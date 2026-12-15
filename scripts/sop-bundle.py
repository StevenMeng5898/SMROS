#!/usr/bin/env python3
"""Build a failure bundle from a PTY run, a recorded session, or a serial log."""

from __future__ import annotations

import json
import os
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ptyloop_common as common  # noqa: E402

ROOT = common.ROOT
HEAVY_SKIPS = (
    "verus=skip cbmc-futex=skip signal-wake-model=skip futex-stress=skip "
    "posix-tool-test=skip posix-fetch=skip posix-audit=skip posix-build=skip posix-stage=skip"
)


def main(argv: list[str]) -> int:
    if "--help" in argv or not argv:
        print(
            "usage: sop-bundle.py (--run DIR | --session DIR|latest | --serial FILE) "
            "[--post-guest FILE] [--profile smpN] [--out DIR] [--grade]",
            file=sys.stderr,
        )
        return 0 if "--help" in argv else 2
    if "--grade" in argv and "--session" in argv:
        return grade_session(argv)
    if "--run" in argv:
        run = Path(_value(argv, "--run") or "")
        if not run.is_dir():
            print(f"run not found: {run}", file=sys.stderr)
            return 2
        text = _read_run_text(run)
        results = {}
        if (run / "results.json").is_file():
            results = json.loads((run / "results.json").read_text(encoding="utf-8"))
        out = Path(_value(argv, "--out") or "") if _value(argv, "--out") else None
        path = build_bundle(text, results, run_dir=run, out=out, post_guest=_post_text(run, argv))
        print(path)
        return 1 if results.get("verdict") == "FAIL" or results.get("kind") not in {None, "pass"} else 0
    if "--serial" in argv:
        serial = Path(_value(argv, "--serial") or "")
        if not serial.is_file():
            print(f"serial not found: {serial}", file=sys.stderr)
            return 2
        text = serial.read_text(encoding="utf-8", errors="replace")
        profile = _value(argv, "--profile")
        smp = int(profile[3:]) if profile and profile.startswith("smp") else _smp_from_text(text)
        post = None
        post_flag = _value(argv, "--post-guest")
        if post_flag:
            post = Path(post_flag).read_text(encoding="utf-8", errors="replace")
        results = _results_from_text(text, smp)
        path = build_bundle(text, results, run_dir=None, out=_out(argv), post_guest=post, smp=smp)
        print(path)
        return 1
    if "--session" in argv:
        print("use --session with --grade, or pass --run/--serial", file=sys.stderr)
        return 2
    print("usage: sop-bundle.py --run DIR | --serial FILE | --session DIR --grade", file=sys.stderr)
    return 2


def grade_session(argv: list[str]) -> int:
    token = _value(argv, "--session") or "latest"
    session = _resolve_session(token)
    serial = session / "serial.log"
    if not serial.is_file():
        raw = session / "transcript.raw"
        text = raw.read_text(encoding="utf-8", errors="replace") if raw.is_file() else ""
    else:
        text = serial.read_text(encoding="utf-8", errors="replace")
    meta = {}
    if (session / "meta.json").is_file():
        meta = json.loads((session / "meta.json").read_text(encoding="utf-8"))
    smp = int(meta.get("qemu_smp") or _smp_from_text(text) or 4)
    parsed = common.parse_hermes_in_log(text) or {}
    mode = "strict" if parsed.get("strict") else "advisory"
    graded = common.grade_serial(
        text,
        smp=smp,
        suite=parsed.get("suite"),
        iterations=int(parsed.get("iterations") or 0),
        seed=int(parsed.get("seed") or 1),
        post_guest=None,
        mode=mode,
    )
    if graded["rc"] == 0 and not common.FATAL_RE.search(text):
        return 0
    results = _results_from_text(text, smp)
    results["grade"] = {"mode": mode, "rc": graded["rc"], "problems": graded["problems"]}
    results["verdict"] = "FAIL"
    path = build_bundle(text, results, run_dir=session, out=_out(argv), smp=smp)
    print(path)
    return 1


