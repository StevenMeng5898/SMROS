# Capability-layer shared state and locking

Single-core boot still runs only CPU0. New shared state is written as if
another CPU can take the same lock. `src/kernel_objects/cap_lock.rs` is the
only lock implementation for this layer. SMP work replaces that module and
does not need to edit the scheduler, the existing `LinuxRuntimeLock`, or
CPU bring-up.

Lock order:

1. `cap_lock` (`KOIDS`, and later the cap arena and audit ring)
2. process handle table
3. VMAR lock

Transfer locks two process tables in ascending pid order. Do not acquire
`cap_lock` while holding a process table or a VMAR lock.

| Global | Module | Protects | Assumption |
|---|---|---|---|
| `CAPS` | `src/kernel_objects/cap.rs` | next koid, cap arena, audit ring | One `CapLock`. `alloc_koid`, derive, close, revoke, and audit append hold it for the whole update. Koids are never reused. The audit ring drops the oldest record and increments `audit_dropped` when it wraps. |
