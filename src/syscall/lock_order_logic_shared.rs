// Unique global lock rank: kobj → task_rt → process_rt → sched.
// Cap is a separate class and must not nest with these four.
//
// N-6 hotfix (F1): kobj is the OUTERMOST rank. Object-table methods run
// `el0_resolve_handle` under the kobj guard, which takes task_rt then
// process_rt (`current_pid`). No code takes kobj while holding task_rt,
// process_rt or sched: table accessors are called only from syscall and
// service top level, never from linux_task / linux_process /
// linux_process_memory / scheduler / kernel_lowlevel, and every one of those
// locks masks IRQs, so no IRQ handler can enter kobj under them. The runtime
// tracker (`LOCK_ORDER_PANIC`) checks this on every acquire. Holding kobj
// across wake / block / schedule is forbidden separately
// (`lock_order::assert_not_held`).

pub const LOCK_RANK_NONE: u8 = 0;
#[allow(dead_code)]
pub const LOCK_RANK_KOBJ: u8 = 1 << 0;
pub const LOCK_RANK_TASK: u8 = 1 << 1;
pub const LOCK_RANK_PROCESS: u8 = 1 << 2;
pub const LOCK_RANK_SCHED: u8 = 1 << 3;
#[allow(dead_code)]
pub const LOCK_RANK_CAP: u8 = 1 << 4;

/// `held` is a bitmask of ranks already owned on this CPU. `next` is one rank.
/// Held ranks must all be strictly less than `next`. Cap is exclusive. The
/// same lock cannot re-enter.
#[allow(unused_macros)]
macro_rules! smros_lock_order_allows_body {
    ($held:expr, $next:expr) => {{
        let held = $held;
        let next = $next;
        if next == 0 || (next & next.wrapping_sub(1)) != 0 {
            false
        } else if held & next != 0 {
            false
        } else if next == 16u8 || held & 16u8 != 0 {
            held == 0 && next == 16u8
        } else {
            held < next
        }
    }};
}

#[allow(unused_macros)]
macro_rules! smros_lock_order_after_acquire_body {
    ($held:expr, $next:expr) => {{
        let held = $held;
        let next = $next;
        (held | next, !smros_lock_order_allows_body!(held, next))
    }};
}

#[allow(unused_macros)]
macro_rules! smros_lock_order_after_release_body {
    ($held:expr, $rank:expr) => {{
        $held & !$rank
    }};
}

#[allow(dead_code)]
pub const fn lock_order_allows(held: u8, next: u8) -> bool {
    smros_lock_order_allows_body!(held, next)
}

pub const fn lock_order_after_acquire(held: u8, next: u8) -> (u8, bool) {
    smros_lock_order_after_acquire_body!(held, next)
}

pub const fn lock_order_after_release(held: u8, rank: u8) -> u8 {
    smros_lock_order_after_release_body!(held, rank)
}
