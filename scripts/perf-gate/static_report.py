#!/usr/bin/env python3
"""Static performance/memory report for one SMROS kernel ELF.

Collects (all from real tool output, no estimates except where marked):
  * section sizes (llvm-size -A)
  * embedded host_shared blob (SMROS_HS_BLOB) split out of .rodata
  * largest static objects (.data/.bss/.rodata, llvm-nm -S)
  * hot-path function sizes, instruction counts, direct/indirect call counts
    (llvm-objdump -d; AArch64 instructions are 4 bytes)
  * per-function stack frames from prologues and a worst-case call-chain
    stack estimate from fixed roots (direct calls only; indirect calls and
    recursion are reported as gaps, never silently ignored)
  * type sizes/alignments from rustc -Zprint-type-sizes (optional --types)

Usage: static_report.py --elf smros.elf [--types types.txt] --out report.json
"""
import argparse
import glob
import json
import os
import re
import shutil
import subprocess
import sys
from collections import defaultdict

HOT_FUNCTIONS = {
    # gate key            : regex on demangled symbol (".llvm.NNN" suffix stripped)
    "syscall_entry": r"^handle_syscall_simple$",
    "dispatch_zircon": r"^smros::syscall::syscall::dispatch_zircon_syscall$",
    "dispatch_linux": r"^smros::syscall::syscall::dispatch_linux_syscall$",
    "el0_resolve_handle": r"^smros::syscall::syscall::el0_resolve_handle$",
    "channel_create": r"^smros::kernel_objects::channel::sys_channel_create$",
    "channel_write": r"^smros::kernel_objects::channel::sys_channel_write$",
    "channel_read": r"^smros::kernel_objects::channel::sys_channel_read$",
    "Channel::write": r"^<smros::kernel_objects::channel::Channel>::write$",
    "futex_wait": r"^smros::syscall::syscall::sys_futex_wait$",
    "futex_wake": r"^smros::syscall::syscall::sys_futex_wake$",
    "futex_requeue": r"^smros::syscall::syscall::sys_futex_requeue$",
    "linux_futex_wait": r"^smros::syscall::linux_futex::wait$",
    "handle_duplicate": r"^smros::syscall::syscall::sys_handle_duplicate$",
    "handle_close": r"^smros::syscall::syscall::sys_handle_close$",
    "vmo_set_size": r"^smros::syscall::syscall::sys_vmo_set_size$",
    "Vmo::set_len": r"^<smros::kernel_objects::vmo::Vmo>::set_len$",
    "page_alloc": r"^<smros::kernel_lowlevel::memory::PageFrameAllocator>::alloc$",
    "page_free": r"^<smros::kernel_lowlevel::memory::PageFrameAllocator>::free$",
    "sched_schedule_on_cpu": r"^smros::kernel_objects::scheduler::schedule_on_cpu$",
    "sched_yield_now": r"^smros::kernel_objects::scheduler::yield_now$",
    "sched_highest_ready_prio": r"^<smros::kernel_objects::scheduler::Scheduler>::highest_ready_priority$",
    "sched_set_ready_bit": r"^<smros::kernel_objects::scheduler::Scheduler>::set_ready_bit$",
    "sched_block_thread": r"^<smros::kernel_objects::scheduler::Scheduler>::block_thread$",
    "sched_wake_step": r"^<smros::kernel_objects::scheduler::Scheduler>::wake_step$",
    "context_switch": r"^context_switch$",
    "irq_handler": r"^irq_interrupt_handler$",
}

STACK_ROOTS = {
    "syscall_path": r"^handle_syscall_simple$",
    "irq_path": r"^irq_interrupt_handler$",
    "schedule_path": r"^smros::kernel_objects::scheduler::schedule_on_cpu$",
}

KEY_TYPES = [
    r"kernel_objects::scheduler::Scheduler",
    r"kernel_lowlevel::arch::thread::ThreadControlBlock",
    r"kernel_objects::scheduler::ThreadScheduleInfo",
    r"kernel_lowlevel::memory::PageFrameAllocator",
    r"kernel_lowlevel::lowlevel_logic::PageFrameAllocatorCore<\d+>",
    r"kernel_objects::futex::FutexTable",
    r"syscall::linux_futex::FutexQueue<\d+>",
    r"kernel_objects::channel::Channel",
    r"kernel_objects::channel::ChannelMessage",
    r"kernel_objects::channel::ChannelMsgRing",
    r"alloc::collections::VecDeque<kernel_objects::channel::ChannelMessage>",
    r"kernel_objects::channel::ChannelTable",
    r"kernel_objects::vmo::Vmo",
    r"syscall::syscall::MemorySyscallState",
    r"syscall::syscall::HandleNamespace<.*>",
    r"kernel_lowlevel::kernel_budget::Budget",
]

SUFFIX = re.compile(r"\s*\(\.llvm\.\d+\)$|\.llvm\.\d+$")


