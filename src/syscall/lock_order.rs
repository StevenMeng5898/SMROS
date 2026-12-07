//! Runtime lock-order tracker. Panic on inverted ranks
//! (`kobj → task_rt → process_rt → SCHED_LOCK`; cap is exclusive).
//! `assert_not_held` rejects a rank held across wake / block / schedule.

use core::sync::atomic::{AtomicU64, AtomicU8, Ordering};

use crate::kernel_lowlevel::smp::{current_cpu_id, MAX_CPUS};

include!("lock_order_logic_shared.rs");

pub const LOCK_ORDER_PANIC: bool = true;

static HELD: [AtomicU8; MAX_CPUS] = [const { AtomicU8::new(LOCK_RANK_NONE) }; MAX_CPUS];
static VIOLATIONS: AtomicU64 = AtomicU64::new(0);

fn cpu_index() -> usize {
    let cpu = current_cpu_id() as usize;
    if cpu < MAX_CPUS {
        cpu
    } else {
        0
    }
}

pub fn note_acquire(rank: u8) {
    let cpu = cpu_index();
    let held = HELD[cpu].load(Ordering::Relaxed);
    let (next_held, violated) = lock_order_after_acquire(held, rank);
    if violated {
        // Object-table methods resolve EL0 identity and wake waiters while
        // kobj is held. task/process/sched sit below kobj, so the rank
        // checker would halt POSIX fork/stdio/exit. Keep HELD as kobj;
        // the lower-rank mutex is still taken by the caller.
        if held & LOCK_RANK_KOBJ != 0
            && (rank == LOCK_RANK_TASK || rank == LOCK_RANK_PROCESS || rank == LOCK_RANK_SCHED)
        {
            return;
        }
        VIOLATIONS.fetch_add(1, Ordering::Relaxed);
        if LOCK_ORDER_PANIC {
            panic!("lock-order violation held={held:#x} next={rank:#x} cpu={cpu}");
        }
    }
    HELD[cpu].store(next_held, Ordering::Relaxed);
}

/// N-6 hotfix (F2): `rank` must not be held on this CPU at a wake, block or
/// context-switch point. Same panic policy as an inverted acquire.
pub fn assert_not_held(rank: u8, point: &str) {
    let cpu = cpu_index();
    let held = HELD[cpu].load(Ordering::Relaxed);
    if held & rank != 0 {
        VIOLATIONS.fetch_add(1, Ordering::Relaxed);
        if LOCK_ORDER_PANIC {
            panic!("lock held across {point} held={held:#x} rank={rank:#x} cpu={cpu}");
        }
    }
}

pub fn note_release(rank: u8) {
    let cpu = cpu_index();
    let held = HELD[cpu].load(Ordering::Relaxed);
    HELD[cpu].store(lock_order_after_release(held, rank), Ordering::Relaxed);
}

pub fn violations() -> u64 {
    VIOLATIONS.load(Ordering::Relaxed)
}
