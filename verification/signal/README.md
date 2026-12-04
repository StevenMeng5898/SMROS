# Signal-wait wakeup model

PR-A3 models the SignalWait / SignalSuspend protocol. A3-fix uses the same
W4/S2/S3 token, nested `task_rt → process_rt` for process-directed signals,
and SchedLock-owned IRQ masking. Lock-order violations panic
(`LOCK_ORDER_PANIC=true`). The kernel still parks ARM64 secondaries
(`SECONDARY_SCHED_ENABLED=true` with `CROSS_CORE_SIGNAL_WAKE_PROVEN=true`).
The wait/wake handshake is modeled on one CPU; `signal_wake_smp2.c` adds
`on_cpu` and SGI-shaped pick/save so P6 (one thread on two CPUs) is checked.

`make signal-wake-model` requires `cbmc` and `herd7`. Missing `herd7` is a
failure, not a skip.

## Step map

Each `// model:` tag in `src/` must match a row here.

| Model | Kernel |
| --- | --- |
| W0 | `src/syscall/linux_task.rs` `prepare_signal_wait` / `with_task_and_process_signals` |
| W1 | `src/kernel_objects/scheduler.rs` `block_thread` (`smros_sched_block_step!`) |
| W1F | `src/syscall/linux_task.rs` `abort_current_signal_wait` |
| W1R | `src/syscall/linux_task.rs` `reblock_current_signal_wait` |
| S0 | `src/syscall/linux_task.rs` `route_process_signal` |
| S2 | `src/syscall/linux_task.rs` `wake_blocked_outcome` / `wake_signal_waiter` / `commit_wake` |
| S3 | `src/kernel_objects/scheduler.rs` `wake_or_post_token` |
| T1 | `src/syscall/linux_task.rs` `on_timer_tick` |
| L | `src/kernel_objects/scheduler.rs` `SchedLock::lock_global` |
| on_cpu | `src/kernel_lowlevel/*/thread.rs` `on_cpu` + `context_switch` STLR |
| SGI | `src/kernel_lowlevel/ARM64/interrupt.rs` `send_sgi` / `handle_resched_sgi` |

## Gate

CBMC (`verification/signal/signal_wake.c`):

- `CURRENT`, `TIMER`, `MUTANT_A`, `MUTANT_C`, `MUT_NO_TOKEN`, `MUT_PRECHECK`, `MUT_ROLLBACK`, `MUT_TIMER_DISCARD`, `MUT_SPLIT_SENDER`, `MUT_REQUIRE_BLOCKED`: `VERIFICATION FAILED` (P1)
- `MUT_FAILED_NO_WAKE`: `VERIFICATION FAILED` (P2)
- `FIXED`: `VERIFICATION SUCCESSFUL`

herd7 (`verification/signal/litmus/`):

- `SB_signal_wake_plain` Sometimes
- `SB_signal_wake_stlr_ldapr` Sometimes (RCpc is not enough)
- `SB_signal_wake_stlr_ldar` Never
- `SB_signal_wake_dmb` Never
- `MP_siginfo_plain` Sometimes
- `MP_siginfo_rel_acq` Never
- `LOCK_handoff_stlr_ldaxr` Never
- `LOCK_handoff_str_ldaxr` Sometimes
- `LOCK_handoff_stlr_ldxr` Sometimes
