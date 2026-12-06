#!/usr/bin/env python3
"""perf-gate decision: compare a candidate result dir against a baseline dir.

Each result dir holds static.json, guest-icount.json, guest-mttcg.json and
meta.json (written by run.sh). With --baseline omitted the gate runs in
self-check mode: absolute limits only (stack budget, zero errors, complete
boots, capacity registry consistency).

Exit status: 0 = PASS (no unwaived hard failure), 1 = FAIL, 2 = usage error.
Outputs gate.json, gate.csv and gate.md in --out.
"""
import argparse
import csv
import datetime
import glob
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))


def load(path):
    try:
        with open(path) as fh:
            return json.load(fh)
    except FileNotFoundError:
        return None


def pct(base, cand):
    if base in (None, 0) or cand is None:
        return None
    return 100.0 * (cand - base) / base


class Gate:
    def __init__(self, waivers):
        self.rows = []
        today = datetime.date.today().isoformat()
        self.waivers = {}
        for w in waivers.get("waivers", []):
            ok = all(w.get(k) for k in ("metric", "reason", "owner", "approved_by", "expires"))
            if ok and w["expires"] >= today:
                self.waivers[w["metric"]] = w

    def add(self, metric, base, cand, delta, limit, status, severity, note=""):
        if status == "FAIL" and metric in self.waivers:
            status = "WAIVED"
            note = (note + " | waiver: " + self.waivers[metric]["reason"]).strip(" |")
        self.rows.append({"metric": metric, "baseline": base, "candidate": cand,
                          "delta_pct": None if delta is None else round(delta, 2),
                          "limit": limit, "status": status, "severity": severity, "note": note})

    def check_pct(self, metric, base, cand, limit, hard=True, floor_abs=0.0, note=""):
        d = pct(base, cand)
        if d is None:
            self.add(metric, base, cand, None, f"<= +{limit}%", "N/A", "info", note or "missing value")
            return
        over = d > limit and (cand - base) > floor_abs
        status = ("FAIL" if hard else "WARN") if over else "PASS"
        self.add(metric, base, cand, d, f"<= +{limit}%", status, "hard" if hard else "warn", note)


