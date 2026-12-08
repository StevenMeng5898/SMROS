// Pure transition logic of the kobj lock (A4). The spinlock, the IRQ mask and
// the guard aliasing stay in `kobj_lock.rs` (trusted). These bodies are the
// decisions that file takes; Verus proves them in `verification/kernel_objects`.
//
// A4 ordering rule (specification assumption, checked by a contract test and
// modelled in the harness): the CPU id is sampled only AFTER IRQs are masked,
// in `lock()` and in `held()`. With IRQs masked the thread cannot be migrated,
// so `owner_cpu == sampled cpu` really means "this thread owns the lock".

/// Free-lock marker stored in `owner_cpu`.
#[allow(dead_code)]
pub const KOBJ_NO_OWNER: usize = usize::MAX;

/// Re-entrant fast path / `held()`: the caller owns the lock iff the owner
/// slot holds its own (IRQ-stable) CPU id. A free lock never matches.
#[allow(unused_macros)]
macro_rules! smros_kobj_owned_by_body {
    ($owner:expr, $cpu:expr) => {{
        $owner == $cpu
    }};
}

/// Re-entrant acquire: depth + 1, never wrapping.
#[allow(unused_macros)]
macro_rules! smros_kobj_depth_enter_body {
    ($depth:expr) => {{
        let depth = $depth;
        if depth == usize::MAX {
            depth
        } else {
            depth + 1
        }
    }};
}

/// Guard drop: returns (new depth, release the lock and restore IRQs).
/// Only the outermost drop (depth <= 1) releases.
#[allow(unused_macros)]
macro_rules! smros_kobj_depth_exit_body {
    ($depth:expr) => {{
        let depth = $depth;
        if depth > 1 {
            (depth - 1, false)
        } else {
            (0usize, true)
        }
    }};
}
