# Capability-layer shared state and locking

Single-core boot still runs only CPU0. New shared state is written as if
another CPU can take the same lock. `src/kernel_objects/cap_lock.rs` is the
only lock implementation for this layer. SMP work replaces that module and
does not need to edit the scheduler, the existing `LinuxRuntimeLock`, or
CPU bring-up.

Lock order:

1. `cap_lock` (later the cap arena and audit ring; `KOIDS` is a lock-free atomic and takes no lock)
2. process handle table
3. VMAR lock

Transfer locks two process tables in ascending pid order. Do not acquire
`cap_lock` while holding a process table or a VMAR lock.

| Global | Module | Protects | Assumption |
|---|---|---|---|
| `KOIDS` | `src/kernel_objects/cap.rs` | monotonic `next` koid | `AtomicU64`; `alloc_koid` advances it with one `fetch_update` (AcqRel) and takes no lock, so it cannot spin against a preempted holder or an IRQ on the same CPU. Koids are never reused. Exhaustion panics. |
