# Cross-core signal-wake evidence

This file is required while `CROSS_CORE_SIGNAL_WAKE_PROVEN` is true.

## Model

- `make signal-wake-model` must include `SMP2_FIXED` (SUCCESSFUL),
  `SMP2_NO_ONCPU` (FAILED P6), and `SMP2_PRECHECK` (FAILED P1).
- herd7 `ONCPU_handoff_plain` is Sometimes; `ONCPU_handoff_stlr_ldar` is Never.

## Guest

Open-gate isolated SKT `-smp 4` (`0837735`, log
`target/smoke/step5-open2.log`):

```
sigstress case=wake_xcpu cpus=4 iters=32 sent=32 recv=32 pending=0 lost=0 timeouts=0 result=PASS
sigstress case=sigwait cpus=4 iters=32 sent=32 recv=32 pending=0 lost=0 timeouts=0 result=PASS
sigstress case=sigsuspend cpus=4 iters=32 sent=32 recv=32 pending=0 lost=0 timeouts=0 result=PASS
sigstress case=timer cpus=4 iters=32 sent=32 recv=32 pending=0 lost=0 timeouts=0 result=PASS
sigstress case=storm cpus=4 iters=32 sent=32 recv=32 pending=0 lost=0 timeouts=0 result=PASS
sigstress case=all cpus=4 iters=32 sent=0 recv=0 pending=0 lost=0 timeouts=0 result=PASS
[TEST] Testing component launchers... [OK] component launchers
```

`smp i3` was not part of that SKT command list. Hermes `-smp 2/4/8`
campaign summaries were not run.
