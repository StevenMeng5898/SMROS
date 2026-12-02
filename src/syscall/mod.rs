//! System Call Interface Module
//!
//! This module handles all syscall-related functionality:
//! - Syscall interface layer (Linux and Zircon compatibility)
//! - Syscall dispatch from assembly exception handler
//! - Syscall handling from EL0 processes
//!
//! Each aspect is in its own file for better organization.

pub(crate) mod address_logic;
pub(crate) mod linux_futex;
pub(crate) mod linux_mqueue;
pub(crate) mod linux_process;
pub(crate) mod linux_process_memory;
pub(crate) mod linux_record_lock;
pub(crate) mod linux_shm_cache_logic_shared;
#[cfg(target_arch = "aarch64")]
pub(crate) mod linux_syscall_context;
#[cfg(target_arch = "riscv64")]
pub(crate) mod linux_riscv_syscall_context;
pub(crate) mod linux_task;
pub(crate) mod lock_order;
pub mod syscall;
pub(crate) mod syscall_bridge;
pub mod syscall_dispatch;
pub mod syscall_handler;
pub(crate) mod syscall_logic;
pub(crate) mod uaccess;

pub use syscall::*;

/// Initialize syscall subsystem
pub fn init() {
    syscall_handler::init();
}
