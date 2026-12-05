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

Hermes `SMROS_HERMES_SMP_LIST="2 4 8"` isolated `test-all` (`6a6bf67`,
`git_dirty=false`, disk `target/hermes-campaign-fxfs.img`):

```
# -smp 2  target/hermes-campaign-serial-smp2.log
sigstress case=all cpus=2 iters=32 sent=0 recv=0 pending=0 lost=0 timeouts=0 result=PASS
smp i3 rounds=64 threads=4 violations=0 result=PASS
ipi ping cpu=1 sent=1000 recv=1000 lost=0
Hermes test-all summary native=pass posixtest=1600/1600 fail=0 unresolved=0 timeout=0 launch_errors=0 sectest=92/0/0/0 ids=92/92 undef=1/0 one=1/0 random=100/100 op_timeouts=0 host-ut=100/0 host-it=100/0 guest=7/0/0 el0=1/0/0 skt=1/0/0 st=1/0/0 posix-tool-test=1/0/0 posix-fetch=1/0/0 posix-audit=1/0/0 posix-build=1/0/0 posix-stage=1/0/0 posix-baseline=0/0/0 launcher-test=1/0/0 verus=1/0/0 testsc=1/0/0 fuzzsc=1/0/0 cbmc-futex=1/0/0 futex-stress=1/0/0 signal-wake-model=1/0/0 shm-mode=pass overall=PASS
Hermes test-all result: PASS

# -smp 4  target/hermes-campaign-serial-smp4.log
sigstress case=all cpus=4 iters=32 sent=0 recv=0 pending=0 lost=0 timeouts=0 result=PASS
smp i3 rounds=64 threads=8 violations=0 result=PASS
ipi ping cpu=1 sent=1000 recv=1000 lost=0
Hermes test-all summary native=pass posixtest=1600/1600 fail=0 unresolved=0 timeout=0 launch_errors=0 sectest=92/0/0/0 ids=92/92 undef=1/0 one=1/0 random=100/100 op_timeouts=0 host-ut=100/0 host-it=100/0 guest=7/0/0 el0=1/0/0 skt=1/0/0 st=1/0/0 posix-tool-test=1/0/0 posix-fetch=1/0/0 posix-audit=1/0/0 posix-build=1/0/0 posix-stage=1/0/0 posix-baseline=0/0/0 launcher-test=1/0/0 verus=1/0/0 testsc=1/0/0 fuzzsc=1/0/0 cbmc-futex=1/0/0 futex-stress=1/0/0 signal-wake-model=1/0/0 shm-mode=pass overall=PASS
Hermes test-all result: PASS

# -smp 8  target/hermes-campaign-serial-smp8.log
sigstress case=all cpus=8 iters=32 sent=0 recv=0 pending=0 lost=0 timeouts=0 result=PASS
smp i3 rounds=64 threads=16 violations=0 result=PASS
ipi ping cpu=1 sent=1000 recv=1000 lost=0
Hermes test-all summary native=pass posixtest=1600/1600 fail=0 unresolved=0 timeout=0 launch_errors=0 sectest=92/0/0/0 ids=92/92 undef=1/0 one=1/0 random=100/100 op_timeouts=0 host-ut=100/0 host-it=100/0 guest=7/0/0 el0=1/0/0 skt=1/0/0 st=1/0/0 posix-tool-test=1/0/0 posix-fetch=1/0/0 posix-audit=1/0/0 posix-build=1/0/0 posix-stage=1/0/0 posix-baseline=0/0/0 launcher-test=1/0/0 verus=1/0/0 testsc=1/0/0 fuzzsc=1/0/0 cbmc-futex=1/0/0 futex-stress=1/0/0 signal-wake-model=1/0/0 shm-mode=pass overall=PASS
Hermes test-all result: PASS
```
