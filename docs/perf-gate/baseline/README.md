# perf-gate baselines

`CURRENT` names the baseline `make perf-gate` compares against.

| dir | code measured | collected (Asia/Tokyo) | how |
|---|---|---|---|
| `e9b1ebe/` | origin/master `13117cc` (2026-12-06 14:11:45 +0900) + the three perf-gate commits (heap-peak instrumentation, EL0 benchmark, scripts). No other kernel change. | 2026-12-06 | `make perf-gate-baseline` equivalent (`make perf-gate-collect`), smp1 + smp4, 3 icount + 3 MTTCG boots each |

Refresh on every master update with `make perf-gate-baseline` on a clean master + perf-gate tree.
