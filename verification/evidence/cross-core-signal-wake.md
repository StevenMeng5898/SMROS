# Cross-core signal-wake evidence

This file is required while `CROSS_CORE_SIGNAL_WAKE_PROVEN` is true.

## Model

- `make signal-wake-model` must include `SMP2_FIXED` (SUCCESSFUL),
  `SMP2_NO_ONCPU` (FAILED P6), and `SMP2_PRECHECK` (FAILED P1).
- herd7 `ONCPU_handoff_plain` is Sometimes; `ONCPU_handoff_stlr_ldar` is Never.

## Guest

Gated SKT (`SECONDARY_SCHED_ENABLED=false`) prints
`sigstress ... result=SKIP reason=single_cpu` and
`smp i3 ... result=PASS` on CPU0.

Open-gate SKT and hermes `-smp 2/4/8` `sigstress all` / `smp i3`
`result=PASS` lines: recorded after the reopen smoke if they pass;
otherwise this file stays honest that they were not run.
