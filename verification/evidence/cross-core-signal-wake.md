# Cross-core signal-wake evidence

This file is required while `CROSS_CORE_SIGNAL_WAKE_PROVEN` is true.
Until step 5 reopens the gate, the constant is still false.

## Model

- `make signal-wake-model` must include `SMP2_FIXED` (SUCCESSFUL),
  `SMP2_NO_ONCPU` (FAILED P6), and `SMP2_PRECHECK` (FAILED P1).
- herd7 `ONCPU_handoff_plain` is Sometimes; `ONCPU_handoff_stlr_ldar` is Never.

## Guest

Gated SKT (`SECONDARY_SCHED_ENABLED=false`) prints
`sigstress ... result=SKIP reason=single_cpu` and
`smp i3 ... result=PASS` on CPU0.

Bringup SKT (`SMROS_FEATURES=secondary_sched_bringup`) and hermes
`-smp 2/4/8` `sigstress all` / `smp i3` lines: not run in this commit.

## Hermes

`result=PASS` campaign summaries for smp 2/4/8: not run in this commit.
