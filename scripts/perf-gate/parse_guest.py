#!/usr/bin/env python3
"""Aggregate perf-gate guest serial logs (several boots of one build, one mode).

Per case and boot the guest prints batch statistics. Per-op values are
(batch_ns - clock_pair_median_ns) / batch. Across boots we report:
  median_ns : median of the per-boot medians
  p99_ns    : worst per-boot p99
  max_ns    : worst per-boot max
  spread_pct: (max-min)/median of the per-boot medians, a noise indicator
Memory snapshots (meminfo) are taken from every boot; the gate uses the
median across boots.

Usage: parse_guest.py --mode icount --out guest-icount.json LOG [LOG...]
"""
import argparse
import json
import re
import statistics
import sys

CASE = re.compile(r"PERFGATE case=(\S+) batch=(\d+) samples=(\d+) min=(\d+) median=(\d+) p99=(\d+) max=(\d+) errors=(\d+)(?: outliers_gt2x=(\d+))?")
STEP = re.compile(r"# PERFGATE-STEP (\S+) ")
HEAP = re.compile(r"Kernel heap: allocated=(\d+) reserve=\d+ limit=\d+ accounted=(\d+) peak=(\d+) alloc_calls=(\d+)")
PAGES = re.compile(r"│\s+Pages:\s+(\d+)")


def parse_log(path):
    text = open(path, "rb").read().decode("utf-8", "replace")
    cases, mem, step = {}, {}, None
    page_buf = []
    for line in text.splitlines():
        s = STEP.search(line)
        if s:
            step = s.group(1)
            page_buf = []
            continue
        m = CASE.search(line)
        if m:
            name = m.group(1)
            cases.setdefault(name, []).append({
                "batch": int(m.group(2)), "samples": int(m.group(3)), "min": int(m.group(4)),
                "median": int(m.group(5)), "p99": int(m.group(6)), "max": int(m.group(7)),
                "errors": int(m.group(8)), "outliers": int(m.group(9) or 0)})
            continue
        p = PAGES.search(line)
        if p:
            page_buf.append(int(p.group(1)))
            continue
        h = HEAP.search(line)
        if h and step:
            snap = {"heap_allocated": int(h.group(1)), "accounted": int(h.group(2)),
                    "heap_peak": int(h.group(3)), "alloc_calls": int(h.group(4))}
            if len(page_buf) >= 3:
                snap.update({"pages_total": page_buf[0], "pages_used": page_buf[1], "pages_free": page_buf[2]})
            mem[step] = snap
    done = "# PERFGATE-DONE" in text
    return cases, mem, done


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--mode", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--label", default="")
    ap.add_argument("logs", nargs="+")
    args = ap.parse_args()

    per_boot = [parse_log(p) for p in args.logs]
    complete = [b for b in per_boot if b[2]]
    names = []
    for cases, _, _ in per_boot:
        for n in cases:
            if n not in names:
                names.append(n)
    result = {"label": args.label, "mode": args.mode, "boots": len(per_boot),
              "complete_boots": len(complete), "logs": args.logs, "cases": {}, "memory": {}}
    for name in names:
        if name == "clock_pair":
            continue
        meds, p99s, maxs, errs, batch, outl, nsamp = [], [], [], 0, None, 0, 0
        for cases, _, _ in per_boot:
            for run in cases.get(name, []):
                clock = statistics.median(r["median"] for r in cases.get("clock_pair", [{"median": 0}]))
                b = run["batch"]
                batch = b
                meds.append(max(run["median"] - clock, 0) / b)
                p99s.append(max(run["p99"] - clock, 0) / b)
                maxs.append(max(run["max"] - clock, 0) / b)
                errs += run["errors"]
                outl += run["outliers"]
                nsamp += run["samples"]
        if not meds:
            continue
        med = statistics.median(meds)
        result["cases"][name] = {
            "batch": batch, "runs": len(meds),
            "median_ns": round(med, 1), "p99_ns": round(max(p99s), 1), "max_ns": round(max(maxs), 1),
            "spread_pct": round(100.0 * (max(meds) - min(meds)) / med, 2) if med else 0.0,
            "errors": errs,
            "outlier_pct": round(100.0 * outl / nsamp, 2) if nsamp else None,
        }
    clock = [r["median"] for cases, _, _ in per_boot for r in cases.get("clock_pair", [])]
    result["clock_pair_ns_median"] = statistics.median(clock) if clock else None
    steps = sorted({s for _, mem, _ in per_boot for s in mem})
    for s in steps:
        snaps = [mem[s] for _, mem, _ in per_boot if s in mem]
        keys = sorted({k for sn in snaps for k in sn})
        result["memory"][s] = {k: statistics.median(sn[k] for sn in snaps if k in sn) for k in keys}
        result["memory"][s]["boots"] = len(snaps)
    with open(args.out, "w") as fh:
        json.dump(result, fh, indent=1)
    print(f"guest report: {args.out} ({len(result['cases'])} cases, {len(complete)}/{len(per_boot)} complete boots)")
    return 0 if complete and len(complete) == len(per_boot) else 1


if __name__ == "__main__":
    sys.exit(main())
