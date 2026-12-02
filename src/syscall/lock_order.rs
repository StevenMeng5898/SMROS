//! Runtime lock-order tracker. Count mode first (`LOCK_ORDER_PANIC=false`);
//! panic mode is a later commit after hermes shows zero violations.

use core::sync::atomic::{AtomicU64, AtomicU8, Ordering};

use crate::kernel_lowlevel::smp::{current_cpu_id, MAX_CPUS};

include!("lock_order_logic_shared.rs");

pub const LOCK_ORDER_PANIC: bool = false;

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
    if !lock_order_allows(held, rank) {
        VIOLATIONS.fetch_add(1, Ordering::Relaxed);
        if LOCK_ORDER_PANIC {
            panic!("lock-order violation held={held:#x} next={rank:#x} cpu={cpu}");
        }
    }
    HELD[cpu].store(held | rank, Ordering::Relaxed);
}

pub fn note_release(rank: u8) {
    let cpu = cpu_index();
    let held = HELD[cpu].load(Ordering::Relaxed);
    HELD[cpu].store(held & !rank, Ordering::Relaxed);
}

pub fn violations() -> u64 {
    VIOLATIONS.load(Ordering::Relaxed)
}