def rustc_sysroot():
    return subprocess.run(
        ["rustc", "--print", "sysroot"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout.strip()


def llvm_tool(name):
    """Resolve llvm-size / llvm-nm / llvm-objdump.

    Debian often has no `llvm-size` on PATH. rustup's `llvm-tools-preview`
    puts them under `$(rustc --print sysroot)/lib/rustlib/*/bin/`.
    """
    env_key = name.upper().replace("-", "_")
    override = os.environ.get(env_key)
    if override:
        return override
    found = shutil.which(name)
    if found:
        return found
    try:
        matches = glob.glob(os.path.join(rustc_sysroot(), "lib", "rustlib", "*", "bin", name))
    except (subprocess.CalledProcessError, FileNotFoundError):
        matches = []
    if matches:
        return sorted(matches)[-1]
    raise FileNotFoundError(
        f"{name} not found on PATH or in rustc sysroot; "
        "install llvm-tools-preview (`rustup component add llvm-tools-preview`) "
        f"or set {env_key}"
    )


def run(cmd):
    return subprocess.run(cmd, check=True, capture_output=True, text=True).stdout


def sections(elf):
    out = {}
    for line in run([llvm_tool("llvm-size"), "-A", "-d", elf]).splitlines():
        parts = line.split()
        if len(parts) >= 3 and parts[0].startswith(".") and parts[1].isdigit():
            out[parts[0]] = int(parts[1])
    return out


def symbols(elf):
    syms = []
    for line in run([llvm_tool("llvm-nm"), "-C", "-S", "--size-sort", elf]).splitlines():
        m = re.match(r"^([0-9a-f]+) ([0-9a-f]+) (\w) (.*)$", line)
        if m:
            syms.append({"addr": int(m.group(1), 16), "size": int(m.group(2), 16),
                         "kind": m.group(3), "name": SUFFIX.sub("", m.group(4))})
    return syms


FUNC_HDR = re.compile(r"^([0-9a-f]+) <(.*)>:$")
INSN = re.compile(r"^\s*([0-9a-f]+):\s+(\S+)\s*(.*)$")
CALL_TGT = re.compile(r"<([^>]+)>")


def parse_disasm(elf):
    """Return {func: {"insns": n, "calls": set, "tail": set, "indirect": n, "frame": n, "dyn": bool}}"""
    funcs = {}
    cur = None
    text = run([llvm_tool("llvm-objdump"), "-d", "-C", "--no-show-raw-insn", "--section=.text", elf])
    for line in text.splitlines():
        h = FUNC_HDR.match(line)
        if h:
            name = SUFFIX.sub("", h.group(2))
            cur = funcs.setdefault(name, {"insns": 0, "calls": set(), "tail": set(),
                                          "indirect": 0, "frame": 0, "dyn": False,
                                          "prologue_open": True, "bl": 0})
            continue
        if cur is None:
            continue
        m = INSN.match(line)
        if not m:
            continue
        op, args = m.group(2), m.group(3)
        cur["insns"] += 1
        if op == "bl":
            t = CALL_TGT.search(args)
            if t:
                tgt = SUFFIX.sub("", t.group(1))
                if "+0x" not in tgt:
                    cur["calls"].add(tgt)
            cur["bl"] += 1
        elif op == "blr":
            cur["indirect"] += 1
        elif op == "b":
            t = CALL_TGT.search(args)
            if t and "+0x" not in t.group(1):
                cur["tail"].add(SUFFIX.sub("", t.group(1)))
        if cur["prologue_open"]:
            # prologue: count sp decrements until the first branch/call
            if op in ("b", "bl", "blr", "br", "ret", "cbz", "cbnz", "tbz", "tbnz") or op.startswith("b."):
                cur["prologue_open"] = False
                continue
            mm = re.match(r"^(?:stp|str|stur)\s.*\[sp, #-(0x[0-9a-f]+|\d+)\]!", f"{op} {args}")
            if mm:
                cur["frame"] += int(mm.group(1), 0)
                continue
            mm = re.match(r"^sub\s+sp, sp, #(0x[0-9a-f]+|\d+)(?:, lsl #(\d+))?$", f"{op} {args}".strip())
            if mm:
                cur["frame"] += int(mm.group(1), 0) << int(mm.group(2) or 0)
                continue
            if re.match(r"^sub\s+sp, sp, x\d+", f"{op} {args}") or (op == "mov" and args.startswith("sp, x")):
                cur["dyn"] = True
    for f in funcs.values():
        f.pop("prologue_open", None)
    return funcs


def worst_stack(funcs, root):
    memo, onstack, gaps = {}, set(), {"recursion": set(), "indirect_calls_in_path": 0, "dynamic_frames": set()}

    def dfs(fn):
        if fn in memo:
            return memo[fn]
        if fn in onstack:
            gaps["recursion"].add(fn)
            return (0, [])
        f = funcs.get(fn)
        if f is None:
            return (0, [])
        onstack.add(fn)
        best = (0, [])
        for callee in f["calls"] | f["tail"]:
            if callee == fn:
                gaps["recursion"].add(fn)
                continue
            d = dfs(callee)
            if d[0] > best[0]:
                best = d
        onstack.discard(fn)
        res = (f["frame"] + best[0], [fn] + best[1])
        memo[fn] = res
        return res

    depth, path = dfs(root)
    for fn in path:
        if funcs[fn]["indirect"]:
            gaps["indirect_calls_in_path"] += funcs[fn]["indirect"]
        if funcs[fn]["dyn"]:
            gaps["dynamic_frames"].add(fn)
    return {"bytes": depth, "path": [(fn, funcs[fn]["frame"]) for fn in path],
            "recursion": sorted(gaps["recursion"])[:20],
            "recursion_count": len(gaps["recursion"]),
            "indirect_calls_in_path": gaps["indirect_calls_in_path"],
            "dynamic_frames": sorted(gaps["dynamic_frames"])}


def parse_types(path):
    types = {}
    cur = None
    with open(path, errors="replace") as fh:
        for line in fh:
            m = re.match(r"print-type-size type: `(.*)`: (\d+) bytes, alignment: (\d+) bytes", line)
            if m:
                types[m.group(1)] = {"size": int(m.group(2)), "align": int(m.group(3))}
    out = {}
    for pat in KEY_TYPES:
        rx = re.compile("^" + pat + "$")
        for name, v in types.items():
            if rx.match(name):
                out[name] = v
    return out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--elf", required=True)
    ap.add_argument("--types")
    ap.add_argument("--out", required=True)
    ap.add_argument("--label", default="")
    ap.add_argument("--kernel-stack-bytes", type=int, default=0x4_0000,
                    help="ARM64 DEFAULT_STACK_SIZE (src/kernel_lowlevel/ARM64/thread.rs)")
    args = ap.parse_args()

    sec = sections(args.elf)
    syms = symbols(args.elf)
    blob = next((s["size"] for s in syms if s["name"] == "SMROS_HS_BLOB"), 0)
    statics = [s for s in syms if s["kind"] in "dDbBrR" and s["size"] >= 16384]
    statics.sort(key=lambda s: -s["size"])
    funcs = parse_disasm(args.elf)

    hot = {}
    for key, pat in HOT_FUNCTIONS.items():
        rx = re.compile(pat)
        names = [n for n in funcs if rx.match(n)]
        if not names:
            hot[key] = None
            continue
        n = names[0]
        f = funcs[n]
        size = next((s["size"] for s in syms if s["name"] == n and s["kind"] in "tT"), f["insns"] * 4)
        hot[key] = {"symbol": n, "bytes": size, "insns": f["insns"], "direct_calls": f["bl"],
                    "indirect_calls": f["indirect"], "frame_bytes": f["frame"],
                    "dynamic_frame": f["dyn"], "duplicates": len(names)}

    stack = {}
    for key, pat in STACK_ROOTS.items():
        rx = re.compile(pat)
        root = next((n for n in funcs if rx.match(n)), None)
        stack[key] = worst_stack(funcs, root) if root else None
    frames = sorted(((f["frame"], n) for n, f in funcs.items()), reverse=True)[:25]

    report = {
        "label": args.label,
        "elf": args.elf,
        "sections": sec,
        "hs_blob_bytes": blob,
        "rodata_excl_blob": sec.get(".rodata", 0) - blob,
        # .text is padded to 4 KiB by the linker script; the sum of function
        # symbol sizes is the byte-exact code size the gate uses.
        "code_bytes": sum(s["size"] for s in syms if s["kind"] in "tT"),
        "static_reserved_bytes": {k: sec.get(k, 0) for k in (".data", ".bss", ".heap", ".stack")},
        # every writable static >= 256 B, so a .data/.bss change can be itemised
        "rw_statics": {s["name"]: s["size"] for s in syms if s["kind"] in "dDbB" and s["size"] >= 256},
        "largest_statics": [{"name": s["name"], "bytes": s["size"], "kind": s["kind"]} for s in statics[:40]],
        "hot_functions": hot,
        "function_count": len(funcs),
        "largest_frames": [{"symbol": n, "frame_bytes": b} for b, n in frames],
        "stack_worst_case": stack,
        "kernel_stack_bytes": args.kernel_stack_bytes,
        "types": parse_types(args.types) if args.types else {},
    }
    with open(args.out, "w") as fh:
        json.dump(report, fh, indent=1, default=list)
    print(f"static report: {args.out} (.text={sec.get('.text')} rodata_excl_blob={report['rodata_excl_blob']} "
          f".data={sec.get('.data')} .bss={sec.get('.bss')})")


if __name__ == "__main__":
    sys.exit(main())