def capacity_consts(src_root, regex):
    rx = re.compile(regex)
    found = {}
    for path in glob.glob(os.path.join(src_root, "src", "**", "*.rs"), recursive=True):
        rel = os.path.relpath(path, src_root)
        with open(path, errors="replace") as fh:
            for line in fh:
                m = rx.match(line)
                if m:
                    found[m.group(1)] = (rel, m.group(2).strip())
    return found


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--candidate", required=True)
    ap.add_argument("--baseline")
    ap.add_argument("--cand-src", default=ROOT)
    ap.add_argument("--base-src")
    ap.add_argument("--budgets", default=os.path.join(ROOT, "docs/perf-gate/budgets.json"))
    ap.add_argument("--waivers", default=os.path.join(ROOT, "docs/perf-gate/waivers.json"))
    ap.add_argument("--registry", default=os.path.join(ROOT, "docs/perf-gate/capacity-registry.json"))
    ap.add_argument("--out", required=True)
    ap.add_argument("--profile", choices=["smp1", "smp4"], default="smp1",
                    help="smp1: icount path-length rules are hard; smp4: other vCPUs share the "
                         "icount timeline, so icount timing rules are advisory there")
    args = ap.parse_args()

    B = load(args.budgets)
    g = Gate(load(args.waivers) or {})
    cand = {k: load(os.path.join(args.candidate, f"{k}.json")) for k in ("static", "guest-icount", "guest-mttcg", "meta")}
    base = {k: load(os.path.join(args.baseline, f"{k}.json")) for k in ("static", "guest-icount", "guest-mttcg", "meta")} if args.baseline else None

    # ---- absolute checks (self-check and compare) ----
    cs = cand["static"]
    if cs is None:
        print("candidate static.json missing", file=sys.stderr)
        return 2
    kstack = cs["kernel_stack_bytes"]
    lim = B["stack"]["worst_case_max_fraction_of_kernel_stack"]
    for root, info in cs["stack_worst_case"].items():
        if not info:
            g.add(f"stack.{root}.worst_bytes", None, None, None, "", "N/A", "info", "root symbol not found")
            continue
        gaps = []
        if info["recursion_count"]:
            gaps.append(f"recursion cut at {info['recursion_count']} fn")
        if info["indirect_calls_in_path"]:
            gaps.append(f"{info['indirect_calls_in_path']} indirect calls on path")
        status = "PASS" if info["bytes"] <= kstack * lim else "FAIL"
        g.add(f"stack.{root}.worst_bytes", None, info["bytes"], None, f"<= {int(kstack*lim)} B ({lim:.0%} of {kstack})",
              status, "hard", "estimate: direct-call graph only; " + ("; ".join(gaps) if gaps else "no gaps on path"))
    for mode in ("guest-icount", "guest-mttcg"):
        gr = cand[mode]
        if gr is None:
            g.add(f"{mode}.present", None, None, None, "", "N/A", "info", "not run")
            continue
        complete = gr["complete_boots"] == gr["boots"] and gr["boots"] > 0
        g.add(f"{mode}.boots_complete", None, f"{gr['complete_boots']}/{gr['boots']}", None, "all", "PASS" if complete else "FAIL", "hard")
        errs = {n: c["errors"] for n, c in gr["cases"].items() if c["errors"]}
        g.add(f"{mode}.case_errors", None, sum(errs.values()), None, "0",
              "PASS" if not errs else "FAIL", "hard", ", ".join(f"{k}={v}" for k, v in errs.items()))

    reg = load(args.registry) or {"entries": {}}
    cconsts = capacity_consts(args.cand_src, B["capacity"]["const_regex"])
    for name, ent in reg["entries"].items():
        have = cconsts.get(name)
        ok = have is not None and have[1] == ent["value"]
        g.add(f"capacity.registry.{name}", ent["value"], have[1] if have else None, None, "registry value == source",
              "PASS" if ok else "FAIL", "hard", "" if ok else "registry out of date or constant removed")
    unreviewed = [n for n, e in reg["entries"].items() if not e.get("reviewed")]
    g.add("capacity.registry.unreviewed", None, len(unreviewed), None, "0", "WARN" if unreviewed else "PASS", "warn",
          ", ".join(unreviewed))

    if base:
        bs = base["static"]
        S = B["static"]
        g.check_pct("static.code_bytes", bs.get("code_bytes"), cs.get("code_bytes"), S["text_growth_pct"],
                    note="sum of function symbol sizes (byte-exact)")
        g.check_pct("static.text_section_bytes", bs["sections"].get(".text"), cs["sections"].get(".text"), S["text_growth_pct"],
                    note=".text section, 4 KiB-padded")
        g.check_pct("static.rodata_excl_hs_blob_bytes", bs["rodata_excl_blob"], cs["rodata_excl_blob"], S["rodata_excl_blob_growth_pct"])
        for sec in (".data", ".bss", ".heap", ".stack"):
            b, c = bs["sections"].get(sec, 0), cs["sections"].get(sec, 0)
            grow = c - b
            status = "FAIL" if grow > S["data_bss_growth_explain_bytes"] else "PASS"
            note = f"delta {grow:+d} B"
            if status == "FAIL" and sec in (".data", ".bss"):
                ba, ca = bs.get("rw_statics", {}), cs.get("rw_statics", {})
                ch = sorted(((ca.get(k, 0) - ba.get(k, 0), k) for k in set(ba) | set(ca) if ca.get(k, 0) != ba.get(k, 0)),
                            key=lambda x: -abs(x[0]))[:5]
                note += "; top changes (.data+.bss): " + ", ".join(f"{k} {d:+d}" for d, k in ch)
            g.add(f"static.{sec}_bytes", b, c, pct(b, c), f"growth <= {S['data_bss_growth_explain_bytes']} B or itemised waiver",
                  status, "hard", note)
        bstat = {s["name"]: s["bytes"] for s in bs["largest_statics"]}
        for s in cs["largest_statics"]:
            if s["name"].startswith("anon."):
                continue  # compiler-named constants: hash changes every build
            b = bstat.get(s["name"])
            if b is None or s["bytes"] - b > S["data_bss_growth_explain_bytes"]:
                g.add(f"static.object.{s['name']}", b, s["bytes"], pct(b, s["bytes"]) if b else None,
                      "itemised", "WARN", "warn", "new or grown large static object")
        for key, cf in cs["hot_functions"].items():
            bf = bs["hot_functions"].get(key)
            if not cf or not bf:
                g.add(f"hot.{key}.insns", bf and bf["insns"], cf and cf["insns"], None, "", "N/A", "info", "symbol missing in one build (renamed or inlined)")
                continue
            g.check_pct(f"hot.{key}.insns", bf["insns"], cf["insns"], S["hot_fn_insn_growth_warn_pct"], hard=False)
            dc = cf["direct_calls"] - bf["direct_calls"]
            if dc >= S["hot_fn_new_direct_calls_warn"]:
                g.add(f"hot.{key}.direct_calls", bf["direct_calls"], cf["direct_calls"], None, "no new out-of-line calls",
                      "WARN", "warn", "possible lost inlining")
            fd = cf["frame_bytes"] - bf["frame_bytes"]
            if fd >= B["stack"]["hot_frame_growth_warn_bytes"]:
                g.add(f"hot.{key}.frame_bytes", bf["frame_bytes"], cf["frame_bytes"], pct(bf["frame_bytes"], cf["frame_bytes"]),
                      f"+{B['stack']['hot_frame_growth_warn_bytes']} B", "WARN", "warn")
        for root in cs["stack_worst_case"]:
            bi, ci = bs["stack_worst_case"].get(root), cs["stack_worst_case"].get(root)
            if bi and ci:
                g.check_pct(f"stack.{root}.worst_growth", bi["bytes"], ci["bytes"], B["stack"]["worst_case_growth_warn_pct"], hard=False)
        for tname, ct in cs.get("types", {}).items():
            bt = bs.get("types", {}).get(tname)
            if bt is None or bt["size"] != ct["size"]:
                g.add(f"type.{tname}.size", bt and bt["size"], ct["size"], pct(bt["size"], ct["size"]) if bt else None,
                      "unchanged or explained", "WARN", "warn", "new type" if bt is None else "size changed")
        for tname in bs.get("types", {}):
            if tname not in cs.get("types", {}):
                g.add(f"type.{tname}.size", bs["types"][tname]["size"], None, None, "", "WARN", "warn", "type removed")

        D = B["dynamic_icount"]
        timing_hard = args.profile == "smp1"
        smp_note = "" if timing_hard else "advisory under smp4 (cross-vCPU work shares the icount clock)"
        bi, ci = base["guest-icount"], cand["guest-icount"]
        if bi and ci:
            for name, cc in ci["cases"].items():
                bc = bi["cases"].get(name)
                if not bc:
                    continue
                g.check_pct(f"icount.{name}.median_ns", bc["median_ns"], cc["median_ns"], D["median_regression_pct"], timing_hard, D["abs_noise_floor_ns"], smp_note)
                g.check_pct(f"icount.{name}.p99_ns", bc["p99_ns"], cc["p99_ns"], D["p99_regression_pct"], timing_hard, D["abs_noise_floor_ns"], smp_note)
                if cc.get("outlier_pct") is not None and cc["outlier_pct"] >= 1.0:
                    g.add(f"icount.{name}.outlier_pct", bc.get("outlier_pct"), cc["outlier_pct"], None, "< 1% (p99 must not be IRQ-dominated)",
                          "WARN", "warn", "p99 may include timer IRQs; shrink the batch")
                g.check_pct(f"icount.{name}.max_ns", bc["max_ns"], cc["max_ns"], D["max_regression_pct"], D["max_is_hard"], D["abs_noise_floor_ns"],
                            "advisory: max includes timer IRQs landing in a sample")
            M = B["memory"]
            for step, key, limit in (("after_testsc", "heap_peak", M["heap_peak_growth_pct"]),
                                     ("after_testsc", "heap_allocated", M["heap_after_load_growth_pct"]),
                                     ("after_bench", "heap_allocated", M["heap_after_load_growth_pct"]),
                                     ("boot", "heap_allocated", M["heap_after_load_growth_pct"]),
                                     ("after_testsc", "pages_used", M["pages_used_growth_pct"])):
                b = bi["memory"].get(step, {}).get(key)
                c = ci["memory"].get(step, {}).get(key)
                g.check_pct(f"memory.{step}.{key}", b, c, limit, True)
            for step in ("boot", "after_bench", "after_testsc"):
                b = bi["memory"].get(step, {}).get("alloc_calls")
                c = ci["memory"].get(step, {}).get("alloc_calls")
                g.check_pct(f"memory.{step}.alloc_calls", b, c, 10.0, False)
        bm, cm = base["guest-mttcg"], cand["guest-mttcg"]
        if bm and cm:
            Dm = B["dynamic_mttcg"]
            for name, cc in cm["cases"].items():
                bc = bm["cases"].get(name)
                if bc:
                    g.check_pct(f"mttcg.{name}.median_ns", bc["median_ns"], cc["median_ns"], Dm["median_regression_pct"], False, 0,
                                f"advisory (host-time TCG); spread base {bc['spread_pct']}% cand {cc['spread_pct']}%")

        if args.base_src:
            bconsts = capacity_consts(args.base_src, B["capacity"]["const_regex"])
            for name, (rel, val) in cconsts.items():
                old = bconsts.get(name)
                if old is None or old[1] != val:
                    ent = reg["entries"].get(name)
                    ok = ent is not None and ent.get("value") == val and ent.get("overflow") and ent.get("sizing")
                    g.add(f"capacity.changed.{name}", old[1] if old else None, val, None,
                          "registered with overflow + sizing", "PASS" if ok else "FAIL", "hard", rel)

    hard_fail = [r for r in g.rows if r["status"] == "FAIL"]
    verdict = "FAIL" if hard_fail else "PASS"
    os.makedirs(args.out, exist_ok=True)
    summary = {"verdict": verdict, "mode": "compare" if base else "self-check", "profile": args.profile,
               "candidate": cand["meta"], "baseline": base["meta"] if base else None,
               "counts": {s: sum(1 for r in g.rows if r["status"] == s) for s in ("PASS", "WARN", "FAIL", "WAIVED", "N/A")},
               "rows": g.rows}
    with open(os.path.join(args.out, "gate.json"), "w") as fh:
        json.dump(summary, fh, indent=1)
    with open(os.path.join(args.out, "gate.csv"), "w", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=list(g.rows[0].keys()))
        w.writeheader()
        w.writerows(g.rows)
    with open(os.path.join(args.out, "gate.md"), "w") as fh:
        fh.write(f"# perf-gate {verdict} ({summary['mode']}, profile {args.profile})\n\n")
        fh.write(f"candidate: {json.dumps(cand['meta'])}\n\nbaseline: {json.dumps(base['meta']) if base else '-'}\n\n")
        fh.write(f"counts: {summary['counts']}\n\n| metric | baseline | candidate | delta % | limit | status | note |\n|---|---|---|---|---|---|---|\n")
        for r in g.rows:
            if r["status"] in ("FAIL", "WARN", "WAIVED"):
                fh.write(f"| {r['metric']} | {r['baseline']} | {r['candidate']} | {r['delta_pct']} | {r['limit']} | {r['status']} | {r['note']} |\n")
    print(f"perf-gate {verdict} ({summary['mode']}): {summary['counts']} -> {args.out}/gate.md")
    for r in hard_fail:
        print(f"  FAIL {r['metric']}: {r['baseline']} -> {r['candidate']} ({r['delta_pct']}%) limit {r['limit']} {r['note']}")
    return 1 if hard_fail else 0


if __name__ == "__main__":
    sys.exit(main())
