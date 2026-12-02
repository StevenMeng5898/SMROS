# Signal-wait wakeup model

PR-A3 models the SignalWait / SignalSuspend protocol. A3-fix uses the same
W4/S2/S3 token, nested `task_rt → process_rt` for process-directed signals,
and SchedLock-owned IRQ masking. The kernel still parks ARM64 secondaries
(`SECONDARY_SCHED_ENABLED=false`). This is a single-core proof of the
wait/wake handshake, not an SMP proof.

`make signal-wake-model` requires `cbmc` and `herd7`. Missing `herd7` is a
failure, not a skip.

## Step map

| Model | Kernel |
| --- | --- |
| W0 peek+install under task_rt→process_rt | `src/syscall/linux_task.rs` `prepare_signal_wait` / `with_task_and_process_signals` |
| W1 sched block / Raced | `src/kernel_objects/scheduler.rs` `block_thread` (`smros_sched_block_step!`) |
| W1F Failed abort | `src/syscall/linux_task.rs` `abort_current_signal_wait` |
| S0 route in one CS | `src/syscall/linux_task.rs` `route_process_signal` |
| S2 wake Linux task | `src/syscall/linux_task.rs` `wake_blocked` / `commit_wake` |
| S3 Ready or `wake_pending` | `src/kernel_objects/scheduler.rs` `wake_or_post_token` |
| T1 expire wait | `src/syscall/linux_task.rs` `on_timer_tick` |
| L `sched_lock` | `src/kernel_objects/scheduler.rs` `SchedLock` |

## Gate

- `CURRENT`, `TIMER`, `MUTANT_A`, `MUTANT_C`: CBMC `VERIFICATION FAILED`
- `FIXED`: CBMC `VERIFICATION SUCCESSFUL`
- `signal_wake_current.litmus`: herd7 `Sometimes`
- `signal_wake_fixed.litmus`: herd7 `Never`
