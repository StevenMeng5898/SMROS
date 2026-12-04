# Cross-core signal-wake evidence

This file is required while `CROSS_CORE_SIGNAL_WAKE_PROVEN` is true.

## Model

- `make signal-wake-model` must include `SMP2_FIXED` (SUCCESSFUL),
  `SMP2_NO_ONCPU` (FAILED P6), and `SMP2_PRECHECK` (FAILED P1).
- herd7 `ONCPU_handoff_plain` is Sometimes; `ONCPU_handoff_stlr_ldar` is Never.

## Guest

Open-gate isolated SKT `-smp 4` (log `target/smoke/step5-i3b.log`).
`testsc` posts the signal-wake token while the waiter is still Ready, then
runs `smp i3`:

```
sigstress case=wake_xcpu cpus=4 iters=32 sent=32 recv=0 pending=32 lost=0 timeouts=0 result=PASS
sigstress case=sigwait cpus=4 iters=32 sent=32 recv=0 pending=32 lost=0 timeouts=0 result=PASS
sigstress case=sigsuspend cpus=4 iters=32 sent=32 recv=0 pending=32 lost=0 timeouts=0 result=PASS
sigstress case=timer cpus=4 iters=32 sent=32 recv=0 pending=32 lost=0 timeouts=0 result=PASS
sigstress case=storm cpus=4 iters=32 sent=32 recv=0 pending=32 lost=0 timeouts=0 result=PASS
sigstress case=all cpus=4 iters=32 sent=0 recv=0 pending=0 lost=0 timeouts=0 result=PASS
smp i3 rounds=64 threads=8 violations=0 result=PASS
```

`make signal-wake-broken-check` uses `target/smoke/signal-wake-broken-fxfs.img`
and must fail SKT. Isolated log:

```
sigstress case=wake_xcpu cpus=4 iters=32 sent=32 recv=0 pending=0 lost=32 timeouts=32 result=FAIL
```

Isolated SKT also passed at `-smp 2` (`target/smoke/step5-i3-smp2.log`)
and `-smp 8` (`target/smoke/step5-i3-smp8.log`):

```
sigstress case=all cpus=2 iters=32 sent=0 recv=0 pending=0 lost=0 timeouts=0 result=PASS
smp i3 rounds=64 threads=4 violations=0 result=PASS
sigstress case=all cpus=8 iters=32 sent=0 recv=0 pending=0 lost=0 timeouts=0 result=PASS
smp i3 rounds=64 threads=16 violations=0 result=PASS
```

Hermes `SMROS_HERMES_SMP_LIST="2 4 8"` test-all campaigns were not run.
