// O2: access discipline of the unlocked `MEMORY_SYSCALL_STATE`.
//
// The state has no lock. It is safe today only because every user runs on the
// boot CPU (EL0 runtime pinned to CPU0, `LINUX_SIGNAL_STATE_CPU0_ONLY`). These
// bodies make that rule one named predicate the kernel can check and Verus can
// prove. The data itself (the `static mut`, `&'static mut` aliasing, cooperative
// switching between syscalls on CPU0) stays trusted and is labelled as such.

/// `true` when this CPU may touch the CPU0-only syscall state.
/// `cpu0_only` mirrors `smp::LINUX_SIGNAL_STATE_CPU0_ONLY`.
#[allow(unused_macros)]
macro_rules! smros_cpu0_only_gate_allows_body {
    ($cpu0_only:expr, $is_boot_cpu:expr) => {{
        !$cpu0_only || $is_boot_cpu
    }};
}

/// Full access rule for `memory_state()` once a MEM lock exists: either the
/// caller holds the MEM lock, or the CPU0-only gate admits it. A caller on a
/// non-boot CPU without the lock is never admitted while the gate is on.
#[allow(unused_macros)]
macro_rules! smros_memory_state_access_allowed_body {
    ($cpu0_only:expr, $is_boot_cpu:expr, $mem_locked:expr) => {{
        $mem_locked || smros_cpu0_only_gate_allows_body!($cpu0_only, $is_boot_cpu)
    }};
}
