# perf-gate baselines

`CURRENT` names the baseline `make perf-gate` compares against.

| dir | code measured | collected (Asia/Tokyo) | how |
|---|---|---|---|
| `e9b1ebe/` | origin/master `13117cc` (2026-12-06 14:11:45 +0900) + the three perf-gate commits (heap-peak instrumentation, EL0 benchmark, scripts). No other kernel change. | 2026-12-06 | `make perf-gate-collect` on box (QEMU 10.0.13, rustc 1.96.0-nightly) |
| `1dab4f2/` | current master after A8/A9 SMP, cap v7, physical-VMO A2, and llvm-tools PATH fix. First collect on this host (QEMU 8.2.2, rustc 1.102.0-nightly). Boot heap and alloc_calls are higher than `e9b1ebe` (cap handle tables + SMP); that is the new reference, not a waiver. | 2026-12-06 | copy of `verification/logs/perf-gate/1dab4f2/{smp1,smp4}` |

Refresh on every master update with `make perf-gate-baseline` on a clean master + perf-gate tree.
