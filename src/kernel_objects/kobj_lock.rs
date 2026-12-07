//! One IRQ-masking spinlock for Zircon object tables.
//!
//! Channel, futex, socket, fifo, port, and compat tables are process-global
//! mutables. SMP may run syscalls on several CPUs; this lock serializes them.
//! Rank is OUTERMOST (`LOCK_RANK_KOBJ` = 1, N-6 hotfix F1): table methods may
//! take task_rt / process_rt (`el0_resolve_handle`) under it; nothing takes
//! kobj while holding those or sched. Never hold a guard across wake, block or
//! schedule (F2; checked by `lock_order::assert_not_held`). Cap stays
//! exclusive and does not nest with this lock.

use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, Ordering};

use crate::syscall::lock_order::{note_acquire, note_release, LOCK_RANK_KOBJ};

pub struct KobjLock {
    locked: AtomicBool,
    owner_cpu: core::sync::atomic::AtomicUsize,
    depth: core::sync::atomic::AtomicUsize,
}

pub struct KobjGuard {
    irq: Option<crate::kernel_lowlevel::cpu::IrqState>,
}

pub struct KobjTableGuard<T: 'static> {
    table: &'static mut T,
    _guard: KobjGuard,
}

static KOBJ_LOCK: KobjLock = KobjLock {
    locked: AtomicBool::new(false),
    owner_cpu: core::sync::atomic::AtomicUsize::new(usize::MAX),
    depth: core::sync::atomic::AtomicUsize::new(0),
};

impl KobjLock {
    fn lock(&self) -> KobjGuard {
        let cpu = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
        if self.owner_cpu.load(Ordering::Acquire) == cpu {
            let depth = self.depth.load(Ordering::Relaxed);
            self.depth.store(depth.saturating_add(1), Ordering::Relaxed);
            return KobjGuard { irq: None };
        }
        let irq = crate::kernel_lowlevel::cpu::mask_interrupts();
        note_acquire(LOCK_RANK_KOBJ);
        loop {
            if self
                .locked
                .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
            {
                self.owner_cpu.store(cpu, Ordering::Release);
                self.depth.store(1, Ordering::Relaxed);
                return KobjGuard { irq: Some(irq) };
            }
            core::hint::spin_loop();
        }
    }
}

impl Drop for KobjGuard {
    fn drop(&mut self) {
        let depth = KOBJ_LOCK.depth.load(Ordering::Relaxed);
        if depth > 1 {
            KOBJ_LOCK
                .depth
                .store(depth.saturating_sub(1), Ordering::Relaxed);
            return;
        }
        KOBJ_LOCK.depth.store(0, Ordering::Relaxed);
        note_release(LOCK_RANK_KOBJ);
        KOBJ_LOCK.owner_cpu.store(usize::MAX, Ordering::Release);
        KOBJ_LOCK.locked.store(false, Ordering::Release);
        if let Some(irq) = self.irq {
            crate::kernel_lowlevel::cpu::restore_interrupts(irq);
        }
    }
}

impl<T> Deref for KobjTableGuard<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.table
    }
}

impl<T> DerefMut for KobjTableGuard<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.table
    }
}

/// Serializes access to one object table for the guard's lifetime.
pub fn lock_table<T: 'static>(table: &'static mut T) -> KobjTableGuard<T> {
    KobjTableGuard {
        _guard: KOBJ_LOCK.lock(),
        table,
    }
}

pub fn held() -> bool {
    let cpu = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
    KOBJ_LOCK.owner_cpu.load(Ordering::Acquire) == cpu
}