def build_bundle(
    text: str,
    results: dict,
    *,
    run_dir: Path | None,
    out: Path | None,
    post_guest: str | None = None,
    smp: int | None = None,
) -> Path:
    kind = results.get("kind") or _kind_from_text(text)
    problems = list((results.get("grade") or {}).get("problems") or [])
    command = results.get("command") or ""
    parsed = common.parse_hermes_command(command) if command else common.parse_hermes_in_log(text)
    if parsed and not command:
        command = parsed.get("line", "")
    bad_index, bad_line = _bad_line(text, kind)
    key = common.failure_key(
        kind,
        text,
        command=command,
        regex=str(results.get("regex") or _regex_from_results(results)),
        problems=problems,
    )
    sig = results.get("signature") or common.signature(kind, key)
    smp_value = int(smp or results.get("smp") or _smp_from_text(text) or 4)
    seed = int(results.get("seed") or (parsed or {}).get("seed") or 1)
    iterations = int(results.get("iterations") or (parsed or {}).get("iterations") or 0)
    last_iter, last_n, op = _last_iter(text, bad_index)
    if results.get("last_iter"):
        match = re.search(r"(\d+)/(\d+)(?: op=(.*))?", str(results["last_iter"]))
        if match:
            last_iter = int(match.group(1))
            last_n = int(match.group(2))
            op = (match.group(3) or op).strip()
    phase = ""
    for line in text.splitlines()[: bad_index + 1]:
        if line.startswith("Hermes test-all phase "):
            phase = line
    suite = (parsed or {}).get("suite") or ("smoke" if "hermes test-all smoke" in text else "sop" if "hermes test-all sop" in text else "")
    stamp = time.strftime("%Y%m%d-%H%M%S") + f"-{time.time_ns() % 1_000_000:06d}"
    dest = out or (ROOT / "target" / "sop-bundles" / stamp)
    dest.mkdir(parents=True, exist_ok=True)
    excerpt = _excerpt(text, bad_index, kind)
    if phase and phase not in excerpt:
        excerpt = phase + "\n" + excerpt
    (dest / "serial-excerpt.log").write_text(excerpt if excerpt.endswith("\n") or not excerpt else excerpt + "\n", encoding="utf-8")
    post_body = post_guest if post_guest is not None else "无\n"
    if post_guest is None and run_dir is not None and (run_dir / "post-guest.log").is_file():
        post_body = (run_dir / "post-guest.log").read_text(encoding="utf-8", errors="replace")
    if not post_body:
        post_body = "无\n"
    if not post_body.endswith("\n"):
        post_body += "\n"
    (dest / "post-guest.log").write_text(post_body, encoding="utf-8")
    (dest / "signature.txt").write_text(sig + "\n", encoding="utf-8")
    git_head = _meta_line(text, "git_head")
    summary = _summary_md(
        kind=kind,
        sig=sig,
        smp=smp_value,
        command=command,
        seed=seed,
        last_iter=last_iter,
        last_n=last_n,
        op=op,
        bad_line=bad_line,
        bad_index=bad_index,
        problems=problems,
        post_guest=post_body,
        restarts=int(results.get("restarts") or 0),
        elapsed=results.get("elapsed"),
        git_head=git_head,
        run_dir=str(run_dir) if run_dir else "",
    )
    (dest / "summary.md").write_text(summary, encoding="utf-8")
    case_path = str(results.get("case") or "")
    step_no = int(results.get("step") or 1)
    repro = _repro(
        suite=suite,
        smp=smp_value,
        seed=seed,
        last_iter=last_iter,
        case_path=case_path,
        step_no=step_no,
        signature=sig,
        command=command,
    )
    repro_path = dest / "repro.sh"
    repro_path.write_text(repro, encoding="utf-8")
    repro_path.chmod(0o755)
    (dest / "cli-prompt.md").write_text(_cli_prompt(dest, sig, kind), encoding="utf-8")
    bundle = {
        "kind": kind,
        "signature": sig,
        "smp": smp_value,
        "cmd": command,
        "seed": seed,
        "iterations": iterations,
        "last_iter": last_iter,
        "op": op,
        "first_bad_line": bad_line,
        "problems": problems,
        "run_dir": str(run_dir) if run_dir else "",
        "git_head": git_head,
    }
    (dest / "bundle.json").write_text(json.dumps(bundle, indent=2) + "\n", encoding="utf-8")
    if run_dir is not None and out is None:
        link = run_dir / "bundle"
        if link.is_symlink() or link.exists():
            if link.is_symlink() or link.is_file():
                link.unlink()
        if not link.exists():
            link.symlink_to(os.path.relpath(dest, run_dir))
    elif run_dir is not None and out == run_dir / "bundle":
        pass
    return dest


