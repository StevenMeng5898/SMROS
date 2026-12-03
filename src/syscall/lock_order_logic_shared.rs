// Unique global lock rank: task_rt → process_rt → sched.
// Cap is a separate class and must not nest with these three.

pub const LOCK_RANK_NONE: u8 = 0;
pub const LOCK_RANK_TASK: u8 = 1 << 0;
pub const LOCK_RANK_PROCESS: u8 = 1 << 1;
pub const LOCK_RANK_SCHED: u8 = 1 << 2;
pub const LOCK_RANK_CAP: u8 = 1 << 3;

/// `held` is a bitmask of ranks already owned on this CPU. `next` is one rank.
/// Held ranks must all be strictly less than `next`. Cap is exclusive. The
/// same lock cannot re-enter.
pub const fn lock_order_allows(held: u8, next: u8) -> bool {
    if next == 0 || (next & next.wrapping_sub(1)) != 0 {
        return false;
    }
    if held & next != 0 {
        return false;
    }
    if next == LOCK_RANK_CAP || held & LOCK_RANK_CAP != 0 {
        return held == 0 && next == LOCK_RANK_CAP;
    }
    held < next
}

pub const fn lock_order_after_acquire(held: u8, next: u8) -> (u8, bool) {
    (held | next, !lock_order_allows(held, next))
}

pub const fn lock_order_after_release(held: u8, rank: u8) -> u8 {
    held & !rank
}
