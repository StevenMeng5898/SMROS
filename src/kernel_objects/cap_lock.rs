//! One lock for capability-layer globals.
//!
//! SMP support should replace this module and keep the `CapLock` API.
//! Callers take the lock for the whole capability operation. The order is
//! `cap_lock`, then a process handle table, then a VMAR lock. Two process
//! tables are locked in ascending pid order. See `verification/cap/SMP_NOTES.md`.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};

pub struct CapLock<T> {
    locked: AtomicBool,
    value: UnsafeCell<T>,
}

// SAFETY: The atomic flag serializes every access to `value`.
unsafe impl<T: Send> Sync for CapLock<T> {}

impl<T> CapLock<T> {
    pub const fn new(value: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            value: UnsafeCell::new(value),
        }
    }

    pub fn lock(&self) -> CapGuard<'_, T> {
        // Hold the lock with interrupts masked. A SCHED_FIFO thread that is
        // preempted while holding this spinlock never runs again if the
        // preempting thread also calls `alloc_koid` and spins.
        loop {
            let irq = crate::kernel_lowlevel::cpu::mask_interrupts();
            if self
                .locked
                .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
            {
                return CapGuard { lock: self, irq };
            }
            crate::kernel_lowlevel::cpu::restore_interrupts(irq);
            core::hint::spin_loop();
        }
    }
}

pub struct CapGuard<'a, T> {
    lock: &'a CapLock<T>,
    irq: crate::kernel_lowlevel::cpu::IrqState,
}

impl<T> core::ops::Deref for CapGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        // SAFETY: The guard holds the lock for its full lifetime.
        unsafe { &*self.lock.value.get() }
    }
}

impl<T> core::ops::DerefMut for CapGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // SAFETY: The guard uniquely owns mutable access while the lock is held.
        unsafe { &mut *self.lock.value.get() }
    }
}

impl<T> Drop for CapGuard<'_, T> {
    fn drop(&mut self) {
        self.lock.locked.store(false, Ordering::Release);
        crate::kernel_lowlevel::cpu::restore_interrupts(self.irq);
    }
}