def _summary_md(**fields: object) -> str:
    rows = [
        ("kind", fields["kind"]),
        ("signature", fields["sig"]),
        ("smp", fields["smp"]),
        ("command", fields["command"]),
        ("seed", fields["seed"]),
        ("last_iter", f"{fields['last_iter']}/{fields['last_n']} op={fields['op']}"),
        ("first_bad", f"L{int(fields['bad_index']) + 1}:{fields['bad_line']}"),
        ("problems", ",".join(fields["problems"]) if fields["problems"] else ""),
        ("post_guest", " | ".join(_post_status(str(fields["post_guest"])))),
        ("restarts", fields["restarts"]),
        ("elapsed", fields["elapsed"]),
        ("git_head", fields["git_head"]),
        ("run", fields["run_dir"]),
    ]
    lines = ["| field | value |", "|---|---|"]
    for key, value in rows:
        cell = str(value).replace("|", "\\|").replace("\n", " ")
        lines.append(f"| {key} | {cell} |")
    return "\n".join(lines) + "\n"


def _post_status(text: str) -> list[str]:
    found = []
    for stage in ("el0", "skt", "st"):
        for word in ("PASS", "FAIL", "not-run"):
            if f"Post-guest stage {stage} {word}" in text:
                found.append(f"{stage}={word}")
                break
        else:
            found.append(f"{stage}=missing")
    return found


def _excerpt(text: str, bad_index: int, kind: str) -> str:
    lines = text.splitlines()
    if kind in {"hang", "timeout"} or bad_index >= len(lines):
        window = lines[-400:]
    else:
        start = max(0, bad_index - 300)
        end = min(len(lines), bad_index + 100)
        window = lines[start:end]
    body = "\n".join(window)
    return body + ("\n" if body else "")


def _bad_line(text: str, kind: str) -> tuple[int, str]:
    lines = text.splitlines()
    if kind in {"hang", "timeout"}:
        return (len(lines) - 1 if lines else 0, lines[-1] if lines else "")
    for index, line in enumerate(lines):
        if common.FATAL_RE.search(line) or common.SOFT_FAIL_RE.search(line) or line.startswith("Hermes test-all result: FAIL"):
            return index, line
    return (len(lines) - 1 if lines else 0, lines[-1] if lines else "")


def _last_iter(text: str, bad_index: int) -> tuple[int, int, str]:
    last = (0, 0, "")
    for line in text.splitlines()[: bad_index + 1]:
        found = common.ITER_RE.search(line)
        if found:
            last = (int(found.group(1)), int(found.group(2)), (found.group(3) or "").strip())
    return last


def _kind_from_text(text: str) -> str:
    if re.search(r"PANIC", text):
        return "panic"
    if common.FATAL_RE.search(text):
        return "fatal-exc"
    if "Hermes test-all result: FAIL" in text:
        return "result-fail"
    if common.SOFT_FAIL_RE.search(text):
        return "soft"
    return "hang"


