// A2/A3: lazy, epoch-checked EL0 pid memo.
//
// `El0SyscallGuard::install` must not resolve the pid (A2: that cost every
// syscall entry two lock round trips). `el0_cached_pid` resolves it on first
// use and keeps it as `memo` together with the process-table epoch sampled
// BEFORE the live lookup. A later use accepts the memo only if the epoch has
// not moved (A3: a stale memo is never trusted).
//
// Action codes: 0 = not an EL0 syscall (no pid), 1 = memo is valid,
// 2 = look the pid up again and refresh the memo.
#[allow(unused_macros)]
macro_rules! smros_el0_pid_memo_action_body {
    ($is_el0:expr, $memo:expr, $memo_epoch:expr, $live_epoch:expr) => {{
        if !$is_el0 {
            0u8
        } else if $memo != 0 && $memo_epoch == $live_epoch {
            1u8
        } else {
            2u8
        }
    }};
}

macro_rules! smros_uaccess_el0_range_body {
    ($ptr:expr, $len:expr, $user_base:expr, $user_limit:expr) => {{
        if $len == 0 {
            true
        } else {
            match $ptr.checked_add($len) {
                Some(end) => $ptr >= $user_base && end <= $user_limit,
                None => false,
            }
        }
    }};
}

#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
pub(crate) fn el0_user_range_plausible(
    ptr: usize,
    len: usize,
    user_base: usize,
    user_limit: usize,
) -> bool {
    smros_uaccess_el0_range_body!(ptr, len, user_base, user_limit)
}
