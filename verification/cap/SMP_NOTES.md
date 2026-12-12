# Capability-layer shared state and locking

New shared state is written as if another CPU can take the same lock.
`src/kernel_objects/cap_lock.rs` is the only lock implementation for this
layer. Replacing that module does not need to edit the scheduler, the
existing `LinuxRuntimeLock`, or CPU bring-up.

Lock order:

1. `kobj`
2. `MEM` (process handle table, after O2-S2)
3. `task_rt`
4. `process_rt`
5. `sched`
6. `CAP` (innermost leaf)

While CAP is held:

- only arena operations and heap allocation (`allocator_lock` is inside CAP and is not a registered rank)
- no wake, block, or schedule
- no log output and no user-memory access

| Global | Module | Protects | Assumption |
|---|---|---|---|
| `KOIDS` | `src/kernel_objects/cap.rs` | monotonic `next` koid | `AtomicU64`; `alloc_koid` advances it with one `try_update` (AcqRel) and takes no lock, so it cannot spin against a preempted holder or an IRQ on the same CPU. Koids are never reused. Exhaustion panics. |
| `CAP_ARENA` | `src/kernel_objects/cap.rs` | capability derivation tree | Introduced in M4-3. Taken under `CapLock`. |