def _results_from_text(text: str, smp: int) -> dict:
    kind = _kind_from_text(text)
    parsed = common.parse_hermes_in_log(text) or {}
    bad_index, _line = _bad_line(text, kind)
    last_iter, _last_n, op = _last_iter(text, bad_index)
    key = common.failure_key(kind, text, command=parsed.get("line", ""), problems=[])
    return {
        "verdict": "FAIL",
        "kind": kind,
        "signature": common.signature(kind, key),
        "smp": smp,
        "command": parsed.get("line", ""),
        "seed": parsed.get("seed", 1),
        "iterations": parsed.get("iterations", 0),
        "last_iter": f"{last_iter}/{_last_n} op={op}".strip(),
        "restarts": max(0, len(common.BANNER_RE.findall(text)) - 1),
        "grade": {"problems": []},
    }


def _repro(
    *,
    suite: str,
    smp: int,
    seed: int,
    last_iter: int,
    case_path: str,
    step_no: int,
    signature: str,
    command: str,
) -> str:
    rounds = max(1, last_iter + 2)
    if case_path and not command.startswith("hermes test-all"):
        level1 = f"scripts/smros-shell-replay.py --case {sh_quote(case_path)} --upto {step_no}"
        level2 = level1
    elif suite == "smoke":
        args = f"seed={seed} iterations={rounds}"
        level1 = f"scripts/smros-shell-replay.py --hermes smoke --smp {smp} --args {sh_quote(args)}"
        level2 = level1
    else:
        args = (
            f"seed={seed} iterations={rounds} posixtest=skip sectest=skip vmc=off {HEAVY_SKIPS}"
        )
        level1 = f"scripts/smros-shell-replay.py --hermes sop --smp {smp} --args {sh_quote(args)}"
        original = command or f"hermes test-all sop seed={seed}"
        level2 = (
            f"scripts/smros-shell-replay.py --hermes sop --smp {smp} --args {sh_quote(original.removeprefix('hermes test-all sop').strip() or f'seed={seed}')}"
        )
    return f"""#!/usr/bin/env bash
# Re-run the failure. Level 1 is the short command; level 2 is the original.
set -euo pipefail
root="$(git -C "$(dirname "$0")" rev-parse --show-toplevel 2>/dev/null || true)"
if [ -z "$root" ]; then
  dir="$(cd "$(dirname "$0")" && pwd)"
  while [ "$dir" != "/" ]; do
    if [ -f "$dir/Makefile" ] && [ -f "$dir/scripts/smros-shell-replay.py" ]; then
      root="$dir"
      break
    fi
    dir="$(dirname "$dir")"
  done
fi
if [ -z "$root" ] || [ ! -d "$root" ]; then
  echo "cannot locate repository root" >&2
  exit 127
fi
cd "$root"
LEVEL=1
if [ "${{1:-}}" = "--level" ]; then
  LEVEL="${{2:-1}}"
fi
LOG="$(mktemp)"
OUT="$root/target/pty-runs/repro-$$"
mkdir -p "$OUT"
set +e
if [ "$LEVEL" = "2" ]; then
  {level2} --out "$OUT" >"$LOG" 2>&1
else
  {level1} --out "$OUT" >"$LOG" 2>&1
fi
rc=$?
set -e
sig=""
if [ -f "$OUT/signature.txt" ]; then
  sig="$(tr -d '[:space:]' < "$OUT/signature.txt")"
fi
expected="{signature}"
if [ "$rc" -ne 0 ] && [ "$sig" = "$expected" ]; then
  echo REPRODUCED
  exit 1
fi
if [ "$rc" -ne 0 ]; then
  echo DIFFERENT-FAILURE
  exit 1
fi
echo NOT-REPRODUCED
exit 0
"""


def sh_quote(text: str) -> str:
    return "'" + text.replace("'", "'\"'\"'") + "'"


