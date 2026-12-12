//! One IRQ-masking spinlock for capability-layer globals.
//!
//! Rank is the innermost leaf (`LOCK_RANK_CAP` = 32): kobj, MEM, task_rt,
//! process_rt, and sched may already be held. While this lock is held the
//! caller may only touch the arena and allocate (`allocator_lock` is inside
//! cap and is not a registered rank). It must not wake, block, or schedule,
//! print a log line, or touch user memory. The lock does not re-enter.

use core::cell::UnsafeCell;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::syscall::lock_order::{note_acquire, note_release, LOCK_RANK_CAP};

pub struct CapLock<T> {
    locked: AtomicBool,
    owner_cpu: AtomicUsize,
    irq: AtomicUsize,
    value: UnsafeCell<T>,
}

// SAFETY: The atomic flag serializes every access to `value`.
unsafe impl<T: Send> Sync for CapLock<T> {}

impl<T> CapLock<T> {
    pub const fn new(value: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            owner_cpu: AtomicUsize::new(usize::MAX),
            irq: AtomicUsize::new(0),
            value: UnsafeCell::new(value),
        }
    }

    pub fn lock(&self) -> CapGuard<'_, T> {
        // A4: mask first, then sample the CPU. A preemption between those
        // two steps can migrate the thread and treat a foreign owner as reentry.
        let irq = crate::kernel_lowlevel::cpu::mask_interrupts();
        let cpu = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
        if self.owner_cpu.load(Ordering::Acquire) == cpu {
            panic!("cap lock re-entered");
        }
        note_acquire(LOCK_RANK_CAP);
        loop {
            if self
                .locked
                .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
            {
                self.owner_cpu.store(cpu, Ordering::Release);
                self.irq.store(irq, Ordering::Relaxed);
                return CapGuard { lock: self };
            }
            core::hint::spin_loop();
        }
    }
}

pub struct CapGuard<'a, T> {
    lock: &'a CapLock<T>,
}

impl<T> Deref for CapGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        // SAFETY: The guard holds the lock for its full lifetime.
        unsafe { &*self.lock.value.get() }
    }
}

impl<T> DerefMut for CapGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // SAFETY: The guard uniquely owns mutable access while the lock is held.
        unsafe { &mut *self.lock.value.get() }
    }
}

impl<T> Drop for CapGuard<'_, T> {
    fn drop(&mut self) {
        note_release(LOCK_RANK_CAP);
        let irq = self.lock.irq.load(Ordering::Relaxed);
        self.lock.owner_cpu.store(usize::MAX, Ordering::Release);
        self.lock.locked.store(false, Ordering::Release);
        crate::kernel_lowlevel::cpu::restore_interrupts(irq);
    }
}
