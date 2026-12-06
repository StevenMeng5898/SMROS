// Unique global lock rank: task_rt → process_rt → sched → kobj.
// Cap is a separate class and must not nest with these four.

pub const LOCK_RANK_NONE: u8 = 0;
pub const LOCK_RANK_TASK: u8 = 1 << 0;
pub const LOCK_RANK_PROCESS: u8 = 1 << 1;
pub const LOCK_RANK_SCHED: u8 = 1 << 2;
#[allow(dead_code)]
pub const LOCK_RANK_CAP: u8 = 1 << 3;
#[allow(dead_code)]
pub const LOCK_RANK_KOBJ: u8 = 1 << 4;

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
        } else if next == 8u8 || held & 8u8 != 0 {
            held == 0 && next == 8u8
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
