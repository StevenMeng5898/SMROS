//! Per-CPU kernel local state.
//!
//! ARM64 hangs this block on `TPIDR_EL1`. RISC-V writes `tp` and x86 writes
//! `GS.base` at bind time; those architectures still index the table by
//! physical CPU id because user TLS reuses `tp` / `GS` after a trap.

use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

use crate::kernel_lowlevel::smp::{self, MAX_CPUS};
use crate::kernel_lowlevel::thread::ThreadId;

#[repr(C, align(64))]
pub struct CpuLocal {
    pub cpu_id: AtomicU32,
    pub current_thread: AtomicUsize,
    pub mpidr: AtomicU64,
    pub next_periodic_compare: AtomicU64,
    pub precision_compare: AtomicU64,
    pub programmed_compare: AtomicU64,
    pub need_resched: AtomicU32,
}

impl CpuLocal {
    pub const fn empty() -> Self {
        Self {
            cpu_id: AtomicU32::new(0),
            current_thread: AtomicUsize::new(ThreadId::IDLE.0),
            mpidr: AtomicU64::new(0),
            next_periodic_compare: AtomicU64::new(0),
            precision_compare: AtomicU64::new(0),
            programmed_compare: AtomicU64::new(0),
            need_resched: AtomicU32::new(0),
        }
    }
}

static CPU_LOCALS: [CpuLocal; MAX_CPUS] = [const { CpuLocal::empty() }; MAX_CPUS];

fn slot(cpu_id: usize) -> usize {
    if cpu_id < MAX_CPUS {
        cpu_id
    } else {
        0
    }
}

fn table() -> &'static [CpuLocal; MAX_CPUS] {
    &CPU_LOCALS
}

/// Bind this CPU's local block to the architecture kernel per-CPU register.
pub fn install(cpu_id: u32, mpidr: u64) {
    let idx = slot(cpu_id as usize);
    let locals = table();
    locals[idx].cpu_id.store(cpu_id, Ordering::Relaxed);
    locals[idx].mpidr.store(mpidr, Ordering::Relaxed);
    crate::kernel_lowlevel::cpu::bind_cpu_local(&locals[idx] as *const CpuLocal as usize);
}

pub fn here() -> &'static CpuLocal {
    if let Some(local) = from_register_if_ours() {
        return local;
    }
    &table()[slot(smp::current_cpu_id() as usize)]
}

pub fn index_from_register_ptr(ptr: usize, base: usize, size: usize, max: usize) -> Option<usize> {
    if ptr == 0 || size == 0 || ptr < base {
        return None;
    }
    let offset = ptr - base;
    if offset % size != 0 {
        return None;
    }
    let index = offset / size;
    if index >= max {
        return None;
    }
    Some(index)
}

fn from_register_if_ours() -> Option<&'static CpuLocal> {
    let ptr = crate::kernel_lowlevel::cpu::cpu_local_from_register();
    let base = table().as_ptr() as usize;
    let size = core::mem::size_of::<CpuLocal>();
    let index = index_from_register_ptr(ptr, base, size, MAX_CPUS)?;
    Some(&table()[index])
}

pub fn current_thread_id() -> usize {
    here().current_thread.load(Ordering::Relaxed)
}

pub fn set_current_thread_id(id: usize) {
    here()
        .current_thread
        .store(id, Ordering::Relaxed);
}

pub fn current_thread_id_on(cpu_id: usize) -> usize {
    table()[slot(cpu_id)]
        .current_thread
        .load(Ordering::Relaxed)
}

pub fn set_current_thread_id_on(cpu_id: usize, id: usize) {
    table()[slot(cpu_id)]
        .current_thread
        .store(id, Ordering::Relaxed);
}

pub fn mpidr() -> u64 {
    here().mpidr.load(Ordering::Relaxed)
}

#[allow(dead_code)]
pub fn next_periodic_compare() -> &'static AtomicU64 {
    &here().next_periodic_compare
}

#[allow(dead_code)]
pub fn precision_compare() -> &'static AtomicU64 {
    &here().precision_compare
}

#[allow(dead_code)]
pub fn programmed_compare() -> &'static AtomicU64 {
    &here().programmed_compare
}

pub fn set_need_resched() {
    here().need_resched.store(1, Ordering::Release);
}

pub fn set_need_resched_on(cpu_id: usize) {
    table()[slot(cpu_id)]
        .need_resched
        .store(1, Ordering::Release);
}

pub fn take_need_resched() -> bool {
    here().need_resched.swap(0, Ordering::AcqRel) != 0
}
