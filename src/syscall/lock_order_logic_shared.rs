// Unique global lock rank: kobj → MEM → task_rt → process_rt → sched → cap.
// MEM is reserved for a future `MEMORY_SYSCALL_STATE` lock (O2-S2). No kernel
// lock takes it yet. Cap is the innermost leaf: any lower rank may be held
// when it is taken, and nothing registered may be taken while it is held.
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
#[allow(dead_code)]
pub const LOCK_RANK_MEM: u8 = 1 << 1;
pub const LOCK_RANK_TASK: u8 = 1 << 2;
pub const LOCK_RANK_PROCESS: u8 = 1 << 3;
pub const LOCK_RANK_SCHED: u8 = 1 << 4;
#[allow(dead_code)]
pub const LOCK_RANK_CAP: u8 = 1 << 5;

// The verified harness states the ranks as literals (1,2,4,8,16,32) because
// consts pulled in through `include!` are plain Rust to Verus. This compile-time
// table ties the named constants to those literals: drift fails the build of
// both the kernel and the Verus harness.
const _: () = {
    assert!(LOCK_RANK_KOBJ == 1);
    assert!(LOCK_RANK_MEM == 2);
    assert!(LOCK_RANK_TASK == 4);
    assert!(LOCK_RANK_PROCESS == 8);
    assert!(LOCK_RANK_SCHED == 16);
    assert!(LOCK_RANK_CAP == 32);
};

/// `held` is a bitmask of ranks already owned on this CPU. `next` is one rank.
/// Every held rank must be strictly below `next`. Cap (32) is the innermost
/// leaf, so the same comparison covers it. The same lock cannot re-enter.
#[allow(unused_macros)]
macro_rules! smros_lock_order_allows_body {
    ($held:expr, $next:expr) => {{
        let held = $held;
        let next = $next;
        if next == 0 || next > 32u8 || (next & next.wrapping_sub(1)) != 0 {
            false
        } else if held & next != 0 {
            false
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