def _cli_prompt(dest: Path, sig: str, kind: str) -> str:
    return f"""# 修复任务卡（PTY 失败证据）

证据目录：`{dest}`
失败种类：`{kind}`
签名：`{sig}`

## 硬规则

- 不修改 `third_party/posixtest/**`。
- 不嵌套 QEMU。post-guest 必须等这次 `make run` 的 QEMU 退出。
- 不杀别人的进程。只允许回收「没有 qemu-system 在跑、却占着 `/tmp/smros-gate.lock` 的空闲 smros-vm-launcher」。
- 不开 PR，不用 `--no-verify`，严禁推 master，严禁 force-push。
- 锁只用 `flock -o -w 60`。不要无界等待。
- 不要 `git add -A` 或 `git add .`。

## 必须先复现

运行本目录的 `repro.sh`，直到输出 `REPRODUCED`。如果没有复现，先把会话用
`scripts/smros-shell-record.py --session latest --to-case <name>` 收成回归用例，并确认它是红的。

## 修复

修的是工具或用例，不是用删断言掩盖失败。失败签名不变就说明修错了，换假设，不要重复同一个补丁。

必须新增或更新一个 `tests/pty/cases/*.json` 回归用例。

## 门禁

- `repro.sh` 转为绿色（退出码 0，且不再打印 `REPRODUCED`）。
- `make build ut it`。diff 涉及 `verification/` 或 `kernel_objects/cap*` 时再加 `make verus`。
- `bash scripts/test-pty-loop.sh`
- `scripts/smros-shell-replay.py --suite fast`
- `flock -o -w 60 /tmp/smros-gate.lock env SMROS_GATE_LOCK_HELD=1 scripts/smros-shell-replay.py --hermes smoke --smp 2,4` 必须 strict PASS。

提交说明：`fix(pty-loop): {sig} <一句话>`

只提交并只推调用方事先建好的 `wi/<WI-ID>/<卡>` 工单分支。在 master 或非 wi 分支上拒绝提交和推送。

回执写 `05-receipt-<卡>.md`，包含原生命令、原始输出、未验证项、SOP 档位建议、专利自检。

缺工具缺环境自己装，不要问。长步骤用这个格式汇报：

`[PTY-LOOP] [<卡>:<步骤>] [已用时 HH:MM:SS] [Status: running|done|blocked] [一句话]`
"""


def _regex_from_results(results: dict) -> str:
    return str(results.get("regex") or "")


def _read_run_text(run: Path) -> str:
    serial = run / "serial.log"
    if serial.is_file():
        return serial.read_text(encoding="utf-8", errors="replace")
    raw = run / "transcript.raw"
    if raw.is_file():
        return raw.read_text(encoding="utf-8", errors="replace")
    return ""


def _post_text(run: Path, argv: list[str]) -> str | None:
    flag = _value(argv, "--post-guest")
    if flag:
        return Path(flag).read_text(encoding="utf-8", errors="replace")
    path = run / "post-guest.log"
    if path.is_file():
        return path.read_text(encoding="utf-8", errors="replace")
    return None


def _out(argv: list[str]) -> Path | None:
    raw = _value(argv, "--out")
    return Path(raw) if raw else None


def _smp_from_text(text: str) -> int:
    match = re.search(r"^hardware_online_cpus=(\d+)$", text, re.M)
    if match:
        return int(match.group(1))
    match = re.search(r"^smp cores=(\d+)", text, re.M)
    if match:
        return int(match.group(1))
    return 4


def _meta_line(text: str, key: str) -> str:
    match = re.search(rf"^{key}=(.*)$", text, re.M)
    return match.group(1).strip() if match else ""


def _resolve_session(token: str) -> Path:
    root = ROOT / "target" / "shell-sessions"
    path = (root / "latest").resolve() if token == "latest" else Path(token)
    if not path.is_dir():
        path = root / token
    if not path.is_dir():
        raise SystemExit(2)
    return path


def _value(argv: list[str], flag: str) -> str | None:
    if flag not in argv:
        return None
    index = argv.index(flag)
    if index + 1 >= len(argv):
        return ""
    return argv[index + 1]


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
