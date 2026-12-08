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
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::syscall::lock_order::{note_acquire, note_release, LOCK_RANK_KOBJ};

include!("kobj_lock_logic_shared.rs");

pub struct KobjLock {
    locked: AtomicBool,
    owner_cpu: AtomicUsize,
    depth: AtomicUsize,
    irq: AtomicUsize,
}

pub struct KobjGuard;

pub struct KobjTableGuard<T: 'static> {
    table: &'static mut T,
    _guard: KobjGuard,
}

static KOBJ_LOCK: KobjLock = KobjLock {
    locked: AtomicBool::new(false),
    owner_cpu: AtomicUsize::new(usize::MAX),
    depth: AtomicUsize::new(0),
    irq: AtomicUsize::new(0),
};

impl KobjLock {
    fn lock(&self) -> KobjGuard {
        // A4: mask first, then sample the CPU. A preemption between those
        // two steps can migrate the thread and treat a foreign owner as reentry.
        let irq = crate::kernel_lowlevel::cpu::mask_interrupts();
        let cpu = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
        if smros_kobj_owned_by_body!(self.owner_cpu.load(Ordering::Acquire), cpu) {
            let depth = self.depth.load(Ordering::Relaxed);
            self.depth
                .store(smros_kobj_depth_enter_body!(depth), Ordering::Relaxed);
            // `irq` is the DAIF from this mask. The owner already holds IRQs
            // off, so restoring it keeps them off.
            crate::kernel_lowlevel::cpu::restore_interrupts(irq);
            return KobjGuard;
        }
        note_acquire(LOCK_RANK_KOBJ);
        loop {
            if self
                .locked
                .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
            {
                self.owner_cpu.store(cpu, Ordering::Release);
                self.irq.store(irq, Ordering::Relaxed);
                self.depth.store(1, Ordering::Relaxed);
                return KobjGuard;
            }
            core::hint::spin_loop();
        }
    }
}

impl Drop for KobjGuard {
    fn drop(&mut self) {
        let depth = KOBJ_LOCK.depth.load(Ordering::Relaxed);
        let (next_depth, release) = smros_kobj_depth_exit_body!(depth);
        KOBJ_LOCK.depth.store(next_depth, Ordering::Relaxed);
        if !release {
            return;
        }
        note_release(LOCK_RANK_KOBJ);
        let irq = KOBJ_LOCK.irq.load(Ordering::Relaxed);
        KOBJ_LOCK.owner_cpu.store(usize::MAX, Ordering::Release);
        KOBJ_LOCK.locked.store(false, Ordering::Release);
        crate::kernel_lowlevel::cpu::restore_interrupts(irq);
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

/// No callers. Kept for debug asserts. A new caller must mask IRQs before
/// reading the CPU id, same as `lock`.
pub fn held() -> bool {
    let irq = crate::kernel_lowlevel::cpu::mask_interrupts();
    let cpu = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
    let owned = smros_kobj_owned_by_body!(KOBJ_LOCK.owner_cpu.load(Ordering::Acquire), cpu);
    crate::kernel_lowlevel::cpu::restore_interrupts(irq);
    owned
}
