# Signal-wait wakeup model

PR-A3 models the SignalWait / SignalSuspend protocol. The kernel still parks
ARM64 secondaries (`SECONDARY_SCHED_ENABLED=false`). This is a single-core
proof of the wait/wake handshake, not an SMP proof.

`make signal-wake-model` requires `cbmc` and `herd7`. Missing `herd7` is a
failure, not a skip.

## Step map

| Model | Kernel |
| --- | --- |
| W1 peek pending | `src/syscall/linux_task.rs` `prepare_signal_wait` |
| W2 install wait | `src/syscall/linux_task_logic_shared.rs` `install_signal_wait` |
| W3 Linux-task block | `src/syscall/linux_task_logic_shared.rs` `block` |
| W4 sched block / Raced | `src/kernel_objects/scheduler.rs` `block_thread` |
| S1 post / complete | `src/syscall/syscall.rs` `queue_process_linux_signal_and_wake_at` |
| S2 wake Linux task | `src/syscall/linux_task.rs` `wake_blocked` |
| S3 Ready or `wake_pending` | `src/kernel_objects/scheduler.rs` `wake_thread` |
| T1 expire wait | `src/syscall/linux_task.rs` `on_timer_tick` |
| L `sched_lock` | `src/kernel_objects/scheduler.rs` `SchedLock` |

## Gate

- `CURRENT`, `TIMER`, `MUTANT_A`, `MUTANT_C`: CBMC `VERIFICATION FAILED`
- `FIXED`: CBMC `VERIFICATION SUCCESSFUL`
- `signal_wake_current.litmus`: herd7 `Sometimes`
- `signal_wake_fixed.litmus`: herd7 `Never`
