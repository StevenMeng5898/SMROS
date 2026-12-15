#![allow(dead_code)]
#![allow(static_mut_refs)]
//! System Call Interface Layer
//!
//! This module provides comprehensive syscall compatibility with both Linux and Zircon APIs,
//! inspired by the grt-zcore project architecture. It bridges SMROS memory management
//! with standard syscall interfaces for process management, virtual memory, and IPC.
//!
//! # Architecture
//!
//! Based on grt-zcore design patterns:
//! - Linux syscalls: mmap, munmap, mprotect, fork, execve, wait4, etc.
//! - Zircon syscalls: VMO, VMAR, handle management, object operations, channels, etc.
//!
//! # Syscall Categories
//!
//! ## Memory Management (VM)
//! - Linux: sys_mmap, sys_munmap, sys_mprotect, sys_mremap
//! - Zircon: sys_vmo_create, sys_vmo_read, sys_vmo_write, sys_vmar_map, sys_vmar_unmap
//!
//! ## Process/Task Management
//! - Linux: sys_fork, sys_execve, sys_wait4, sys_exit, sys_getpid, sys_kill
//! - Zircon: sys_process_create, sys_thread_create, sys_task_kill, sys_process_exit
//!
//! ## Handle & Object Management (Zircon-style)
//! - Handle operations: create, close, duplicate, replace
//! - Object operations: wait, signal, get_info, get_property
//!
//! ## IPC & Communication
//! - Channels: create, read, write
//! - Sockets: create, read, write, shutdown
//! - FIFOs: create, read, write
//! - Futex: wait, wake, requeue
//!
//! ## Time & Clock
//! - Clock: get, create, read
//! - Timer: create, set, cancel
//! - Sleep: nanosleep, clock_nanosleep

use alloc::string::String;
use alloc::vec::Vec;
use core::convert::TryFrom;
use core::sync::atomic::{compiler_fence, AtomicBool, AtomicI64, AtomicU64, Ordering};

use super::address_logic::{
    checked_end, fixed_linux_mmap_request_ok as shared_fixed_linux_mmap_request_ok,
    page_aligned as shared_page_aligned,
    regular_file_mmap_span_ok as shared_regular_file_mmap_span_ok,
};
use super::linux_futex;
use super::linux_mqueue;
use super::linux_process;
use super::linux_process::{
    try_clone_linux_fork_path, LinuxCredentialsCore, LinuxDescriptorEntry, LinuxKernelSigaction,
    LinuxOpenDescription,
};
use super::linux_process_memory::{self, LinuxMemoryFaultAccess, LinuxMemoryFaultSignal};
use super::linux_record_lock;
use super::linux_shm_cache_logic_shared::sorted_path_search;
#[cfg(target_arch = "aarch64")]
use super::linux_syscall_context;
use super::linux_task;
use super::linux_task::{
    linux_aarch64_signal_user_frame, linux_aarch64_ucontext_core, select_linux_pending_signal,
    LinuxBlockReason, LinuxCloneRequest, LinuxCloneValidationError, LinuxPendingSignal,
    LinuxPendingSignalReservation, LinuxPendingSignalSource, LinuxPendingSignals,
    LinuxRestartBlock, LinuxSignalDisposition, LinuxSignalFrame, LinuxSignalStack, LinuxSignalWait,
    LinuxSignalWaitOutcome, LinuxSleepOutcome, LinuxSleepWait, LinuxTaskSchedParam,
    CLONE_CHILD_CLEARTID, CLONE_CHILD_SETTID, CLONE_FILES, CLONE_SIGHAND, CLONE_THREAD, CLONE_VM,
    LINUX_SIGNAL_INFO_BYTES, LINUX_SIGNAL_UCONTEXT_BYTES,
};
use crate::kernel_lowlevel::memory::{process_manager, PAGE_SIZE};
use crate::kernel_objects::channel;
use crate::kernel_objects::compat;
use crate::kernel_objects::fifo;
use crate::kernel_objects::fifo_logic;
use crate::kernel_objects::futex;
use crate::kernel_objects::hypervisor;
use crate::kernel_objects::job::JobRecord;
use crate::kernel_objects::port;
use crate::kernel_objects::process::{ProcessRecord, ThreadRecord};
use crate::kernel_objects::right::{self, ProcessRightProfile};
use crate::kernel_objects::scheduler;
use crate::kernel_objects::socket;
use crate::kernel_objects::vmar::{Vmar, VmarMapping};
use crate::kernel_objects::{default_rights_for_object, rights_are_valid};
use crate::syscall::syscall_logic::{
    self, LinuxPosixClock, LinuxPosixTimerCore, LinuxPosixTimerSpec,
};
use crate::user_level::fxfs;

#[path = "fuzz.rs"]
mod fuzz;
pub use fuzz::{
    fuzz_syscalls, fuzz_syscalls_with_config, SyscallFuzzConfig, SyscallFuzzReport,
    POSIX_API_FUZZ_NAMES,
};

// Re-export kernel objects for convenience
pub use crate::kernel_objects::channel::{
    sys_channel_call_noretry, sys_channel_create, sys_channel_read, sys_channel_write,
};
pub use crate::kernel_objects::{
    pages, roundup_pages, CachePolicy, HandleValue, MmuFlags, ObjectType, Rights, VmOptions,
    VmarFlags, Vmo, VmoCloneFlags, VmoOpType, VmoType, ZxError, ZxResult, INVALID_HANDLE,
    RIGHT_SAME_RIGHTS,
};

include!("handle_namespace_logic_shared.rs");
include!("handle_namespace.rs");
include!("memory_state_logic_shared.rs");

const LINUX_MAX_PROCESS_FDS: usize = 1024;

#[derive(Clone, Copy)]
struct ProcessHandleObject {
    cap: crate::kernel_objects::cap::CapId,
    owns_object: bool,
}

#[derive(Clone, Copy)]
struct ProcessHandleView {
    cap: crate::kernel_objects::cap::CapId,
    koid: u64,
    object: u32,
    obj_type: ObjectType,
    rights: u32,
    owns_object: bool,
}

fn object_type_from_u8(value: u8) -> Option<ObjectType> {
    if (1..=ObjectType::Hypervisor as u8).contains(&value) {
        Some(unsafe { core::mem::transmute::<u8, ObjectType>(value) })
    } else {
        None
    }
}

fn process_handle_view(slot: ProcessHandleObject) -> Option<ProcessHandleView> {
    let view = crate::kernel_objects::cap::cap_get(slot.cap)?;
    Some(ProcessHandleView {
        cap: slot.cap,
        koid: view.koid,
        object: view.object,
        obj_type: object_type_from_u8(view.otype)?,
        rights: view.rights,
        owns_object: slot.owns_object,
    })
}

fn process_object_id<'a>(
    arena: &'a crate::kernel_objects::cap::CapArena,
) -> impl Fn(&ProcessHandleObject) -> u32 + 'a {
    move |object| arena.object_of(object.cap)
}

fn cap_namespace_error(error: crate::kernel_objects::cap::CapError) -> HandleNamespaceError {
    match crate::kernel_objects::cap::cap_error_namespace_tag(error) {
        2 => HandleNamespaceError::AccessDenied,
        3 => HandleNamespaceError::Full,
        _ => HandleNamespaceError::Invalid,
    }
}

fn close_slot(
    handles: &mut HandleNamespace<ProcessHandleObject>,
    handle: u32,
) -> Result<ProcessHandleObject, HandleNamespaceError> {
    let value = handles
        .lookup(handle)
        .copied()
        .ok_or(HandleNamespaceError::Invalid)?;
    handles.close_slot_with_arena(handle, value.cap, |cap| {
        smros_close_slot_arena_ok!(cap, crate::kernel_objects::cap::cap_close(cap).is_ok())
    })
}

fn release_table_caps(
    handles: &HandleNamespace<ProcessHandleObject>,
) -> Result<(), crate::kernel_objects::cap::CapError> {
    let mut ids = Vec::new();
    crate::kernel_objects::cap::with_cap_arena(|arena| {
        for slot in handles.slots() {
            if let Some(value) = slot.value.as_ref() {
                if value.cap != crate::kernel_objects::cap::CAP_NONE && arena.holds_cap(value.cap) {
                    ids.push(value.cap);
                }
            }
        }
    });
    crate::kernel_objects::cap::cap_close_many(&ids)
}

fn assign_forked_caps(
    handles: &mut HandleNamespace<ProcessHandleObject>,
    child_caps: &[(u32, u64)],
) -> bool {
    let mut matched = 0usize;
    let mut index = 0usize;
    let len = handles.slots().len();
    while index < len {
        let generation = handles.slots()[index].generation;
        let occupied = handles.slots()[index].value.is_some();
        if occupied {
            let Some(handle) = encode_process_handle(index, generation) else {
                return false;
            };
            let mut found = None;
            let mut cursor = 0usize;
            while cursor < child_caps.len() {
                if child_caps[cursor].0 == handle {
                    found = Some(child_caps[cursor].1);
                }
                cursor += 1;
            }
            let Some(cap) = found else {
                return false;
            };
            if cap != crate::kernel_objects::cap::CAP_NONE {
                return false;
            }
            let Some(slot) = handles.lookup_mut(handle) else {
                return false;
            };
            slot.cap = cap;
            matched += 1;
        }
        index += 1;
    }
    matched == child_caps.len()
}

fn process_cap_image(resources: &[LinuxProcessResources]) -> Vec<crate::kernel_objects::cap::ProcessCapRef> {
    let mut rows = Vec::new();
    let mut proc = 0usize;
    while proc < resources.len() {
        let pid = resources[proc].pid as u32;
        let slots = resources[proc].handles.slots();
        let mut index = 0usize;
        while index < slots.len() {
            let generation = slots[index].generation;
            let occupied = slots[index].value.is_some();
            if occupied {
                if let Some(handle) = encode_process_handle(index, generation) {
                    if let Some(value) = slots[index].value {
                        if rows.try_reserve(1).is_ok() {
                            rows.push(crate::kernel_objects::cap::ProcessCapRef {
                                pid,
                                handle,
                                cap: value.cap,
                            });
                        }
                    }
                }
            }
            index += 1;
        }
        proc += 1;
    }
    rows
}

fn require_process_handle_image(resources: &[LinuxProcessResources]) -> Result<(), crate::kernel_objects::cap::CapError> {
    crate::kernel_objects::cap::cap_require_handle_image(&process_cap_image(resources))
}

fn place_process_cap(
    handles: &mut HandleNamespace<ProcessHandleObject>,
    object: ProcessHandleObject,
    create: impl FnOnce(&mut crate::kernel_objects::cap::CapArena, u32) -> Result<
        crate::kernel_objects::cap::CapId,
        crate::kernel_objects::cap::CapError,
    >,
) -> Result<u32, HandleNamespaceError> {
    if handles.free_slots() < 1 {
        return Err(HandleNamespaceError::Full);
    }
    let mut placeholder = object;
    placeholder.cap = crate::kernel_objects::cap::CAP_NONE;
    let handle = handles.insert_encoded(placeholder)?;
    let created = crate::kernel_objects::cap::with_cap_arena(|arena| match create(arena, handle) {
        Ok(cap) => match handles.lookup_mut(handle) {
            Some(slot) => {
                slot.cap = cap;
                Ok(handle)
            }
            None => {
                let _ = arena.close(cap);
                Err(HandleNamespaceError::Invalid)
            }
        },
        Err(error) => Err(cap_namespace_error(error)),
    });
    if created.is_err() {
        let _ = close_slot(handles, handle);
    }
    created
}

fn clone_handles_for_child(
    parent: &HandleNamespace<ProcessHandleObject>,
) -> Result<HandleNamespace<ProcessHandleObject>, ()> {
    use crate::kernel_objects::cap::{
        cap_close_many, cap_derive_many, CAP_NONE, CAP_OWNER_KERNEL,
    };
    let mut handles = parent.try_clone().map_err(|_| ())?;
    let mut parent_caps = Vec::new();
    let mut saw_none = false;
    parent.for_each_value(|_, _, value| {
        if value.cap == CAP_NONE {
            saw_none = true;
        } else {
            parent_caps.push(value.cap);
        }
    });
    if saw_none {
        return Err(());
    }
    let mut derived = Vec::new();
    if derived.try_reserve_exact(parent_caps.len()).is_err() {
        return Err(());
    }
    for parent_cap in &parent_caps {
        let mut one = Vec::new();
        if cap_derive_many(&[*parent_cap], CAP_OWNER_KERNEL, &mut one).is_err() || one.len() != 1 {
            let _ = cap_close_many(&derived);
            let _ = cap_close_many(&one);
            return Err(());
        }
        derived.push(one[0]);
        if linux_process::fork_failpoint(linux_process_memory::LinuxForkFailurePoint::HandleCapDerive)
        {
            let _ = cap_close_many(&derived);
            return Err(());
        }
    }
    let mut index = 0usize;
    handles.for_each_value_mut(|value| {
        if index < derived.len() {
            value.cap = derived[index];
            index += 1;
        }
    });
    if index != derived.len() {
        let _ = cap_close_many(&derived);
        return Err(());
    }
    Ok(handles)
}

// Simple logging macros (placeholder for real logging)
macro_rules! info {
    ($($arg:tt)*) => {
        // In a real kernel, would write to debug log
        let _ = format_args!($($arg)*);
    };
}

macro_rules! warn {
    ($($arg:tt)*) => {
        // In a real kernel, would write to warning log
        let _ = format_args!($($arg)*);
    };
}

// ============================================================================
// Constants and Types
// ============================================================================

// These are now in kernel_objects.rs and re-exported above

/// Linux syscall error codes
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SysError {
    EPERM = 1,
    ENOENT = 2,
    ESRCH = 3,
    EINTR = 4,
    EIO = 5,
    ENXIO = 6,
    E2BIG = 7,
    EBADF = 9,
    ECHILD = 10,
    EAGAIN = 11,
    ENOMEM = 12,
    EACCES = 13,
    EFAULT = 14,
    EBUSY = 16,
    EEXIST = 17,
    EMFILE = 24,
    ENODEV = 19,
    ENOTDIR = 20,
    EISDIR = 21,
    EINVAL = 22,
    ESPIPE = 29,
    ENAMETOOLONG = 36,
    ENOLCK = 37,
    ENOSYS = 38,
    EOVERFLOW = 75,
    ENOTSOCK = 88,
    EMSGSIZE = 90,
    EOPNOTSUPP = 95,
    ETIMEDOUT = 110,
}

/// Syscall result type
pub type SysResult = Result<usize, SysError>;

impl From<SysError> for usize {
    fn from(err: SysError) -> Self {
        -(err as i32) as usize
    }
}

const ZIRCON_ROOT_VMAR_BASE: usize = 0x7000_0000;
const ZIRCON_ROOT_VMAR_SIZE: usize = 0x1000_0000;
const MEMORY_HANDLE_START: u32 = 0x1000;
const ARM64_SYS_IO_SETUP: u32 = 0;
const ARM64_SYS_IO_DESTROY: u32 = 1;
const ARM64_SYS_IO_SUBMIT: u32 = 2;
const ARM64_SYS_IO_CANCEL: u32 = 3;
const ARM64_SYS_IO_GETEVENTS: u32 = 4;
const ARM64_SYS_SETXATTR: u32 = 5;
const ARM64_SYS_LSETXATTR: u32 = 6;
const ARM64_SYS_FSETXATTR: u32 = 7;
const ARM64_SYS_GETXATTR: u32 = 8;
const ARM64_SYS_LGETXATTR: u32 = 9;
const ARM64_SYS_FGETXATTR: u32 = 10;
const ARM64_SYS_LISTXATTR: u32 = 11;
const ARM64_SYS_LLISTXATTR: u32 = 12;
const ARM64_SYS_FLISTXATTR: u32 = 13;
const ARM64_SYS_REMOVEXATTR: u32 = 14;
const ARM64_SYS_LREMOVEXATTR: u32 = 15;
const ARM64_SYS_FREMOVEXATTR: u32 = 16;
const ARM64_SYS_GETCWD: u32 = 17;
const ARM64_SYS_EVENTFD2: u32 = 19;
const ARM64_SYS_EPOLL_CREATE1: u32 = 20;
const ARM64_SYS_EPOLL_CTL: u32 = 21;
const ARM64_SYS_EPOLL_PWAIT: u32 = 22;
const ARM64_SYS_INOTIFY_INIT1: u32 = 26;
const ARM64_SYS_INOTIFY_ADD_WATCH: u32 = 27;
const ARM64_SYS_INOTIFY_RM_WATCH: u32 = 28;
const ARM64_SYS_OPENAT: u32 = 56;
const ARM64_SYS_PIPE2: u32 = 59;
const ARM64_SYS_GETDENTS64: u32 = 61;
const ARM64_SYS_WRITE: u32 = 64;
const ARM64_SYS_READ: u32 = 63;
const ARM64_SYS_CLOSE: u32 = 57;
const ARM64_SYS_DUP: u32 = 23;
const ARM64_SYS_DUP3: u32 = 24;
const ARM64_SYS_FCNTL: u32 = 25;
const ARM64_SYS_IOCTL: u32 = 29;
const ARM64_SYS_FLOCK: u32 = 32;
const ARM64_SYS_MKNODAT: u32 = 33;
const ARM64_SYS_MKDIRAT: u32 = 34;
const ARM64_SYS_UNLINKAT: u32 = 35;
const ARM64_SYS_SYMLINKAT: u32 = 36;
const ARM64_SYS_LINKAT: u32 = 37;
const ARM64_SYS_RENAMEAT: u32 = 38;
const ARM64_SYS_UMOUNT2: u32 = 39;
const ARM64_SYS_MOUNT: u32 = 40;
const ARM64_SYS_PIVOT_ROOT: u32 = 41;
const ARM64_SYS_NFSSERVCTL: u32 = 42;
const ARM64_SYS_STATFS: u32 = 43;
const ARM64_SYS_FSTATFS: u32 = 44;
const ARM64_SYS_TRUNCATE: u32 = 45;
const ARM64_SYS_FTRUNCATE: u32 = 46;
const ARM64_SYS_FALLOCATE: u32 = 47;
const ARM64_SYS_FACCESSAT: u32 = 48;
const ARM64_SYS_CHDIR: u32 = 49;
const ARM64_SYS_FCHDIR: u32 = 50;
const ARM64_SYS_CHROOT: u32 = 51;
const ARM64_SYS_FCHMOD: u32 = 52;
const ARM64_SYS_FCHMODAT: u32 = 53;
/// Linux 6.6 `fchmodat2`. aarch64 number 452. `fchmodat` (53) stays the
/// historical 3-argument call and ignores the fourth register.
const ARM64_SYS_FCHMODAT2: u32 = 452;
const ARM64_SYS_FCHOWNAT: u32 = 54;
const ARM64_SYS_FCHOWN: u32 = 55;
const ARM64_SYS_LSEEK: u32 = 62;
const ARM64_SYS_READV: u32 = 65;
const ARM64_SYS_WRITEV: u32 = 66;
const ARM64_SYS_PREAD64: u32 = 67;
const ARM64_SYS_PWRITE64: u32 = 68;
const ARM64_SYS_PREADV: u32 = 69;
const ARM64_SYS_PWRITEV: u32 = 70;
const ARM64_SYS_SENDFILE: u32 = 71;
const ARM64_SYS_PSELECT6: u32 = 72;
const ARM64_SYS_PPOLL: u32 = 73;
const ARM64_SYS_SIGNALFD4: u32 = 74;
const ARM64_SYS_VMSPLICE: u32 = 75;
const ARM64_SYS_SPLICE: u32 = 76;
const ARM64_SYS_TEE: u32 = 77;
const ARM64_SYS_READLINKAT: u32 = 78;
const ARM64_SYS_NEWFSTATAT: u32 = 79;
const ARM64_SYS_FSTATAT: u32 = ARM64_SYS_NEWFSTATAT;
const ARM64_SYS_FSTAT: u32 = 80;
const ARM64_SYS_SYNC: u32 = 81;
const ARM64_SYS_FSYNC: u32 = 82;
const ARM64_SYS_FDATASYNC: u32 = 83;
const ARM64_SYS_SYNC_FILE_RANGE: u32 = 84;
const ARM64_SYS_TIMERFD_CREATE: u32 = 85;
const ARM64_SYS_TIMERFD_SETTIME: u32 = 86;
const ARM64_SYS_TIMERFD_GETTIME: u32 = 87;
const ARM64_SYS_UTIMENSAT: u32 = 88;
const ARM64_SYS_EXIT: u32 = 93;
const ARM64_SYS_EXIT_GROUP: u32 = 94;
const ARM64_SYS_WAITID: u32 = 95;
const ARM64_SYS_SET_TID_ADDRESS: u32 = 96;
const ARM64_SYS_UNSHARE: u32 = 97;
const ARM64_SYS_FUTEX: u32 = 98;
const ARM64_SYS_SET_ROBUST_LIST: u32 = 99;
const ARM64_SYS_GET_ROBUST_LIST: u32 = 100;
const ARM64_SYS_NANOSLEEP: u32 = 101;
const ARM64_SYS_GETITIMER: u32 = 102;
const ARM64_SYS_SETITIMER: u32 = 103;
const ARM64_SYS_TIMER_CREATE: u32 = 107;
const ARM64_SYS_TIMER_GETTIME: u32 = 108;
const ARM64_SYS_TIMER_GETOVERRUN: u32 = 109;
const ARM64_SYS_TIMER_SETTIME: u32 = 110;
const ARM64_SYS_TIMER_DELETE: u32 = 111;
const ARM64_SYS_CLOCK_SETTIME: u32 = 112;
const ARM64_SYS_CLOCK_GETTIME: u32 = 113;
const ARM64_SYS_CLOCK_GETRES: u32 = 114;
const ARM64_SYS_CLOCK_NANOSLEEP: u32 = 115;
const ARM64_SYS_SCHED_SETPARAM: u32 = 118;
const ARM64_SYS_SCHED_SETSCHEDULER: u32 = 119;
const ARM64_SYS_SCHED_GETSCHEDULER: u32 = 120;
const ARM64_SYS_SCHED_GETPARAM: u32 = 121;
const ARM64_SYS_SCHED_SETAFFINITY: u32 = 122;
const ARM64_SYS_SCHED_GETAFFINITY: u32 = 123;
const ARM64_SYS_SCHED_YIELD: u32 = 124;
const ARM64_SYS_SCHED_GET_PRIORITY_MAX: u32 = 125;
const ARM64_SYS_SCHED_GET_PRIORITY_MIN: u32 = 126;
const ARM64_SYS_SCHED_RR_GET_INTERVAL: u32 = 127;
const ARM64_SYS_KILL: u32 = 129;
const ARM64_SYS_TKILL: u32 = 130;
const ARM64_SYS_TGKILL: u32 = 131;
const ARM64_SYS_SIGALTSTACK: u32 = 132;
const ARM64_SYS_RT_SIGSUSPEND: u32 = 133;
const ARM64_SYS_RT_SIGACTION: u32 = 134;
const ARM64_SYS_RT_SIGPROCMASK: u32 = 135;
const ARM64_SYS_RT_SIGPENDING: u32 = 136;
const ARM64_SYS_RT_SIGTIMEDWAIT: u32 = 137;
const ARM64_SYS_RT_SIGQUEUEINFO: u32 = 138;
const ARM64_SYS_RT_SIGRETURN: u32 = 139;
const ARM64_SYS_SETPRIORITY: u32 = 140;
const ARM64_SYS_GETPRIORITY: u32 = 141;
const ARM64_SYS_SETREGID: u32 = 143;
const ARM64_SYS_SETGID: u32 = 144;
const ARM64_SYS_SETREUID: u32 = 145;
const ARM64_SYS_SETUID: u32 = 146;
const ARM64_SYS_SETRESUID: u32 = 147;
const ARM64_SYS_GETRESUID: u32 = 148;
const ARM64_SYS_SETRESGID: u32 = 149;
const ARM64_SYS_GETRESGID: u32 = 150;
const ARM64_SYS_SETFSUID: u32 = 151;
const ARM64_SYS_SETFSGID: u32 = 152;
const ARM64_SYS_TIMES: u32 = 153;
const ARM64_SYS_SETPGID: u32 = 154;
const ARM64_SYS_GETPGID: u32 = 155;
const ARM64_SYS_GETSID: u32 = 156;
const ARM64_SYS_SETSID: u32 = 157;
const ARM64_SYS_GETGROUPS: u32 = 158;
const ARM64_SYS_SETGROUPS: u32 = 159;
const ARM64_SYS_UNAME: u32 = 160;
const ARM64_SYS_SETHOSTNAME: u32 = 161;
const ARM64_SYS_SETDOMAINNAME: u32 = 162;
const ARM64_SYS_GETRLIMIT: u32 = 163;
const ARM64_SYS_SETRLIMIT: u32 = 164;
const ARM64_SYS_GETRUSAGE: u32 = 165;
const ARM64_SYS_UMASK: u32 = 166;
const ARM64_SYS_PRCTL: u32 = 167;
const ARM64_SYS_GETCPU: u32 = 168;
const ARM64_SYS_GETTIMEOFDAY: u32 = 169;
const ARM64_SYS_GETPID: u32 = 172;
const ARM64_SYS_GETPPID: u32 = 173;
const ARM64_SYS_GETUID: u32 = 174;
const ARM64_SYS_GETEUID: u32 = 175;
const ARM64_SYS_GETGID: u32 = 176;
const ARM64_SYS_GETEGID: u32 = 177;
const ARM64_SYS_GETTID: u32 = 178;
const ARM64_SYS_SYSINFO: u32 = 179;
const ARM64_SYS_MSGGET: u32 = 186;
const ARM64_SYS_MSGCTL: u32 = 187;
const ARM64_SYS_MSGRCV: u32 = 188;
const ARM64_SYS_MSGSND: u32 = 189;
const ARM64_SYS_SEMGET: u32 = 190;
const ARM64_SYS_SEMCTL: u32 = 191;
const ARM64_SYS_SEMTIMEDOP: u32 = 192;
const ARM64_SYS_SEMOP: u32 = 193;
const ARM64_SYS_SHMGET: u32 = 194;
const ARM64_SYS_SHMCTL: u32 = 195;
const ARM64_SYS_SHMAT: u32 = 196;
const ARM64_SYS_SHMDT: u32 = 197;
const ARM64_SYS_SOCKET: u32 = 198;
const ARM64_SYS_SOCKETPAIR: u32 = 199;
const ARM64_SYS_BIND: u32 = 200;
const ARM64_SYS_LISTEN: u32 = 201;
const ARM64_SYS_ACCEPT: u32 = 202;
const ARM64_SYS_CONNECT: u32 = 203;
const ARM64_SYS_GETSOCKNAME: u32 = 204;
const ARM64_SYS_GETPEERNAME: u32 = 205;
const ARM64_SYS_SENDTO: u32 = 206;
const ARM64_SYS_RECVFROM: u32 = 207;
const ARM64_SYS_SETSOCKOPT: u32 = 208;
const ARM64_SYS_GETSOCKOPT: u32 = 209;
const ARM64_SYS_SHUTDOWN: u32 = 210;
const ARM64_SYS_SENDMSG: u32 = 211;
const ARM64_SYS_RECVMSG: u32 = 212;
const ARM64_SYS_READAHEAD: u32 = 213;
const ARM64_SYS_BRK: u32 = 214;
const ARM64_SYS_MUNMAP: u32 = 215;
const ARM64_SYS_MREMAP: u32 = 216;
const ARM64_SYS_CLONE: u32 = 220;
const ARM64_SYS_EXECVE: u32 = 221;
const ARM64_SYS_MMAP: u32 = 222;
const ARM64_SYS_FADVISE64: u32 = 223;
const ARM64_SYS_MPROTECT: u32 = 226;
const ARM64_SYS_MSYNC: u32 = 227;
const ARM64_SYS_MLOCK: u32 = 228;
const ARM64_SYS_MUNLOCK: u32 = 229;
const ARM64_SYS_MLOCKALL: u32 = 230;
const ARM64_SYS_MUNLOCKALL: u32 = 231;
const ARM64_SYS_MINCORE: u32 = 232;
const ARM64_SYS_MADVISE: u32 = 233;
const ARM64_SYS_REMAP_FILE_PAGES: u32 = 234;
const ARM64_SYS_RT_TGSIGQUEUEINFO: u32 = 240;
const ARM64_SYS_ACCEPT4: u32 = 242;
const ARM64_SYS_RECVMMSG: u32 = 243;
const ARM64_SYS_WAIT4: u32 = 260;
const ARM64_SYS_PRLIMIT64: u32 = 261;
const ARM64_SYS_GETRANDOM: u32 = 278;
const ARM64_SYS_MEMFD_CREATE: u32 = 279;
const ARM64_SYS_MEMBARRIER: u32 = 283;
const ARM64_SYS_COPY_FILE_RANGE: u32 = 285;
const ARM64_SYS_PREADV2: u32 = 286;
const ARM64_SYS_PWRITEV2: u32 = 287;
const ARM64_SYS_STATX: u32 = 291;
const ARM64_SYS_CLOSE_RANGE: u32 = 436;
const ARM64_SYS_OPENAT2: u32 = 437;
const ARM64_SYS_FACCESSAT2: u32 = 439;
const ARM64_SYS_EPOLL_PWAIT2: u32 = 441;
const ARM64_SYS_LOOKUP_DCOOKIE: u32 = 18;
const ARM64_SYS_IOPRIO_SET: u32 = 30;
const ARM64_SYS_IOPRIO_GET: u32 = 31;
const ARM64_SYS_VHANGUP: u32 = 58;
const ARM64_SYS_QUOTACTL: u32 = 60;
const ARM64_SYS_ACCT: u32 = 89;
const ARM64_SYS_CAPGET: u32 = 90;
const ARM64_SYS_CAPSET: u32 = 91;
const ARM64_SYS_PERSONALITY: u32 = 92;
const ARM64_SYS_KEXEC_LOAD: u32 = 104;
const ARM64_SYS_INIT_MODULE: u32 = 105;
const ARM64_SYS_DELETE_MODULE: u32 = 106;
const ARM64_SYS_SYSLOG: u32 = 116;
const ARM64_SYS_PTRACE: u32 = 117;
const ARM64_SYS_RESTART_SYSCALL: u32 = 128;
const ARM64_SYS_REBOOT: u32 = 142;
const ARM64_SYS_SETTIMEOFDAY: u32 = 170;
const ARM64_SYS_ADJTIMEX: u32 = 171;
const ARM64_SYS_MQ_OPEN: u32 = 180;
const ARM64_SYS_MQ_UNLINK: u32 = 181;
const ARM64_SYS_MQ_TIMEDSEND: u32 = 182;
const ARM64_SYS_MQ_TIMEDRECEIVE: u32 = 183;
const ARM64_SYS_MQ_NOTIFY: u32 = 184;
const ARM64_SYS_MQ_GETSETATTR: u32 = 185;
const ARM64_SYS_ADD_KEY: u32 = 217;
const ARM64_SYS_REQUEST_KEY: u32 = 218;
const ARM64_SYS_KEYCTL: u32 = 219;
const ARM64_SYS_SWAPON: u32 = 224;
const ARM64_SYS_SWAPOFF: u32 = 225;
const ARM64_SYS_MBIND: u32 = 235;
const ARM64_SYS_GET_MEMPOLICY: u32 = 236;
const ARM64_SYS_SET_MEMPOLICY: u32 = 237;
const ARM64_SYS_MIGRATE_PAGES: u32 = 238;
const ARM64_SYS_MOVE_PAGES: u32 = 239;
const ARM64_SYS_PERF_EVENT_OPEN: u32 = 241;
const ARM64_SYS_FANOTIFY_INIT: u32 = 262;
const ARM64_SYS_FANOTIFY_MARK: u32 = 263;
const ARM64_SYS_NAME_TO_HANDLE_AT: u32 = 264;
const ARM64_SYS_OPEN_BY_HANDLE_AT: u32 = 265;
const ARM64_SYS_CLOCK_ADJTIME: u32 = 266;
const ARM64_SYS_SYNCFS: u32 = 267;
const ARM64_SYS_SETNS: u32 = 268;
const ARM64_SYS_SENDMMSG: u32 = 269;
const ARM64_SYS_PROCESS_VM_READV: u32 = 270;
const ARM64_SYS_PROCESS_VM_WRITEV: u32 = 271;
const ARM64_SYS_KCMP: u32 = 272;
const ARM64_SYS_FINIT_MODULE: u32 = 273;
const ARM64_SYS_SCHED_SETATTR: u32 = 274;
const ARM64_SYS_SCHED_GETATTR: u32 = 275;
const ARM64_SYS_RENAMEAT2: u32 = 276;
const ARM64_SYS_SECCOMP: u32 = 277;
const ARM64_SYS_BPF: u32 = 280;
const ARM64_SYS_EXECVEAT: u32 = 281;
const ARM64_SYS_USERFAULTFD: u32 = 282;
const ARM64_SYS_MLOCK2: u32 = 284;
const ARM64_SYS_PKEY_MPROTECT: u32 = 288;
const ARM64_SYS_PKEY_ALLOC: u32 = 289;
const ARM64_SYS_PKEY_FREE: u32 = 290;
const ARM64_SYS_IO_PGETEVENTS: u32 = 292;
const ARM64_SYS_RSEQ: u32 = 293;
const ARM64_SYS_KEXEC_FILE_LOAD: u32 = 294;
const ARM64_SYS_PIDFD_SEND_SIGNAL: u32 = 424;
const ARM64_SYS_IO_URING_SETUP: u32 = 425;
const ARM64_SYS_IO_URING_ENTER: u32 = 426;
const ARM64_SYS_IO_URING_REGISTER: u32 = 427;
const ARM64_SYS_OPEN_TREE: u32 = 428;
const ARM64_SYS_MOVE_MOUNT: u32 = 429;
const ARM64_SYS_FSOPEN: u32 = 430;
const ARM64_SYS_FSCONFIG: u32 = 431;
const ARM64_SYS_FSMOUNT: u32 = 432;
const ARM64_SYS_FSPICK: u32 = 433;
const ARM64_SYS_PIDFD_OPEN: u32 = 434;
const ARM64_SYS_CLONE3: u32 = 435;
const ARM64_SYS_PIDFD_GETFD: u32 = 438;
const ARM64_SYS_PROCESS_MADVISE: u32 = 440;
const ARM64_SYS_MOUNT_SETATTR: u32 = 442;
const ARM64_SYS_LANDLOCK_CREATE_RULESET: u32 = 444;
const ARM64_SYS_LANDLOCK_ADD_RULE: u32 = 445;
const ARM64_SYS_LANDLOCK_RESTRICT_SELF: u32 = 446;
const ZX_SIGNAL_TERMINATED: u32 = 1 << 3;
const ZX_USER_SIGNAL_0: u32 = 1 << 24;
const ZX_TIMER_SIGNALED: u32 = 1 << 7;
const CLOCK_REALTIME: usize = 0;
const CLOCK_MONOTONIC: usize = 1;
const CLOCK_PROCESS_CPUTIME_ID: usize = 2;
const CLOCK_THREAD_CPUTIME_ID: usize = 3;
const CLOCK_MONOTONIC_RAW: usize = 4;
const CLOCK_REALTIME_COARSE: usize = 5;
const CLOCK_MONOTONIC_COARSE: usize = 6;
const CLOCK_BOOTTIME: usize = 7;
const LINUX_TIMER_ABSTIME: usize = 1;
const LINUX_SIGEV_SIGNAL: i32 = 0;
const LINUX_SIGEV_NONE: i32 = 1;
const LINUX_SIGEV_THREAD: i32 = 2;
const LINUX_SIGEV_THREAD_ID: i32 = 4;
const ZX_CLOCK_OPT_AUTO_START: u32 = 1 << 0;
const ZX_CLOCK_UPDATE_OPTION_SYNTHETIC_VALUE_VALID: u64 = 1 << 0;
const ZX_CLOCK_UPDATE_OPTION_REFERENCE_VALUE_VALID: u64 = 1 << 1;
const ZX_CLOCK_UPDATE_OPTIONS_MASK: u64 =
    ZX_CLOCK_UPDATE_OPTION_SYNTHETIC_VALUE_VALID | ZX_CLOCK_UPDATE_OPTION_REFERENCE_VALUE_VALID;
const ZX_TIMER_OPTIONS_MASK: u32 = 0;
const ZX_DEBUGLOG_CREATE_OPTIONS_MASK: u32 = 0;
const ZX_DEBUGLOG_OPTIONS_MASK: u32 = 0;
const ZX_SYSTEM_EVENT_KIND_MAX: u32 = 3;
const ZX_EXCEPTION_CHANNEL_DEBUGGER: u32 = 1 << 0;
const ZX_EXCEPTION_CHANNEL_OPTIONS_MASK: u32 = ZX_EXCEPTION_CHANNEL_DEBUGGER;
const ZX_HYPERVISOR_OPTIONS_MASK: u32 = 0;
const ZX_GUEST_TRAP_BELL: u32 = 0;
const ZX_GUEST_TRAP_MEM: u32 = 1;
const ZX_GUEST_TRAP_IO: u32 = 2;
const ZX_GUEST_TRAP_KIND_MAX: u32 = ZX_GUEST_TRAP_IO;
const ZX_GUEST_PHYS_LIMIT: u64 = 0x1_0000_0000;
const ZX_VCPU_ENTRY_ALIGNMENT: u64 = 4;
const ZX_VCPU_INTERRUPT_VECTOR_MAX: u32 = 1023;
const ZX_VCPU_STATE: u32 = 0;
const ZX_VCPU_IO: u32 = 1;
const ZX_VCPU_STATE_SIZE: usize = 256;
const ZX_VCPU_IO_SIZE: usize = 24;
const ZX_VCPU_PACKET_SIZE: usize = 48;
const ZX_SMC_PARAMETERS_SIZE: usize = 64;
const ZX_SMC_RESULT_SIZE: usize = 64;
const COMPAT_FD_START: usize = 3;
const LINUX_SHM_ID_START: u32 = 1;
const LINUX_STDIO_FD_MAX: usize = 2;
const LINUX_O_ACCMODE: usize = 0o3;
const LINUX_O_RDONLY: usize = 0;
const LINUX_O_WRONLY: usize = 1;
const LINUX_O_RDWR: usize = 2;
const LINUX_O_CREAT: usize = 0o100;
const LINUX_O_EXCL: usize = 0o200;
const LINUX_O_TRUNC: usize = 0o1000;
const LINUX_O_APPEND: usize = 0o2000;
const LINUX_O_NONBLOCK: usize = 0o4000;
#[cfg(target_arch = "aarch64")]
const LINUX_O_LARGEFILE: usize = 0o400000;
#[cfg(not(target_arch = "aarch64"))]
const LINUX_O_LARGEFILE: usize = 0o100000;
#[cfg(target_arch = "aarch64")]
const LINUX_O_DIRECTORY: usize = 0o40000;
#[cfg(not(target_arch = "aarch64"))]
const LINUX_O_DIRECTORY: usize = 0o200000;
#[cfg(target_arch = "aarch64")]
const LINUX_O_NOFOLLOW: usize = 0o100000;
#[cfg(not(target_arch = "aarch64"))]
const LINUX_O_NOFOLLOW: usize = 0o400000;
const LINUX_O_CLOEXEC: usize = 0o2000000;
const LINUX_OPEN_ALLOWED_FLAGS: usize = LINUX_O_ACCMODE
    | LINUX_O_CREAT
    | LINUX_O_EXCL
    | LINUX_O_TRUNC
    | LINUX_O_APPEND
    | LINUX_O_NONBLOCK
    | LINUX_O_LARGEFILE
    | LINUX_O_DIRECTORY
    | LINUX_O_NOFOLLOW
    | LINUX_O_CLOEXEC;
const LINUX_PATH_MAX_BYTES: usize = 4096;
const LINUX_NAME_MAX_BYTES: usize = 255;
const LINUX_SHM_ROOT_PATH: &str = "/dev/shm/";
const LINUX_MAX_OPEN_FDS: usize = 1024;
const LINUX_MQUEUE_ALLOWED_FLAGS: usize =
    LINUX_O_ACCMODE | LINUX_O_CREAT | LINUX_O_EXCL | LINUX_O_NONBLOCK | LINUX_O_CLOEXEC;
const LINUX_MQ_ATTR_BYTES: usize = 64;
const LINUX_MQ_ATTR_FLAGS_OFFSET: usize = 0;
const LINUX_MQ_ATTR_MAXMSG_OFFSET: usize = 8;
const LINUX_MQ_ATTR_MSGSIZE_OFFSET: usize = 16;
const LINUX_MQ_ATTR_CURMSGS_OFFSET: usize = 24;
const LINUX_PIPE_ALLOWED_FLAGS: usize = LINUX_O_CLOEXEC | LINUX_O_NONBLOCK;
const LINUX_FCNTL_STATUS_ALLOWED_FLAGS: usize = LINUX_O_APPEND | LINUX_O_NONBLOCK;
const LINUX_ACCESS_MODE_MASK: usize = 0o7;
const LINUX_AT_REMOVEDIR: usize = 0x200;
const LINUX_UNLINK_ALLOWED_FLAGS: usize = LINUX_AT_REMOVEDIR;
const LINUX_RENAME_NOREPLACE: usize = 1;
const LINUX_RENAME_EXCHANGE: usize = 2;
const LINUX_RENAME_WHITEOUT: usize = 4;
const LINUX_RENAME_ALLOWED_FLAGS: usize =
    LINUX_RENAME_NOREPLACE | LINUX_RENAME_EXCHANGE | LINUX_RENAME_WHITEOUT;
const LINUX_AT_SYMLINK_NOFOLLOW: usize = 0x100;
const LINUX_AT_EMPTY_PATH: usize = 0x1000;
const LINUX_AT_FDCWD: usize = usize::MAX - 99;
const LINUX_AT_METADATA_FLAGS: usize = LINUX_AT_SYMLINK_NOFOLLOW | LINUX_AT_EMPTY_PATH;
const LINUX_STAT_ALLOWED_FLAGS: usize = LINUX_AT_SYMLINK_NOFOLLOW | LINUX_AT_EMPTY_PATH;
const LINUX_STATX_BASIC_STATS: usize = 0x7ff;
const LINUX_SEEK_MAX_WHENCE: usize = 5;
const LINUX_MAX_IOV: usize = 1024;
const LINUX_IO_STAGING_BYTES: usize = 256;
const ZIRCON_MAX_IOV: usize = 1024;
const ZIRCON_IO_STAGING_BYTES: usize = 256;
const LINUX_MAX_POLL_FDS: usize = 1024;
const LINUX_POLL_ALLOWED_EVENTS: i16 = 0x0001 | 0x0004 | 0x0008 | 0x0010 | 0x0020 | 0x0040;
const LINUX_AF_UNIX: usize = 1;
const LINUX_AF_LOCAL: usize = LINUX_AF_UNIX;
const LINUX_AF_INET: usize = 2;
const LINUX_AF_NETLINK: usize = 16;
const LINUX_AF_PACKET: usize = 17;
const LINUX_SOCK_TYPE_MASK: usize = 0xff;
const LINUX_SOCK_STREAM: usize = 1;
const LINUX_SOCK_DGRAM: usize = 2;
const LINUX_SOCK_RAW: usize = 3;
const LINUX_SOCK_NONBLOCK: usize = 0x800;
const LINUX_SOCK_CLOEXEC: usize = 0x80000;
const LINUX_SOCK_ALLOWED_FLAGS: usize =
    LINUX_SOCK_TYPE_MASK | LINUX_SOCK_NONBLOCK | LINUX_SOCK_CLOEXEC;
const LINUX_IPPROTO_IP: usize = 0;
const LINUX_IPPROTO_TCP: usize = 6;
const LINUX_IPPROTO_UDP: usize = 17;
const LINUX_MAX_SIGNAL: usize = 64;
const LINUX_SIGSET_SIZE: usize = core::mem::size_of::<u64>();
const LINUX_SIG_DFL: u64 = 0;
const LINUX_SIG_IGN: u64 = 1;
const LINUX_SIGBUS: usize = 7;
const LINUX_SIGSEGV: usize = 11;
const LINUX_SIGALRM: usize = 14;
const LINUX_SIGCHLD: usize = 17;
const LINUX_SIGCONT: usize = 18;
const LINUX_SIGSTOP: usize = 19;
const LINUX_SIGKILL: usize = 9;
const LINUX_SEGV_MAPERR: i32 = 1;
const LINUX_SEGV_ACCERR: i32 = 2;
const LINUX_BUS_ADRERR: i32 = 2;
const LINUX_CLD_STOPPED: i32 = 5;
const LINUX_CLD_CONTINUED: i32 = 6;
const LINUX_SI_TIMER: i32 = -2;
const LINUX_SIGINFO_SIGNO_OFF: usize = 0;
const LINUX_SIGINFO_CODE_OFF: usize = 8;
const LINUX_SIGINFO_CHILD_PID_OFF: usize = 16;
const LINUX_SIGINFO_CHILD_STATUS_OFF: usize = 24;
const LINUX_SIGINFO_TIMER_ID_OFF: usize = 16;
const LINUX_SIGINFO_TIMER_OVERRUN_OFF: usize = 20;
const LINUX_SIGINFO_TIMER_VALUE_OFF: usize = 24;
const LINUX_SA_NOCLDSTOP: u64 = 0x0000_0001;
const LINUX_SA_SIGINFO: u64 = 0x0000_0004;
const LINUX_SA_ONSTACK: u64 = 0x0800_0000;
const LINUX_SA_RESETHAND: u64 = 0x8000_0000;
const LINUX_NANOS_PER_SECOND: u64 = 1_000_000_000;
const LINUX_SIGNAL_TICK_NANOS: u64 = 10_000_000;
/// Keep an already-due timer from raising a precision interrupt until the
/// caller can reach an interruptible sleep. One second covers the userspace
/// gap between `timer_settime` and `sleep`, including a scheduler yield.
const LINUX_ALREADY_DUE_TIMER_DEFER_NANOS: u64 = 1_000_000_000;
// RISC-V uses the SBI compare for precision wakeups. Keep waits through the
// hybrid range on that platform in the precision path so a coarse 100 Hz wake
// cannot consume the entire tail and return a sleep late by multiple ticks.
#[cfg(target_arch = "riscv64")]
const LINUX_HIGH_RES_RELATIVE_SLEEP_MAX_NANOS: u64 = LINUX_HYBRID_RELATIVE_SLEEP_MAX_NANOS;
#[cfg(not(target_arch = "riscv64"))]
const LINUX_HIGH_RES_RELATIVE_SLEEP_MAX_NANOS: u64 = 100_000_000;
const LINUX_HYBRID_RELATIVE_SLEEP_MAX_NANOS: u64 = 2_100_000_000;
const LINUX_HYBRID_RELATIVE_SLEEP_MARGIN_NANOS: u64 = 50_000_000;
const LINUX_DEFAULT_REALTIME_OFFSET_NANOS: i64 = 1_700_000_000_000_000_000;
const LINUX_SS_ONSTACK: u64 = linux_task::LINUX_SS_ONSTACK;
const LINUX_SS_DISABLE: u64 = linux_task::LINUX_SS_DISABLE;
const LINUX_MINSIGSTKSZ: u64 = 5120;
const LINUX_SIG_BLOCK: isize = 0;
const LINUX_SIG_UNBLOCK: isize = 1;
const LINUX_SIG_SETMASK: isize = 2;
const LINUX_ITIMER_REAL: usize = 0;
const LINUX_ITIMER_MAX: usize = 2;
const LINUX_TIMER_HZ: u64 = 100;
const LINUX_TIMER_DISABLED: u64 = 0;
const LINUX_MAX_SEMAPHORES: usize = 256;
const LINUX_MAX_IPC_BYTES: usize = 65536;
const LINUX_MAX_MSG_BYTES: usize = 8192;
const LINUX_MEMFD_ALLOWED_FLAGS: usize = 0x0001 | 0x0002 | 0x0004;
const LINUX_GETRANDOM_ALLOWED_FLAGS: u32 = 0x0001 | 0x0002;
const LINUX_RLIMIT_MEMLOCK: usize = 8;
const LINUX_MCL_CURRENT: usize = 0x1;
const LINUX_MCL_FUTURE: usize = 0x2;
const LINUX_MCL_ALLOWED_FLAGS: usize = LINUX_MCL_CURRENT | LINUX_MCL_FUTURE;
const LINUX_CLONE_NEWNS: usize = 0x0002_0000;
const LINUX_CLONE_NEWCGROUP: usize = 0x0200_0000;
const LINUX_CLONE_NEWUTS: usize = 0x0400_0000;
const LINUX_CLONE_NEWIPC: usize = 0x0800_0000;
const LINUX_CLONE_NEWUSER: usize = 0x1000_0000;
const LINUX_CLONE_NEWPID: usize = 0x2000_0000;
const LINUX_CLONE_NEWNET: usize = 0x4000_0000;
const LINUX_CONTAINER_NAMESPACE_FLAGS: usize = LINUX_CLONE_NEWNS
    | LINUX_CLONE_NEWCGROUP
    | LINUX_CLONE_NEWUTS
    | LINUX_CLONE_NEWIPC
    | LINUX_CLONE_NEWUSER
    | LINUX_CLONE_NEWPID
    | LINUX_CLONE_NEWNET;
const LINUX_MOUNT_ALLOWED_FLAGS: usize = 0x1
    | 0x2
    | 0x4
    | 0x8
    | 0x10
    | 0x20
    | 0x40
    | 0x80
    | 0x400
    | 0x800
    | 0x1000
    | 0x2000
    | 0x4000
    | 0x8000
    | 0x10000
    | 0x20000
    | 0x40000
    | 0x100000
    | 0x200000
    | 0x400000
    | 0x800000;
const LINUX_UMOUNT_ALLOWED_FLAGS: usize = 0x1 | 0x2 | 0x4 | 0x8;
const LINUX_SECCOMP_MODE_STRICT: usize = 1;
const LINUX_SECCOMP_MODE_FILTER: usize = 2;
const LINUX_SECCOMP_SET_MODE_STRICT: usize = 0;
const LINUX_SECCOMP_SET_MODE_FILTER: usize = 1;
const LINUX_SECCOMP_GET_ACTION_AVAIL: usize = 2;
const LINUX_SECCOMP_GET_NOTIF_SIZES: usize = 3;
const LINUX_SECCOMP_FILTER_FLAG_TSYNC: usize = 1 << 0;
const LINUX_SECCOMP_FILTER_FLAG_LOG: usize = 1 << 1;
const LINUX_SECCOMP_FILTER_FLAG_SPEC_ALLOW: usize = 1 << 2;
const LINUX_SECCOMP_FILTER_FLAG_NEW_LISTENER: usize = 1 << 3;
const LINUX_SECCOMP_FILTER_ALLOWED_FLAGS: usize = LINUX_SECCOMP_FILTER_FLAG_TSYNC
    | LINUX_SECCOMP_FILTER_FLAG_LOG
    | LINUX_SECCOMP_FILTER_FLAG_SPEC_ALLOW
    | LINUX_SECCOMP_FILTER_FLAG_NEW_LISTENER;
const LINUX_CAPABILITY_VERSION_3: u32 = 0x2008_0522;
const LINUX_CAP_LAST_CAP: u32 = 40;
const LINUX_CAP_FULL_SET: u64 = (1u64 << (LINUX_CAP_LAST_CAP + 1)) - 1;
const LINUX_MAX_MOUNTS: usize = 16;
const LINUX_UTS_NAME_MAX: usize = 64;

struct VmoRecord {
    handle: u32,
    vmo: Vmo,
    accounted_pid: usize,
    accounted_bytes: usize,
}

struct VmarRecord {
    handle: u32,
    vmar: Vmar,
}

#[derive(Clone)]
struct LinuxSharedMemoryRecord {
    id: u32,
    handle: u32,
    size: usize,
    named: bool,
    references: usize,
}

#[derive(Clone, Copy)]
struct KernelHandleRecord {
    handle: u32,
    object_handle: u32,
    koid: u64,
    obj_type: ObjectType,
    rights: u32,
    cap: crate::kernel_objects::cap::CapId,
}

struct SignalRecord {
    handle: u32,
    signals: u32,
    property_value: u64,
}

#[derive(Clone)]
struct LinuxFdRecord {
    fd: usize,
    description_id: u32,
    handle: u32,
    object_type: ObjectType,
    status_flags: usize,
    offset: usize,
    close_on_exec: bool,
    readable: bool,
    writable: bool,
}

#[derive(Clone, Copy)]
struct LinuxMountRecord {
    flags: usize,
}

struct LinuxProcessContainerState {
    mounts: Vec<LinuxMountRecord>,
    namespace_flags: usize,
    setns_count: usize,
    pivot_rooted: bool,
    chrooted: bool,
    no_new_privs: bool,
    seccomp_mode: usize,
    seccomp_filters: usize,
    cap_effective: u64,
    cap_permitted: u64,
    cap_inheritable: u64,
    hostname_set: bool,
    domainname_set: bool,
}

impl LinuxProcessContainerState {
    const fn new() -> Self {
        Self {
            mounts: Vec::new(),
            namespace_flags: 0,
            setns_count: 0,
            pivot_rooted: false,
            chrooted: false,
            no_new_privs: false,
            seccomp_mode: 0,
            seccomp_filters: 0,
            cap_effective: LINUX_CAP_FULL_SET,
            cap_permitted: LINUX_CAP_FULL_SET,
            cap_inheritable: 0,
            hostname_set: false,
            domainname_set: false,
        }
    }

    fn try_fork(&self, namespace_flags: usize) -> Result<Self, SysError> {
        let mut mounts = Vec::new();
        mounts
            .try_reserve_exact(self.mounts.len())
            .map_err(|_| SysError::ENOMEM)?;
        mounts.extend_from_slice(&self.mounts);
        Ok(Self {
            mounts,
            namespace_flags: self.namespace_flags
                | (namespace_flags & LINUX_CONTAINER_NAMESPACE_FLAGS),
            setns_count: self.setns_count,
            pivot_rooted: self.pivot_rooted,
            chrooted: self.chrooted,
            no_new_privs: self.no_new_privs,
            seccomp_mode: self.seccomp_mode,
            seccomp_filters: self.seccomp_filters,
            cap_effective: self.cap_effective,
            cap_permitted: self.cap_permitted,
            cap_inheritable: self.cap_inheritable,
            hostname_set: self.hostname_set,
            domainname_set: self.domainname_set,
        })
    }
}

struct LinuxProcessResources {
    pid: usize,
    descriptors: Vec<LinuxDescriptorEntry>,
    handles: HandleNamespace<ProcessHandleObject>,
    next_fd: usize,
    fd_hint_needs_scan: bool,
    objects: Vec<u32>,
    credentials: LinuxCredentialsCore,
    umask: usize,
    cwd: String,
    root: String,
    container: LinuxProcessContainerState,
    scheduler_policy: usize,
    scheduler_priority: i32,
    timer_handles: Vec<u32>,
    posix_timers: Vec<LinuxPosixTimerCore>,
    real_timer_deadline_tick: u64,
    cpu_start_tick: u64,
    cpu_start_nanos: u64,
    cpu_clock_offset_nanos: i64,
    child_user_ticks: isize,
    child_system_ticks: isize,
    rlimit_memlock: LinuxRlimit64,
    mlock_future: bool,
}

impl LinuxProcessResources {
    fn new(pid: usize) -> Self {
        Self {
            pid,
            descriptors: Vec::new(),
            handles: HandleNamespace::new(PROCESS_HANDLE_SLOTS),
            next_fd: COMPAT_FD_START,
            fd_hint_needs_scan: false,
            objects: Vec::new(),
            credentials: LinuxCredentialsCore::default(),
            umask: 0o022,
            cwd: String::from("/"),
            root: String::from("/"),
            container: LinuxProcessContainerState::new(),
            scheduler_policy: 0,
            scheduler_priority: 0,
            timer_handles: Vec::new(),
            posix_timers: Vec::new(),
            real_timer_deadline_tick: LINUX_TIMER_DISABLED,
            cpu_start_tick: linux_cpu_start_tick(),
            cpu_start_nanos: monotonic_nanos(),
            cpu_clock_offset_nanos: LINUX_CPU_CLOCK_OFFSET_NANOS.load(Ordering::SeqCst),
            child_user_ticks: 0,
            child_system_ticks: 0,
            rlimit_memlock: LINUX_RLIMIT64_UNLIMITED,
            mlock_future: false,
        }
    }
}

pub(crate) struct LinuxProcessForkState {
    credentials: LinuxCredentialsCore,
    umask: usize,
    cwd: String,
    root: String,
    container: LinuxProcessContainerState,
    scheduler_policy: usize,
    scheduler_priority: i32,
    rlimit_memlock: LinuxRlimit64,
    handles: HandleNamespace<ProcessHandleObject>,
    /// Arena pid of the forked CAP_NONE rows. Install renames it to the real
    /// child pid. Drop releases it if install never took it.
    cap_shadow_pid: Option<u32>,
}

impl Drop for LinuxProcessForkState {
    fn drop(&mut self) {
        if let Some(pid) = self.cap_shadow_pid.take() {
            if crate::kernel_objects::cap::cap_release_pid(pid).is_err() {
                crate::kernel_objects::cap::note_cap_release_fault();
            }
        }
    }
}

#[derive(Clone)]
struct LinuxFxfsFileRecord {
    handle: u32,
    cursor: fxfs::FxfsCursor,
    path: String,
}

#[derive(Clone)]
struct LinuxShmCachedHandle {
    path: String,
    handle: u32,
    description_id: u32,
    cursor: fxfs::FxfsCursor,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ZxWaitItem {
    handle: u32,
    waitfor: u32,
    pending: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct LinuxTimespec {
    tv_sec: i64,
    tv_nsec: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct LinuxTimeval {
    tv_sec: i64,
    tv_usec: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct LinuxItimerval {
    it_interval: LinuxTimeval,
    it_value: LinuxTimeval,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct LinuxItimerspec {
    it_interval: LinuxTimespec,
    it_value: LinuxTimespec,
}

#[repr(C)]
struct LinuxSigevent {
    sigev_value: usize,
    sigev_signo: i32,
    sigev_notify: i32,
    padding: [u8; 48],
}

#[repr(C)]
struct LinuxTms {
    tms_utime: isize,
    tms_stime: isize,
    tms_cutime: isize,
    tms_cstime: isize,
}

#[repr(C)]
struct LinuxRusage {
    ru_utime: LinuxTimeval,
    ru_stime: LinuxTimeval,
    rest: [isize; 14],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct LinuxRlimit64 {
    rlim_cur: u64,
    rlim_max: u64,
}

const LINUX_RLIMIT64_UNLIMITED: LinuxRlimit64 = LinuxRlimit64 {
    rlim_cur: u64::MAX,
    rlim_max: u64::MAX,
};

#[repr(C)]
struct LinuxSysinfo {
    uptime: isize,
    loads: [usize; 3],
    totalram: usize,
    freeram: usize,
    sharedram: usize,
    bufferram: usize,
    totalswap: usize,
    freeswap: usize,
    procs: u16,
    pad: u16,
    totalhigh: usize,
    freehigh: usize,
    mem_unit: u32,
}

#[repr(C)]
struct LinuxIovec {
    base: usize,
    len: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ZirconIovec {
    base: usize,
    len: usize,
}

#[repr(C)]
struct LinuxPollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

#[repr(C)]
struct LinuxStat {
    data: [u8; 128],
}

#[repr(C)]
struct LinuxStatFs {
    f_type: i64,
    f_bsize: i64,
    f_blocks: u64,
    f_bfree: u64,
    f_bavail: u64,
    f_files: u64,
    f_ffree: u64,
    f_fsid: (i32, i32),
    f_namelen: isize,
    f_frsize: isize,
    f_flags: isize,
    f_spare: [isize; 4],
}

#[repr(C)]
struct LinuxUtsname {
    sysname: [u8; 65],
    nodename: [u8; 65],
    release: [u8; 65],
    version: [u8; 65],
    machine: [u8; 65],
    domainname: [u8; 65],
}

#[repr(C)]
struct LinuxCapUserHeader {
    version: u32,
    pid: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct LinuxCapUserData {
    effective: u32,
    permitted: u32,
    inheritable: u32,
}

const LINUX_FLOCK_BYTES: usize = 32;
const LINUX_FLOCK_TYPE_OFFSET: usize = 0;
const LINUX_FLOCK_WHENCE_OFFSET: usize = 2;
const LINUX_FLOCK_START_OFFSET: usize = 8;
const LINUX_FLOCK_LEN_OFFSET: usize = 16;
const LINUX_FLOCK_PID_OFFSET: usize = 24;

#[derive(Clone, Copy)]
struct LinuxFlock {
    l_type: i16,
    l_whence: i16,
    l_start: i64,
    l_len: i64,
    l_pid: i32,
}

fn linux_put_wire_field(bytes: &mut [u8], offset: usize, field: &[u8]) -> Result<(), SysError> {
    let end = offset.checked_add(field.len()).ok_or(SysError::EFAULT)?;
    let destination = bytes.get_mut(offset..end).ok_or(SysError::EFAULT)?;
    destination.copy_from_slice(field);
    Ok(())
}

fn linux_wire_field<const N: usize>(bytes: &[u8], offset: usize) -> Result<[u8; N], SysError> {
    let end = offset.checked_add(N).ok_or(SysError::EFAULT)?;
    let source = bytes.get(offset..end).ok_or(SysError::EFAULT)?;
    let mut field = [0u8; N];
    field.copy_from_slice(source);
    Ok(field)
}

fn linux_read_flock(address: usize) -> Result<LinuxFlock, SysError> {
    let mut bytes = [0u8; LINUX_FLOCK_BYTES];
    linux_copy_from_user(address, &mut bytes)?;
    Ok(LinuxFlock {
        l_type: i16::from_ne_bytes(linux_wire_field(&bytes, LINUX_FLOCK_TYPE_OFFSET)?),
        l_whence: i16::from_ne_bytes(linux_wire_field(&bytes, LINUX_FLOCK_WHENCE_OFFSET)?),
        l_start: i64::from_ne_bytes(linux_wire_field(&bytes, LINUX_FLOCK_START_OFFSET)?),
        l_len: i64::from_ne_bytes(linux_wire_field(&bytes, LINUX_FLOCK_LEN_OFFSET)?),
        l_pid: i32::from_ne_bytes(linux_wire_field(&bytes, LINUX_FLOCK_PID_OFFSET)?),
    })
}

fn linux_write_flock(address: usize, flock: LinuxFlock) -> Result<(), SysError> {
    let mut bytes = [0u8; LINUX_FLOCK_BYTES];
    linux_put_wire_field(
        &mut bytes,
        LINUX_FLOCK_TYPE_OFFSET,
        &flock.l_type.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        LINUX_FLOCK_WHENCE_OFFSET,
        &flock.l_whence.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        LINUX_FLOCK_START_OFFSET,
        &flock.l_start.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        LINUX_FLOCK_LEN_OFFSET,
        &flock.l_len.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        LINUX_FLOCK_PID_OFFSET,
        &flock.l_pid.to_ne_bytes(),
    )?;
    linux_copy_to_user(address, &bytes)
}

fn linux_kernel_buffer(len: usize) -> Result<Vec<u8>, SysError> {
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(len).map_err(|_| SysError::ENOMEM)?;
    bytes.resize(len, 0);
    Ok(bytes)
}

fn linux_write_user_u32(address: usize, value: u32) -> SysResult {
    linux_copy_to_user(address, &value.to_ne_bytes())?;
    Ok(0)
}

fn linux_write_user_i32(address: usize, value: i32) -> SysResult {
    linux_copy_to_user(address, &value.to_ne_bytes())?;
    Ok(0)
}

fn linux_write_user_i32_pair(address: usize, first: i32, second: i32) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<[i32; 2]>()];
    linux_put_wire_field(&mut bytes, 0, &first.to_ne_bytes())?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::size_of::<i32>(),
        &second.to_ne_bytes(),
    )?;
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_write_user_u64(address: usize, value: u64) -> SysResult {
    linux_copy_to_user(address, &value.to_ne_bytes())?;
    Ok(0)
}

fn linux_write_user_usize(address: usize, value: usize) -> SysResult {
    linux_copy_to_user(address, &value.to_ne_bytes())?;
    Ok(0)
}

fn linux_read_user_u32(address: usize) -> Result<u32, SysError> {
    let mut bytes = [0u8; core::mem::size_of::<u32>()];
    linux_copy_from_user(address, &mut bytes)?;
    Ok(u32::from_ne_bytes(bytes))
}

fn linux_fill_user(address: usize, len: usize, value: u8) -> SysResult {
    if len == 0 {
        return Ok(0);
    }
    if !linux_user_buffer_writable(address, len) {
        return Err(SysError::EFAULT);
    }
    let bytes = [value; 256];
    let mut offset = 0usize;
    while offset < len {
        let chunk = core::cmp::min(bytes.len(), len - offset);
        linux_copy_to_user(
            address.checked_add(offset).ok_or(SysError::EFAULT)?,
            &bytes[..chunk],
        )?;
        offset += chunk;
    }
    Ok(0)
}

fn linux_encode_flat_timespec(
    value: LinuxTimespec,
) -> Result<[u8; core::mem::size_of::<LinuxTimespec>()], SysError> {
    let mut bytes = [0u8; core::mem::size_of::<LinuxTimespec>()];
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxTimespec, tv_sec),
        &value.tv_sec.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxTimespec, tv_nsec),
        &value.tv_nsec.to_ne_bytes(),
    )?;
    Ok(bytes)
}

fn linux_write_user_timespec(address: usize, value: LinuxTimespec) -> SysResult {
    let bytes = linux_encode_flat_timespec(value)?;
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_write_user_timespec_clock_gettime(address: usize, value: LinuxTimespec) -> SysResult {
    let bytes = linux_encode_flat_timespec(value)?;
    linux_copy_to_user(address, &bytes).map(|_| 0)
}

fn linux_encode_timeval(
    bytes: &mut [u8],
    offset: usize,
    value: LinuxTimeval,
) -> Result<(), SysError> {
    linux_put_wire_field(
        bytes,
        offset
            .checked_add(core::mem::offset_of!(LinuxTimeval, tv_sec))
            .ok_or(SysError::EFAULT)?,
        &value.tv_sec.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        bytes,
        offset
            .checked_add(core::mem::offset_of!(LinuxTimeval, tv_usec))
            .ok_or(SysError::EFAULT)?,
        &value.tv_usec.to_ne_bytes(),
    )
}

fn linux_decode_timeval(bytes: &[u8], offset: usize) -> Result<LinuxTimeval, SysError> {
    let seconds_offset = offset
        .checked_add(core::mem::offset_of!(LinuxTimeval, tv_sec))
        .ok_or(SysError::EFAULT)?;
    let microseconds_offset = offset
        .checked_add(core::mem::offset_of!(LinuxTimeval, tv_usec))
        .ok_or(SysError::EFAULT)?;
    Ok(LinuxTimeval {
        tv_sec: i64::from_ne_bytes(linux_wire_field(bytes, seconds_offset)?),
        tv_usec: i64::from_ne_bytes(linux_wire_field(bytes, microseconds_offset)?),
    })
}

fn linux_read_user_timeval(address: usize) -> Result<LinuxTimeval, SysError> {
    let mut bytes = [0u8; core::mem::size_of::<LinuxTimeval>()];
    linux_copy_from_user(address, &mut bytes)?;
    linux_decode_timeval(&bytes, 0)
}

fn linux_write_user_timeval(address: usize, value: LinuxTimeval) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<LinuxTimeval>()];
    linux_encode_timeval(&mut bytes, 0, value)?;
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_write_user_itimerval(address: usize, value: LinuxItimerval) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<LinuxItimerval>()];
    linux_encode_timeval(
        &mut bytes,
        core::mem::offset_of!(LinuxItimerval, it_interval),
        value.it_interval,
    )?;
    linux_encode_timeval(
        &mut bytes,
        core::mem::offset_of!(LinuxItimerval, it_value),
        value.it_value,
    )?;
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_read_user_itimerval(address: usize) -> Result<LinuxItimerval, SysError> {
    let mut bytes = [0u8; core::mem::size_of::<LinuxItimerval>()];
    linux_copy_from_user(address, &mut bytes)?;
    Ok(LinuxItimerval {
        it_interval: linux_decode_timeval(
            &bytes,
            core::mem::offset_of!(LinuxItimerval, it_interval),
        )?,
        it_value: linux_decode_timeval(&bytes, core::mem::offset_of!(LinuxItimerval, it_value))?,
    })
}

fn linux_decode_timespec(bytes: &[u8], offset: usize) -> Result<LinuxTimespec, SysError> {
    let seconds_offset = offset
        .checked_add(core::mem::offset_of!(LinuxTimespec, tv_sec))
        .ok_or(SysError::EFAULT)?;
    let nanoseconds_offset = offset
        .checked_add(core::mem::offset_of!(LinuxTimespec, tv_nsec))
        .ok_or(SysError::EFAULT)?;
    Ok(LinuxTimespec {
        tv_sec: i64::from_ne_bytes(linux_wire_field(bytes, seconds_offset)?),
        tv_nsec: i64::from_ne_bytes(linux_wire_field(bytes, nanoseconds_offset)?),
    })
}

fn linux_encode_timespec(
    bytes: &mut [u8],
    offset: usize,
    value: LinuxTimespec,
) -> Result<(), SysError> {
    linux_put_wire_field(
        bytes,
        offset
            .checked_add(core::mem::offset_of!(LinuxTimespec, tv_sec))
            .ok_or(SysError::EFAULT)?,
        &value.tv_sec.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        bytes,
        offset
            .checked_add(core::mem::offset_of!(LinuxTimespec, tv_nsec))
            .ok_or(SysError::EFAULT)?,
        &value.tv_nsec.to_ne_bytes(),
    )
}

fn linux_read_user_itimerspec(address: usize) -> Result<LinuxItimerspec, SysError> {
    let mut bytes = [0u8; core::mem::size_of::<LinuxItimerspec>()];
    linux_copy_from_user(address, &mut bytes)?;
    Ok(LinuxItimerspec {
        it_interval: linux_decode_timespec(
            &bytes,
            core::mem::offset_of!(LinuxItimerspec, it_interval),
        )?,
        it_value: linux_decode_timespec(&bytes, core::mem::offset_of!(LinuxItimerspec, it_value))?,
    })
}

fn linux_write_user_itimerspec(address: usize, value: LinuxItimerspec) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<LinuxItimerspec>()];
    linux_encode_timespec(
        &mut bytes,
        core::mem::offset_of!(LinuxItimerspec, it_interval),
        value.it_interval,
    )?;
    linux_encode_timespec(
        &mut bytes,
        core::mem::offset_of!(LinuxItimerspec, it_value),
        value.it_value,
    )?;
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_read_user_sigevent(address: usize) -> Result<LinuxSigevent, SysError> {
    let mut bytes = [0u8; core::mem::size_of::<LinuxSigevent>()];
    linux_copy_from_user(address, &mut bytes)?;
    let mut padding = [0u8; 48];
    let padding_offset = core::mem::offset_of!(LinuxSigevent, padding);
    let padding_len = padding.len();
    padding.copy_from_slice(&bytes[padding_offset..padding_offset + padding_len]);
    Ok(LinuxSigevent {
        sigev_value: usize::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxSigevent, sigev_value),
        )?),
        sigev_signo: i32::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxSigevent, sigev_signo),
        )?),
        sigev_notify: i32::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxSigevent, sigev_notify),
        )?),
        padding,
    })
}

fn linux_read_user_mq_attr(address: usize) -> Result<linux_mqueue::LinuxMqueueAttr, SysError> {
    if address == 0 {
        return Err(SysError::EFAULT);
    }
    let mut bytes = [0u8; LINUX_MQ_ATTR_BYTES];
    linux_copy_from_user(address, &mut bytes)?;
    let maxmsg = i64::from_ne_bytes(linux_wire_field(&bytes, LINUX_MQ_ATTR_MAXMSG_OFFSET)?);
    let msgsize = i64::from_ne_bytes(linux_wire_field(&bytes, LINUX_MQ_ATTR_MSGSIZE_OFFSET)?);
    if maxmsg <= 0 || msgsize <= 0 {
        return Err(SysError::EINVAL);
    }
    Ok(linux_mqueue::LinuxMqueueAttr {
        flags: 0,
        maxmsg: usize::try_from(maxmsg).map_err(|_| SysError::EINVAL)?,
        msgsize: usize::try_from(msgsize).map_err(|_| SysError::EINVAL)?,
        curmsgs: 0,
    })
}

fn linux_read_user_mq_flags(address: usize) -> Result<usize, SysError> {
    if address == 0 {
        return Err(SysError::EFAULT);
    }
    let mut bytes = [0u8; core::mem::size_of::<i64>()];
    linux_copy_from_user(address, &mut bytes)?;
    let flags = i64::from_ne_bytes(bytes);
    if flags < 0 {
        return Err(SysError::EINVAL);
    }
    usize::try_from(flags).map_err(|_| SysError::EINVAL)
}

fn linux_write_user_mq_attr(
    address: usize,
    attr: linux_mqueue::LinuxMqueueAttr,
) -> Result<(), SysError> {
    if address == 0 {
        return Err(SysError::EFAULT);
    }
    let mut bytes = [0u8; LINUX_MQ_ATTR_BYTES];
    linux_put_wire_field(
        &mut bytes,
        LINUX_MQ_ATTR_FLAGS_OFFSET,
        &(attr.flags as i64).to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        LINUX_MQ_ATTR_MAXMSG_OFFSET,
        &(attr.maxmsg as i64).to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        LINUX_MQ_ATTR_MSGSIZE_OFFSET,
        &(attr.msgsize as i64).to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        LINUX_MQ_ATTR_CURMSGS_OFFSET,
        &(attr.curmsgs as i64).to_ne_bytes(),
    )?;
    linux_copy_to_user(address, &bytes)
}

fn linux_timespec_from_nanoseconds(nanoseconds: u64) -> LinuxTimespec {
    LinuxTimespec {
        tv_sec: (nanoseconds / 1_000_000_000) as i64,
        tv_nsec: (nanoseconds % 1_000_000_000) as i64,
    }
}

fn linux_itimerspec_from_timer_spec(spec: LinuxPosixTimerSpec) -> LinuxItimerspec {
    LinuxItimerspec {
        it_interval: linux_timespec_from_nanoseconds(spec.interval),
        it_value: linux_timespec_from_nanoseconds(spec.value),
    }
}

fn linux_write_user_signal_stack(address: usize, value: LinuxSignalStack) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<LinuxSignalStack>()];
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxSignalStack, sp),
        &value.sp.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxSignalStack, flags),
        &value.flags.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxSignalStack, size),
        &value.size.to_ne_bytes(),
    )?;
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_read_user_signal_stack(address: usize) -> Result<LinuxSignalStack, SysError> {
    let mut bytes = [0u8; core::mem::size_of::<LinuxSignalStack>()];
    linux_copy_from_user(address, &mut bytes)?;
    Ok(LinuxSignalStack {
        sp: u64::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxSignalStack, sp),
        )?),
        flags: u32::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxSignalStack, flags),
        )?),
        _padding: 0,
        size: u64::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxSignalStack, size),
        )?),
    })
}

fn linux_write_user_statfs(address: usize, value: LinuxStatFs) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<LinuxStatFs>()];
    for (offset, field) in [
        (
            core::mem::offset_of!(LinuxStatFs, f_type),
            value.f_type.to_ne_bytes(),
        ),
        (
            core::mem::offset_of!(LinuxStatFs, f_bsize),
            value.f_bsize.to_ne_bytes(),
        ),
    ] {
        linux_put_wire_field(&mut bytes, offset, &field)?;
    }
    for (offset, field) in [
        (core::mem::offset_of!(LinuxStatFs, f_blocks), value.f_blocks),
        (core::mem::offset_of!(LinuxStatFs, f_bfree), value.f_bfree),
        (core::mem::offset_of!(LinuxStatFs, f_bavail), value.f_bavail),
        (core::mem::offset_of!(LinuxStatFs, f_files), value.f_files),
        (core::mem::offset_of!(LinuxStatFs, f_ffree), value.f_ffree),
    ] {
        linux_put_wire_field(&mut bytes, offset, &field.to_ne_bytes())?;
    }
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxStatFs, f_fsid),
        &value.f_fsid.0.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxStatFs, f_fsid) + core::mem::size_of::<i32>(),
        &value.f_fsid.1.to_ne_bytes(),
    )?;
    for (offset, field) in [
        (
            core::mem::offset_of!(LinuxStatFs, f_namelen),
            value.f_namelen,
        ),
        (core::mem::offset_of!(LinuxStatFs, f_frsize), value.f_frsize),
        (core::mem::offset_of!(LinuxStatFs, f_flags), value.f_flags),
    ] {
        linux_put_wire_field(&mut bytes, offset, &field.to_ne_bytes())?;
    }
    for (index, field) in value.f_spare.iter().enumerate() {
        linux_put_wire_field(
            &mut bytes,
            core::mem::offset_of!(LinuxStatFs, f_spare) + index * core::mem::size_of::<isize>(),
            &field.to_ne_bytes(),
        )?;
    }
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_write_user_utsname(address: usize, value: &LinuxUtsname) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<LinuxUtsname>()];
    for (offset, field) in [
        (core::mem::offset_of!(LinuxUtsname, sysname), &value.sysname),
        (
            core::mem::offset_of!(LinuxUtsname, nodename),
            &value.nodename,
        ),
        (core::mem::offset_of!(LinuxUtsname, release), &value.release),
        (core::mem::offset_of!(LinuxUtsname, version), &value.version),
        (core::mem::offset_of!(LinuxUtsname, machine), &value.machine),
        (
            core::mem::offset_of!(LinuxUtsname, domainname),
            &value.domainname,
        ),
    ] {
        linux_put_wire_field(&mut bytes, offset, field)?;
    }
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_write_user_tms(address: usize, value: LinuxTms) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<LinuxTms>()];
    for (offset, field) in [
        (core::mem::offset_of!(LinuxTms, tms_utime), value.tms_utime),
        (core::mem::offset_of!(LinuxTms, tms_stime), value.tms_stime),
        (
            core::mem::offset_of!(LinuxTms, tms_cutime),
            value.tms_cutime,
        ),
        (
            core::mem::offset_of!(LinuxTms, tms_cstime),
            value.tms_cstime,
        ),
    ] {
        linux_put_wire_field(&mut bytes, offset, &field.to_ne_bytes())?;
    }
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_write_user_rusage(address: usize, value: LinuxRusage) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<LinuxRusage>()];
    linux_encode_timeval(
        &mut bytes,
        core::mem::offset_of!(LinuxRusage, ru_utime),
        value.ru_utime,
    )?;
    linux_encode_timeval(
        &mut bytes,
        core::mem::offset_of!(LinuxRusage, ru_stime),
        value.ru_stime,
    )?;
    for (index, field) in value.rest.iter().enumerate() {
        linux_put_wire_field(
            &mut bytes,
            core::mem::offset_of!(LinuxRusage, rest) + index * core::mem::size_of::<isize>(),
            &field.to_ne_bytes(),
        )?;
    }
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_write_user_rlimit64(address: usize, value: LinuxRlimit64) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<LinuxRlimit64>()];
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxRlimit64, rlim_cur),
        &value.rlim_cur.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxRlimit64, rlim_max),
        &value.rlim_max.to_ne_bytes(),
    )?;
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_read_user_rlimit64(address: usize) -> Result<LinuxRlimit64, SysError> {
    let mut bytes = [0u8; core::mem::size_of::<LinuxRlimit64>()];
    linux_copy_from_user(address, &mut bytes)?;
    Ok(LinuxRlimit64 {
        rlim_cur: u64::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxRlimit64, rlim_cur),
        )?),
        rlim_max: u64::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxRlimit64, rlim_max),
        )?),
    })
}

fn linux_write_user_sysinfo(address: usize, value: LinuxSysinfo) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<LinuxSysinfo>()];
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxSysinfo, uptime),
        &value.uptime.to_ne_bytes(),
    )?;
    for (index, field) in value.loads.iter().enumerate() {
        linux_put_wire_field(
            &mut bytes,
            core::mem::offset_of!(LinuxSysinfo, loads) + index * core::mem::size_of::<usize>(),
            &field.to_ne_bytes(),
        )?;
    }
    for (offset, field) in [
        (
            core::mem::offset_of!(LinuxSysinfo, totalram),
            value.totalram,
        ),
        (core::mem::offset_of!(LinuxSysinfo, freeram), value.freeram),
        (
            core::mem::offset_of!(LinuxSysinfo, sharedram),
            value.sharedram,
        ),
        (
            core::mem::offset_of!(LinuxSysinfo, bufferram),
            value.bufferram,
        ),
        (
            core::mem::offset_of!(LinuxSysinfo, totalswap),
            value.totalswap,
        ),
        (
            core::mem::offset_of!(LinuxSysinfo, freeswap),
            value.freeswap,
        ),
        (
            core::mem::offset_of!(LinuxSysinfo, totalhigh),
            value.totalhigh,
        ),
        (
            core::mem::offset_of!(LinuxSysinfo, freehigh),
            value.freehigh,
        ),
    ] {
        linux_put_wire_field(&mut bytes, offset, &field.to_ne_bytes())?;
    }
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxSysinfo, procs),
        &value.procs.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxSysinfo, pad),
        &value.pad.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxSysinfo, mem_unit),
        &value.mem_unit.to_ne_bytes(),
    )?;
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_read_user_iovec(address: usize) -> Result<LinuxIovec, SysError> {
    let mut bytes = [0u8; core::mem::size_of::<LinuxIovec>()];
    linux_copy_from_user(address, &mut bytes)?;
    Ok(LinuxIovec {
        base: usize::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxIovec, base),
        )?),
        len: usize::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxIovec, len),
        )?),
    })
}

fn linux_read_user_iovecs(
    iov_ptr: usize,
    iov_count: usize,
    buffers_writable: bool,
) -> Result<Vec<LinuxIovec>, SysError> {
    if iov_count == 0 {
        return Ok(Vec::new());
    }
    if !syscall_logic::linux_iov_count_valid(iov_count, LINUX_MAX_IOV)
        || !syscall_logic::linux_iov_bytes_valid(
            iov_count,
            core::mem::size_of::<LinuxIovec>(),
            LINUX_MAX_IOV,
        )
    {
        return Err(SysError::EINVAL);
    }
    let byte_len = iov_count
        .checked_mul(core::mem::size_of::<LinuxIovec>())
        .ok_or(SysError::EINVAL)?;
    if !linux_user_buffer_readable(iov_ptr, byte_len) {
        return Err(SysError::EFAULT);
    }

    let mut iovecs = Vec::new();
    iovecs
        .try_reserve_exact(iov_count)
        .map_err(|_| SysError::ENOMEM)?;
    for index in 0..iov_count {
        let iov = linux_read_user_iovec(
            iov_ptr
                .checked_add(index * core::mem::size_of::<LinuxIovec>())
                .ok_or(SysError::EFAULT)?,
        )?;
        if iov.len != 0 {
            let accessible = if buffers_writable {
                linux_user_buffer_writable(iov.base, iov.len)
            } else {
                linux_user_buffer_readable(iov.base, iov.len)
            };
            if iov.base == 0 || !accessible {
                return Err(SysError::EFAULT);
            }
        }
        iovecs.push(iov);
    }
    Ok(iovecs)
}

fn linux_read_user_poll_fd(address: usize) -> Result<LinuxPollFd, SysError> {
    let mut bytes = [0u8; core::mem::size_of::<LinuxPollFd>()];
    linux_copy_from_user(address, &mut bytes)?;
    Ok(LinuxPollFd {
        fd: i32::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxPollFd, fd),
        )?),
        events: i16::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxPollFd, events),
        )?),
        revents: i16::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxPollFd, revents),
        )?),
    })
}

fn linux_write_user_poll_fd(address: usize, value: LinuxPollFd) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<LinuxPollFd>()];
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxPollFd, fd),
        &value.fd.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxPollFd, events),
        &value.events.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxPollFd, revents),
        &value.revents.to_ne_bytes(),
    )?;
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_encode_cap_user_data(
    value: LinuxCapUserData,
) -> Result<[u8; core::mem::size_of::<LinuxCapUserData>()], SysError> {
    let mut bytes = [0u8; core::mem::size_of::<LinuxCapUserData>()];
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxCapUserData, effective),
        &value.effective.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxCapUserData, permitted),
        &value.permitted.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxCapUserData, inheritable),
        &value.inheritable.to_ne_bytes(),
    )?;
    Ok(bytes)
}

fn linux_decode_cap_user_data(bytes: &[u8]) -> Result<LinuxCapUserData, SysError> {
    Ok(LinuxCapUserData {
        effective: u32::from_ne_bytes(linux_wire_field(
            bytes,
            core::mem::offset_of!(LinuxCapUserData, effective),
        )?),
        permitted: u32::from_ne_bytes(linux_wire_field(
            bytes,
            core::mem::offset_of!(LinuxCapUserData, permitted),
        )?),
        inheritable: u32::from_ne_bytes(linux_wire_field(
            bytes,
            core::mem::offset_of!(LinuxCapUserData, inheritable),
        )?),
    })
}

fn linux_read_user_cap_header(address: usize) -> Result<LinuxCapUserHeader, SysError> {
    let mut bytes = [0u8; core::mem::size_of::<LinuxCapUserHeader>()];
    linux_copy_from_user(address, &mut bytes)?;
    Ok(LinuxCapUserHeader {
        version: u32::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxCapUserHeader, version),
        )?),
        pid: i32::from_ne_bytes(linux_wire_field(
            &bytes,
            core::mem::offset_of!(LinuxCapUserHeader, pid),
        )?),
    })
}

fn linux_write_user_cap_header(address: usize, value: LinuxCapUserHeader) -> SysResult {
    let mut bytes = [0u8; core::mem::size_of::<LinuxCapUserHeader>()];
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxCapUserHeader, version),
        &value.version.to_ne_bytes(),
    )?;
    linux_put_wire_field(
        &mut bytes,
        core::mem::offset_of!(LinuxCapUserHeader, pid),
        &value.pid.to_ne_bytes(),
    )?;
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn linux_read_user_cap_data(address: usize) -> Result<LinuxCapUserData, SysError> {
    let mut bytes = [0u8; core::mem::size_of::<LinuxCapUserData>()];
    linux_copy_from_user(address, &mut bytes)?;
    linux_decode_cap_user_data(&bytes)
}

fn linux_write_user_cap_data(address: usize, value: LinuxCapUserData) -> SysResult {
    let bytes = linux_encode_cap_user_data(value)?;
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

#[derive(Clone, Copy, Default)]
pub struct MemorySyscallStats {
    pub linux_mapping_count: usize,
    pub linux_mapped_bytes: usize,
    pub linux_committed_pages: usize,
    pub brk_start: usize,
    pub brk_current: usize,
    pub brk_limit: usize,
    pub brk_committed_pages: usize,
    pub zircon_vmo_count: usize,
    pub zircon_vmo_bytes: usize,
    pub zircon_vmo_committed_pages: usize,
    pub zircon_vmar_count: usize,
    pub zircon_mapping_count: usize,
    pub zircon_root_vmar_handle: u32,
}

#[derive(Clone)]
pub enum LinuxMappingSourceSnapshot {
    Anonymous,
    File {
        fd: usize,
        offset: u64,
        path: String,
        backing_len: usize,
    },
    SharedMemory {
        id: u32,
    },
}

#[derive(Clone)]
pub struct LinuxMappingSnapshot {
    pub addr: usize,
    pub len: usize,
    pub prot: usize,
    pub flags: usize,
    pub committed_pages: usize,
    pub first_pfn: Option<u64>,
    pub last_pfn: Option<u64>,
    pub shared: bool,
    pub private: bool,
    pub dirty_pages: usize,
    pub dirty_tracked: bool,
    pub source: LinuxMappingSourceSnapshot,
}

#[derive(Clone, Copy)]
pub struct SharedMemoryAttachmentSnapshot {
    pub addr: usize,
    pub len: usize,
}

#[derive(Clone)]
pub struct SharedMemorySnapshot {
    pub id: u32,
    pub size: usize,
    pub attach_count: usize,
    pub mapped_bytes: usize,
    pub attachments: Vec<SharedMemoryAttachmentSnapshot>,
}

#[derive(Clone, Copy)]
pub struct VmoSnapshot {
    pub handle: u32,
    pub size: usize,
    pub page_count: usize,
    pub committed_pages: usize,
    pub vmo_type: VmoType,
    pub resizable: bool,
}

#[derive(Clone, Copy)]
pub struct VmarSnapshot {
    pub handle: u32,
    pub base_addr: usize,
    pub size: usize,
    pub mapping_count: usize,
    pub child_count: usize,
    pub parent_idx: Option<usize>,
}

#[derive(Clone, Copy)]
pub struct VmarMappingSnapshot {
    pub vmar_handle: u32,
    pub vaddr: usize,
    pub size: usize,
    pub vmo_handle: u32,
    pub vmo_offset: usize,
    pub mmu_flags: u32,
    pub valid: bool,
    pub vmo_committed_pages: usize,
}

pub struct MemoryMapSnapshot {
    pub stats: MemorySyscallStats,
    pub linux_mappings: Vec<LinuxMappingSnapshot>,
    pub shared_memory: Vec<SharedMemorySnapshot>,
    pub vmos: Vec<VmoSnapshot>,
    pub vmars: Vec<VmarSnapshot>,
    pub vmar_mappings: Vec<VmarMappingSnapshot>,
}

#[derive(Clone, Copy, Default)]
pub struct LinuxContainerStats {
    pub namespace_flags: usize,
    pub setns_count: usize,
    pub mount_count: usize,
    pub mount_flags: usize,
    pub pivot_rooted: bool,
    pub chrooted: bool,
    pub no_new_privs: bool,
    pub seccomp_mode: usize,
    pub seccomp_filters: usize,
    pub cap_effective: u64,
    pub cap_permitted: u64,
    pub cap_inheritable: u64,
    pub hostname_set: bool,
    pub domainname_set: bool,
}

struct MemorySyscallState {
    vmos: Vec<VmoRecord>,
    vmars: Vec<VmarRecord>,
    jobs: Vec<JobRecord>,
    processes: Vec<ProcessRecord>,
    threads: Vec<ThreadRecord>,
    handles: Vec<KernelHandleRecord>,
    signals: Vec<SignalRecord>,
    linux_open_descriptions: Vec<LinuxOpenDescription>,
    linux_open_description_indices: Vec<usize>,
    linux_process_resources: Vec<LinuxProcessResources>,
    linux_fxfs_files: Vec<LinuxFxfsFileRecord>,
    linux_shm_cached_handles: Vec<LinuxShmCachedHandle>,
    linux_shared_memory: Vec<LinuxSharedMemoryRecord>,
    next_shared_memory_id: u32,
    next_handle: u32,
    next_open_description_id: u32,
    root_vmar_handle: u32,
}

impl MemorySyscallState {
    fn new() -> Self {
        let root_vmar_handle = MEMORY_HANDLE_START;
        let mut root_vmar = Vmar::new(ZIRCON_ROOT_VMAR_BASE, ZIRCON_ROOT_VMAR_SIZE);
        root_vmar.handle = HandleValue(root_vmar_handle);
        let mut vmars = Vec::new();
        vmars.push(VmarRecord {
            handle: root_vmar_handle,
            vmar: root_vmar,
        });
        let mut handles = Vec::with_capacity(syscall_logic::MEMORY_PERMANENT_HANDLE_COUNT);
        handles.push(KernelHandleRecord {
            handle: root_vmar_handle,
            object_handle: root_vmar_handle,
            koid: root_vmar_handle as u64,
            obj_type: ObjectType::Vmar,
            rights: crate::kernel_objects::default_rights_for_object(ObjectType::Vmar),
            cap: crate::kernel_objects::cap::CAP_NONE,
        });
        debug_assert_eq!(handles.len(), syscall_logic::MEMORY_PERMANENT_HANDLE_COUNT);

        Self {
            vmos: Vec::new(),
            vmars,
            jobs: Vec::new(),
            processes: Vec::new(),
            threads: Vec::new(),
            handles,
            signals: Vec::new(),
            linux_open_descriptions: Vec::new(),
            linux_open_description_indices: Vec::new(),
            linux_process_resources: Vec::new(),
            linux_fxfs_files: Vec::new(),
            linux_shm_cached_handles: Vec::new(),
            linux_shared_memory: Vec::new(),
            next_shared_memory_id: LINUX_SHM_ID_START,
            next_handle: MEMORY_HANDLE_START + 1,
            next_open_description_id: 1,
            root_vmar_handle,
        }
    }

    fn alloc_handle(&mut self) -> u32 {
        let handle = self.next_handle;
        // Encoded process handles live at `0x4000_0000`. Stop before that
        // prefix and never wrap back to a live id.
        if handle == 0 || handle >= 0x4000_0000 {
            panic!("kernel handle space exhausted");
        }
        self.next_handle = handle + 1;
        handle
    }

    fn register_handle(
        &mut self,
        handle: u32,
        object_handle: u32,
        koid: u64,
        obj_type: ObjectType,
        rights: u32,
    ) -> bool {
        if syscall_logic::handle_invalid(handle, INVALID_HANDLE)
            || !rights_are_valid(rights)
            || self.handles.iter().any(|record| record.handle == handle)
        {
            return false;
        }

        // EL1 kernel table, not the EL0 process-handle shadow. These records
        // stay CAP_NONE and are not arena slots.
        self.handles.push(KernelHandleRecord {
            handle,
            object_handle,
            koid,
            obj_type,
            rights,
            cap: crate::kernel_objects::cap::CAP_NONE,
        });
        true
    }

    fn register_object_handle(&mut self, handle: u32, obj_type: ObjectType) -> bool {
        self.register_handle(
            handle,
            handle,
            handle as u64,
            obj_type,
            default_rights_for_object(obj_type),
        )
    }

    fn register_object_handle_with_rights(
        &mut self,
        handle: u32,
        obj_type: ObjectType,
        rights: u32,
    ) -> bool {
        self.register_handle(handle, handle, handle as u64, obj_type, rights)
    }

    fn alloc_object_handle(&mut self, obj_type: ObjectType) -> u32 {
        self.alloc_object_handle_with_rights(obj_type, default_rights_for_object(obj_type))
            .unwrap_or(0)
    }

    fn ensure_root_vmar_handle(&mut self) {
        if let Some(record) = self
            .handles
            .iter_mut()
            .find(|entry| entry.handle == self.root_vmar_handle)
        {
            record.object_handle = self.root_vmar_handle;
            record.obj_type = ObjectType::Vmar;
            record.rights = default_rights_for_object(ObjectType::Vmar);
            return;
        }

        self.handles.push(KernelHandleRecord {
            handle: self.root_vmar_handle,
            object_handle: self.root_vmar_handle,
            koid: self.root_vmar_handle as u64,
            obj_type: ObjectType::Vmar,
            rights: default_rights_for_object(ObjectType::Vmar),
            cap: crate::kernel_objects::cap::CAP_NONE,
        });
    }

    fn release_single_handle_record(&mut self, handle: u32) -> bool {
        let Some(index) = self.handles.iter().position(|entry| entry.handle == handle) else {
            return false;
        };
        self.handles.swap_remove(index);
        self.signals.retain(|signal| signal.handle != handle);
        true
    }

    fn clear_external_handle_state(&mut self, handle: u32) {
        self.signals.retain(|signal| signal.handle != handle);
        for resources in &mut self.linux_process_resources {
            if let Some(index) = resources
                .timer_handles
                .iter()
                .position(|timer_handle| *timer_handle == handle)
            {
                resources.timer_handles.swap_remove(index);
                resources.posix_timers.swap_remove(index);
            }
        }
    }

    fn alloc_object_handle_with_rights(
        &mut self,
        obj_type: ObjectType,
        rights: u32,
    ) -> ZxResult<u32> {
        if crate::syscall::uaccess::el0_syscall_active() {
            let pid = linux_process::current_pid().map_err(|_| ZxError::ErrBadHandle)?;
            return self
                .insert_owned_process_handle(pid, obj_type, rights)
                .map_err(namespace_error);
        }
        let handle = self.alloc_handle();
        if self.register_object_handle_with_rights(handle, obj_type, rights) {
            Ok(handle)
        } else {
            Err(ZxError::ErrInvalidArgs)
        }
    }

    fn process_handles_mut(
        &mut self,
        pid: usize,
    ) -> Option<&mut HandleNamespace<ProcessHandleObject>> {
        self.process_resources_mut_if_exists(pid)
            .map(|resources| &mut resources.handles)
    }

    fn lookup_process_handle(&self, pid: usize, handle: u32) -> Option<ProcessHandleView> {
        let slot = self.process_resources(pid)?.handles.lookup(handle).copied()?;
        process_handle_view(slot)
    }

    fn insert_owned_process_handle(
        &mut self,
        pid: usize,
        obj_type: ObjectType,
        rights: u32,
    ) -> Result<u32, HandleNamespaceError> {
        let Some(handles) = self.process_handles_mut(pid) else {
            return Err(HandleNamespaceError::Missing);
        };
        let koid = crate::kernel_objects::cap::alloc_koid();
        let object = crate::kernel_objects::cap::object_key_for_koid(koid);
        let handle = place_process_cap(
            handles,
            ProcessHandleObject {
                owns_object: true,
                cap: crate::kernel_objects::cap::CAP_NONE,
            },
            |arena, handle| arena.mint_at(pid as u32, handle, koid, object, obj_type as u8, rights),
        )?;
        if require_process_handle_image(&self.linux_process_resources).is_err() {
            return Err(HandleNamespaceError::Invalid);
        }
        Ok(handle)
    }

    fn insert_process_alias(
        &mut self,
        pid: usize,
        koid: u64,
        object: u32,
        obj_type: ObjectType,
        rights: u32,
        owns_object: bool,
        parent: crate::kernel_objects::cap::CapId,
    ) -> Result<u32, HandleNamespaceError> {
        let Some(handles) = self.process_handles_mut(pid) else {
            return Err(HandleNamespaceError::Missing);
        };
        let handle = place_process_cap(
            handles,
            ProcessHandleObject {
                owns_object,
                cap: crate::kernel_objects::cap::CAP_NONE,
            },
            |arena, handle| {
                if parent == crate::kernel_objects::cap::CAP_NONE {
                    arena.mint_at(pid as u32, handle, koid, object, obj_type as u8, rights)
                } else {
                    arena.derive_at(parent, rights, pid as u32, handle)
                }
            },
        )?;
        if require_process_handle_image(&self.linux_process_resources).is_err() {
            return Err(HandleNamespaceError::Invalid);
        }
        Ok(handle)
    }

    fn adopt_process_object(
        &mut self,
        pid: usize,
        object: u32,
        obj_type: ObjectType,
        rights: u32,
        owns_object: bool,
    ) -> Result<(), HandleNamespaceError> {
        if crate::kernel_objects::cap::with_cap_arena(|arena| {
            self.process_resources(pid).is_some_and(|resources| {
                resources
                    .handles
                    .find_by_object(object, process_object_id(arena))
                    .is_some()
            })
        }) {
            return Ok(());
        }
        let Some(handles) = self.process_handles_mut(pid) else {
            return Err(HandleNamespaceError::Missing);
        };
        place_process_cap(
            handles,
            ProcessHandleObject {
                owns_object,
                cap: crate::kernel_objects::cap::CAP_NONE,
            },
            |arena, handle| {
                arena.mint_at(pid as u32, handle, object as u64, object, obj_type as u8, rights)
            },
        )
        .map(|_| ())?;
        if require_process_handle_image(&self.linux_process_resources).is_err() {
            return Err(HandleNamespaceError::Invalid);
        }
        Ok(())
    }

    fn publish_encoded_object(
        &mut self,
        pid: usize,
        object: u32,
        obj_type: ObjectType,
        rights: u32,
    ) -> Result<u32, HandleNamespaceError> {
        if let Some(existing) = crate::kernel_objects::cap::with_cap_arena(|arena| {
            self.process_resources(pid).and_then(|resources| {
                resources
                    .handles
                    .encoded_handle_for_object(object, process_object_id(arena))
            })
        }) {
            return Ok(existing);
        }
        let Some(handles) = self.process_handles_mut(pid) else {
            return Err(HandleNamespaceError::Missing);
        };
        let handle = place_process_cap(
            handles,
            ProcessHandleObject {
                owns_object: false,
                cap: crate::kernel_objects::cap::CAP_NONE,
            },
            |arena, handle| {
                arena.mint_at(pid as u32, handle, object as u64, object, obj_type as u8, rights)
            },
        )?;
        if require_process_handle_image(&self.linux_process_resources).is_err() {
            return Err(HandleNamespaceError::Invalid);
        }
        Ok(handle)
    }

    fn drop_object_aliases(&mut self, object: u32) {
        let stale = crate::kernel_objects::cap::with_cap_arena(|arena| {
            let object_of = process_object_id(arena);
            let mut found = Vec::new();
            for resources in &self.linux_process_resources {
                let mut handles = Vec::new();
                for (index, slot) in resources.handles.slots().iter().enumerate() {
                    let Some(value) = slot.value.as_ref() else {
                        continue;
                    };
                    if object_of(value) != object {
                        continue;
                    }
                    let handle = encode_process_handle(index, slot.generation)
                        .unwrap_or_else(|| object_of(value));
                    handles.push(handle);
                }
                found.push(handles);
            }
            found
        });
        for (index, handles) in stale.into_iter().enumerate() {
            for handle in handles {
                let _ = close_slot(&mut self.linux_process_resources[index].handles, handle);
            }
        }
    }

    fn forget_user_handle(&mut self, handle: u32) {
        if crate::syscall::uaccess::el0_syscall_active() {
            if let Ok(pid) = linux_process::current_pid() {
                if let Some(handles) = self.process_handles_mut(pid) {
                    if close_slot(handles, handle).is_err() {
                        return;
                    }
                }
            }
            return;
        }
        if let Some(index) = self.handles.iter().position(|entry| entry.handle == handle) {
            self.handles.swap_remove(index);
        }
    }

    fn object_reference_count(&self, object_handle: u32) -> usize {
        let kernel = self
            .handles
            .iter()
            .filter(|entry| entry.object_handle == object_handle)
            .count();
        let processes = crate::kernel_objects::cap::with_cap_arena(|arena| {
            let object_of = process_object_id(arena);
            self.linux_process_resources
                .iter()
                .map(|resources| {
                    resources
                        .handles
                        .slots()
                        .iter()
                        .filter(|slot| {
                            slot.value
                                .as_ref()
                                .is_some_and(|value| object_of(value) == object_handle)
                        })
                        .count()
                })
                .sum::<usize>()
        });
        kernel + processes
    }

    fn require_process_object(
        &self,
        handle: u32,
        obj_type: ObjectType,
        rights: u32,
    ) -> ZxResult<u32> {
        let record = self.handle_record(handle).ok_or(ZxError::ErrBadHandle)?;
        authorize_handle_use(
            true,
            record.obj_type as u8,
            obj_type as u8,
            record.rights,
            rights,
        )
        .map_err(|error| match error {
            HandleNamespaceError::WrongType => ZxError::ErrWrongType,
            HandleNamespaceError::AccessDenied => ZxError::ErrAccessDenied,
            _ => ZxError::ErrBadHandle,
        })?;
        Ok(record.object_handle)
    }

    fn handle_record(&self, handle: u32) -> Option<KernelHandleRecord> {
        if crate::syscall::uaccess::el0_syscall_active() {
            let pid = linux_process::current_pid().ok()?;
            let object = self.lookup_process_handle(pid, handle)?;
            return Some(KernelHandleRecord {
                handle,
                object_handle: object.object,
                koid: object.koid,
                obj_type: object.obj_type,
                rights: object.rights,
                cap: object.cap,
            });
        }
        self.handles
            .iter()
            .find(|record| record.handle == handle)
            .copied()
    }

    fn handle_object_type(&self, handle: u32) -> Option<ObjectType> {
        self.handle_record(handle).map(|record| record.obj_type)
    }

    fn handle_rights(&self, handle: u32) -> Option<u32> {
        self.handle_record(handle).map(|record| record.rights)
    }

    fn handle_has_rights(&self, handle: u32, required: u32) -> bool {
        self.handle_rights(handle)
            .map(|rights| crate::kernel_objects::rights_contain(rights, required))
            .unwrap_or(false)
    }

    fn resolve_handle(&self, handle: u32, obj_type: ObjectType) -> Option<u32> {
        self.handle_record(handle)
            .filter(|record| record.obj_type == obj_type)
            .map(|record| record.object_handle)
    }

    fn duplicate_handle(&mut self, handle: u32, requested_rights: u32) -> ZxResult<u32> {
        let record = self.handle_record(handle).ok_or(ZxError::ErrBadHandle)?;
        if !crate::kernel_objects::object_logic::duplicate_rights_allowed(
            record.rights,
            requested_rights,
            Rights::Duplicate as u32,
            RIGHT_SAME_RIGHTS,
            crate::kernel_objects::RIGHTS_ALL,
        ) {
            return Err(ZxError::ErrAccessDenied);
        }

        let rights = if requested_rights == RIGHT_SAME_RIGHTS {
            record.rights
        } else {
            requested_rights
        };
        if crate::syscall::uaccess::el0_syscall_active() {
            let pid = linux_process::current_pid().map_err(|_| ZxError::ErrBadHandle)?;
            return self
                .insert_process_alias(
                    pid,
                    record.koid,
                    record.object_handle,
                    record.obj_type,
                    rights,
                    false,
                    record.cap,
                )
                .map_err(namespace_error);
        }
        let new_handle = self.alloc_handle();
        if self.register_handle(
            new_handle,
            record.object_handle,
            record.koid,
            record.obj_type,
            rights,
        ) {
            Ok(new_handle)
        } else {
            Err(ZxError::ErrNoMemory)
        }
    }

    fn replace_handle(&mut self, handle: u32, requested_rights: u32) -> ZxResult<u32> {
        let record = self.handle_record(handle).ok_or(ZxError::ErrBadHandle)?;
        if !crate::kernel_objects::object_logic::replace_rights_allowed(
            record.rights,
            requested_rights,
            RIGHT_SAME_RIGHTS,
            crate::kernel_objects::RIGHTS_ALL,
        ) {
            return Err(ZxError::ErrAccessDenied);
        }

        let rights = if requested_rights == RIGHT_SAME_RIGHTS {
            record.rights
        } else {
            requested_rights
        };
        if crate::syscall::uaccess::el0_syscall_active() {
            let pid = linux_process::current_pid().map_err(|_| ZxError::ErrBadHandle)?;
            let new_handle = self
                .insert_process_alias(
                    pid,
                    record.koid,
                    record.object_handle,
                    record.obj_type,
                    rights,
                    false,
                    record.cap,
                )
                .map_err(namespace_error)?;
            if self.forget_process_handle(pid, handle) {
                return Ok(new_handle);
            }
            let _ = self.forget_process_handle(pid, new_handle);
            return Err(ZxError::ErrBadHandle);
        }
        let new_handle = self.alloc_handle();
        if !self.register_handle(
            new_handle,
            record.object_handle,
            record.koid,
            record.obj_type,
            rights,
        ) {
            return Err(ZxError::ErrNoMemory);
        }
        if self.release_single_handle_record(handle) {
            return Ok(new_handle);
        }
        let _ = self.release_handle(new_handle);
        Err(ZxError::ErrNotFound)
    }

    fn forget_process_handle(&mut self, pid: usize, handle: u32) -> bool {
        let closed = {
            let Some(handles) = self.process_handles_mut(pid) else {
                return false;
            };
            close_slot(handles, handle).is_ok()
        };
        if closed && require_process_handle_image(&self.linux_process_resources).is_err() {
            return false;
        }
        closed
    }

    /// Drop the encoded process slot that `publish_created_handle` installed
    /// for a compatibility object whose fd stores the raw kernel id.
    fn forget_encoded_publish_alias(&mut self, pid: usize, kernel_id: u32) {
        let encoded = crate::kernel_objects::cap::with_cap_arena(|arena| {
            self.process_resources(pid).and_then(|resources| {
                resources
                    .handles
                    .encoded_handle_for_object(kernel_id, process_object_id(arena))
            })
        });
        if let Some(encoded) = encoded {
            if encoded != kernel_id {
                let _ = self.forget_process_handle(pid, encoded);
            }
        }
    }

    fn pid_owning_object(&self, object: u32) -> Option<usize> {
        crate::kernel_objects::cap::with_cap_arena(|arena| {
            self.linux_process_resources.iter().find_map(|resources| {
                resources
                    .handles
                    .find_by_object(object, process_object_id(arena))
                    .map(|_| resources.pid)
            })
        })
    }

    fn move_user_handles(
        &mut self,
        src: usize,
        peer_object: u32,
        handles: &[u32],
    ) -> ZxResult<Vec<u32>> {
        if handles_contain_duplicate(handles) {
            return Err(ZxError::ErrBadHandle);
        }
        for handle in handles {
            let record = self
                .lookup_process_handle(src, *handle)
                .ok_or(ZxError::ErrBadHandle)?;
            if !crate::kernel_objects::rights_contain(record.rights, Rights::Transfer as u32) {
                return Err(ZxError::ErrAccessDenied);
            }
        }
        match self.pid_owning_object(peer_object) {
            Some(dest) if dest == src => self.transfer_within_pid(src, handles),
            Some(dest) => self.transfer_between_pids(src, dest, handles),
            None => {
                let mut out = Vec::new();
                out.try_reserve_exact(handles.len())
                    .map_err(|_| ZxError::ErrNoMemory)?;
                for handle in handles {
                    let record = self
                        .lookup_process_handle(src, *handle)
                        .ok_or(ZxError::ErrBadHandle)?;
                    out.push(record.object);
                }
                for handle in handles {
                    if !self.forget_process_handle(src, *handle) {
                        return Err(ZxError::ErrBadHandle);
                    }
                }
                Ok(out)
            }
        }
    }

    fn transfer_within_pid(&mut self, pid: usize, handles: &[u32]) -> ZxResult<Vec<u32>> {
        let table = self.process_handles_mut(pid).ok_or(ZxError::ErrBadHandle)?;
        let mut caps = Vec::new();
        if caps.try_reserve_exact(handles.len()).is_err() {
            return Err(ZxError::ErrNoMemory);
        }
        for handle in handles {
            let value = table.lookup(*handle).ok_or(ZxError::ErrBadHandle)?;
            caps.push(value.cap);
        }
        let moved = table.transfer_within(handles).map_err(namespace_error)?;
        let renamed = crate::kernel_objects::cap::with_cap_arena(|arena| {
            let snapshot = arena.clone();
            let mut index = 0usize;
            while index < handles.len() {
                if caps[index] != crate::kernel_objects::cap::CAP_NONE
                    && arena
                        .rename_handle(pid as u32, handles[index], moved[index])
                        .is_err()
                {
                    *arena = snapshot;
                    return Err(ZxError::ErrBadState);
                }
                index += 1;
            }
            Ok(())
        });
        renamed?;
        require_process_handle_image(&self.linux_process_resources).map_err(|_| ZxError::ErrBadState)?;
        Ok(moved)
    }

    fn transfer_between_pids(
        &mut self,
        src: usize,
        dest: usize,
        handles: &[u32],
    ) -> ZxResult<Vec<u32>> {
        let src_index = self
            .linux_process_resources
            .iter()
            .position(|resources| resources.pid == src)
            .ok_or(ZxError::ErrBadHandle)?;
        let dest_index = self
            .linux_process_resources
            .iter()
            .position(|resources| resources.pid == dest)
            .ok_or(ZxError::ErrBadHandle)?;
        if src_index == dest_index {
            return self.transfer_within_pid(src, handles);
        }
        let (src_handles, dest_handles) = if src_index < dest_index {
            let (left, right) = self.linux_process_resources.split_at_mut(dest_index);
            (&mut left[src_index].handles, &mut right[0].handles)
        } else {
            let (left, right) = self.linux_process_resources.split_at_mut(src_index);
            (&mut right[0].handles, &mut left[dest_index].handles)
        };
        let mut caps = Vec::new();
        if caps.try_reserve_exact(handles.len()).is_err() {
            return Err(ZxError::ErrNoMemory);
        }
        for handle in handles {
            let value = src_handles
                .lookup(*handle)
                .ok_or(ZxError::ErrBadHandle)?;
            caps.push(value.cap);
        }
        let preview = dest_handles
            .preview_insert_handles(handles.len())
            .map_err(namespace_error)?;
        crate::kernel_objects::cap::with_cap_arena(|arena| {
            let snapshot = arena.clone();
            let mut index = 0usize;
            while index < caps.len() {
                if caps[index] != crate::kernel_objects::cap::CAP_NONE
                    && arena
                        .retarget(caps[index], dest as u32, preview[index])
                        .is_err()
                {
                    *arena = snapshot.clone();
                    return Err(ZxError::ErrBadState);
                }
                index += 1;
            }
            match src_handles.transfer_to(dest_handles, handles) {
                Ok(transferred) if transferred == preview => Ok(transferred),
                Ok(_) => {
                    *arena = snapshot;
                    Err(ZxError::ErrBadState)
                }
                Err(error) => {
                    *arena = snapshot;
                    Err(namespace_error(error))
                }
            }
        })?;
        require_process_handle_image(&self.linux_process_resources).map_err(|_| ZxError::ErrBadState)?;
        Ok(preview)
    }

    fn stats(&self) -> MemorySyscallStats {
        let linux = linux_process_memory::current_stats();
        MemorySyscallStats {
            linux_mapping_count: linux.as_ref().map(|stats| stats.mapping_count).unwrap_or(0),
            linux_mapped_bytes: linux.as_ref().map(|stats| stats.mapped_bytes).unwrap_or(0),
            linux_committed_pages: linux
                .as_ref()
                .map(|stats| stats.committed_pages)
                .unwrap_or(0),
            brk_start: linux
                .as_ref()
                .map(|stats| stats.brk_start)
                .unwrap_or(linux_process_memory::LINUX_BRK_BASE),
            brk_current: linux
                .as_ref()
                .map(|stats| stats.brk_current)
                .unwrap_or(linux_process_memory::LINUX_BRK_BASE),
            brk_limit: linux
                .as_ref()
                .map(|stats| stats.brk_limit)
                .unwrap_or(linux_process_memory::LINUX_BRK_LIMIT),
            brk_committed_pages: linux
                .as_ref()
                .map(|stats| stats.brk_committed_pages)
                .unwrap_or(0),
            zircon_vmo_count: self.vmos.len(),
            zircon_vmo_bytes: self.vmos.iter().map(|record| record.vmo.len()).sum(),
            zircon_vmo_committed_pages: self
                .vmos
                .iter()
                .map(|record| record.vmo.committed_pages())
                .sum(),
            zircon_vmar_count: self.vmars.len(),
            zircon_mapping_count: self
                .vmars
                .iter()
                .map(|record| {
                    record
                        .vmar
                        .mappings
                        .iter()
                        .filter(|mapping| {
                            self.resolve_handle(mapping.vmo_handle.0, ObjectType::Vmo)
                                .is_some()
                        })
                        .count()
                })
                .sum(),
            zircon_root_vmar_handle: self.root_vmar_handle,
        }
    }

    fn memory_map_snapshot(&self) -> MemoryMapSnapshot {
        let linux_mappings = linux_process_memory::current_snapshots()
            .into_iter()
            .map(|mapping| LinuxMappingSnapshot {
                addr: mapping.addr,
                len: mapping.len,
                prot: mapping.prot,
                flags: mapping.flags,
                committed_pages: mapping.pfns.len(),
                first_pfn: mapping.pfns.first().copied(),
                last_pfn: mapping.pfns.last().copied(),
                shared: mapping.flags & MmapFlags::SHARED.bits() != 0,
                private: mapping.flags & MmapFlags::PRIVATE.bits() != 0,
                dirty_pages: 0,
                dirty_tracked: false,
                source: match mapping.source {
                    linux_process_memory::LinuxMappingSource::Anonymous => {
                        LinuxMappingSourceSnapshot::Anonymous
                    }
                    linux_process_memory::LinuxMappingSource::File {
                        fd,
                        offset,
                        path,
                        object_id: _,
                        backing_len,
                    } => LinuxMappingSourceSnapshot::File {
                        fd,
                        offset,
                        path,
                        backing_len,
                    },
                    linux_process_memory::LinuxMappingSource::SharedMemory { id } => {
                        LinuxMappingSourceSnapshot::SharedMemory { id }
                    }
                },
            })
            .collect();
        let shared_memory = self
            .linux_shared_memory
            .iter()
            .map(|record| {
                let attachments: Vec<SharedMemoryAttachmentSnapshot> =
                    linux_process_memory::current_shared_attachments()
                        .into_iter()
                        .filter_map(|attachment| {
                            (attachment.object_id == record.id).then_some(
                                SharedMemoryAttachmentSnapshot {
                                    addr: attachment.addr,
                                    len: attachment.len,
                                },
                            )
                        })
                        .collect();
                SharedMemorySnapshot {
                    id: record.id,
                    size: record.size,
                    attach_count: attachments.len(),
                    mapped_bytes: attachments.iter().map(|attachment| attachment.len).sum(),
                    attachments,
                }
            })
            .collect();
        let vmos = self
            .vmos
            .iter()
            .map(|record| VmoSnapshot {
                handle: record.handle,
                size: record.vmo.len(),
                page_count: record.vmo.page_count,
                committed_pages: record.vmo.committed_pages(),
                vmo_type: record.vmo.get_type(),
                resizable: record.vmo.is_resizable(),
            })
            .collect();
        let vmars = self
            .vmars
            .iter()
            .map(|record| VmarSnapshot {
                handle: record.handle,
                base_addr: record.vmar.base_addr,
                size: record.vmar.size,
                mapping_count: record
                    .vmar
                    .mappings
                    .iter()
                    .filter(|mapping| {
                        self.resolve_handle(mapping.vmo_handle.0, ObjectType::Vmo)
                            .is_some()
                    })
                    .count(),
                child_count: record.vmar.children.len(),
                parent_idx: record.vmar.parent_idx,
            })
            .collect();
        let mut vmar_mappings = Vec::new();
        for record in &self.vmars {
            for mapping in &record.vmar.mappings {
                let Some(vmo_handle) = self.resolve_handle(mapping.vmo_handle.0, ObjectType::Vmo)
                else {
                    continue;
                };
                let vmo_committed_pages = self
                    .vmos
                    .iter()
                    .find(|vmo| vmo.handle == vmo_handle)
                    .map(|vmo| vmo.vmo.committed_pages())
                    .unwrap_or(0);
                vmar_mappings.push(VmarMappingSnapshot {
                    vmar_handle: record.handle,
                    vaddr: mapping.vaddr,
                    size: mapping.size,
                    vmo_handle,
                    vmo_offset: mapping.vmo_offset,
                    mmu_flags: mapping.mmu_flags.bits(),
                    valid: mapping.valid,
                    vmo_committed_pages,
                });
            }
        }
        MemoryMapSnapshot {
            stats: self.stats(),
            linux_mappings,
            shared_memory,
            vmos,
            vmars,
            vmar_mappings,
        }
    }

    fn register_shared_memory(&mut self, handle: u32, size: usize) -> Option<u32> {
        let id = self.next_shared_memory_id;
        if id == 0 || id > i32::MAX as u32 {
            return None;
        }
        self.next_shared_memory_id = id.checked_add(1)?;
        self.linux_shared_memory.push(LinuxSharedMemoryRecord {
            id,
            handle,
            size,
            named: true,
            references: 1,
        });
        Some(id)
    }

    fn shared_memory_handle(&self, id: u32) -> Option<u32> {
        self.linux_shared_memory
            .iter()
            .find(|record| record.id == id && record.named)
            .map(|record| record.handle)
    }

    fn acquire_shared_memory_reference(&mut self, id: u32) -> bool {
        let Some(record) = self
            .linux_shared_memory
            .iter_mut()
            .find(|record| record.id == id)
        else {
            return false;
        };
        let Some(references) = record.references.checked_add(1) else {
            return false;
        };
        record.references = references;
        true
    }

    fn release_shared_memory_reference(&mut self, id: u32) -> Option<u32> {
        let index = self
            .linux_shared_memory
            .iter()
            .position(|record| record.id == id)?;
        let record = &mut self.linux_shared_memory[index];
        record.references = record.references.checked_sub(1)?;
        if record.references != 0 {
            return None;
        }
        Some(self.linux_shared_memory.swap_remove(index).handle)
    }

    fn remove_shared_memory_name(&mut self, id: u32) -> bool {
        let Some(record) = self
            .linux_shared_memory
            .iter_mut()
            .find(|record| record.id == id && record.named)
        else {
            return false;
        };
        record.named = false;
        true
    }

    fn remove_shared_memory_by_handle(&mut self, handle: u32) {
        self.linux_shared_memory
            .retain(|record| record.handle != handle);
    }

    fn get_vmo(&self, handle: u32) -> Option<&Vmo> {
        let handle = self.resolve_handle(handle, ObjectType::Vmo)?;
        self.vmos
            .iter()
            .find(|record| record.handle == handle)
            .map(|record| &record.vmo)
    }

    fn get_vmo_mut(&mut self, handle: u32) -> Option<&mut Vmo> {
        let handle = self.resolve_handle(handle, ObjectType::Vmo)?;
        self.vmos
            .iter_mut()
            .find(|record| record.handle == handle)
            .map(|record| &mut record.vmo)
    }

    fn get_vmar(&self, handle: u32) -> Option<&Vmar> {
        let handle = self.resolve_handle(handle, ObjectType::Vmar)?;
        self.vmars
            .iter()
            .find(|record| record.handle == handle)
            .map(|record| &record.vmar)
    }

    fn get_vmar_mut(&mut self, handle: u32) -> Option<&mut Vmar> {
        let handle = self.resolve_handle(handle, ObjectType::Vmar)?;
        self.vmars
            .iter_mut()
            .find(|record| record.handle == handle)
            .map(|record| &mut record.vmar)
    }

    fn get_process_mut(&mut self, handle: u32) -> Option<&mut ProcessRecord> {
        let handle = self.resolve_handle(handle, ObjectType::Process)?;
        self.processes
            .iter_mut()
            .find(|record| record.handle == handle)
    }

    fn get_process_by_object(&self, object_handle: u32) -> Option<&ProcessRecord> {
        self.processes
            .iter()
            .find(|record| record.handle == object_handle)
    }

    fn get_job(&self, handle: u32) -> Option<&JobRecord> {
        let handle = self.resolve_handle(handle, ObjectType::Job)?;
        self.jobs.iter().find(|record| record.handle == handle)
    }

    fn get_job_mut(&mut self, handle: u32) -> Option<&mut JobRecord> {
        let handle = self.resolve_handle(handle, ObjectType::Job)?;
        self.jobs.iter_mut().find(|record| record.handle == handle)
    }

    fn get_thread_mut(&mut self, handle: u32) -> Option<&mut ThreadRecord> {
        let handle = self.resolve_handle(handle, ObjectType::Thread)?;
        self.threads
            .iter_mut()
            .find(|record| record.handle == handle)
    }

    fn task_handle_known(&self, handle: u32) -> bool {
        if !self.live_handle_known(handle) {
            return false;
        }
        matches!(
            self.handle_object_type(handle),
            Some(ObjectType::Job | ObjectType::Process | ObjectType::Thread)
        )
    }

    fn handle_known(&self, handle: u32) -> bool {
        self.handle_record(handle).is_some()
    }

    fn live_handle_known(&self, handle: u32) -> bool {
        let Some(record) = self.handle_record(handle) else {
            return false;
        };
        match record.obj_type {
            ObjectType::Vmo => self
                .vmos
                .iter()
                .any(|object| object.handle == record.object_handle),
            ObjectType::Vmar => self
                .vmars
                .iter()
                .any(|object| object.handle == record.object_handle),
            ObjectType::Job => self
                .jobs
                .iter()
                .any(|object| object.handle == record.object_handle),
            ObjectType::Process => self
                .processes
                .iter()
                .any(|object| object.handle == record.object_handle),
            ObjectType::Thread => self
                .threads
                .iter()
                .any(|object| object.handle == record.object_handle),
            _ => true,
        }
    }

    fn process_handle_known(&self, handle: u32) -> bool {
        let Some(object_handle) = self.resolve_handle(handle, ObjectType::Process) else {
            return false;
        };
        self.processes
            .iter()
            .any(|record| record.handle == object_handle)
    }

    fn signal_key(&self, handle: u32) -> u32 {
        self.handle_record(handle)
            .map(|record| record.object_handle)
            .unwrap_or(handle)
    }

    fn get_signal_value(&self, handle: u32) -> u32 {
        let handle = self.signal_key(handle);
        self.signals
            .iter()
            .find(|record| record.handle == handle)
            .map(|record| record.signals)
            .unwrap_or(0)
    }

    fn get_property_value(&self, handle: u32) -> u64 {
        let handle = self.signal_key(handle);
        self.signals
            .iter()
            .find(|record| record.handle == handle)
            .map(|record| record.property_value)
            .unwrap_or(0)
    }

    fn set_property_value(&mut self, handle: u32, value: u64) {
        let handle = self.signal_key(handle);
        if let Some(record) = self
            .signals
            .iter_mut()
            .find(|record| record.handle == handle)
        {
            record.property_value = value;
        } else {
            self.signals.push(SignalRecord {
                handle,
                signals: 0,
                property_value: value,
            });
        }
    }

    fn update_signal_value(&mut self, handle: u32, clear_mask: u32, set_mask: u32) -> u32 {
        let handle = self.signal_key(handle);
        if let Some(record) = self
            .signals
            .iter_mut()
            .find(|record| record.handle == handle)
        {
            record.signals = syscall_logic::signal_update(record.signals, clear_mask, set_mask);
            record.signals
        } else {
            let signals = syscall_logic::signal_update(0, clear_mask, set_mask);
            self.signals.push(SignalRecord {
                handle,
                signals,
                property_value: 0,
            });
            signals
        }
    }

    fn remove_vmo(&mut self, handle: u32) -> bool {
        let Some(record) = self.handle_record(handle) else {
            return false;
        };
        if record.obj_type != ObjectType::Vmo {
            return false;
        }

        let object_handle = record.object_handle;
        let shared = self.object_reference_count(object_handle) > 1;
        self.forget_user_handle(handle);
        self.signals.retain(|signal| signal.handle != handle);
        if shared {
            return true;
        }

        if let Some(index) = self
            .vmos
            .iter()
            .position(|record| record.handle == object_handle)
        {
            let mut record = self.vmos.swap_remove(index);
            record.vmo.release_pages();
            if record.accounted_bytes != 0 && record.accounted_pid != 0 {
                crate::kernel_lowlevel::kernel_budget::forget_process(
                    record.accounted_pid,
                    record.accounted_bytes,
                );
            }
            true
        } else {
            false
        }
    }

    fn destroy_vmar_recursive(&mut self, handle: u32) -> bool {
        let Some(index) = self.vmars.iter().position(|record| record.handle == handle) else {
            return false;
        };

        let child_handles = self.vmars[index].vmar.children.clone();
        for child_handle in child_handles {
            self.destroy_vmar_recursive(child_handle as u32);
        }

        if handle == self.root_vmar_handle {
            self.vmars[index].vmar.destroy().ok();
            self.signals.retain(|signal| signal.handle != handle);
            self.ensure_root_vmar_handle();
            return true;
        }

        let parent_handle = self.vmars[index]
            .vmar
            .parent_idx
            .map(|parent| parent as u32);
        let child_base = self.vmars[index].vmar.base_addr;
        let child_size = self.vmars[index].vmar.size;
        let mut record = self.vmars.swap_remove(index);
        record.vmar.destroy().ok();
        self.handles.retain(|entry| entry.object_handle != handle);
        self.drop_object_aliases(handle);
        self.signals.retain(|signal| signal.handle != handle);

        if let Some(parent_handle) = parent_handle {
            if let Some(parent) = self.get_vmar_mut(parent_handle) {
                parent.children.retain(|child| *child != handle as usize);
                parent.unmap(child_base, roundup_pages(child_size)).ok();
            }
        }

        true
    }

    fn remove_vmar(&mut self, handle: u32) -> bool {
        let Some(record) = self.handle_record(handle) else {
            return false;
        };
        if record.obj_type != ObjectType::Vmar {
            return false;
        }

        let object_handle = record.object_handle;
        if object_handle == self.root_vmar_handle {
            if handle != self.root_vmar_handle {
                let _ = self.release_single_handle_record(handle);
            }
            self.ensure_root_vmar_handle();
            return true;
        }
        let shared = self.object_reference_count(object_handle) > 1;
        self.forget_user_handle(handle);
        self.signals.retain(|signal| signal.handle != handle);
        if shared {
            return true;
        }

        self.destroy_vmar_recursive(object_handle)
    }

    fn remove_job(&mut self, handle: u32) -> bool {
        let Some(record) = self.handle_record(handle) else {
            return false;
        };
        if record.obj_type != ObjectType::Job {
            return false;
        }

        let object_handle = record.object_handle;
        let shared = self.object_reference_count(object_handle) > 1;
        self.forget_user_handle(handle);
        self.signals.retain(|signal| signal.handle != handle);
        if shared {
            return true;
        }

        if let Some(index) = self
            .jobs
            .iter()
            .position(|record| record.handle == object_handle)
        {
            let parent = self.jobs[index].parent;
            self.jobs.swap_remove(index);
            if let Some(parent) = parent {
                if let Some(parent_job) =
                    self.jobs.iter_mut().find(|record| record.handle == parent)
                {
                    parent_job.remove_child();
                }
            }
            true
        } else {
            false
        }
    }

    fn remove_process(&mut self, handle: u32) -> bool {
        let Some(record) = self.handle_record(handle) else {
            return false;
        };
        if record.obj_type != ObjectType::Process {
            return false;
        }

        let object_handle = record.object_handle;
        let shared = self.object_reference_count(object_handle) > 1;
        self.forget_user_handle(handle);
        self.signals.retain(|signal| signal.handle != handle);
        if shared {
            return true;
        }

        if let Some(index) = self
            .processes
            .iter()
            .position(|record| record.handle == object_handle)
        {
            let record = self.processes.swap_remove(index);
            if record.pid != 0 {
                let _ = process_manager().terminate_process(record.pid);
            }
            if let Some(job) = self
                .jobs
                .iter_mut()
                .find(|job| job.handle == record.job_handle)
            {
                job.remove_child();
            }
            let root_vmar_handle = self
                .handles
                .iter()
                .find(|entry| {
                    entry.obj_type == ObjectType::Vmar
                        && entry.object_handle == record.root_vmar_handle
                })
                .map(|entry| entry.handle);
            if let Some(root_vmar_handle) = root_vmar_handle {
                let _ = self.remove_vmar(root_vmar_handle);
            }
            true
        } else {
            false
        }
    }

    fn remove_thread(&mut self, handle: u32) -> bool {
        let Some(record) = self.handle_record(handle) else {
            return false;
        };
        if record.obj_type != ObjectType::Thread {
            return false;
        }

        let object_handle = record.object_handle;
        let shared = self.object_reference_count(object_handle) > 1;
        self.forget_user_handle(handle);
        self.signals.retain(|signal| signal.handle != handle);
        if shared {
            return true;
        }

        if let Some(index) = self
            .threads
            .iter()
            .position(|record| record.handle == object_handle)
        {
            self.threads.swap_remove(index);
            true
        } else {
            false
        }
    }

    fn release_handle(&mut self, handle: u32) -> bool {
        self.remove_vmo(handle)
            || self.remove_vmar(handle)
            || self.remove_job(handle)
            || self.remove_process(handle)
            || self.remove_thread(handle)
    }

    fn release_compat_handle(&mut self, handle: u32) {
        self.remove_shared_memory_by_handle(handle);
    }

    fn process_resources_mut(&mut self, pid: usize) -> &mut LinuxProcessResources {
        if let Some(index) = self
            .linux_process_resources
            .iter()
            .position(|resources| resources.pid == pid)
        {
            return &mut self.linux_process_resources[index];
        }
        self.linux_process_resources
            .push(LinuxProcessResources::new(pid));
        self.linux_process_resources.last_mut().unwrap()
    }

    fn process_resources_mut_if_exists(
        &mut self,
        pid: usize,
    ) -> Option<&mut LinuxProcessResources> {
        let index = self
            .linux_process_resources
            .iter()
            .position(|resources| resources.pid == pid)?;
        Some(&mut self.linux_process_resources[index])
    }

    fn process_resources(&self, pid: usize) -> Option<&LinuxProcessResources> {
        self.linux_process_resources
            .iter()
            .find(|resources| resources.pid == pid)
    }

    fn open_description(&self, id: u32) -> Option<&LinuxOpenDescription> {
        let index = *self.linux_open_description_indices.get(id as usize)?;
        let description = self.linux_open_descriptions.get(index)?;
        (description.id == id).then_some(description)
    }

    fn open_description_mut(&mut self, id: u32) -> Option<&mut LinuxOpenDescription> {
        let index = *self.linux_open_description_indices.get(id as usize)?;
        let description = self.linux_open_descriptions.get_mut(index)?;
        (description.id == id).then_some(description)
    }

    fn create_open_description(
        &mut self,
        handle: u32,
        object_type: ObjectType,
        status_flags: usize,
    ) -> Option<u32> {
        let id = self.next_open_description_id;
        let index_len = (id as usize).checked_add(1)?;
        if self.linux_open_descriptions.try_reserve(1).is_err() {
            return None;
        }
        if self.linux_open_description_indices.len() < index_len
            && self
                .linux_open_description_indices
                .try_reserve(index_len - self.linux_open_description_indices.len())
                .is_err()
        {
            return None;
        }
        self.next_open_description_id = id.checked_add(1).unwrap_or(1);
        let index = self.linux_open_descriptions.len();
        self.linux_open_descriptions.push(LinuxOpenDescription {
            id,
            handle,
            object_type,
            status_flags,
            offset: 0,
            references: 0,
        });
        if self.linux_open_description_indices.len() < index_len {
            self.linux_open_description_indices
                .resize(index_len, usize::MAX);
        }
        self.linux_open_description_indices[id as usize] = index;
        Some(id)
    }

    fn acquire_open_description(&mut self, id: u32) -> bool {
        let Some(description) = self.open_description_mut(id) else {
            return false;
        };
        let Some(references) = description.references.checked_add(1) else {
            return false;
        };
        description.references = references;
        true
    }

    fn release_open_description(&mut self, id: u32) -> Option<LinuxOpenDescription> {
        let index = *self.linux_open_description_indices.get(id as usize)?;
        if self
            .linux_open_descriptions
            .get(index)
            .is_none_or(|description| description.id != id)
        {
            return None;
        }
        let references = self.linux_open_descriptions[index]
            .references
            .checked_sub(1)?;
        self.linux_open_descriptions[index].references = references;
        if references != 0 {
            return None;
        }
        self.linux_open_description_indices[id as usize] = usize::MAX;
        let removed = self.linux_open_descriptions.swap_remove(index);
        if let Some(moved) = self.linux_open_descriptions.get(index) {
            self.linux_open_description_indices[moved.id as usize] = index;
        }
        Some(removed)
    }

    fn alloc_fd(&mut self, handle: u32, readable: bool, writable: bool) -> Result<usize, SysError> {
        let status_flags = match (readable, writable) {
            (true, true) => LINUX_O_RDWR,
            (false, true) => LINUX_O_WRONLY,
            _ => LINUX_O_RDONLY,
        };
        self.alloc_fd_with_flags(handle, status_flags, false)
    }

    fn alloc_fd_with_flags(
        &mut self,
        handle: u32,
        status_flags: usize,
        close_on_exec: bool,
    ) -> Result<usize, SysError> {
        let description_id = self
            .linux_open_descriptions
            .iter()
            .find(|description| description.handle == handle)
            .map(|description| description.id);
        let description_id = match description_id {
            Some(id) => id,
            None => {
                let object_type = compat::table()
                    .object_type(HandleValue(handle))
                    .unwrap_or(ObjectType::LinuxFile);
                self.create_open_description(handle, object_type, status_flags)
                    .ok_or(SysError::ENOMEM)?
            }
        };
        self.alloc_fd_for_description(description_id, status_flags, close_on_exec)
    }

    fn alloc_fd_for_description(
        &mut self,
        description_id: u32,
        _status_flags: usize,
        close_on_exec: bool,
    ) -> Result<usize, SysError> {
        let pid = linux_resource_pid()?;
        let open = self
            .process_resources(pid)
            .map(|resources| resources.descriptors.len())
            .unwrap_or(0);
        if !fd_slot_available(open, LINUX_MAX_PROCESS_FDS, false) {
            return Err(SysError::EMFILE);
        }
        let mut fd = self
            .process_resources(pid)
            .map(|resources| resources.next_fd.max(COMPAT_FD_START))
            .unwrap_or(COMPAT_FD_START);
        while self
            .process_resources(pid)
            .is_some_and(|resources| resources.descriptors.iter().any(|entry| entry.fd == fd))
        {
            fd = fd.saturating_add(1);
        }
        if !self.acquire_open_description(description_id) {
            return Err(SysError::EBADF);
        }
        let resources = self.process_resources_mut(pid);
        if resources.descriptors.try_reserve(1).is_err() {
            let _ = self.release_open_description(description_id);
            return Err(SysError::ENOMEM);
        }
        resources.next_fd = fd.saturating_add(1);
        resources.fd_hint_needs_scan = false;
        resources.descriptors.push(LinuxDescriptorEntry {
            fd,
            description_id,
            close_on_exec,
        });
        if pid != linux_process::LINUX_KERNEL_PRIVATE_PID {
            if let Some(description) = self.open_description(description_id).copied() {
                let rights = default_rights_for_object(description.object_type);
                if self
                    .adopt_process_object(
                        pid,
                        description.handle,
                        description.object_type,
                        rights,
                        false,
                    )
                    .is_err()
                {
                    let _ = self.remove_fd_entry(fd);
                    let _ = self.release_open_description(description_id);
                    return Err(SysError::EMFILE);
                }
            }
        }
        Ok(fd)
    }

    fn update_fd_access(&mut self, fd: usize, readable: bool, writable: bool) -> bool {
        let Some(record) = self.get_fd(fd) else {
            return false;
        };
        let access = match (readable, writable) {
            (true, true) => LINUX_O_RDWR,
            (false, true) => LINUX_O_WRONLY,
            _ => LINUX_O_RDONLY,
        };
        let Some(description) = self.open_description_mut(record.description_id) else {
            return false;
        };
        description.status_flags = (description.status_flags & !LINUX_O_ACCMODE) | access;
        true
    }

    fn alloc_fd_from(
        &mut self,
        min_fd: usize,
        handle: u32,
        readable: bool,
        writable: bool,
    ) -> Result<usize, SysError> {
        let pid = linux_resource_pid()?;
        let open = self
            .process_resources(pid)
            .map(|resources| resources.descriptors.len())
            .unwrap_or(0);
        if !fd_slot_available(open, LINUX_MAX_PROCESS_FDS, false) {
            return Err(SysError::EMFILE);
        }
        let mut fd = self
            .process_resources(pid)
            .map(|resources| resources.next_fd.max(min_fd).max(COMPAT_FD_START))
            .unwrap_or(min_fd.max(COMPAT_FD_START));
        while self
            .process_resources(pid)
            .is_some_and(|resources| resources.descriptors.iter().any(|entry| entry.fd == fd))
        {
            fd = fd.saturating_add(1);
        }
        let Some(description_id) = self
            .linux_open_descriptions
            .iter()
            .find(|description| description.handle == handle)
            .map(|description| description.id)
        else {
            return self.alloc_fd(handle, readable, writable);
        };
        if !self.acquire_open_description(description_id) {
            return Err(SysError::EBADF);
        }
        let resources = self.process_resources_mut(pid);
        if resources.descriptors.try_reserve(1).is_err() {
            let _ = self.release_open_description(description_id);
            return Err(SysError::ENOMEM);
        }
        resources.next_fd = fd.saturating_add(1);
        resources.fd_hint_needs_scan = false;
        resources.descriptors.push(LinuxDescriptorEntry {
            fd,
            description_id,
            close_on_exec: false,
        });
        Ok(fd)
    }

    fn install_fd(&mut self, fd: usize, description_id: u32, close_on_exec: bool) -> bool {
        let Ok(pid) = linux_resource_pid() else {
            return false;
        };
        let replacing = self
            .process_resources(pid)
            .is_some_and(|resources| resources.descriptors.iter().any(|entry| entry.fd == fd));
        let open = self
            .process_resources(pid)
            .map(|resources| resources.descriptors.len())
            .unwrap_or(0);
        if !fd_slot_available(open, LINUX_MAX_PROCESS_FDS, replacing) {
            return false;
        }
        if !self.acquire_open_description(description_id) {
            return false;
        }
        let resources = self.process_resources_mut(pid);
        if resources.descriptors.try_reserve(1).is_err() {
            let _ = self.release_open_description(description_id);
            return false;
        }
        if fd <= resources.next_fd {
            resources.fd_hint_needs_scan = true;
        }
        resources.descriptors.push(LinuxDescriptorEntry {
            fd,
            description_id,
            close_on_exec,
        });
        true
    }

    fn get_fd(&self, fd: usize) -> Option<LinuxFdRecord> {
        let entry = self
            .process_resources(linux_resource_pid().ok()?)?
            .descriptors
            .iter()
            .find(|entry| entry.fd == fd)?;
        let description = self.open_description(entry.description_id)?;
        let access = description.status_flags & LINUX_O_ACCMODE;
        Some(LinuxFdRecord {
            fd,
            description_id: description.id,
            handle: description.handle,
            object_type: description.object_type,
            status_flags: description.status_flags,
            offset: description.offset,
            close_on_exec: entry.close_on_exec,
            readable: access != LINUX_O_WRONLY,
            writable: access != LINUX_O_RDONLY,
        })
    }

    fn close_on_exec_fds(&self, pid: usize) -> Vec<usize> {
        self.process_resources(pid)
            .map(|resources| {
                resources
                    .descriptors
                    .iter()
                    .filter(|entry| entry.close_on_exec)
                    .map(|entry| entry.fd)
                    .collect()
            })
            .unwrap_or_default()
    }

    fn remove_fd_entry(&mut self, fd: usize) -> Option<LinuxDescriptorEntry> {
        let resources = self.process_resources_mut(linux_resource_pid().ok()?);
        let index = resources
            .descriptors
            .iter()
            .position(|entry| entry.fd == fd)?;
        let entry = resources.descriptors.swap_remove(index);
        resources.next_fd = resources.next_fd.min(entry.fd);
        resources.fd_hint_needs_scan = true;
        Some(entry)
    }

    fn close_fd(&mut self, fd: usize) -> Option<u32> {
        let entry = self.remove_fd_entry(fd)?;
        self.release_open_description(entry.description_id)
            .map(|description| description.handle)
    }

    fn handle_has_fd(&self, handle: u32) -> bool {
        self.linux_open_descriptions
            .iter()
            .any(|description| description.handle == handle && description.references != 0)
    }

    fn set_fd_close_on_exec(&mut self, fd: usize, close_on_exec: bool) -> bool {
        let Ok(pid) = linux_resource_pid() else {
            return false;
        };
        let resources = self.process_resources_mut(pid);
        let Some(entry) = resources
            .descriptors
            .iter_mut()
            .find(|entry| entry.fd == fd)
        else {
            return false;
        };
        entry.close_on_exec = close_on_exec;
        true
    }

    fn set_description_status_flags(&mut self, id: u32, flags: usize) -> bool {
        let Some(description) = self.open_description_mut(id) else {
            return false;
        };
        description.status_flags = (description.status_flags & !LINUX_FCNTL_STATUS_ALLOWED_FLAGS)
            | (flags & LINUX_FCNTL_STATUS_ALLOWED_FLAGS);
        true
    }

    fn set_description_offset(&mut self, id: u32, offset: usize) -> bool {
        let Some(description) = self.open_description_mut(id) else {
            return false;
        };
        description.offset = offset;
        true
    }

    fn register_process_object(&mut self, handle: u32, object_type: ObjectType) -> Option<u32> {
        let description_id = self.create_open_description(handle, object_type, 0)?;
        if !self.acquire_open_description(description_id) {
            return None;
        }
        let Some(pid) = linux_resource_pid().ok() else {
            let _ = self.release_open_description(description_id);
            return None;
        };
        let resources = self.process_resources_mut(pid);
        if resources.objects.try_reserve(1).is_err() {
            let _ = self.release_open_description(description_id);
            return None;
        }
        resources.objects.push(description_id);
        Some(description_id)
    }

    fn clone_linux_process_state(
        &self,
        parent_pid: usize,
        namespace_flags: usize,
    ) -> Result<LinuxProcessForkState, SysError> {
        if let Some(parent) = self.process_resources(parent_pid) {
            let mut handles = parent.handles.try_clone().map_err(|_| SysError::ENOMEM)?;
            let shadow = crate::kernel_objects::cap::cap_alloc_fork_pid();
            let child_caps = match crate::kernel_objects::cap::cap_shadow_fork_caps(
                parent_pid as u32,
                shadow,
            ) {
                Ok(caps) => caps,
                Err(()) => return Err(SysError::ENOMEM),
            };
            if !assign_forked_caps(&mut handles, &child_caps) {
                if crate::kernel_objects::cap::cap_release_pid(shadow).is_err() {
                    crate::kernel_objects::cap::note_cap_release_fault();
                }
                return Err(SysError::ENOMEM);
            }
            let mut image = process_cap_image(&self.linux_process_resources);
            let mut cap_at = 0usize;
            while cap_at < child_caps.len() {
                if image.try_reserve(1).is_err() {
                    return Err(SysError::ENOMEM);
                }
                image.push(crate::kernel_objects::cap::ProcessCapRef {
                    pid: shadow,
                    handle: child_caps[cap_at].0,
                    cap: child_caps[cap_at].1,
                });
                cap_at += 1;
            }
            if crate::kernel_objects::cap::cap_require_handle_image(&image).is_err() {
                if crate::kernel_objects::cap::cap_release_pid(shadow).is_err() {
                    crate::kernel_objects::cap::note_cap_release_fault();
                }
                return Err(SysError::ENOMEM);
            }
            return Ok(LinuxProcessForkState {
                credentials: parent.credentials.fork_child(),
                umask: parent.umask,
                cwd: try_clone_linux_fork_path(&parent.cwd).map_err(|_| SysError::ENOMEM)?,
                root: try_clone_linux_fork_path(&parent.root).map_err(|_| SysError::ENOMEM)?,
                container: parent.container.try_fork(namespace_flags)?,
                scheduler_policy: parent.scheduler_policy,
                scheduler_priority: parent.scheduler_priority,
                rlimit_memlock: parent.rlimit_memlock,
                handles,
                cap_shadow_pid: Some(shadow),
            });
        }
        Ok(LinuxProcessForkState {
            credentials: LinuxCredentialsCore::default(),
            umask: 0o022,
            cwd: try_clone_linux_fork_path("/").map_err(|_| SysError::ENOMEM)?,
            root: try_clone_linux_fork_path("/").map_err(|_| SysError::ENOMEM)?,
            container: LinuxProcessContainerState::new().try_fork(namespace_flags)?,
            scheduler_policy: 0,
            scheduler_priority: 0,
            rlimit_memlock: LINUX_RLIMIT64_UNLIMITED,
            handles: HandleNamespace::new(PROCESS_HANDLE_SLOTS),
            cap_shadow_pid: None,
        })
    }

    fn reserve_process_resources(
        &mut self,
        parent_pid: usize,
        namespace_flags: usize,
    ) -> Option<(Vec<LinuxDescriptorEntry>, Vec<u32>, LinuxProcessForkState)> {
        let mut parent_descriptors = Vec::new();
        let mut parent_objects = Vec::new();
        let mut process_state = match self.clone_linux_process_state(parent_pid, namespace_flags) {
            Ok(state) => state,
            Err(_) => return None,
        };
        if self.linux_process_resources.try_reserve(1).is_err() {
            return None;
        }
        if let Some(parent) = self.process_resources(parent_pid) {
            if parent_descriptors
                .try_reserve_exact(parent.descriptors.len())
                .is_err()
            {
                return None;
            }
            parent_descriptors.extend_from_slice(&parent.descriptors);
            if parent_objects
                .try_reserve_exact(parent.objects.len())
                .is_err()
            {
                return None;
            }
            parent_objects.extend_from_slice(&parent.objects);
        }
        let mut descriptors = Vec::new();
        if descriptors
            .try_reserve_exact(parent_descriptors.len())
            .is_err()
        {
            return None;
        }
        let mut objects = Vec::new();
        if objects.try_reserve_exact(parent_objects.len()).is_err() {
            return None;
        }
        for entry in parent_descriptors {
            if !self.acquire_open_description(entry.description_id) {
                self.release_reserved_fork_resources(&descriptors, &objects);
                return None;
            }
            descriptors.push(entry);
            if linux_process::fork_failpoint(
                linux_process_memory::LinuxForkFailurePoint::DescriptorReference,
            ) {
                self.release_reserved_fork_resources(&descriptors, &objects);
                return None;
            }
        }
        for description_id in parent_objects {
            if !self.acquire_open_description(description_id) {
                self.release_reserved_fork_resources(&descriptors, &objects);
                return None;
            }
            if linux_process::fork_failpoint(
                linux_process_memory::LinuxForkFailurePoint::DescriptorReference,
            ) {
                let _ = self.release_open_description(description_id);
                self.release_reserved_fork_resources(&descriptors, &objects);
                return None;
            }
            let Some(description) = self.open_description(description_id).copied() else {
                self.release_reserved_fork_resources(&descriptors, &objects);
                return None;
            };
            if description.object_type == ObjectType::SharedMemory {
                let Some(id) = self
                    .linux_shared_memory
                    .iter()
                    .find(|record| record.handle == description.handle)
                    .map(|record| record.id)
                else {
                    let _ = self.release_open_description(description_id);
                    self.release_reserved_fork_resources(&descriptors, &objects);
                    return None;
                };
                if !self.acquire_shared_memory_reference(id) {
                    let _ = self.release_open_description(description_id);
                    self.release_reserved_fork_resources(&descriptors, &objects);
                    return None;
                }
                if linux_process::fork_failpoint(
                    linux_process_memory::LinuxForkFailurePoint::SharedReference,
                ) {
                    let _ = self.release_shared_memory_reference(id);
                    let _ = self.release_open_description(description_id);
                    self.release_reserved_fork_resources(&descriptors, &objects);
                    return None;
                }
            }
            objects.push(description_id);
        }
        let child_handles = if self.process_resources(parent_pid).is_some() {
            let result = {
                let parent = self.process_resources(parent_pid).unwrap();
                clone_handles_for_child(&parent.handles)
            };
            Some(result)
        } else {
            None
        };
        if let Some(result) = child_handles {
            match result {
                Ok(handles) => process_state.handles = handles,
                Err(()) => {
                    let _ = release_table_caps(&process_state.handles);
                    self.release_reserved_fork_resources(&descriptors, &objects);
                    return None;
                }
            }
        }
        Some((descriptors, objects, process_state))
    }

    fn rollback_fork_resource_clone(
        &mut self,
        descriptors: &[LinuxDescriptorEntry],
        objects: &[u32],
    ) -> bool {
        let mut parent_ownership_preserved = true;
        for description_id in objects.iter().copied().rev() {
            let object = self.open_description(description_id).copied();
            let final_reference = self.release_open_description(description_id);
            if let Some(object) = object {
                if object.object_type == ObjectType::SharedMemory {
                    if let Some(id) = self
                        .linux_shared_memory
                        .iter()
                        .find(|record| record.handle == object.handle)
                        .map(|record| record.id)
                    {
                        parent_ownership_preserved &=
                            self.release_shared_memory_reference(id).is_none();
                    }
                } else {
                    parent_ownership_preserved &= final_reference.is_none();
                }
            }
        }
        for entry in descriptors.iter().rev() {
            parent_ownership_preserved &= self
                .release_open_description(entry.description_id)
                .is_none();
        }
        parent_ownership_preserved
    }

    fn release_reserved_fork_resources(
        &mut self,
        descriptors: &[LinuxDescriptorEntry],
        objects: &[u32],
    ) {
        let parent_ownership_preserved = self.rollback_fork_resource_clone(descriptors, objects);
        assert!(parent_ownership_preserved);
    }

    fn release_resource_clone(
        &mut self,
        descriptors: &[LinuxDescriptorEntry],
        objects: &[u32],
    ) -> Vec<u32> {
        let mut released_handles = Vec::new();
        for description_id in objects.iter().copied().rev() {
            let object = self.open_description(description_id).copied();
            let final_reference = self.release_open_description(description_id);
            if let Some(object) = object {
                if object.object_type == ObjectType::SharedMemory {
                    if let Some(id) = self
                        .linux_shared_memory
                        .iter()
                        .find(|record| record.handle == object.handle)
                        .map(|record| record.id)
                    {
                        if let Some(handle) = self.release_shared_memory_reference(id) {
                            released_handles.push(handle);
                        }
                    }
                } else if final_reference.is_some() {
                    released_handles.push(object.handle);
                }
            }
        }
        for entry in descriptors.iter().rev() {
            if let Some(description) = self.release_open_description(entry.description_id) {
                if description.object_type == ObjectType::MessageQueue {
                    linux_mqueue::close_handle(description.handle);
                }
                self.remove_linux_fxfs_file(description.handle);
                released_handles.push(description.handle);
            }
        }
        released_handles
    }

    fn ensure_root_resources(&mut self, pid: usize) -> Result<(), SysError> {
        if self.process_resources(pid).is_some() {
            return Ok(());
        }
        if self.linux_process_resources.try_reserve(1).is_err() {
            return Err(SysError::ENOMEM);
        }
        let mut descriptors = Vec::new();
        let mut objects = Vec::new();
        // No parent namespace exists for the first ELF task. Clone builds the
        // same empty credential, cwd, and handle table a fork would use.
        let process_state = self.clone_linux_process_state(usize::MAX, 0)?;
        if !self.install_process_resources(pid, &mut descriptors, &mut objects, process_state) {
            return Err(SysError::ENOMEM);
        }
        Ok(())
    }

    fn install_process_resources(
        &mut self,
        pid: usize,
        descriptors: &mut Vec<LinuxDescriptorEntry>,
        objects: &mut Vec<u32>,
        mut process_state: LinuxProcessForkState,
    ) -> bool {
        crate::kobj_debug!(
            "posix-fork",
            "resource state install begin pid={} current={}",
            pid,
            scheduler::scheduler().current().0
        );
        let shadow = process_state.cap_shadow_pid.take();
        if self.process_resources(pid).is_some()
            || self.linux_process_resources.len() == self.linux_process_resources.capacity()
        {
            if let Some(shadow) = shadow {
                if crate::kernel_objects::cap::cap_release_pid(shadow).is_err() {
                    crate::kernel_objects::cap::note_cap_release_fault();
                }
            }
            return false;
        }
        if let Some(shadow) = shadow {
            if crate::kernel_objects::cap::cap_rename_pid(shadow, pid as u32).is_err() {
                if crate::kernel_objects::cap::cap_release_pid(shadow).is_err() {
                    crate::kernel_objects::cap::note_cap_release_fault();
                }
                return false;
            }
        }
        let next_fd = descriptors
            .iter()
            .map(|entry| entry.fd)
            .max()
            .unwrap_or(COMPAT_FD_START)
            .saturating_add(1);
        self.linux_process_resources.push(LinuxProcessResources {
            pid,
            descriptors: core::mem::take(descriptors),
            handles: core::mem::replace(
                &mut process_state.handles,
                HandleNamespace::new(PROCESS_HANDLE_SLOTS),
            ),
            next_fd,
            fd_hint_needs_scan: false,
            objects: core::mem::take(objects),
            credentials: process_state.credentials,
            umask: process_state.umask,
            cwd: core::mem::take(&mut process_state.cwd),
            root: core::mem::take(&mut process_state.root),
            container: core::mem::replace(
                &mut process_state.container,
                LinuxProcessContainerState::new(),
            ),
            scheduler_policy: process_state.scheduler_policy,
            scheduler_priority: process_state.scheduler_priority,
            timer_handles: Vec::new(),
            posix_timers: Vec::new(),
            real_timer_deadline_tick: LINUX_TIMER_DISABLED,
            cpu_start_tick: linux_cpu_start_tick(),
            cpu_start_nanos: monotonic_nanos(),
            cpu_clock_offset_nanos: 0,
            child_user_ticks: 0,
            child_system_ticks: 0,
            rlimit_memlock: process_state.rlimit_memlock,
            mlock_future: false,
        });
        crate::kobj_debug!("posix-fork", "resource state install pushed pid={}", pid);
        self.publish_fork_cap_owners(pid);
        true
    }

    fn publish_fork_cap_owners(&self, pid: usize) {
        let Some(resources) = self.process_resources(pid) else {
            return;
        };
        let mut caps = Vec::new();
        resources.handles.for_each_value(|_, _, value| {
            if value.cap != crate::kernel_objects::cap::CAP_NONE {
                caps.push(value.cap);
            }
        });
        for cap in caps {
            let _ = crate::kernel_objects::cap::cap_set_owner(cap, pid as u32);
        }
    }

    fn release_process_resources(&mut self, pid: usize) -> Option<Vec<u32>> {
        let Some(index) = self
            .linux_process_resources
            .iter()
            .position(|resources| resources.pid == pid)
        else {
            return None;
        };
        let resources = self.linux_process_resources.swap_remove(index);
        debug_assert_eq!(resources.timer_handles.len(), resources.posix_timers.len());
        let mut released = self.release_resource_clone(&resources.descriptors, &resources.objects);
        released.extend(resources.timer_handles);
        self.destroy_unshared_owned(resources.pid, resources.handles);
        Some(released)
    }

    fn destroy_unshared_owned(&mut self, pid: usize, handles: HandleNamespace<ProcessHandleObject>) {
        let owned = crate::kernel_objects::cap::with_cap_arena(|arena| {
            let mut owned = Vec::new();
            for slot in handles.slots() {
                let Some(value) = slot.value else {
                    continue;
                };
                if !value.owns_object {
                    continue;
                }
                let Some(view) = arena.get(value.cap) else {
                    continue;
                };
                owned.push((view.object, view.otype));
            }
            owned
        });
        if crate::kernel_objects::cap::cap_release_pid(pid as u32).is_err()
            || release_table_caps(&handles).is_err()
        {
            crate::kernel_objects::cap::note_cap_release_fault();
        }
        if require_process_handle_image(&self.linux_process_resources).is_err() {
            crate::kernel_objects::cap::note_cap_release_fault();
        }
        let released_pid = pid as u32;
        let leftover = crate::kernel_objects::cap::with_cap_arena(|arena| arena.child_bindings(released_pid));
        let mut left = 0usize;
        while left < leftover.len() {
            if leftover[left].1 != crate::kernel_objects::cap::CAP_NONE {
                crate::kernel_objects::cap::note_cap_release_fault();
                break;
            }
            left += 1;
        }
        for (object, otype) in owned {
            if self.object_reference_count(object) > 0 {
                continue;
            }
            let Some(obj_type) = object_type_from_u8(otype) else {
                continue;
            };
            self.destroy_owned_object(object, obj_type);
        }
    }

    fn destroy_owned_object(&mut self, object: u32, obj_type: ObjectType) {
        match obj_type {
            ObjectType::Vmo => {
                if let Some(index) = self.vmos.iter().position(|record| record.handle == object) {
                    let mut record = self.vmos.swap_remove(index);
                    record.vmo.release_pages();
                    if record.accounted_bytes != 0 && record.accounted_pid != 0 {
                        crate::kernel_lowlevel::kernel_budget::forget_process(
                            record.accounted_pid,
                            record.accounted_bytes,
                        );
                    }
                }
            }
            ObjectType::Vmar if object != self.root_vmar_handle => {
                let _ = self.destroy_vmar_recursive(object);
            }
            ObjectType::Job => {
                if let Some(index) = self.jobs.iter().position(|record| record.handle == object) {
                    self.jobs.swap_remove(index);
                }
            }
            ObjectType::Process => {
                if let Some(index) = self
                    .processes
                    .iter()
                    .position(|record| record.handle == object)
                {
                    self.processes.swap_remove(index);
                }
            }
            ObjectType::Thread => {
                if let Some(index) = self
                    .threads
                    .iter()
                    .position(|record| record.handle == object)
                {
                    self.threads.swap_remove(index);
                }
            }
            ObjectType::Channel => {
                let _ = channel::channel_table().remove_channel(HandleValue(object));
            }
            _ => {}
        }
    }

    fn rollback_fork_process_resources(&mut self, pid: usize) -> bool {
        let Some(index) = self
            .linux_process_resources
            .iter()
            .position(|resources| resources.pid == pid)
        else {
            return false;
        };
        let resources = self.linux_process_resources.swap_remove(index);
        let transient_state_empty = resources.timer_handles.is_empty()
            && resources.posix_timers.is_empty()
            && resources.real_timer_deadline_tick == LINUX_TIMER_DISABLED;
        let parent_ownership_preserved =
            self.rollback_fork_resource_clone(&resources.descriptors, &resources.objects);
        transient_state_empty && parent_ownership_preserved
    }

    fn bind_linux_fxfs_file(&mut self, handle: u32, path: String, cursor: fxfs::FxfsCursor) {
        if let Some(record) = self
            .linux_fxfs_files
            .iter_mut()
            .find(|record| record.handle == handle)
        {
            record.cursor = cursor;
            record.path = path;
        } else {
            self.linux_fxfs_files.push(LinuxFxfsFileRecord {
                handle,
                cursor,
                path,
            });
        }
    }

    fn linux_shm_cached_handle(&self, path: &str) -> Option<(u32, u32, fxfs::FxfsCursor)> {
        let index = sorted_path_search(&self.linux_shm_cached_handles, path, |record| {
            record.path.as_str()
        })
        .ok()?;
        let record = &self.linux_shm_cached_handles[index];
        Some((record.handle, record.description_id, record.cursor))
    }

    fn cache_linux_shm_handle(
        &mut self,
        path: &str,
        handle: u32,
        description_id: u32,
        cursor: fxfs::FxfsCursor,
    ) {
        match sorted_path_search(&self.linux_shm_cached_handles, path, |record| {
            record.path.as_str()
        }) {
            Ok(index) => {
                let record = &mut self.linux_shm_cached_handles[index];
                record.handle = handle;
                record.description_id = description_id;
                record.cursor = cursor;
            }
            Err(index) => self.linux_shm_cached_handles.insert(
                index,
                LinuxShmCachedHandle {
                    path: String::from(path),
                    handle,
                    description_id,
                    cursor,
                },
            ),
        }
    }

    fn remove_linux_shm_cached_path(&mut self, path: &str) {
        if let Ok(index) = sorted_path_search(&self.linux_shm_cached_handles, path, |record| {
            record.path.as_str()
        }) {
            self.linux_shm_cached_handles.remove(index);
        }
    }

    fn remove_linux_shm_cached_handle(&mut self, handle: u32) {
        self.linux_shm_cached_handles
            .retain(|record| record.handle != handle);
    }

    fn linux_fxfs_file(&self, handle: u32) -> Option<&LinuxFxfsFileRecord> {
        self.linux_fxfs_files
            .iter()
            .find(|record| record.handle == handle)
    }

    fn linux_fxfs_file_mut(&mut self, handle: u32) -> Option<&mut LinuxFxfsFileRecord> {
        self.linux_fxfs_files
            .iter_mut()
            .find(|record| record.handle == handle)
    }

    fn remove_linux_fxfs_file(&mut self, handle: u32) {
        self.remove_linux_shm_cached_handle(handle);
        if let Some(index) = self
            .linux_fxfs_files
            .iter()
            .position(|record| record.handle == handle)
        {
            let object_id = self.linux_fxfs_files.swap_remove(index).cursor.object_id();
            if !self
                .linux_fxfs_files
                .iter()
                .any(|record| record.cursor.object_id() == object_id)
            {
                let _ = fxfs::release_unlinked_file(object_id);
            }
        }
    }

    fn apply_linux_namespace_flags(&mut self, flags: usize) {
        let namespace_flags = flags & LINUX_CONTAINER_NAMESPACE_FLAGS;
        let Ok(pid) = linux_resource_pid() else {
            return;
        };
        self.process_resources_mut(pid).container.namespace_flags |= namespace_flags;
    }

    fn linux_timer_owned(&self, pid: usize, timer_id: u32) -> bool {
        self.process_resources(pid).is_some_and(|resources| {
            resources
                .posix_timers
                .iter()
                .any(|timer| timer.timer_id == timer_id)
        })
    }

    fn register_linux_timer(
        &mut self,
        pid: usize,
        handle: u32,
        timer_id: u32,
        clock: LinuxPosixClock,
        signal: usize,
        signal_value: usize,
    ) -> bool {
        let resources = self.process_resources_mut(pid);
        if resources.timer_handles.try_reserve(1).is_err()
            || resources.posix_timers.try_reserve(1).is_err()
        {
            return false;
        }
        resources.timer_handles.push(handle);
        resources.posix_timers.push(LinuxPosixTimerCore::new(
            timer_id,
            clock,
            signal,
            signal_value,
        ));
        true
    }

    fn linux_timer_handle(&self, pid: usize, timer_id: u32) -> Option<u32> {
        let resources = self.process_resources(pid)?;
        let index = resources
            .posix_timers
            .iter()
            .position(|timer| timer.timer_id == timer_id)?;
        resources.timer_handles.get(index).copied()
    }

    fn linux_timer(&self, pid: usize, timer_id: u32) -> Option<&LinuxPosixTimerCore> {
        self.process_resources(pid)?
            .posix_timers
            .iter()
            .find(|timer| timer.timer_id == timer_id)
    }

    fn linux_timer_mut(&mut self, pid: usize, timer_id: u32) -> Option<&mut LinuxPosixTimerCore> {
        self.linux_process_resources
            .iter_mut()
            .find(|resources| resources.pid == pid)?
            .posix_timers
            .iter_mut()
            .find(|timer| timer.timer_id == timer_id)
    }

    fn remove_linux_timer(&mut self, pid: usize, timer_id: u32) {
        if let Some(resources) = self
            .linux_process_resources
            .iter_mut()
            .find(|resources| resources.pid == pid)
        {
            if let Some(index) = resources
                .posix_timers
                .iter()
                .position(|timer| timer.timer_id == timer_id)
            {
                resources.timer_handles.swap_remove(index);
                resources.posix_timers.swap_remove(index);
            }
        }
    }

    fn release_linux_exec_timers(&mut self, pid: usize) -> Vec<u32> {
        let Some(resources) = self
            .linux_process_resources
            .iter_mut()
            .find(|resources| resources.pid == pid)
        else {
            return Vec::new();
        };
        resources.posix_timers.clear();
        resources.real_timer_deadline_tick = LINUX_TIMER_DISABLED;
        core::mem::take(&mut resources.timer_handles)
    }

    fn linux_real_timer_deadline(&self, pid: usize) -> u64 {
        self.process_resources(pid)
            .map(|resources| resources.real_timer_deadline_tick)
            .unwrap_or(LINUX_TIMER_DISABLED)
    }

    fn set_linux_real_timer_deadline(&mut self, pid: usize, deadline: u64) {
        self.process_resources_mut(pid).real_timer_deadline_tick = deadline;
    }

    fn record_linux_setns(&mut self, namespace: usize) {
        let Ok(pid) = linux_resource_pid() else {
            return;
        };
        let container = &mut self.process_resources_mut(pid).container;
        container.namespace_flags |= namespace & LINUX_CONTAINER_NAMESPACE_FLAGS;
        container.setns_count = container.setns_count.saturating_add(1);
    }

    fn record_linux_mount(&mut self, flags: usize) -> SysResult {
        let pid = linux_resource_pid()?;
        let mounts = &mut self.process_resources_mut(pid).container.mounts;
        if mounts.len() >= LINUX_MAX_MOUNTS {
            return Err(SysError::EBUSY);
        }
        mounts.try_reserve(1).map_err(|_| SysError::ENOMEM)?;
        mounts.push(LinuxMountRecord { flags });
        Ok(0)
    }

    fn record_linux_umount(&mut self) {
        let Ok(pid) = linux_resource_pid() else {
            return;
        };
        let _ = self.process_resources_mut(pid).container.mounts.pop();
    }

    fn reset_linux_process_state(&mut self) -> Vec<u32> {
        let mut released_handles = Vec::new();
        let resources = core::mem::take(&mut self.linux_process_resources);
        for resources in resources {
            debug_assert_eq!(resources.timer_handles.len(), resources.posix_timers.len());
            released_handles
                .extend(self.release_resource_clone(&resources.descriptors, &resources.objects));
            released_handles.extend(resources.timer_handles);
            if release_table_caps(&resources.handles).is_err() {
                crate::kernel_objects::cap::note_cap_release_fault();
            }
        }
        let shared_memory = core::mem::take(&mut self.linux_shared_memory);
        for record in shared_memory {
            released_handles.push(record.handle);
        }

        self.linux_open_descriptions.clear();
        self.linux_open_description_indices.clear();
        self.linux_shm_cached_handles.clear();
        while let Some(handle) = self.linux_fxfs_files.last().map(|file| file.handle) {
            self.remove_linux_fxfs_file(handle);
        }
        self.next_open_description_id = 1;
        self.next_shared_memory_id = LINUX_SHM_ID_START;
        released_handles
    }

    fn linux_container_stats(&self, pid: usize) -> LinuxContainerStats {
        let Some(container) = self
            .process_resources(pid)
            .map(|resources| &resources.container)
        else {
            return LinuxContainerStats {
                cap_effective: LINUX_CAP_FULL_SET,
                cap_permitted: LINUX_CAP_FULL_SET,
                ..LinuxContainerStats::default()
            };
        };
        let mut mount_flags = 0usize;
        for mount in &container.mounts {
            mount_flags |= mount.flags;
        }
        LinuxContainerStats {
            namespace_flags: container.namespace_flags,
            setns_count: container.setns_count,
            mount_count: container.mounts.len(),
            mount_flags,
            pivot_rooted: container.pivot_rooted,
            chrooted: container.chrooted,
            no_new_privs: container.no_new_privs,
            seccomp_mode: container.seccomp_mode,
            seccomp_filters: container.seccomp_filters,
            cap_effective: container.cap_effective,
            cap_permitted: container.cap_permitted,
            cap_inheritable: container.cap_inheritable,
            hostname_set: container.hostname_set,
            domainname_set: container.domainname_set,
        }
    }
}

static mut MEMORY_SYSCALL_STATE: Option<MemorySyscallState> = None;
static LINUX_SIGNAL_TRAMPOLINE: AtomicU64 = AtomicU64::new(0);
static LINUX_TIMER_SIGNAL_DIAGNOSTIC_TICKS: AtomicU64 = AtomicU64::new(0);
static LINUX_TIMER_SIGNAL_DIAGNOSTIC_REJECTS: AtomicU64 = AtomicU64::new(0);
static LINUX_REALTIME_OFFSET_NANOS: AtomicI64 = AtomicI64::new(LINUX_DEFAULT_REALTIME_OFFSET_NANOS);
static LINUX_CPU_CLOCK_OFFSET_NANOS: AtomicI64 = AtomicI64::new(0);

pub(crate) fn linux_realtime_offset_nanoseconds() -> i64 {
    LINUX_REALTIME_OFFSET_NANOS.load(Ordering::SeqCst)
}
const LINUX_SIGNAL_TRAMPOLINE_BYTES: usize = PAGE_SIZE;
fn memory_state() -> &'static mut MemorySyscallState {
    unsafe {
        if MEMORY_SYSCALL_STATE.is_none() {
            MEMORY_SYSCALL_STATE = Some(MemorySyscallState::new());
        }

        MEMORY_SYSCALL_STATE.as_mut().unwrap()
    }
}

fn with_initialized_memory_state<R>(
    operation: impl FnOnce(&mut MemorySyscallState) -> R,
) -> Option<R> {
    unsafe { MEMORY_SYSCALL_STATE.as_mut().map(operation) }
}

static EL0_RAW_OBJECT_CLOSE: AtomicBool = AtomicBool::new(false);
static POSIX_TIMER_DELIVERY_ERRORS: AtomicU64 = AtomicU64::new(0);

pub fn posix_timer_delivery_errors() -> u64 {
    POSIX_TIMER_DELIVERY_ERRORS.load(Ordering::Relaxed)
}

struct RawObjectCloseGuard;

impl RawObjectCloseGuard {
    fn enter() -> Self {
        EL0_RAW_OBJECT_CLOSE.store(true, Ordering::Relaxed);
        Self
    }
}

impl Drop for RawObjectCloseGuard {
    fn drop(&mut self) {
        EL0_RAW_OBJECT_CLOSE.store(false, Ordering::Relaxed);
    }
}

fn fd_handle_from_published(published: u32) -> Result<u32, SysError> {
    let kernel = el0_resolve_handle(published).ok_or(SysError::ENOMEM)?;
    Ok(fd_stored_object_id(published, kernel))
}

pub(crate) fn el0_resolve_handle(handle: u32) -> Option<u32> {
    if !crate::syscall::uaccess::el0_syscall_active()
        || EL0_RAW_OBJECT_CLOSE.load(Ordering::Relaxed)
    {
        return Some(handle);
    }
    // Pid cached at EL0 entry. This is the only caller of el0_cached_pid:
    // table methods invoke handle resolve while kobj is already held.
    let pid = crate::syscall::uaccess::el0_cached_pid()?;
    let state = memory_state();
    if let Some(object) = state.lookup_process_handle(pid, handle) {
        return Some(object.object);
    }
    // An encoded value that missed its generation is dead. Do not scan.
    if decode_process_handle(handle).is_some() {
        return None;
    }
    crate::kernel_objects::cap::with_cap_arena(|arena| {
        state.process_resources(pid).and_then(|resources| {
            resources
                .handles
                .find_by_object(handle, process_object_id(arena))
                .map(|value| arena.object_of(value.cap))
        })
    })
}

pub(crate) fn publish_created_handle(handle: u32, obj_type: ObjectType) -> ZxResult<u32> {
    if !crate::syscall::uaccess::el0_syscall_active() {
        return Ok(handle);
    }
    let pid = linux_process::current_pid().map_err(|_| ZxError::ErrBadHandle)?;
    let rights = default_rights_for_object(obj_type);
    memory_state()
        .publish_encoded_object(pid, handle, obj_type, rights)
        .map_err(|_| ZxError::ErrNoMemory)
}

pub(crate) fn with_raw_object_close<R>(operation: impl FnOnce() -> R) -> R {
    let _guard = RawObjectCloseGuard::enter();
    operation()
}

pub(crate) fn transfer_channel_handles_to(peer_object: u32, handles: &[u32]) -> ZxResult<Vec<u32>> {
    let src = linux_process::current_pid().map_err(|_| ZxError::ErrBadHandle)?;
    memory_state().move_user_handles(src, peer_object, handles)
}

fn handles_contain_duplicate(handles: &[u32]) -> bool {
    let mut i = 0;
    while i < handles.len() {
        let mut j = i + 1;
        while j < handles.len() {
            if handles[i] == handles[j] {
                return true;
            }
            j += 1;
        }
        i += 1;
    }
    false
}

fn namespace_error(error: HandleNamespaceError) -> ZxError {
    match error {
        HandleNamespaceError::Full => ZxError::ErrNoMemory,
        HandleNamespaceError::AccessDenied => ZxError::ErrAccessDenied,
        HandleNamespaceError::WrongType => ZxError::ErrWrongType,
        HandleNamespaceError::Missing | HandleNamespaceError::Invalid => ZxError::ErrBadHandle,
    }
}

pub(crate) fn revoke_created_handle(handle: u32) {
    if !crate::syscall::uaccess::el0_syscall_active() {
        return;
    }
    if let Ok(pid) = linux_process::current_pid() {
        let _ = memory_state().forget_process_handle(pid, handle);
    }
}

pub(crate) struct SecurityVmoCollision {
    pub object_ids_equal: bool,
    pub child_read_saw_parent: bool,
}

/// M0 probe. Two fresh process tables, one of them a fork-clone of the other,
/// each create a VMO the way `insert_owned_process_handle` does today (object
/// id = encoded creator handle). Returns whether those ids collided and
/// whether a global `vmos` lookup of the child id observed the parent's byte.
pub(crate) fn security_probe_vmo_koid_collision() -> Option<SecurityVmoCollision> {
    const PID_A: usize = 0x00c0_f1a1;
    const PID_B: usize = 0x00c0_f1b2;
    let state = memory_state();
    if state.process_resources(PID_A).is_some() || state.process_resources(PID_B).is_some() {
        return None;
    }
    let _ = state.process_resources_mut(PID_A);
    let _ = state.process_resources_mut(PID_B);
    let rights = default_rights_for_object(ObjectType::Vmo);
    let mut created_ids: Option<(u32, u32)> = None;
    let outcome = (|| {
        let _seeded = state
            .insert_owned_process_handle(PID_A, ObjectType::Vmo, rights)
            .ok()?;
        let mut cloned = state.process_resources(PID_A)?.handles.try_clone().ok()?;
        cloned.for_each_value_mut(|value| {
            value.cap = crate::kernel_objects::cap::CAP_NONE;
        });
        state.process_resources_mut(PID_B).handles = cloned;
        let user_a = state
            .insert_owned_process_handle(PID_A, ObjectType::Vmo, rights)
            .ok()?;
        let user_b = state
            .insert_owned_process_handle(PID_B, ObjectType::Vmo, rights)
            .ok()?;
        let id_a = state.lookup_process_handle(PID_A, user_a)?.object;
        let id_b = state.lookup_process_handle(PID_B, user_b)?.object;
        let mut vmo_a = Vmo::new_paged_with_resizable(false, 1)?;
        vmo_a.write(0, &[0xA1]).ok()?;
        let mut vmo_b = Vmo::new_paged_with_resizable(false, 1)?;
        vmo_b.write(0, &[0xB2]).ok()?;
        state.vmos.try_reserve(2).ok()?;
        created_ids = Some((id_a, id_b));
        state.vmos.push(VmoRecord {
            handle: id_a,
            vmo: vmo_a,
            accounted_pid: 0,
            accounted_bytes: 0,
        });
        state.vmos.push(VmoRecord {
            handle: id_b,
            vmo: vmo_b,
            accounted_pid: 0,
            accounted_bytes: 0,
        });
        let mut buf = [0u8; 1];
        let child_read_saw_parent = state
            .vmos
            .iter()
            .find(|record| record.handle == id_b)
            .and_then(|record| {
                record.vmo.read(0, &mut buf).ok()?;
                Some(buf[0] == 0xA1)
            })?;
        Some((id_a == id_b, child_read_saw_parent))
    })();
    let released = if let Some((id_a, id_b)) = created_ids {
        security_probe_vmo_cleanup(state, PID_A, PID_B, Some(id_a), Some(id_b))
    } else {
        security_probe_vmo_cleanup(state, PID_A, PID_B, None, None)
    };
    if !released {
        return None;
    }
    outcome.map(
        |(object_ids_equal, child_read_saw_parent)| SecurityVmoCollision {
            object_ids_equal,
            child_read_saw_parent,
        },
    )
}

fn security_probe_vmo_cleanup(
    state: &mut MemorySyscallState,
    pid_a: usize,
    pid_b: usize,
    id_a: Option<u32>,
    id_b: Option<u32>,
) -> bool {
    state
        .vmos
        .retain(|record| Some(record.handle) != id_a && Some(record.handle) != id_b);
    let mut released = true;
    for resources in &state.linux_process_resources {
        if resources.pid == pid_a || resources.pid == pid_b {
            if release_table_caps(&resources.handles).is_err() {
                crate::kernel_objects::cap::note_cap_release_fault();
                released = false;
            }
        }
    }
    state
        .linux_process_resources
        .retain(|resources| resources.pid != pid_a && resources.pid != pid_b);
    released
}

/// M0 probe. Close and reopen one slot until the generation space is exhausted.
/// Returns true when the original encoded handle resolves again.
pub(crate) fn security_probe_handle_generation_wrap() -> bool {
    let mut table = HandleNamespace::<u32>::new(1);
    let Ok(original) = table.insert_encoded(0u32) else {
        return false;
    };
    let mut current = original;
    for _ in 0..PROCESS_HANDLE_GENERATION_MAX {
        if table.close(current).is_err() {
            return false;
        }
        current = match table.insert_encoded(0u32) {
            Ok(handle) => handle,
            Err(_) => return false,
        };
        if current == original {
            return table.lookup(original).is_some();
        }
    }
    table.lookup(original).is_some()
}

pub(crate) struct SecurityTransferDup {
    pub within_rejected: bool,
    pub between_rejected: bool,
    pub kernel_rejected: bool,
    pub sources_intact: bool,
    pub dest_unchanged: bool,
    pub control_moved: bool,
}

pub(crate) fn security_probe_channel_transfer_dup() -> Option<SecurityTransferDup> {
    const PID_A: usize = 0x00c0_f1c1;
    const PID_B: usize = 0x00c0_f1d2;
    let state = memory_state();
    if state.process_resources(PID_A).is_some() || state.process_resources(PID_B).is_some() {
        return None;
    }
    let _ = state.process_resources_mut(PID_A);
    let _ = state.process_resources_mut(PID_B);
    let outcome = (|| {
        let h = state
            .insert_owned_process_handle(PID_A, ObjectType::Vmo, Rights::Transfer as u32)
            .ok()?;
        let hc_a = state
            .insert_owned_process_handle(PID_A, ObjectType::Channel, Rights::Transfer as u32)
            .ok()?;
        let hc_b = state
            .insert_owned_process_handle(PID_B, ObjectType::Channel, Rights::Transfer as u32)
            .ok()?;
        let obj_a = state.lookup_process_handle(PID_A, hc_a)?.object;
        let obj_b = state.lookup_process_handle(PID_B, hc_b)?.object;
        let dest_before = state.process_resources(PID_B)?.handles.len();
        let src_before = state.process_resources(PID_A)?.handles.len();
        let within_rejected = state.move_user_handles(PID_A, obj_a, &[h, h])
            == Err(ZxError::ErrBadHandle)
            && state.lookup_process_handle(PID_A, h).is_some();
        let between_rejected = state.move_user_handles(PID_A, obj_b, &[h, h])
            == Err(ZxError::ErrBadHandle)
            && state.lookup_process_handle(PID_A, h).is_some();
        let kernel_rejected = state.move_user_handles(PID_A, 0xFFFF_FFF0, &[h, h])
            == Err(ZxError::ErrBadHandle)
            && state.lookup_process_handle(PID_A, h).is_some();
        let dest_unchanged = state.process_resources(PID_B)?.handles.len() == dest_before
            && state.process_resources(PID_A)?.handles.len() == src_before;
        let sources_intact = state.lookup_process_handle(PID_A, h).is_some();
        let control = state.move_user_handles(PID_A, obj_b, &[h]);
        let control_moved = control.as_ref().map(|moved| moved.len() == 1).unwrap_or(false)
            && state.lookup_process_handle(PID_A, h).is_none();
        Some(SecurityTransferDup {
            within_rejected,
            between_rejected,
            kernel_rejected,
            sources_intact,
            dest_unchanged,
            control_moved,
        })
    })();
    let mut released = true;
    for resources in &state.linux_process_resources {
        if resources.pid == PID_A || resources.pid == PID_B {
            if release_table_caps(&resources.handles).is_err() {
                crate::kernel_objects::cap::note_cap_release_fault();
                released = false;
            }
        }
    }
    state
        .linux_process_resources
        .retain(|resources| resources.pid != PID_A && resources.pid != PID_B);
    if !released {
        return None;
    }
    outcome
}

pub(crate) fn security_create_process_vmo(pid: usize, rights: u32) -> Result<u32, ()> {
    let state = memory_state();
    let _ = state.process_resources_mut(pid);
    let user = state
        .insert_owned_process_handle(pid, ObjectType::Vmo, rights)
        .map_err(|_| ())?;
    let object = state
        .lookup_process_handle(pid, user)
        .map(|entry| entry.object)
        .ok_or(())?;
    let mut vmo = Vmo::new_paged_with_resizable(false, 1).ok_or(())?;
    // Boot/kernel helper VMO: not charged to a guest process.
    // The record key is the raw object id. The returned value is the encoded
    // user handle from insert_owned_process_handle.
    vmo.handle = HandleValue(object);
    state.vmos.push(VmoRecord {
        handle: object,
        vmo,
        accounted_pid: 0,
        accounted_bytes: 0,
    });
    Ok(user)
}

#[derive(Clone, Copy)]
struct SecurityForeignWaits {
    sleep_tid: usize,
    sleep_thread: usize,
    sleep_deadline: u64,
    futex_tid: usize,
    futex_thread: usize,
    futex_ticks: u64,
    mqueue_tid: usize,
    mqueue_thread: usize,
    mqueue_ticks: u64,
    mqueue_handle: u32,
    absolute: u64,
}

struct SecurityClockProbe {
    noted: bool,
    offset: i64,
    request_nanos: u64,
    request_valid: bool,
    credential_pid: Option<usize>,
    foreign: Option<SecurityForeignWaits>,
}

static mut SECURITY_CLOCK_PROBE: SecurityClockProbe = SecurityClockProbe {
    noted: false,
    offset: 0,
    request_nanos: 0,
    request_valid: false,
    credential_pid: None,
    foreign: None,
};

fn security_clock_probe() -> &'static mut SecurityClockProbe {
    unsafe { &mut *core::ptr::addr_of_mut!(SECURITY_CLOCK_PROBE) }
}

/// Remember the realtime offset before a sectest clock probe.
pub fn security_note_clock_probe() {
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let probe = security_clock_probe();
    probe.noted = true;
    probe.offset = LINUX_REALTIME_OFFSET_NANOS.load(Ordering::SeqCst);
    probe.request_valid = false;
    probe.request_nanos = 0;
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
}

/// Write the absolute time a sectest `clock_settime` or `settimeofday` asks for.
/// `kind` 1 is one day ahead. `kind` 2 and 3 are three seconds ahead.
pub fn security_fill_clock_request(buf: &mut [u8], offset: usize, kind: u64) -> Result<(), ()> {
    let realtime = linux_realtime_nanos().map_err(|_| ())?;
    let delta_seconds: u64 = if kind == 1 { 86_400 } else { 3 };
    let seconds = (realtime / 1_000_000_000).saturating_add(delta_seconds);
    if seconds > i64::MAX as u64 {
        return Err(());
    }
    let end = offset.checked_add(16).ok_or(())?;
    if end > buf.len() {
        return Err(());
    }
    buf[offset..offset + 8].copy_from_slice(&(seconds as i64).to_le_bytes());
    buf[offset + 8..end].copy_from_slice(&0i64.to_le_bytes());
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let probe = security_clock_probe();
    probe.request_valid = true;
    probe.request_nanos = seconds.saturating_mul(1_000_000_000);
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    Ok(())
}

/// `mode` 1 drops to euid 1 and clears `CAP_SYS_TIME`. `mode` 2 keeps euid 0
/// and clears the capability. Either one must make a realtime settime fail.
pub fn security_set_clock_credentials(mode: u64) -> bool {
    let Ok(pid) = linux_process::current_pid() else {
        return false;
    };
    let resources = memory_state().process_resources_mut(pid);
    let bit = 1u64 << syscall_logic::LINUX_CAP_SYS_TIME;
    if mode == 1 {
        resources.credentials.set_resuid(1, 1, 1);
    }
    resources.container.cap_effective &= !bit;
    resources.container.cap_permitted &= !bit;
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    security_clock_probe().credential_pid = Some(pid);
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    true
}

const SECURITY_SLEEP_THREAD: usize = 3_000_001;
const SECURITY_FUTEX_THREAD: usize = 3_000_002;
const SECURITY_MQUEUE_THREAD: usize = 3_000_003;
const SECURITY_FUTEX_ADDRESS: usize = 0x1200_0300;
const SECURITY_MQUEUE_HANDLE: u32 = 0x51ec;

/// Plant another process's absolute-realtime sleep, futex, and mqueue waits
/// one day ahead, so a successful `clock_settime` to that instant would wake them.
pub fn security_plant_foreign_realtime_waits() -> bool {
    let Ok(realtime) = linux_realtime_nanos() else {
        return false;
    };
    let seconds = (realtime / 1_000_000_000).saturating_add(86_400);
    if seconds > i64::MAX as u64 {
        return false;
    }
    let absolute = seconds.saturating_mul(1_000_000_000);
    let Some(ticks) = linux_task::linux_sleep_realtime_deadline_ticks(
        absolute,
        LINUX_REALTIME_OFFSET_NANOS.load(Ordering::SeqCst),
        LINUX_SIGNAL_TICK_NANOS,
    ) else {
        return false;
    };
    let Some((sleep_tid, sleep_thread)) = linux_task::security_plant_blocked_task(
        SECURITY_SLEEP_THREAD,
        linux_task::LinuxBlockReason::Sleep,
        Some(linux_task::LinuxSleepWait::absolute_realtime_waiting(
            ticks, absolute,
        )),
    ) else {
        return false;
    };
    let Some((futex_tid, futex_thread)) = linux_task::security_plant_blocked_task(
        SECURITY_FUTEX_THREAD,
        linux_task::LinuxBlockReason::Futex,
        None,
    ) else {
        linux_task::security_retire_task(sleep_tid, sleep_thread);
        return false;
    };
    if !linux_futex::security_plant_realtime_waiter(
        futex_tid,
        futex_thread,
        SECURITY_FUTEX_ADDRESS,
        ticks,
        absolute,
    ) {
        linux_task::security_retire_task(sleep_tid, sleep_thread);
        linux_task::security_retire_task(futex_tid, futex_thread);
        return false;
    }
    let Some((mqueue_tid, mqueue_thread)) = linux_task::security_plant_blocked_task(
        SECURITY_MQUEUE_THREAD,
        linux_task::LinuxBlockReason::Mqueue,
        None,
    ) else {
        linux_futex::security_clear_waiter(futex_tid, futex_thread);
        linux_task::security_retire_task(sleep_tid, sleep_thread);
        linux_task::security_retire_task(futex_tid, futex_thread);
        return false;
    };
    if !linux_mqueue::security_plant_realtime_receive(
        mqueue_tid,
        mqueue_thread,
        SECURITY_MQUEUE_HANDLE,
        ticks,
        absolute,
    ) {
        linux_futex::security_clear_waiter(futex_tid, futex_thread);
        linux_task::security_retire_task(sleep_tid, sleep_thread);
        linux_task::security_retire_task(futex_tid, futex_thread);
        linux_task::security_retire_task(mqueue_tid, mqueue_thread);
        return false;
    }
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    security_clock_probe().foreign = Some(SecurityForeignWaits {
        sleep_tid,
        sleep_thread,
        sleep_deadline: ticks,
        futex_tid,
        futex_thread,
        futex_ticks: ticks,
        mqueue_tid,
        mqueue_thread,
        mqueue_ticks: ticks,
        mqueue_handle: SECURITY_MQUEUE_HANDLE,
        absolute,
    });
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    true
}

pub fn security_clock_change_denied() -> bool {
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let probe = security_clock_probe();
    let unchanged =
        probe.noted && LINUX_REALTIME_OFFSET_NANOS.load(Ordering::SeqCst) == probe.offset;
    let foreign_ok = match probe.foreign {
        None => true,
        Some(foreign) => {
            linux_task::security_realtime_sleep_intact(
                foreign.sleep_tid,
                foreign.sleep_thread,
                foreign.sleep_deadline,
                foreign.absolute,
            ) && linux_task::security_blocked_task_intact(
                foreign.futex_tid,
                foreign.futex_thread,
                linux_task::LinuxBlockReason::Futex,
            ) && linux_futex::security_realtime_waiter_intact(
                foreign.futex_tid,
                foreign.futex_thread,
                foreign.futex_ticks,
                foreign.absolute,
            ) && linux_task::security_blocked_task_intact(
                foreign.mqueue_tid,
                foreign.mqueue_thread,
                linux_task::LinuxBlockReason::Mqueue,
            ) && linux_mqueue::security_realtime_receive_intact(
                foreign.mqueue_tid,
                foreign.mqueue_thread,
                foreign.mqueue_ticks,
                foreign.absolute,
            )
        }
    };
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    unchanged && foreign_ok
}

/// Sample the clock probe before `exit` tears the wait records down.
pub fn security_snapshot_clock_probe() -> (bool, bool) {
    (
        security_clock_change_denied(),
        security_clock_change_applied(),
    )
}

pub fn security_clock_change_applied() -> bool {
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let probe = security_clock_probe();
    let changed = probe.noted && LINUX_REALTIME_OFFSET_NANOS.load(Ordering::SeqCst) != probe.offset;
    let request = probe.request_nanos;
    let request_valid = probe.request_valid;
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    if !changed || !request_valid {
        return false;
    }
    let Ok(realtime) = linux_realtime_nanos() else {
        return false;
    };
    realtime.abs_diff(request) < 2_000_000_000
}

/// Drop planted waits, put the probe credentials back, and undo a clock change.
pub fn security_finish_clock_probe() {
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let probe = security_clock_probe();
    let foreign = probe.foreign.take();
    let credential_pid = probe.credential_pid.take();
    let noted = probe.noted;
    let saved_offset = probe.offset;
    probe.noted = false;
    probe.request_valid = false;
    probe.request_nanos = 0;
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    if let Some(foreign) = foreign {
        linux_futex::security_clear_waiter(foreign.futex_tid, foreign.futex_thread);
        linux_mqueue::security_clear_realtime_receive(
            foreign.mqueue_handle,
            foreign.mqueue_tid,
            foreign.mqueue_thread,
        );
        linux_task::security_retire_task(foreign.sleep_tid, foreign.sleep_thread);
        linux_task::security_retire_task(foreign.futex_tid, foreign.futex_thread);
        linux_task::security_retire_task(foreign.mqueue_tid, foreign.mqueue_thread);
    }
    if let Some(pid) = credential_pid {
        let resources = memory_state().process_resources_mut(pid);
        resources.credentials.set_resuid(0, 0, 0);
        resources.container.cap_effective = LINUX_CAP_FULL_SET;
        resources.container.cap_permitted = LINUX_CAP_FULL_SET;
    }
    if noted && LINUX_REALTIME_OFFSET_NANOS.load(Ordering::SeqCst) != saved_offset {
        apply_linux_realtime_offset(saved_offset);
    }
}

pub(crate) fn security_probe_cap_slot() -> Option<bool> {
    use crate::kernel_objects::cap::cap_audit;
    const PID_A: usize = 0x00c0_f1e1;
    const PID_B: usize = 0x00c0_f1f2;
    let state = memory_state();
    if state.process_resources(PID_A).is_some() || state.process_resources(PID_B).is_some() {
        return None;
    }
    let _ = state.process_resources_mut(PID_A);
    let _ = state.process_resources_mut(PID_B);
    let before = cap_audit().ok()?;
    let before_used = before.live + before.zombie + before.revoked;
    let rights = default_rights_for_object(ObjectType::Vmo);
    let outcome = (|| {
        let created = state
            .insert_owned_process_handle(PID_A, ObjectType::Vmo, rights | Rights::Transfer as u32)
            .ok()?;
        let created_view = state.lookup_process_handle(PID_A, created)?;
        let alias = state
            .insert_process_alias(
                PID_A,
                created_view.koid,
                created_view.object,
                ObjectType::Vmo,
                Rights::Read as u32 | Rights::Transfer as u32,
                false,
                created_view.cap,
            )
            .ok()?;
        let alias_view = state.lookup_process_handle(PID_A, alias)?;
        let replaced = state
            .insert_process_alias(
                PID_A,
                alias_view.koid,
                alias_view.object,
                ObjectType::Vmo,
                Rights::Read as u32 | Rights::Transfer as u32,
                false,
                alias_view.cap,
            )
            .ok()?;
        if !state.forget_process_handle(PID_A, alias) {
            return None;
        }
        if state.lookup_process_handle(PID_A, replaced).is_none() {
            return None;
        }
        let peer = state
            .insert_owned_process_handle(PID_B, ObjectType::Channel, Rights::Transfer as u32)
            .ok()?;
        let peer_object = state.lookup_process_handle(PID_B, peer)?.object;
        state.move_user_handles(PID_A, peer_object, &[replaced]).ok()?;
        let encoded = crate::kernel_objects::cap::with_cap_arena(|arena| {
            state.process_resources(PID_B).and_then(|resources| {
                resources
                    .handles
                    .slots()
                    .iter()
                    .enumerate()
                    .find_map(|(index, slot)| {
                        let value = slot.value.as_ref()?;
                        let view = arena.get(value.cap)?;
                        if view.otype == ObjectType::Vmo as u8 {
                            encode_process_handle(index, slot.generation)
                        } else {
                            None
                        }
                    })
            })
        })?;
        state.lookup_process_handle(PID_B, encoded)?;
        if !state.forget_process_handle(PID_B, encoded) {
            return None;
        }
        Some(())
    })();
    let mut released = true;
    for resources in &state.linux_process_resources {
        if resources.pid == PID_A || resources.pid == PID_B {
            if release_table_caps(&resources.handles).is_err() {
                crate::kernel_objects::cap::note_cap_release_fault();
                released = false;
            }
        }
    }
    state
        .linux_process_resources
        .retain(|resources| resources.pid != PID_A && resources.pid != PID_B);
    if !released {
        return None;
    }
    let after = cap_audit().ok()?;
    outcome?;
    Some(after.live + after.zombie + after.revoked == before_used)
}

pub(crate) fn security_probe_cap_fork_owner() -> Option<bool> {
    use crate::kernel_objects::cap::{cap_audit, cap_get, cap_parent_of, cap_set_owner};
    const PID_A: usize = 0x00c0_f201;
    const PID_B: usize = 0x00c0_f212;
    let state = memory_state();
    if state.process_resources(PID_A).is_some() || state.process_resources(PID_B).is_some() {
        return None;
    }
    let _ = state.process_resources_mut(PID_A);
    let _ = state.process_resources_mut(PID_B);
    let before = cap_audit().ok()?;
    let before_used = before.live + before.zombie + before.revoked;
    let rights = default_rights_for_object(ObjectType::Vmo);
    let outcome = (|| -> Option<bool> {
        let h1 = state
            .insert_owned_process_handle(PID_A, ObjectType::Vmo, rights | Rights::Transfer as u32)
            .ok()?;
        let created = state.lookup_process_handle(PID_A, h1)?;
        let h2 = state
            .insert_process_alias(
                PID_A,
                created.koid,
                created.object,
                ObjectType::Vmo,
                Rights::Read as u32 | Rights::Transfer as u32,
                false,
                created.cap,
            )
            .ok()?;
        let h3 = state
            .insert_owned_process_handle(PID_A, ObjectType::Channel, Rights::Transfer as u32)
            .ok()?;
        let child = {
            let parent = &state.process_resources(PID_A)?.handles;
            clone_handles_for_child(parent).ok()?
        };
        let mut parent_caps = Vec::new();
        state
            .process_resources(PID_A)?
            .handles
            .for_each_value(|_, _, value| parent_caps.push(value.cap));
        let mut child_caps = Vec::new();
        child.for_each_value(|_, _, value| child_caps.push(value.cap));
        for cap in &child_caps {
            let _ = cap_set_owner(*cap, PID_B as u32);
        }
        state.process_resources_mut(PID_B).handles = child;
        if parent_caps.len() != 3 || child_caps.len() != 3 {
            return Some(false);
        }
        let mut ok = true;
        for (parent_cap, child_cap) in parent_caps.iter().zip(child_caps.iter()) {
            if cap_parent_of(*child_cap) != Some(*parent_cap) {
                ok = false;
            }
            match cap_get(*child_cap) {
                Some(view) if view.owner == PID_B as u32 => {}
                _ => ok = false,
            }
        }
        ok &= state.lookup_process_handle(PID_A, h1).is_some()
            && state.lookup_process_handle(PID_A, h2).is_some()
            && state.lookup_process_handle(PID_A, h3).is_some();
        let b_handles = {
            let mut encoded = Vec::new();
            state.process_resources(PID_B)?.handles.for_each_value(
                |index, generation, _| {
                    if let Some(handle) = encode_process_handle(index, generation) {
                        encoded.push(handle);
                    }
                },
            );
            encoded
        };
        if b_handles.len() != 3 {
            return Some(false);
        }
        for handle in b_handles {
            if !state.forget_process_handle(PID_B, handle) {
                return None;
            }
        }
        ok &= state.lookup_process_handle(PID_A, h1).is_some()
            && state.lookup_process_handle(PID_A, h2).is_some()
            && state.lookup_process_handle(PID_A, h3).is_some();
        for handle in [h1, h2, h3] {
            if !state.forget_process_handle(PID_A, handle) {
                return None;
            }
        }
        Some(ok)
    })();
    for resources in &state.linux_process_resources {
        if resources.pid == PID_A || resources.pid == PID_B {
            let _ = release_table_caps(&resources.handles);
        }
    }
    state
        .linux_process_resources
        .retain(|resources| resources.pid != PID_A && resources.pid != PID_B);
    let after = cap_audit().ok()?;
    let used_ok = after.live + after.zombie + after.revoked == before_used;
    match outcome {
        Some(true) => Some(used_ok),
        Some(false) => Some(false),
        None => None,
    }
}

pub(crate) struct CapAuditReport {
    pub cpu: u32,
    pub nodes: usize,
    pub live: usize,
    pub zombie: usize,
    pub revoked: usize,
    pub free: usize,
    pub retired: usize,
    pub tables_checked: bool,
    pub slot_count: usize,
    pub violations: usize,
    pub unreferenced: usize,
    pub dangling_objects: usize,
    pub ticks: u64,
    pub kept: Vec<crate::kernel_objects::cap::CapAuditViolation>,
}

pub(crate) fn cap_audit_all() -> CapAuditReport {
    use crate::kernel_objects::cap::{audit_cap_slots, cap_audit};
    let cpu = crate::kernel_lowlevel::smp::current_cpu_id();
    let started = crate::kernel_lowlevel::timer::get_tick_count();
    let state = memory_state();
    let mut report = if cpu != 0 {
        let stats = cap_audit().ok();
        CapAuditReport {
            cpu,
            nodes: stats.map(|stats| stats.nodes).unwrap_or(0),
            live: stats.map(|stats| stats.live).unwrap_or(0),
            zombie: stats.map(|stats| stats.zombie).unwrap_or(0),
            revoked: stats.map(|stats| stats.revoked).unwrap_or(0),
            free: stats.map(|stats| stats.free).unwrap_or(0),
            retired: stats.map(|stats| stats.retired).unwrap_or(0),
            tables_checked: false,
            slot_count: 0,
            violations: 0,
            unreferenced: 0,
            dangling_objects: 0,
            ticks: 0,
            kept: Vec::new(),
        }
    } else {
        crate::kernel_objects::cap::with_cap_arena(|arena| {
            let mut rows = Vec::new();
            for resources in &state.linux_process_resources {
                let pid = resources.pid as u32;
                resources.handles.for_each_value(|_, _, value| {
                    rows.push((pid, value.cap));
                });
            }
            let audited = audit_cap_slots(arena, &rows);
            let stats = arena.audit().ok();
            CapAuditReport {
                cpu,
                nodes: stats.map(|stats| stats.nodes).unwrap_or(0),
                live: stats.map(|stats| stats.live).unwrap_or(0),
                zombie: stats.map(|stats| stats.zombie).unwrap_or(0),
                revoked: stats.map(|stats| stats.revoked).unwrap_or(0),
                free: stats.map(|stats| stats.free).unwrap_or(0),
                retired: stats.map(|stats| stats.retired).unwrap_or(0),
                tables_checked: true,
                slot_count: audited.slot_count,
                violations: audited.violations,
                unreferenced: audited.unreferenced,
                dangling_objects: 0,
                ticks: 0,
                kept: audited.kept,
            }
        })
    };
    report.ticks = crate::kernel_lowlevel::timer::get_tick_count().wrapping_sub(started);
    report
}

pub(crate) fn security_probe_cap_arena_audit() -> Option<bool> {
    use crate::kernel_objects::cap::{audit_cap_slots, cap_audit, cap_close, cap_mint_root};
    let before = cap_audit().ok()?;
    let before_used = before.live + before.zombie + before.revoked;
    let first = cap_audit_all();
    if first.violations != 0 {
        return Some(false);
    }
    const PID_A: usize = 0x00c0_f301;
    const PID_B: usize = 0x00c0_f312;
    let state = memory_state();
    if state.process_resources(PID_A).is_some() || state.process_resources(PID_B).is_some() {
        return None;
    }
    let _ = state.process_resources_mut(PID_A);
    let _ = state.process_resources_mut(PID_B);
    let rights = default_rights_for_object(ObjectType::Vmo);
    let built = (|| {
        state
            .insert_owned_process_handle(PID_A, ObjectType::Vmo, rights | Rights::Transfer as u32)
            .ok()?;
        let created = state.lookup_process_handle(PID_A, {
            // the handle just inserted is the only one; re-read via slots below
            0
        });
        let _ = created;
        let handle = {
            let mut encoded = None;
            state.process_resources(PID_A)?.handles.for_each_value(|index, generation, _| {
                encoded = encode_process_handle(index, generation);
            });
            encoded?
        };
        let view = state.lookup_process_handle(PID_A, handle)?;
        state
            .insert_process_alias(
                PID_A,
                view.koid,
                view.object,
                ObjectType::Vmo,
                Rights::Read as u32 | Rights::Transfer as u32,
                false,
                view.cap,
            )
            .ok()?;
        let child = {
            let parent = &state.process_resources(PID_A)?.handles;
            clone_handles_for_child(parent).ok()?
        };
        for_each_set_owner(&child, PID_B as u32);
        state.process_resources_mut(PID_B).handles = child;
        Some(())
    })();
    let mid = cap_audit_all();
    let slots_grew = mid.slot_count > first.slot_count;
    for resources in &state.linux_process_resources {
        if resources.pid == PID_A || resources.pid == PID_B {
            let _ = release_table_caps(&resources.handles);
        }
    }
    state
        .linux_process_resources
        .retain(|resources| resources.pid != PID_A && resources.pid != PID_B);
    let stale = cap_mint_root(1, 2, ObjectType::Vmo as u8, rights, PID_A as u32).ok()?;
    let _ = cap_close(stale);
    let foreign = cap_mint_root(3, 4, ObjectType::Vmo as u8, rights, PID_A as u32).ok()?;
    let negative = crate::kernel_objects::cap::with_cap_arena(|arena| {
        audit_cap_slots(arena, &[(PID_B as u32, stale), (PID_B as u32, foreign)])
    });
    let _ = cap_close(foreign);
    let after = cap_audit().ok()?;
    let used_ok = after.live + after.zombie + after.revoked == before_used;
    if built.is_none() || !slots_grew || mid.violations != 0 || negative.violations != 2 {
        return Some(false);
    }
    Some(used_ok && first.violations == 0)
}

fn for_each_set_owner(handles: &HandleNamespace<ProcessHandleObject>, owner: u32) {
    let mut caps = Vec::new();
    handles.for_each_value(|_, _, value| caps.push(value.cap));
    for cap in caps {
        let _ = crate::kernel_objects::cap::cap_set_owner(cap, owner);
    }
}

pub(crate) fn security_close_process_handle(pid: usize, handle: u32) -> Result<(), ()> {
    let state = memory_state();
    let object = state.lookup_process_handle(pid, handle).ok_or(())?;
    if !state.forget_process_handle(pid, handle) {
        return Err(());
    }
    if object.owns_object && state.object_reference_count(object.object) == 0 {
        state.destroy_owned_object(object.object, object.obj_type);
    }
    Ok(())
}

fn linux_resource_pid() -> Result<usize, SysError> {
    if let Ok(pid) = linux_process::current_pid() {
        return Ok(pid);
    }
    if crate::syscall::uaccess::el0_syscall_active() {
        return Err(SysError::ESRCH);
    }
    Ok(linux_process::LINUX_KERNEL_PRIVATE_PID)
}

pub(crate) fn release_table_caps_of_fork_state(state: &LinuxProcessForkState) {
    let _ = release_table_caps(&state.handles);
}

pub(crate) fn reserve_linux_resource_clone(
    parent_pid: usize,
    namespace_flags: usize,
) -> Result<(Vec<LinuxDescriptorEntry>, Vec<u32>, LinuxProcessForkState), SysError> {
    memory_state()
        .reserve_process_resources(parent_pid, namespace_flags)
        .ok_or(SysError::ENOMEM)
}

pub(crate) fn release_linux_resource_clone(descriptors: &[LinuxDescriptorEntry], objects: &[u32]) {
    memory_state().release_reserved_fork_resources(descriptors, objects);
}

/// Give the root ELF task a handle namespace before its first `open`.
///
/// Forked children inherit this table. The initial `run` / `posixtest` task is
/// not a fork, so nothing else installs one. Without it, adopting the
/// compatibility object for a library returns `ENOMEM` and `ld.so` exits 127.
pub(crate) fn ensure_linux_root_resources(pid: usize) -> Result<(), SysError> {
    memory_state().ensure_root_resources(pid)
}

pub(crate) fn install_linux_resource_clone(
    pid: usize,
    descriptors: &mut Vec<LinuxDescriptorEntry>,
    objects: &mut Vec<u32>,
    process_state: LinuxProcessForkState,
) -> bool {
    crate::kobj_debug!("posix-fork", "resource state access begin pid={}", pid);
    let state = memory_state();
    crate::kobj_debug!("posix-fork", "resource state access ready pid={}", pid);
    let installed = state.install_process_resources(pid, descriptors, objects, process_state);
    crate::kobj_debug!(
        "posix-fork",
        "resource state access done pid={} installed={}",
        pid,
        installed
    );
    installed
}

pub(crate) fn release_linux_process_resources(pid: usize) -> bool {
    linux_record_lock::release_owner(pid);
    let Some(released_handles) = memory_state().release_process_resources(pid) else {
        return false;
    };
    let _raw_close = RawObjectCloseGuard::enter();
    for handle in released_handles {
        let _ = sys_handle_close(handle);
    }
    true
}

fn release_linux_exec_timer_resources(pid: usize) {
    let released_handles = {
        let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
        let released_handles = memory_state().release_linux_exec_timers(pid);
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        released_handles
    };
    for handle in released_handles {
        let _ = sys_handle_close(handle);
    }
}

fn close_linux_close_on_exec_fds(pid: usize) {
    let fds = memory_state().close_on_exec_fds(pid);
    for fd in fds {
        let _ = close_linux_fd_for_current_process(fd);
    }
}

fn prepare_linux_exec_transition(pid: usize) {
    close_linux_close_on_exec_fds(pid);
    release_linux_exec_timer_resources(pid);
}

pub(crate) fn rollback_linux_fork_process_resources(pid: usize) -> bool {
    memory_state().rollback_fork_process_resources(pid)
}

pub(crate) fn acquire_shared_memory_attachment_reference(id: u32) -> bool {
    memory_state().acquire_shared_memory_reference(id)
}

pub(crate) fn release_shared_memory_attachment_reference(id: u32) -> bool {
    let Some(handle) = memory_state().release_shared_memory_reference(id) else {
        return false;
    };
    let _ = sys_handle_close(handle);
    true
}

fn linux_copy_from_user(address: usize, out: &mut [u8]) -> Result<(), SysError> {
    #[cfg(target_arch = "x86_64")]
    return x86_64_raw_copy_from_user(address, out);
    #[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
    return linux_process_memory::copy_from_current(address, out);
    // aarch64 does not compile `x86_64_raw_copy_from_user`. Naming it from this
    // architecture is a compile error, not a runtime fallback to the raw copy.
    #[cfg(not(any(
        target_arch = "aarch64",
        target_arch = "riscv64",
        target_arch = "x86_64"
    )))]
    compile_error!("user copy has no backend for this architecture");
}

fn linux_copy_to_user(address: usize, bytes: &[u8]) -> Result<(), SysError> {
    #[cfg(target_arch = "x86_64")]
    return x86_64_raw_copy_to_user(address, bytes);
    #[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
    return linux_process_memory::copy_to_current(address, bytes);
    #[cfg(not(any(
        target_arch = "aarch64",
        target_arch = "riscv64",
        target_arch = "x86_64"
    )))]
    compile_error!("user copy has no backend for this architecture");
}

/// Weak x86_64 copy-in. The symbol exists only for that architecture.
#[cfg(target_arch = "x86_64")]
fn x86_64_raw_copy_from_user(address: usize, out: &mut [u8]) -> Result<(), SysError> {
    if !syscall_logic::user_buffer_valid(address, out.len()) {
        return Err(SysError::EFAULT);
    }
    unsafe {
        core::ptr::copy_nonoverlapping(address as *const u8, out.as_mut_ptr(), out.len());
    }
    Ok(())
}

/// Weak x86_64 copy-out. The symbol exists only for that architecture.
#[cfg(target_arch = "x86_64")]
fn x86_64_raw_copy_to_user(address: usize, bytes: &[u8]) -> Result<(), SysError> {
    if !syscall_logic::user_buffer_valid(address, bytes.len()) {
        return Err(SysError::EFAULT);
    }
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), address as *mut u8, bytes.len());
    }
    Ok(())
}

fn read_user_bytes(ptr: usize, len: usize) -> Result<Vec<u8>, SysError> {
    let mut bytes = Vec::new();
    if len == 0 {
        return Ok(bytes);
    }
    bytes.try_reserve_exact(len).map_err(|_| SysError::ENOMEM)?;
    bytes.resize(len, 0);
    linux_copy_from_user(ptr, &mut bytes)?;
    Ok(bytes)
}

fn write_user_bytes(ptr: usize, bytes: &[u8]) -> Result<(), SysError> {
    if bytes.is_empty() {
        return Ok(());
    }
    linux_copy_to_user(ptr, bytes)
}

fn read_user_pod<T: Copy>(ptr: usize) -> Result<T, SysError> {
    let size = core::mem::size_of::<T>();
    let mut raw = [0u8; 256];
    if size > raw.len() {
        return Err(SysError::EINVAL);
    }
    linux_copy_from_user(ptr, &mut raw[..size])?;
    let mut value = core::mem::MaybeUninit::<T>::uninit();
    unsafe {
        core::ptr::copy_nonoverlapping(raw.as_ptr(), value.as_mut_ptr() as *mut u8, size);
        Ok(value.assume_init())
    }
}

fn write_user_pod<T: Copy>(ptr: usize, value: &T) -> Result<(), SysError> {
    let size = core::mem::size_of::<T>();
    let bytes = unsafe { core::slice::from_raw_parts(value as *const T as *const u8, size) };
    linux_copy_to_user(ptr, bytes)
}

fn zx_from_sys(error: SysError) -> ZxError {
    match error {
        SysError::ENOMEM => ZxError::ErrNoMemory,
        SysError::ESRCH | SysError::EBADF | SysError::ENOENT => ZxError::ErrNotFound,
        _ => ZxError::ErrInvalidArgs,
    }
}

fn zx_read_bytes(ptr: usize, len: usize) -> ZxResult<Vec<u8>> {
    read_user_bytes(ptr, len).map_err(zx_from_sys)
}

fn zx_write_bytes(ptr: usize, bytes: &[u8]) -> ZxResult {
    write_user_bytes(ptr, bytes).map_err(zx_from_sys)
}

pub(crate) fn zx_write_user_bytes(ptr: usize, bytes: &[u8]) -> ZxResult {
    zx_write_bytes(ptr, bytes)
}

pub(crate) fn zx_read_user_bytes(ptr: usize, len: usize) -> ZxResult<Vec<u8>> {
    zx_read_bytes(ptr, len)
}

pub(crate) fn zx_read_user_pod_i32(ptr: usize) -> ZxResult<i32> {
    zx_read_pod::<i32>(ptr)
}

fn observed_futex_i32(ptr: usize) -> ZxResult<i32> {
    // Same path as every other user load. A direct EL1 read of an unmapped
    // futex word (the sectest probe at the user base) is a translation fault.
    zx_read_user_pod_i32(ptr)
}

fn zx_zero(ptr: usize, len: usize) -> ZxResult {
    let zeros = [0u8; 64];
    let mut offset = 0usize;
    while offset < len {
        let address = ptr.checked_add(offset).ok_or(ZxError::ErrInvalidArgs)?;
        let count = core::cmp::min(zeros.len(), len - offset);
        zx_write_bytes(address, &zeros[..count])?;
        offset += count;
    }
    Ok(())
}

fn zx_read_pod<T: Copy>(ptr: usize) -> ZxResult<T> {
    read_user_pod(ptr).map_err(zx_from_sys)
}

fn zx_write_pod<T: Copy>(ptr: usize, value: &T) -> ZxResult {
    write_user_pod(ptr, value).map_err(zx_from_sys)
}

fn linux_user_cstr(ptr: usize, max_len: usize) -> Result<String, SysError> {
    if ptr == 0 {
        return Err(SysError::EFAULT);
    }

    let mut bytes = Vec::new();
    while bytes.len() < max_len {
        let address = ptr.checked_add(bytes.len()).ok_or(SysError::EFAULT)?;
        let mut byte = [0u8; 1];
        linux_copy_from_user(address, &mut byte)?;
        if byte[0] == 0 {
            return String::from_utf8(bytes).map_err(|_| SysError::EINVAL);
        }
        bytes.push(byte[0]);
    }

    Err(SysError::ENAMETOOLONG)
}

fn linux_user_usize(ptr: usize) -> Result<usize, SysError> {
    let mut bytes = [0u8; core::mem::size_of::<usize>()];
    linux_copy_from_user(ptr, &mut bytes)?;
    Ok(usize::from_ne_bytes(bytes))
}

fn linux_user_argv_string(
    argv: usize,
    index: usize,
    max_len: usize,
) -> Result<Option<String>, SysError> {
    if argv == 0 {
        return Ok(None);
    }
    let offset = index
        .checked_mul(core::mem::size_of::<usize>())
        .ok_or(SysError::EFAULT)?;
    let pointer = linux_user_usize(argv.checked_add(offset).ok_or(SysError::EFAULT)?)?;
    if pointer == 0 {
        return Ok(None);
    }
    linux_user_cstr(pointer, max_len).map(Some)
}

fn linux_mqueue_user_name(ptr: usize) -> Result<String, SysError> {
    if ptr == 0 {
        return Err(SysError::EFAULT);
    }

    let max_len = linux_mqueue::LINUX_MQ_NAME_MAX + 1;
    let mut bytes = Vec::new();
    loop {
        let address = ptr.checked_add(bytes.len()).ok_or(SysError::EFAULT)?;
        let mut byte = [0u8; 1];
        linux_copy_from_user(address, &mut byte)?;
        if byte[0] == 0 {
            return String::from_utf8(bytes).map_err(|_| SysError::EINVAL);
        }
        bytes.push(byte[0]);
        if bytes.len() > max_len {
            return Err(SysError::ENAMETOOLONG);
        }
    }
}

fn linux_path_is_container_pseudo_file(path: &str) -> bool {
    path.starts_with("/sys/fs/cgroup/") || path.starts_with("/proc/self/attr/")
}

fn linux_shm_path_error(path: &str) -> Option<SysError> {
    let name = path.strip_prefix(LINUX_SHM_ROOT_PATH)?;
    if name.is_empty() || name.contains('/') {
        return Some(SysError::EINVAL);
    }
    if name.as_bytes().len() > LINUX_NAME_MAX_BYTES {
        return Some(SysError::ENAMETOOLONG);
    }
    None
}

fn linux_shm_current_credentials() -> (LinuxCredentialsCore, usize) {
    let Ok(pid) = linux_resource_pid() else {
        return (LinuxCredentialsCore::default(), 0o022);
    };
    memory_state()
        .process_resources(pid)
        .map(|resources| (resources.credentials, resources.umask))
        .unwrap_or((LinuxCredentialsCore::default(), 0o022))
}

fn linux_shm_check_open_permissions(path: &str, access_mode: usize) -> Result<bool, SysError> {
    let Ok(attrs) = fxfs::attrs(path) else {
        return Ok(false);
    };
    let (credentials, _) = linux_shm_current_credentials();
    let allowed = syscall_logic::linux_mode_access_allowed(
        attrs.mode,
        attrs.uid as usize,
        attrs.gid as usize,
        credentials.effective_uid,
        credentials.effective_gid,
        access_mode != LINUX_O_WRONLY,
        access_mode != LINUX_O_RDONLY,
    );
    if !allowed {
        return Err(SysError::EACCES);
    }
    Ok(true)
}

fn linux_shm_check_unlink_permissions(path: &str) -> Result<(), SysError> {
    if !path.starts_with(LINUX_SHM_ROOT_PATH) {
        return Ok(());
    }
    let (credentials, _) = linux_shm_current_credentials();
    if let Ok(attrs) = fxfs::attrs(path) {
        // The creator can remove the object even when /dev/shm is 0755.
        // shm_open of a new name does not require directory write, so a
        // non-root test can create a mode-0 object and then fail to unlink
        // it. The name stays, and the next boot's shm_open returns EACCES.
        if credentials.effective_uid == 0 || attrs.uid as usize == credentials.effective_uid {
            return Ok(());
        }
    }
    let attrs = fxfs::attrs("/dev/shm").map_err(linux_fxfs_error)?;
    if !syscall_logic::linux_mode_access_allowed(
        attrs.mode,
        attrs.uid as usize,
        attrs.gid as usize,
        credentials.effective_uid,
        credentials.effective_gid,
        false,
        true,
    ) {
        return Err(SysError::EACCES);
    }
    Ok(())
}

fn linux_apply_creation_attributes(path: &str, mode: usize) -> Result<(), SysError> {
    let (credentials, umask) = linux_shm_current_credentials();
    let attrs = fxfs::attrs(path).map_err(linux_fxfs_error)?;
    let mode = (attrs.mode & 0o170000) | (syscall_logic::linux_creation_mode(mode, umask) & 0o777);
    fxfs::set_attrs(
        path,
        mode,
        credentials.effective_uid as u32,
        credentials.effective_gid as u32,
    )
    .map(|_| ())
    .map_err(linux_fxfs_error)
}

fn linux_path_visible(path: &str) -> bool {
    fxfs::attrs(path).is_ok()
        || linux_path_is_container_pseudo_file(path)
        || crate::user_level::run_elf::active_exec_path()
            .map(|exec_path| exec_path == path)
            .unwrap_or(false)
}

fn linux_fxfs_error(err: fxfs::FxfsError) -> SysError {
    match err {
        fxfs::FxfsError::NotMounted => SysError::ENODEV,
        fxfs::FxfsError::InvalidPath => SysError::EINVAL,
        fxfs::FxfsError::NotFound => SysError::ENOENT,
        fxfs::FxfsError::AlreadyExists => SysError::EEXIST,
        fxfs::FxfsError::NoSpace => SysError::ENOMEM,
        fxfs::FxfsError::NotDirectory => SysError::ENOTDIR,
        fxfs::FxfsError::IsDirectory => SysError::EISDIR,
        fxfs::FxfsError::NotFile => SysError::EISDIR,
        fxfs::FxfsError::InvalidOffset => SysError::EINVAL,
        fxfs::FxfsError::StorageUnavailable | fxfs::FxfsError::StorageCorrupt => SysError::EIO,
        fxfs::FxfsError::PermissionDenied => SysError::EPERM,
    }
}

fn linux_prepare_fxfs_cursor(
    path: &str,
    object_type: ObjectType,
    flags: usize,
    _access_mode: usize,
) -> Result<Option<fxfs::FxfsCursor>, SysError> {
    if object_type != ObjectType::LinuxFile {
        return Ok(None);
    }

    let exists_in_fxfs = fxfs::attrs(path).is_ok();
    let create = flags & LINUX_O_CREAT != 0;
    let exclusive = flags & LINUX_O_EXCL != 0;
    if exists_in_fxfs && create && exclusive {
        return Err(SysError::EEXIST);
    }

    if !exists_in_fxfs {
        if create {
            fxfs::write_file(path, &[]).map_err(linux_fxfs_error)?;
        } else if linux_path_visible(path) {
            return Ok(None);
        } else {
            return Err(SysError::ENOENT);
        }
    } else if flags & LINUX_O_TRUNC != 0 {
        fxfs::write_file(path, &[]).map_err(linux_fxfs_error)?;
    }

    let mut cursor = fxfs::open_cursor(path).map_err(linux_fxfs_error)?;
    if flags & LINUX_O_APPEND != 0 {
        let attrs = fxfs::attrs(path).map_err(linux_fxfs_error)?;
        fxfs::seek_cursor(&mut cursor, attrs.size).map_err(linux_fxfs_error)?;
    }
    Ok(Some(cursor))
}

pub fn linux_container_stats() -> LinuxContainerStats {
    let Ok(pid) = linux_resource_pid() else {
        return LinuxContainerStats {
            cap_effective: LINUX_CAP_FULL_SET,
            cap_permitted: LINUX_CAP_FULL_SET,
            ..LinuxContainerStats::default()
        };
    };
    memory_state().linux_container_stats(pid)
}

pub fn reset_linux_container_state() {
    let Ok(pid) = linux_resource_pid() else {
        return;
    };
    memory_state().process_resources_mut(pid).container = LinuxProcessContainerState::new();
}

pub(crate) fn register_linux_initial_stack(address: usize, len: usize) -> bool {
    linux_process_memory::register_initial_stack(address, len).is_ok()
}

pub fn reset_linux_process_state() {
    // Capture the owner before task reset clears the Linux process table.
    let pid = linux_process::current_pid().ok();
    linux_futex::reset();
    linux_mqueue::reset();
    linux_epoll_reset();
    // Stop all user scheduler threads before tearing down their address space.
    linux_task::reset();
    if let Some(pid) = pid {
        // This thread is still on its kernel stack. The address space is
        // freed after the next context switch.
        let _ = linux_process_memory::unregister_after_switch(pid);
    }
    linux_process_memory::reset_launch();
    linux_record_lock::reset();
    let released_handles = memory_state().reset_linux_process_state();
    for handle in released_handles {
        let _ = sys_handle_close(handle);
    }
    reset_linux_signal_timer_state();
}

fn mmu_flags_from_vm_options(options: VmOptions) -> MmuFlags {
    let mut flags = MmuFlags::USER;

    if options.contains(VmOptions::PERM_READ) {
        flags |= MmuFlags::READ;
    }
    if options.contains(VmOptions::PERM_WRITE) {
        flags |= MmuFlags::WRITE;
    }
    if options.contains(VmOptions::PERM_EXECUTE) {
        flags |= MmuFlags::EXECUTE;
    }
    if flags == MmuFlags::USER {
        flags |= MmuFlags::READ;
    }

    flags
}

pub fn memory_syscall_stats() -> MemorySyscallStats {
    memory_state().stats()
}

pub fn memory_map_snapshot() -> MemoryMapSnapshot {
    memory_state().memory_map_snapshot()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PosixResourceSnapshot {
    pub processes: usize,
    pub scheduler_threads: usize,
    pub linux_mappings: usize,
    pub linux_processes: usize,
    pub linux_zombies: usize,
    pub private_pages: usize,
    pub shared_pages: usize,
    pub page_table_pages: usize,
    pub linux_fds: usize,
    pub linux_shared_memory: usize,
    pub kernel_handles: usize,
    pub timers: usize,
    pub aio_requests: usize,
    pub ipc_objects: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct MemoryResourceCounts {
    linux_mappings: usize,
    linux_fds: usize,
    linux_shared_memory: usize,
    kernel_handles: usize,
    real_timers: usize,
}

fn memory_resource_counts() -> MemoryResourceCounts {
    unsafe {
        match MEMORY_SYSCALL_STATE.as_ref() {
            Some(state) => MemoryResourceCounts {
                linux_mappings: linux_process_memory::total_mapping_count(),
                linux_fds: state
                    .linux_process_resources
                    .iter()
                    .map(|resources| resources.descriptors.len())
                    .sum(),
                linux_shared_memory: state.linux_shared_memory.len(),
                kernel_handles: syscall_logic::logical_memory_handle_count(Some(
                    state.handles.len(),
                )),
                real_timers: state
                    .linux_process_resources
                    .iter()
                    .filter(|resources| resources.real_timer_deadline_tick != LINUX_TIMER_DISABLED)
                    .count(),
            },
            None => MemoryResourceCounts {
                kernel_handles: syscall_logic::logical_memory_handle_count(None),
                ..MemoryResourceCounts::default()
            },
        }
    }
}

fn linux_aio_request_count() -> usize {
    // The AIO entry points do not allocate request state; active requests are invariantly zero.
    0
}

pub fn posix_resource_snapshot() -> PosixResourceSnapshot {
    let memory_counts = memory_resource_counts();
    let linux_process_counts = linux_process::resource_counts();
    let compat_counts = compat::posix_resource_counts();
    PosixResourceSnapshot {
        processes: crate::kernel_lowlevel::memory::process_manager().active_processes(),
        scheduler_threads: crate::kernel_objects::scheduler::scheduler().active_threads(),
        linux_mappings: memory_counts.linux_mappings,
        linux_processes: linux_process_counts.linux_processes,
        linux_zombies: linux_process_counts.linux_zombies,
        private_pages: linux_process_counts.private_pages,
        shared_pages: linux_process_counts.shared_pages,
        page_table_pages: linux_process_counts.page_table_pages,
        linux_fds: memory_counts.linux_fds,
        linux_shared_memory: memory_counts.linux_shared_memory,
        kernel_handles: memory_counts.kernel_handles,
        timers: compat_counts.timers + memory_counts.real_timers,
        aio_requests: linux_aio_request_count(),
        ipc_objects: compat_counts.ipc_objects,
    }
}

pub fn memory_root_vmar_handle() -> u32 {
    memory_state().root_vmar_handle
}

fn channel_handle_known(handle: u32) -> bool {
    channel::channel_table()
        .get_channel(HandleValue(handle))
        .is_some()
}

fn handle_known_type(handle: u32) -> Option<ObjectType> {
    if syscall_logic::handle_invalid(handle, INVALID_HANDLE) {
        return None;
    }
    let state = memory_state();
    if state.live_handle_known(handle) {
        let obj_type = state.handle_object_type(handle)?;
        return Some(obj_type);
    }
    if channel_handle_known(handle) {
        return Some(ObjectType::Channel);
    }
    if fifo::fifo_table().contains(HandleValue(handle)) {
        return Some(ObjectType::Fifo);
    }
    if port::port_table().contains(HandleValue(handle)) {
        return Some(ObjectType::Port);
    }
    if socket::socket_table().contains(HandleValue(handle)) {
        return Some(ObjectType::Socket);
    }
    if hypervisor::hypervisor().contains_handle(HandleValue(handle)) {
        return Some(ObjectType::Hypervisor);
    }
    compat::table().object_type(HandleValue(handle))
}

fn handle_known_rights(handle: u32) -> Option<u32> {
    let obj_type = handle_known_type(handle)?;
    if memory_state().live_handle_known(handle) {
        let rights = memory_state().handle_rights(handle)?;
        return Some(rights);
    }
    if let Some(rights) = channel::channel_table().rights(HandleValue(handle)) {
        return Some(rights);
    }
    if let Some(rights) = fifo::fifo_table().rights(HandleValue(handle)) {
        return Some(rights);
    }
    if let Some(rights) = port::port_table().rights(HandleValue(handle)) {
        return Some(rights);
    }
    if let Some(rights) = socket::socket_table().rights(HandleValue(handle)) {
        return Some(rights);
    }
    if hypervisor::hypervisor().contains_handle(HandleValue(handle)) {
        return Some(crate::kernel_objects::default_rights_for_object(
            ObjectType::Hypervisor,
        ));
    }
    compat::table().rights(HandleValue(handle)).or(Some(
        crate::kernel_objects::default_rights_for_object(obj_type),
    ))
}

fn handle_has_rights(handle: u32, required: u32) -> bool {
    handle_known_rights(handle)
        .map(|rights| crate::kernel_objects::rights_contain(rights, required))
        .unwrap_or(false)
}

fn kernel_object_handle_known(handle: u32) -> bool {
    handle_known_type(handle).is_some()
}

fn object_signal_state(handle: u32) -> ZxResult<u32> {
    let state = memory_state();
    if state.live_handle_known(handle) {
        let record = state.handle_record(handle).ok_or(ZxError::ErrNotFound)?;
        if record.obj_type == ObjectType::Channel {
            let channel_signal = channel::channel_table()
                .get_channel(HandleValue(record.object_handle))
                .map(|channel| channel.get_signal_state(HandleValue(record.object_handle)))
                .ok_or(ZxError::ErrNotFound)?;
            return Ok(channel_signal | state.get_signal_value(handle));
        }
        return Ok(state.get_signal_value(handle));
    }

    let channel_signal = channel::channel_table()
        .get_channel(HandleValue(handle))
        .map(|channel| channel.get_signal_state(HandleValue(handle)));

    if let Some(channel_signal) = channel_signal {
        Ok(channel_signal | memory_state().get_signal_value(handle))
    } else if let Some(signals) = fifo::fifo_table().signals(HandleValue(handle)) {
        Ok(signals | memory_state().get_signal_value(handle))
    } else if let Some(signals) = port::port_table().signals(HandleValue(handle)) {
        Ok(signals | memory_state().get_signal_value(handle))
    } else if let Some(signals) = socket::socket_table().signals(HandleValue(handle)) {
        Ok(signals | memory_state().get_signal_value(handle))
    } else if let Some(signals) = compat::table().signals(HandleValue(handle)) {
        Ok(signals | memory_state().get_signal_value(handle))
    } else {
        Err(ZxError::ErrNotFound)
    }
}

fn set_object_signal_state(handle: u32, clear_mask: u32, set_mask: u32) -> ZxResult<u32> {
    let user_signals_allowed =
        syscall_logic::signal_mask_allowed(clear_mask, set_mask, syscall_logic::user_signal_mask());

    let updated = if memory_state().live_handle_known(handle) {
        if !user_signals_allowed {
            return Err(ZxError::ErrInvalidArgs);
        }
        Ok(memory_state().update_signal_value(handle, clear_mask, set_mask))
    } else if channel_handle_known(handle) {
        if !user_signals_allowed {
            return Err(ZxError::ErrInvalidArgs);
        }
        Ok(memory_state().update_signal_value(handle, clear_mask, set_mask))
    } else if fifo::fifo_table().contains(HandleValue(handle)) {
        if !user_signals_allowed {
            return Err(ZxError::ErrInvalidArgs);
        }
        fifo::fifo_table()
            .update_signals(HandleValue(handle), clear_mask, set_mask)
            .ok_or(ZxError::ErrNotFound)
    } else if port::port_table().contains(HandleValue(handle)) {
        if !user_signals_allowed {
            return Err(ZxError::ErrInvalidArgs);
        }
        port::port_table()
            .update_signals(HandleValue(handle), clear_mask, set_mask)
            .ok_or(ZxError::ErrNotFound)
    } else if socket::socket_table().contains(HandleValue(handle)) {
        if !user_signals_allowed {
            return Err(ZxError::ErrInvalidArgs);
        }
        socket::socket_table()
            .update_signals(HandleValue(handle), clear_mask, set_mask)
            .ok_or(ZxError::ErrNotFound)
    } else if compat::handle_known(HandleValue(handle)) {
        compat::table().update_signals_checked(HandleValue(handle), clear_mask, set_mask)
    } else {
        Err(ZxError::ErrNotFound)
    }?;

    port::port_table().notify_signal(HandleValue(handle), updated);
    Ok(updated)
}

fn monotonic_nanos() -> u64 {
    crate::kernel_lowlevel::timer::get_nanoseconds()
}

fn linux_realtime_nanos() -> Result<u64, SysError> {
    syscall_logic::linux_realtime_from_offset(
        monotonic_nanos(),
        LINUX_REALTIME_OFFSET_NANOS.load(Ordering::SeqCst),
    )
    .ok_or(SysError::EOVERFLOW)
}

fn linux_cpu_clock_nanos() -> Result<u64, SysError> {
    syscall_logic::linux_realtime_from_offset(
        monotonic_nanos(),
        LINUX_CPU_CLOCK_OFFSET_NANOS.load(Ordering::SeqCst),
    )
    .ok_or(SysError::EOVERFLOW)
}

fn linux_cpu_start_tick() -> u64 {
    scheduler::scheduler().get_tick_count()
}

fn linux_process_elapsed_ticks(pid: usize) -> isize {
    let Some(resources) = memory_state().process_resources(pid) else {
        return scheduler::scheduler().get_tick_count() as isize;
    };
    let elapsed = linux_cpu_start_tick().saturating_sub(resources.cpu_start_tick);
    isize::try_from(elapsed).unwrap_or(isize::MAX)
}

fn linux_current_cpu_clock_nanos() -> Result<u64, SysError> {
    let pid = linux_resource_pid()?;
    let Some(resources) = memory_state().process_resources(pid) else {
        return linux_cpu_clock_nanos();
    };
    let elapsed = monotonic_nanos().saturating_sub(resources.cpu_start_nanos);
    syscall_logic::linux_realtime_from_offset(elapsed, resources.cpu_clock_offset_nanos)
        .ok_or(SysError::EOVERFLOW)
}

fn set_linux_current_cpu_clock_nanos(requested_nanos: u64) -> Result<(), SysError> {
    let pid = linux_resource_pid()?;
    let start_nanos = memory_state()
        .process_resources(pid)
        .map(|resources| resources.cpu_start_nanos);
    if let Some(start_nanos) = start_nanos {
        let elapsed = monotonic_nanos().saturating_sub(start_nanos);
        let offset = i128::from(requested_nanos) - i128::from(elapsed);
        let offset = i64::try_from(offset).map_err(|_| SysError::EOVERFLOW)?;
        memory_state()
            .process_resources_mut(pid)
            .cpu_clock_offset_nanos = offset;
        return Ok(());
    }

    let offset = i128::from(requested_nanos) - i128::from(monotonic_nanos());
    let offset = i64::try_from(offset).map_err(|_| SysError::EOVERFLOW)?;
    LINUX_CPU_CLOCK_OFFSET_NANOS.store(offset, Ordering::SeqCst);
    Ok(())
}

pub(crate) fn record_linux_child_cpu_usage(parent_pid: usize, child_pid: usize) {
    if parent_pid == 0 || parent_pid == child_pid {
        return;
    }
    let child_ticks = linux_process_elapsed_ticks(child_pid).max(1);
    let Some(parent) = memory_state().process_resources_mut_if_exists(parent_pid) else {
        return;
    };
    parent.child_user_ticks = parent.child_user_ticks.saturating_add(child_ticks);
}

fn linux_dynamic_cpu_clock_current_ids(clock_id: usize) -> Option<(usize, usize)> {
    let Some(pid) = syscall_logic::linux_cpu_clock_id_pid(clock_id) else {
        return None;
    };
    if pid == 0 {
        return Some((0, 0));
    }
    let current_pid = linux_process::current_pid().ok()?;
    let current_tid = linux_task::current_tid().ok()?;
    Some((current_pid, current_tid))
}

fn linux_cpu_clock_id_valid_for_current(clock_id: usize) -> bool {
    let Some((current_pid, current_tid)) = linux_dynamic_cpu_clock_current_ids(clock_id) else {
        return false;
    };
    syscall_logic::linux_cpu_clock_id_valid_for_current_ids(clock_id, current_pid, current_tid)
}

fn linux_clock_id_valid_for_current(clock_id: usize) -> bool {
    let Some((current_pid, current_tid)) = linux_dynamic_cpu_clock_current_ids(clock_id) else {
        return clock_id <= CLOCK_BOOTTIME;
    };
    syscall_logic::linux_clock_id_valid_for_current_ids(clock_id, current_pid, current_tid)
}

fn linux_posix_clock_settable_for_current(clock_id: usize) -> bool {
    let Some((current_pid, current_tid)) = linux_dynamic_cpu_clock_current_ids(clock_id) else {
        return syscall_logic::linux_posix_clock_settable_for_current_ids(clock_id, 0, 0);
    };
    syscall_logic::linux_posix_clock_settable_for_current_ids(clock_id, current_pid, current_tid)
}

/// `CLOCK_REALTIME` may move only for a root caller who still holds
/// `CAP_SYS_TIME`. A missing process record is the default root credential
/// (`euid == 0` and the full capability set), matching `geteuid` and `capget`.
fn linux_current_can_set_system_time() -> bool {
    let Ok(pid) = linux_resource_pid() else {
        return false;
    };
    let (effective_uid, cap_effective) = match memory_state().process_resources(pid) {
        Some(resources) => (
            resources.credentials.effective_uid,
            resources.container.cap_effective,
        ),
        None => (0, LINUX_CAP_FULL_SET),
    };
    syscall_logic::linux_can_set_system_time(effective_uid, cap_effective)
}

fn linux_posix_timer_clock_for_current(clock_id: usize) -> Option<LinuxPosixClock> {
    let current_pid = linux_process::current_pid().ok()?;
    let current_tid = linux_task::current_tid().ok()?;
    syscall_logic::linux_posix_timer_clock_for_current_ids(clock_id, current_pid, current_tid)
}

fn linux_clock_nanoseconds(clock_id: usize) -> Result<u64, SysError> {
    match clock_id {
        CLOCK_REALTIME | CLOCK_REALTIME_COARSE => linux_realtime_nanos(),
        CLOCK_PROCESS_CPUTIME_ID | CLOCK_THREAD_CPUTIME_ID => linux_current_cpu_clock_nanos(),
        CLOCK_MONOTONIC | CLOCK_MONOTONIC_RAW | CLOCK_MONOTONIC_COARSE | CLOCK_BOOTTIME => {
            Ok(monotonic_nanos())
        }
        _ if linux_cpu_clock_id_valid_for_current(clock_id) => linux_current_cpu_clock_nanos(),
        _ => Err(SysError::EINVAL),
    }
}

fn linux_timeval_is_zero(timeval: LinuxTimeval) -> bool {
    timeval.tv_sec == 0 && timeval.tv_usec == 0
}

fn linux_timeval_to_ticks(timeval: LinuxTimeval) -> u64 {
    if timeval.tv_sec < 0 || timeval.tv_usec < 0 {
        return 0;
    }
    let seconds = timeval.tv_sec as u64;
    let micros = timeval.tv_usec as u64;
    seconds.saturating_mul(LINUX_TIMER_HZ).saturating_add(
        micros
            .saturating_mul(LINUX_TIMER_HZ)
            .saturating_add(999_999)
            / 1_000_000,
    )
}

fn linux_timeval_from_ticks(ticks: u64) -> LinuxTimeval {
    LinuxTimeval {
        tv_sec: (ticks / LINUX_TIMER_HZ) as i64,
        tv_usec: ((ticks % LINUX_TIMER_HZ) * 1_000_000 / LINUX_TIMER_HZ) as i64,
    }
}

pub fn reset_linux_signal_timer_state() {
    let _ = linux_process::reset_current_signal_state();
    LINUX_SIGNAL_TRAMPOLINE.store(0, Ordering::SeqCst);
    LINUX_REALTIME_OFFSET_NANOS.store(LINUX_DEFAULT_REALTIME_OFFSET_NANOS, Ordering::SeqCst);
    LINUX_CPU_CLOCK_OFFSET_NANOS.store(0, Ordering::SeqCst);
}

fn linux_signal_bit(signum: usize) -> u64 {
    linux_task::linux_signal_bit(signum)
}

fn linux_uncatchable_signal_mask() -> u64 {
    linux_signal_bit(9) | linux_signal_bit(19)
}

fn linux_signal_action(signum: usize) -> Result<LinuxKernelSigaction, SysError> {
    with_linux_process_signal_state(|actions, _| actions[signum])
}

fn linux_signal_action_for(pid: usize, signum: usize) -> Result<LinuxKernelSigaction, SysError> {
    with_linux_process_signal_state_for(pid, |actions, _| actions[signum])
}

fn linux_signal_disposition(signum: usize) -> Result<LinuxSignalDisposition, SysError> {
    Ok(linux_task::linux_signal_disposition(
        linux_signal_action(signum)?.handler,
        signum,
    ))
}

fn linux_signal_disposition_for(
    pid: usize,
    signum: usize,
) -> Result<LinuxSignalDisposition, SysError> {
    Ok(linux_task::linux_signal_disposition(
        linux_signal_action_for(pid, signum)?.handler,
        signum,
    ))
}

fn store_linux_signal_action(signum: usize, action: LinuxKernelSigaction) -> Result<(), SysError> {
    let tgid = linux_resource_pid()?;
    with_linux_process_signal_state(|actions, _| {
        actions[signum] = LinuxKernelSigaction {
            mask: action.mask & !linux_uncatchable_signal_mask(),
            ..action
        };
    })?;
    if action.handler == LINUX_SIG_IGN {
        discard_process_linux_signal(signum);
        linux_task::discard_signal(tgid, signum);
    }
    Ok(())
}

fn ensure_linux_signal_trampoline() -> Result<usize, SysError> {
    let existing = LINUX_SIGNAL_TRAMPOLINE.load(Ordering::SeqCst) as usize;
    if existing != 0 {
        return Ok(existing);
    }

    let mapped = sys_mmap(
        0,
        LINUX_SIGNAL_TRAMPOLINE_BYTES,
        MmapProt::READ.bits() | MmapProt::WRITE.bits(),
        MmapFlags::PRIVATE.bits() | MmapFlags::ANONYMOUS.bits(),
        0,
        0,
    )?;
    #[cfg(target_arch = "aarch64")]
    let instructions = [0xd63f_0200u32, 0xd280_1168, 0xd400_0001, 0xd420_0000];
    #[cfg(target_arch = "riscv64")]
    let instructions = [0x08b0_0893u32, 0x0000_0073, 0x0010_0073, 0x0000_0013];
    #[cfg(not(any(target_arch = "aarch64", target_arch = "riscv64")))]
    let instructions = [0u32; 4];
    let mut instruction_bytes = [0u8; 16];
    for (index, instruction) in instructions.iter().enumerate() {
        instruction_bytes[index * 4..index * 4 + 4].copy_from_slice(&instruction.to_ne_bytes());
    }
    linux_copy_to_user(mapped, &instruction_bytes)?;
    crate::kernel_lowlevel::cpu::sync_instruction_cache();
    sys_mprotect(
        mapped,
        PAGE_SIZE,
        MmapProt::READ.bits() | MmapProt::EXEC.bits(),
    )?;
    LINUX_SIGNAL_TRAMPOLINE.store(mapped as u64, Ordering::SeqCst);
    Ok(mapped)
}

fn linux_signal_record_from_user(
    signum: usize,
    info: usize,
) -> Result<LinuxPendingSignal, SysError> {
    if !linux_signal_user_range_readable(info, LINUX_SIGNAL_INFO_BYTES) {
        return Err(SysError::EFAULT);
    }
    let mut record = LinuxPendingSignal::EMPTY;
    record.signum = signum;
    record.has_info = true;
    linux_copy_from_user(info, &mut record.info)?;
    Ok(record)
}

fn linux_sigchld_child_state_record(
    child_pid: usize,
    status: i32,
    code: i32,
) -> LinuxPendingSignal {
    debug_assert!(matches!(code, LINUX_CLD_STOPPED | LINUX_CLD_CONTINUED));
    let mut record = LinuxPendingSignal::standard(LINUX_SIGCHLD);
    record.has_info = true;
    record.info[LINUX_SIGINFO_SIGNO_OFF..LINUX_SIGINFO_SIGNO_OFF + 4]
        .copy_from_slice(&(LINUX_SIGCHLD as i32).to_ne_bytes());
    record.info[LINUX_SIGINFO_CODE_OFF..LINUX_SIGINFO_CODE_OFF + 4]
        .copy_from_slice(&code.to_ne_bytes());
    record.info[LINUX_SIGINFO_CHILD_PID_OFF..LINUX_SIGINFO_CHILD_PID_OFF + 4]
        .copy_from_slice(&(child_pid as i32).to_ne_bytes());
    record.info[LINUX_SIGINFO_CHILD_STATUS_OFF..LINUX_SIGINFO_CHILD_STATUS_OFF + 4]
        .copy_from_slice(&status.to_ne_bytes());
    record
}

fn linux_timer_signal_record(
    signum: usize,
    pid: usize,
    timer_id: u32,
    overrun: u64,
    signal_value: usize,
) -> LinuxPendingSignal {
    let mut record = LinuxPendingSignal::standard(signum);
    record.has_info = true;
    record.timer_pid = pid;
    record.timer_id = timer_id;
    record.info[LINUX_SIGINFO_SIGNO_OFF..LINUX_SIGINFO_SIGNO_OFF + 4]
        .copy_from_slice(&(signum as i32).to_ne_bytes());
    record.info[LINUX_SIGINFO_CODE_OFF..LINUX_SIGINFO_CODE_OFF + 4]
        .copy_from_slice(&LINUX_SI_TIMER.to_ne_bytes());
    record.info[LINUX_SIGINFO_TIMER_ID_OFF..LINUX_SIGINFO_TIMER_ID_OFF + 4]
        .copy_from_slice(&(timer_id as i32).to_ne_bytes());
    let overrun = i32::try_from(overrun).unwrap_or(i32::MAX);
    record.info[LINUX_SIGINFO_TIMER_OVERRUN_OFF..LINUX_SIGINFO_TIMER_OVERRUN_OFF + 4]
        .copy_from_slice(&overrun.to_ne_bytes());
    record.info[LINUX_SIGINFO_TIMER_VALUE_OFF
        ..LINUX_SIGINFO_TIMER_VALUE_OFF + core::mem::size_of::<usize>()]
        .copy_from_slice(&signal_value.to_ne_bytes());
    record
}

fn queue_linux_sigchld_child_state(
    parent_pid: usize,
    child_pid: usize,
    status: i32,
    code: i32,
) -> Result<(), SysError> {
    let action = linux_signal_action_for(parent_pid, LINUX_SIGCHLD)?;
    if action.flags & LINUX_SA_NOCLDSTOP != 0 {
        return Ok(());
    }
    if linux_task::linux_signal_disposition(action.handler, LINUX_SIGCHLD)
        == LinuxSignalDisposition::Ignore
    {
        return Ok(());
    }
    queue_process_linux_signal_and_wake(
        parent_pid,
        linux_sigchld_child_state_record(child_pid, status, code),
    )
}

fn with_linux_process_signal_state<R>(
    operation: impl FnOnce(
        &mut [LinuxKernelSigaction; LINUX_MAX_SIGNAL + 1],
        &mut LinuxPendingSignals,
    ) -> R,
) -> Result<R, SysError> {
    if crate::kernel_lowlevel::smp::LINUX_SIGNAL_STATE_CPU0_ONLY
        && !crate::kernel_lowlevel::smp::is_boot_cpu()
    {
        return Err(SysError::EINVAL);
    }
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    compiler_fence(Ordering::SeqCst);
    let pid = linux_resource_pid()?;
    let result = linux_process::with_signal_state(pid, operation);
    compiler_fence(Ordering::SeqCst);
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    result
}

fn with_linux_process_signal_state_for<R>(
    pid: usize,
    operation: impl FnOnce(
        &mut [LinuxKernelSigaction; LINUX_MAX_SIGNAL + 1],
        &mut LinuxPendingSignals,
    ) -> R,
) -> Result<R, SysError> {
    if crate::kernel_lowlevel::smp::LINUX_SIGNAL_STATE_CPU0_ONLY
        && !crate::kernel_lowlevel::smp::is_boot_cpu()
    {
        return Err(SysError::EINVAL);
    }
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    compiler_fence(Ordering::SeqCst);
    let result = linux_process::with_signal_state(pid, operation);
    compiler_fence(Ordering::SeqCst);
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    result
}

fn with_linux_process_pending<R>(
    operation: impl FnOnce(&mut LinuxPendingSignals) -> R,
) -> Result<R, SysError> {
    with_linux_process_signal_state(|_, pending| operation(pending))
}

fn linux_signal_route_error(error: linux_task::LinuxSignalRouteError) -> SysError {
    match error {
        linux_task::LinuxSignalRouteError::NoSuchTask => SysError::ESRCH,
        linux_task::LinuxSignalRouteError::InvalidSignal
        | linux_task::LinuxSignalRouteError::InvalidReservation => SysError::EINVAL,
        linux_task::LinuxSignalRouteError::QueueFull => SysError::EAGAIN,
    }
}

fn queue_process_linux_signal(record: LinuxPendingSignal) -> Result<(), SysError> {
    with_linux_process_pending(|pending| pending.queue(record).map_err(linux_signal_route_error))?
}

fn queue_process_linux_signal_for(tgid: usize, record: LinuxPendingSignal) -> Result<(), SysError> {
    with_linux_process_signal_state_for(tgid, |_, pending| {
        pending.queue(record).map_err(linux_signal_route_error)
    })?
}

fn reserve_process_linux_signal(
    record: LinuxPendingSignal,
) -> Result<Option<LinuxPendingSignalReservation>, SysError> {
    with_linux_process_pending(|pending| {
        pending
            .reserve_direct(record)
            .map_err(linux_signal_route_error)
    })?
}

fn discard_process_linux_signal(signum: usize) {
    let _ = with_linux_process_pending(|pending| pending.discard(signum));
}

fn discard_pending_linux_stop_signals(tgid: usize) {
    let _ = with_linux_process_signal_state_for(tgid, |_, pending| {
        pending.discard_stop_signals();
    });
    for signum in linux_task::LINUX_STOP_SIGNAL_FIRST..=linux_task::LINUX_STOP_SIGNAL_LAST {
        linux_task::discard_signal(tgid, signum);
    }
}

fn discard_pending_linux_continue_signal(tgid: usize) {
    let _ = with_linux_process_signal_state_for(tgid, |_, pending| {
        pending.discard(LINUX_SIGCONT);
    });
    linux_task::discard_signal(tgid, LINUX_SIGCONT);
}

fn cancel_opposing_linux_stop_continue_signals(tgid: usize, signum: usize) {
    if signum == LINUX_SIGCONT {
        discard_pending_linux_stop_signals(tgid);
    } else if (linux_task::LINUX_STOP_SIGNAL_FIRST..=linux_task::LINUX_STOP_SIGNAL_LAST)
        .contains(&signum)
    {
        discard_pending_linux_continue_signal(tgid);
    }
}

fn process_pending_linux_signal_mask() -> u64 {
    with_linux_process_pending(|pending| pending.pending_mask()).unwrap_or(0)
}

#[derive(Clone, Copy)]
struct LinuxDeliverableSignal {
    record: LinuxPendingSignal,
    source: LinuxPendingSignalSource,
    reservation: Option<LinuxPendingSignalReservation>,
}

fn take_process_linux_signal(
    mask: u64,
) -> Option<(LinuxPendingSignal, LinuxPendingSignalReservation)> {
    with_linux_process_pending(|pending| {
        pending.take_eligible_reserved(|signum| {
            // Process-directed signals are pending for the whole process. Any
            // currently running thread that does not block the signal may
            // consume the pending record; pinning it to the first eligible
            // thread can starve delivery behind a higher-priority thread.
            mask & linux_signal_bit(signum) == 0
        })
    })
    .ok()
    .flatten()
}

fn peek_process_linux_signal_matching(wait_mask: u64) -> Option<LinuxPendingSignal> {
    with_linux_process_pending(|pending| pending.peek_matching(wait_mask))
        .ok()
        .flatten()
}

fn take_process_linux_signal_matching(
    wait_mask: u64,
) -> Option<(LinuxPendingSignal, LinuxPendingSignalReservation)> {
    with_linux_process_pending(|pending| pending.take_matching_reserved(wait_mask))
        .ok()
        .flatten()
}

fn take_selected_linux_signal(
    source: LinuxPendingSignalSource,
    signum: usize,
) -> Result<Option<LinuxDeliverableSignal>, SysError> {
    let selected = match source {
        LinuxPendingSignalSource::Task => {
            linux_task::take_current_matching_signal(linux_signal_bit(signum))?
        }
        LinuxPendingSignalSource::Process => {
            take_process_linux_signal_matching(linux_signal_bit(signum))
        }
    };
    Ok(
        selected.map(|(record, reservation)| LinuxDeliverableSignal {
            record,
            source,
            reservation: Some(reservation),
        }),
    )
}

fn take_unblocked_linux_signal() -> Option<LinuxDeliverableSignal> {
    if let Ok(Some((record, reservation))) = linux_task::take_current_unblocked_signal() {
        return Some(LinuxDeliverableSignal {
            record,
            source: LinuxPendingSignalSource::Task,
            reservation: Some(reservation),
        });
    }
    let mask = linux_task::with_current_signal_state(|signal_state| signal_state.mask).ok()?;
    take_process_linux_signal(mask).map(|(record, reservation)| LinuxDeliverableSignal {
        record,
        source: LinuxPendingSignalSource::Process,
        reservation: Some(reservation),
    })
}

fn update_process_linux_signals_and_handoff(
    operation: impl FnOnce(&mut LinuxPendingSignals) -> Result<(), linux_task::LinuxSignalRouteError>,
) -> Result<(), SysError> {
    let tgid = linux_process::current_pid()?;
    let mut wakes = [None; linux_task::LINUX_TASK_LIMIT];
    let result = linux_task::with_task_and_process_signals(tgid, |tasks, _actions, pending| {
        operation(pending)?;
        for wake in &mut wakes {
            let Some((target, reason)) = tasks.handoff_process_pending_signal_for(tgid, pending)?
            else {
                break;
            };
            *wake = Some((target.tid, target.scheduler_thread, reason));
        }
        Ok(())
    })?;
    for wake in wakes.into_iter().flatten() {
        let (tid, scheduler_thread, reason) = wake;
        let _ = linux_task::wake_signal_waiter(tid, scheduler_thread, reason);
    }
    result.map_err(linux_signal_route_error)
}

fn poll_current_signal_wait_after_wake(
) -> Result<linux_task::SignalWaitPoll<LinuxSignalWait>, SysError> {
    let outcome = linux_task::take_current_signal_wait_outcome()?;
    let mut abort_error = None;
    let poll = linux_task::poll_root_timeout_signal_wait(
        outcome,
        linux_task::root_timeout_armed(),
        || match linux_task::abort_current_signal_wait() {
            Ok(wait) => wait,
            Err(error) => {
                abort_error = Some(error);
                None
            }
        },
    );
    match abort_error {
        Some(error) => Err(error),
        None => Ok(poll),
    }
}

fn release_aborted_signal_wait(wait: LinuxSignalWait) -> Result<(), SysError> {
    let Some((record, source, reservation)) = linux_task::aborted_signal_wait_reservation(wait)
    else {
        return Ok(());
    };
    requeue_linux_signal(LinuxDeliverableSignal {
        record,
        source,
        reservation: Some(reservation),
    })
}

fn requeue_linux_signal(deliverable: LinuxDeliverableSignal) -> Result<(), SysError> {
    match deliverable.source {
        LinuxPendingSignalSource::Task => {
            let result = linux_task::with_current_signal_state(|signal_state| {
                if let Some(reservation) = deliverable.reservation {
                    signal_state
                        .pending
                        .rollback_reservation(reservation, deliverable.record)
                } else {
                    signal_state.requeue_front(deliverable.record)
                }
            })?;
            result.map_err(linux_signal_route_error)
        }
        LinuxPendingSignalSource::Process => update_process_linux_signals_and_handoff(|pending| {
            if let Some(reservation) = deliverable.reservation {
                pending.rollback_reservation(reservation, deliverable.record)
            } else {
                pending.requeue_front(deliverable.record)
            }
        }),
    }
}

fn acknowledge_linux_timer_notification(record: LinuxPendingSignal) {
    let Some(timer_identity) = record.timer_identity() else {
        return;
    };
    acknowledge_linux_timer_identity(timer_identity);
}

fn acknowledge_linux_timer_identity((pid, timer_id): (usize, u32)) {
    let now_monotonic = monotonic_nanos();
    let now_realtime = linux_realtime_nanos().unwrap_or(now_monotonic);
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    if let Some(timer) = memory_state().linux_timer_mut(pid, timer_id) {
        timer.catch_up_overrun(now_monotonic, now_realtime);
        timer.acknowledge_notification();
    }
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
}

fn commit_linux_signal(deliverable: LinuxDeliverableSignal) -> Result<(), SysError> {
    commit_linux_signal_with_timer_ack(deliverable, true)
}

fn commit_linux_signal_deferred_timer_ack(
    deliverable: LinuxDeliverableSignal,
) -> Result<(), SysError> {
    commit_linux_signal_with_timer_ack(deliverable, false)
}

fn commit_linux_signal_with_timer_ack(
    deliverable: LinuxDeliverableSignal,
    acknowledge_timer: bool,
) -> Result<(), SysError> {
    let record = deliverable.record;
    let Some(reservation) = deliverable.reservation else {
        if acknowledge_timer {
            acknowledge_linux_timer_notification(record);
        }
        return Ok(());
    };
    let result = match deliverable.source {
        LinuxPendingSignalSource::Task => {
            let result = linux_task::with_current_signal_state(|signal_state| {
                signal_state.pending.commit_reservation(reservation)
            })?;
            result.map_err(linux_signal_route_error)
        }
        LinuxPendingSignalSource::Process => update_process_linux_signals_and_handoff(|pending| {
            pending.commit_reservation(reservation)
        }),
    };
    if result.is_ok() && acknowledge_timer {
        acknowledge_linux_timer_notification(record);
    }
    result
}

fn notify_linux_child_state(
    transition: linux_process::LinuxChildStateTransition,
    code: i32,
) -> Result<(), SysError> {
    queue_linux_sigchld_child_state(
        transition.parent_pid,
        transition.child_pid,
        transition.status,
        code,
    )
}

fn stop_current_linux_process_for_signal(signum: usize) -> Result<(), SysError> {
    if let Some(transition) = linux_process::stop_current_child(signum)? {
        notify_linux_child_state(transition, LINUX_CLD_STOPPED)?;
    }
    Ok(())
}

fn continue_linux_process_for_signal(pid: usize) -> Result<(), SysError> {
    if let Some(transition) = linux_process::continue_child(pid)? {
        notify_linux_child_state(transition, LINUX_CLD_CONTINUED)?;
    }
    Ok(())
}

fn interrupt_linux_signal_target(target: linux_task::LinuxTaskCore, signum: usize) {
    if target.state != linux_task::LinuxTaskState::Blocked {
        return;
    }
    match target.block_reason {
        linux_task::LinuxBlockReason::Stopped if signum == LINUX_SIGCONT => {
            let _ = continue_linux_process_for_signal(target.tgid);
            let _ = linux_task::wake_blocked(
                target.tid,
                target.scheduler_thread,
                LinuxBlockReason::Stopped,
            );
        }
        linux_task::LinuxBlockReason::Futex => {
            let _ = linux_futex::interrupt_task(target.tid, target.scheduler_thread);
        }
        linux_task::LinuxBlockReason::Mqueue => {
            let _ = linux_mqueue::interrupt_task(target.tid, target.scheduler_thread);
        }
        linux_task::LinuxBlockReason::RecordLock => {
            let _ = linux_record_lock::interrupt_task(target.tid, target.scheduler_thread);
        }
        linux_task::LinuxBlockReason::Sleep => {
            let interrupts_sleep = linux_signal_disposition_for(target.tgid, signum)
                .is_ok_and(linux_task::linux_signal_interrupts_sleep);
            if interrupts_sleep
                && linux_task::interrupt_sleep(target.tid, target.scheduler_thread, signum)
                && !linux_task::wake_blocked(
                    target.tid,
                    target.scheduler_thread,
                    LinuxBlockReason::Sleep,
                )
            {
                let _ = linux_task::cancel_sleep(target.tid, target.scheduler_thread);
            }
        }
        _ => {}
    }
}

pub(crate) fn queue_process_linux_signal_and_wake(
    tgid: usize,
    record: LinuxPendingSignal,
) -> Result<(), SysError> {
    queue_process_linux_signal_and_wake_at(tgid, record, None)
}

fn queue_process_linux_signal_and_wake_at(
    tgid: usize,
    record: LinuxPendingSignal,
    timer_deadline_nanos: Option<u64>,
) -> Result<(), SysError> {
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let result = (|| {
        cancel_opposing_linux_stop_continue_signals(tgid, record.signum);
        if record.signum == LINUX_SIGCONT {
            // Continue even when SIGCONT is blocked. The signal stays pending
            // until it is unblocked; the default action is never termination.
            let _ = continue_linux_process_for_signal(tgid);
            linux_task::wake_stopped_group(tgid);
        }
        // model: S0
        let route = linux_task::with_task_and_process_signals(tgid, |tasks, _actions, pending| {
            tasks
                .route_process_signal(tgid, record, pending, |table, tgid, signum| {
                    table.process_signal_target_for(tgid, signum)
                })
                .map_err(linux_signal_route_error)
        })??;
        match route {
            linux_task::LinuxProcessSignalRoute::CompletedWait {
                tid,
                scheduler_thread,
                reason,
            } => {
                let _ = linux_task::wake_signal_waiter(tid, scheduler_thread, reason);
                if reason == LinuxBlockReason::SignalWait {
                    if let Some(deadline) = timer_deadline_nanos {
                        linux_task::arm_timer_notify_gate(scheduler_thread, deadline);
                    }
                }
            }
            linux_task::LinuxProcessSignalRoute::Interrupt(target) => {
                interrupt_linux_signal_target(target, record.signum);
            }
            linux_task::LinuxProcessSignalRoute::Done => {}
        }
        Ok(())
    })();
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    result
}

fn queue_directed_linux_signal(
    tgid: Option<usize>,
    tid: usize,
    signum: usize,
    make_record: impl FnOnce() -> Result<LinuxPendingSignal, SysError>,
) -> SysResult {
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let result = (|| {
        let validated_target = linux_task::queue_task_signal(tgid, tid, LinuxPendingSignal::EMPTY)?;
        if signum == 0 {
            return Ok(0);
        }
        if signum == LINUX_SIGKILL {
            return terminate_linux_process_by_signal(validated_target.tgid, signum);
        }
        cancel_opposing_linux_stop_continue_signals(validated_target.tgid, signum);
        match linux_signal_disposition_for(validated_target.tgid, signum)? {
            LinuxSignalDisposition::Ignore => Ok(0),
            LinuxSignalDisposition::Stop
            | LinuxSignalDisposition::Continue
            | LinuxSignalDisposition::Terminate
            | LinuxSignalDisposition::Handled => {
                let record = make_record()?;
                let (target, wake_reason) =
                    linux_task::route_signal_and_complete_wait(tgid, tid, record)?;
                if let Some(
                    reason @ (LinuxBlockReason::SignalWait | LinuxBlockReason::SignalSuspend),
                ) = wake_reason
                {
                    let _ = linux_task::wake_signal_waiter(
                        target.tid,
                        target.scheduler_thread,
                        reason,
                    );
                } else {
                    interrupt_linux_signal_target(target, record.signum);
                }
                Ok(0)
            }
        }
    })();
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    result
}

fn install_linux_signal_handler(
    saved_regs: usize,
    return_pc: u64,
    pending: LinuxPendingSignal,
    action: LinuxKernelSigaction,
    restart: Option<LinuxRestartBlock>,
    context_fault_address: u64,
) -> Result<(), SysError> {
    const LINUX_SA_NODEFER: u64 = 0x4000_0000;

    if saved_regs == 0 {
        return Err(SysError::EFAULT);
    }
    let trampoline = ensure_linux_signal_trampoline()?;
    let saved_registers = unsafe { core::ptr::read(saved_regs as *const [u64; 32]) };
    let user_sp = crate::kernel_lowlevel::cpu::read_user_stack_pointer();
    let pstate = crate::kernel_lowlevel::cpu::read_exception_return_state();
    let prepared = linux_task::with_current_signal_state(|signal_state| {
        if signal_state.frame_depth >= signal_state.frames.len() {
            return None;
        }
        let handler_base_mask = signal_state.mask;
        let previous_mask = signal_state
            .suspend_restore_mask
            .unwrap_or(handler_base_mask);
        let mut handler_mask = handler_base_mask | action.mask;
        if action.flags & LINUX_SA_NODEFER == 0 {
            handler_mask |= linux_signal_bit(pending.signum);
        }
        let alt_stack = signal_state.alt_stack;
        let use_alt_stack = action.flags & LINUX_SA_ONSTACK != 0
            && alt_stack.flags as u64 & (LINUX_SS_DISABLE | LINUX_SS_ONSTACK) == 0;
        let stack_top = if use_alt_stack {
            alt_stack.sp.checked_add(alt_stack.size)? & !0xf
        } else {
            user_sp
        };
        let (frame_sp, info, context) = linux_aarch64_signal_user_frame(stack_top)?;
        Some((
            signal_state.frame_depth,
            handler_base_mask,
            previous_mask,
            handler_mask,
            alt_stack,
            use_alt_stack,
            frame_sp,
            info,
            context,
        ))
    })?;
    let Some((
        frame_depth,
        handler_base_mask,
        previous_mask,
        handler_mask,
        alt_stack,
        use_alt_stack,
        frame_sp,
        info,
        context,
    )) = prepared
    else {
        return Err(SysError::EFAULT);
    };

    let user_frame_bytes = LINUX_SIGNAL_INFO_BYTES
        .checked_add(LINUX_SIGNAL_UCONTEXT_BYTES)
        .ok_or(SysError::EFAULT)?;
    let frame_address = usize::try_from(frame_sp).map_err(|_| SysError::EFAULT)?;
    if !linux_signal_user_range_writable(frame_address, user_frame_bytes) {
        return Err(SysError::EFAULT);
    }
    let mut signal_info = pending.info;
    if !pending.has_info {
        signal_info = [0; LINUX_SIGNAL_INFO_BYTES];
        signal_info[..core::mem::size_of::<i32>()]
            .copy_from_slice(&(pending.signum as i32).to_ne_bytes());
    }
    linux_copy_to_user(info as usize, &signal_info)?;
    linux_zero_user(context as usize, LINUX_SIGNAL_UCONTEXT_BYTES)?;
    let context_core = linux_aarch64_ucontext_core(
        context_fault_address,
        saved_registers,
        user_sp,
        return_pc,
        pstate,
        previous_mask,
        alt_stack,
    );
    linux_copy_to_user(context as usize, &context_core)?;

    let frame = LinuxSignalFrame {
        regs: saved_registers,
        return_pc,
        previous_mask,
        user_sp,
        previous_stack_flags: alt_stack.flags as u64,
        restart,
    };
    let installed = linux_task::with_current_signal_state(|signal_state| {
        if signal_state.frame_depth != frame_depth
            || signal_state.mask != handler_base_mask
            || signal_state.alt_stack != alt_stack
            || signal_state
                .suspend_restore_mask
                .unwrap_or(handler_base_mask)
                != previous_mask
        {
            return false;
        }
        if signal_state.push_frame(frame).is_none() {
            return false;
        }
        if !signal_state.defer_timer_notification(frame_depth, pending.timer_identity()) {
            return false;
        }
        signal_state.suspend_restore_mask = None;
        signal_state.mask = handler_mask & !linux_uncatchable_signal_mask();
        if use_alt_stack {
            signal_state.alt_stack.flags = LINUX_SS_ONSTACK as u32;
        }
        true
    })?;
    if !installed {
        return Err(SysError::EAGAIN);
    }
    let regs = unsafe { &mut *(saved_regs as *mut [u64; 32]) };
    #[cfg(target_arch = "aarch64")]
    {
        regs[0] = pending.signum as u64;
        regs[1] = 0;
        regs[2] = 0;
        regs[16] = action.handler;
        if action.flags & LINUX_SA_SIGINFO != 0 {
            regs[1] = info;
            regs[2] = context;
        }
        crate::kernel_lowlevel::cpu::set_exception_return_pc(trampoline as u64);
    }
    #[cfg(target_arch = "riscv64")]
    {
        // RISC-V trap frames store x1..x31 in ABI order with a0 at slot 8.
        // Return from the handler through the sigreturn trampoline in ra.
        regs[0] = trampoline as u64;
        regs[8] = pending.signum as u64;
        regs[9] = 0;
        regs[10] = 0;
        if action.flags & LINUX_SA_SIGINFO != 0 {
            regs[9] = info;
            regs[10] = context;
        }
        crate::kernel_lowlevel::cpu::set_exception_return_pc(action.handler);
    }
    crate::kernel_lowlevel::cpu::set_user_stack_pointer(frame_sp);
    Ok(())
}

fn deliver_next_linux_signal(saved_regs: usize, return_pc: u64) -> LinuxSignalDeliveryOutcome {
    const LINUX_SA_RESTART: u64 = 0x1000_0000;
    let mut default_stopped = false;
    // Another thread in this process may already have stopped the group.
    // Do not return to userspace until SIGCONT resumes it.
    if linux_process::current()
        .ok()
        .is_some_and(|process| process.stopped)
        && linux_task::block_current(LinuxBlockReason::Stopped).is_ok()
    {
        scheduler::schedule();
    }
    while let Some(deliverable) = take_unblocked_linux_signal() {
        let pending = deliverable.record;
        let signum = pending.signum;
        #[cfg(not(target_arch = "riscv64"))]
        crate::kobj_debug!(
            "posix-timer",
            "deliver signal signum={} saved_frame={:#x}",
            signum,
            saved_regs
        );
        let Ok(action) = linux_signal_action(signum) else {
            return LinuxSignalDeliveryOutcome::Idle;
        };
        let Ok(disposition) = linux_signal_disposition(signum) else {
            return LinuxSignalDeliveryOutcome::Idle;
        };
        match linux_process::linux_signal_delivery_route(
            disposition,
            LinuxSignalDisposition::Ignore,
            LinuxSignalDisposition::Terminate,
        ) {
            linux_process::LinuxSignalDeliveryRoute::Ignore => {
                if commit_linux_signal(deliverable).is_err() {
                    return LinuxSignalDeliveryOutcome::Idle;
                }
                continue;
            }
            linux_process::LinuxSignalDeliveryRoute::TerminateProcess => {
                let _ = linux_task::clear_current_restart_block();
                if commit_linux_signal(deliverable).is_err() {
                    return LinuxSignalDeliveryOutcome::Idle;
                }
                if let Ok(current) = linux_task::current_task() {
                    if let Ok(launch_id) = terminate_linux_process_by_signal(current.tgid, signum) {
                        let launch_id = launch_id as u64;
                        let regs = unsafe { &mut *(saved_regs as *mut [u64; 32]) };
                        #[cfg(target_arch = "riscv64")]
                        {
                            // The trap frame stores x1..x31, so a0 (x10) is
                            // slot 8. Slot 0 is ra and must remain intact.
                            regs[8] = launch_id;
                        }
                        #[cfg(not(target_arch = "riscv64"))]
                        {
                            regs[0] = launch_id;
                        }
                    }
                }
                return LinuxSignalDeliveryOutcome::Idle;
            }
            linux_process::LinuxSignalDeliveryRoute::Handle => {
                // SIG_DFL is not a user handler. Killing the process for that
                // reason is only valid for a catchable signal whose default
                // action is termination. SIGSTOP must stop, and SIGCONT must
                // continue; neither may become WIFSIGNALED.
                if !linux_user_handler_executable(action.handler) {
                    if linux_task::linux_nonexecutable_handler_terminates(signum) {
                        if commit_linux_signal(deliverable).is_err() {
                            return LinuxSignalDeliveryOutcome::Idle;
                        }
                        if let Ok(current) = linux_task::current_task() {
                            if terminate_linux_process_by_signal(current.tgid, signum).is_ok() {
                                return LinuxSignalDeliveryOutcome::Idle;
                            }
                        }
                        return LinuxSignalDeliveryOutcome::Idle;
                    }
                    if !matches!(
                        disposition,
                        LinuxSignalDisposition::Stop | LinuxSignalDisposition::Continue
                    ) {
                        if commit_linux_signal(deliverable).is_err() {
                            return LinuxSignalDeliveryOutcome::Idle;
                        }
                        continue;
                    }
                }
            }
        }
        match disposition {
            LinuxSignalDisposition::Stop => {
                if commit_linux_signal(deliverable).is_err() {
                    return LinuxSignalDeliveryOutcome::Idle;
                }
                if stop_current_linux_process_for_signal(signum).is_err() {
                    return LinuxSignalDeliveryOutcome::Idle;
                }
                if linux_task::block_current(LinuxBlockReason::Stopped).is_err() {
                    return LinuxSignalDeliveryOutcome::Idle;
                }
                default_stopped = true;
                scheduler::schedule();
                continue;
            }
            LinuxSignalDisposition::Continue => {
                if commit_linux_signal(deliverable).is_err() {
                    return LinuxSignalDeliveryOutcome::Idle;
                }
                if let Ok(current) = linux_task::current_task() {
                    let _ = continue_linux_process_for_signal(current.tgid);
                }
                default_stopped = true;
                continue;
            }
            _ => {}
        }
        let restart = linux_task::with_current_signal_state(|signal_state| {
            signal_state.take_restart_for_signal(action.flags & LINUX_SA_RESTART != 0)
        })
        .ok()
        .flatten();
        if install_linux_signal_handler(saved_regs, return_pc, pending, action, restart, 0).is_err()
        {
            if let Some(restart) = restart {
                let _ = linux_task::install_current_restart_block(restart);
            }
            if requeue_linux_signal(deliverable).is_err() {
                return LinuxSignalDeliveryOutcome::Idle;
            }
            return LinuxSignalDeliveryOutcome::Idle;
        }
        if commit_linux_signal_deferred_timer_ack(deliverable).is_err() {
            return LinuxSignalDeliveryOutcome::Idle;
        }
        if action.flags & LINUX_SA_RESETHAND != 0 {
            let _ = store_linux_signal_action(signum, LinuxKernelSigaction::default());
        }
        return LinuxSignalDeliveryOutcome::HandlerInstalled;
    }
    if default_stopped {
        LinuxSignalDeliveryOutcome::DefaultStopped
    } else {
        LinuxSignalDeliveryOutcome::Idle
    }
}

pub(crate) fn deliver_linux_synchronous_memory_fault(
    saved_regs: usize,
    return_pc: u64,
    fault_address: u64,
    access: LinuxMemoryFaultAccess,
) -> Result<(), SysError> {
    if saved_regs == 0 {
        return Err(SysError::EFAULT);
    }
    crate::kobj_debug!(
        "posix-fault",
        "fault pid={} address={:#x} access={:?}",
        linux_process::current_pid().unwrap_or(0),
        fault_address,
        access
    );
    if matches!(access, LinuxMemoryFaultAccess::Write)
        && !matches!(
            linux_process_memory::classify_current_memory_fault(
                fault_address as usize,
                access
            ),
            LinuxMemoryFaultSignal::BusAdrerr
        )
    {
        let cow_result = linux_process_memory::resolve_current_cow_fault(fault_address as usize);
        crate::kobj_debug!(
            "posix-cow",
            "fault pid={} address={:#x} result={:?}",
            linux_process::current_pid().unwrap_or(0),
            fault_address,
            cow_result
        );
        if cow_result.unwrap_or(false) {
            return Ok(());
        }
    }
    crate::user_level::services::security_case::observe_fault(fault_address);
    let current = linux_task::current_task()?;
    let (signum, code) =
        match linux_process_memory::classify_current_memory_fault(fault_address as usize, access) {
            LinuxMemoryFaultSignal::SegvMaperr => (LINUX_SIGSEGV, LINUX_SEGV_MAPERR),
            LinuxMemoryFaultSignal::SegvAccerr => (LINUX_SIGSEGV, LINUX_SEGV_ACCERR),
            LinuxMemoryFaultSignal::BusAdrerr => (LINUX_SIGBUS, LINUX_BUS_ADRERR),
        };
    let pending = LinuxPendingSignal::synchronous_fault(signum, code, fault_address);
    let action = linux_signal_action(signum)?;
    let blocked = linux_task::with_current_signal_state(|signal_state| {
        signal_state.mask & linux_signal_bit(signum) != 0
    })?;
    if linux_task::linux_signal_disposition(action.handler, signum)
        == LinuxSignalDisposition::Handled
        && !blocked
        && linux_user_handler_executable(action.handler)
        && install_linux_signal_handler(saved_regs, return_pc, pending, action, None, fault_address)
            .is_ok()
    {
        if action.flags & LINUX_SA_RESETHAND != 0 {
            let _ = store_linux_signal_action(signum, LinuxKernelSigaction::default());
        }
        return Ok(());
    }

    let launch_id = terminate_linux_process_by_signal(current.tgid, signum)?;
    let regs = unsafe { &mut *(saved_regs as *mut [u64; 32]) };
    #[cfg(target_arch = "riscv64")]
    {
        regs[8] = launch_id as u64;
    }
    #[cfg(not(target_arch = "riscv64"))]
    {
        regs[0] = launch_id as u64;
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum LinuxSignalFrameRestore {
    Return,
    Restart(LinuxRestartBlock),
}

fn apply_linux_restart_block(saved_regs: usize, restart: LinuxRestartBlock) {
    let regs = unsafe { &mut *(saved_regs as *mut [u64; 32]) };
    regs[0] = restart.arguments[0];
    regs[1] = restart.arguments[1];
    regs[2] = restart.arguments[2];
    regs[3] = restart.arguments[3];
    regs[4] = restart.arguments[4];
    regs[5] = restart.arguments[5];
    regs[8] = restart.syscall_number;
    crate::kernel_lowlevel::cpu::set_exception_return_pc(restart.svc_address);
}

fn restore_linux_signal_frame(saved_regs: usize) -> Option<LinuxSignalFrameRestore> {
    let Ok(Some((frame, timer_identity))) = linux_task::with_current_signal_state(|signal_state| {
        let (frame, timer_identity) =
            signal_state.take_requested_frame_with_timer_notification()?;
        signal_state.mask = frame.previous_mask;
        signal_state.alt_stack.flags = frame.previous_stack_flags as u32;
        Some((frame, timer_identity))
    }) else {
        return None;
    };
    if let Some(timer_identity) = timer_identity {
        acknowledge_linux_timer_identity(timer_identity);
    }
    let regs = unsafe { &mut *(saved_regs as *mut [u64; 32]) };
    *regs = frame.regs;
    crate::kernel_lowlevel::cpu::set_user_stack_pointer(frame.user_sp);
    crate::kernel_lowlevel::cpu::set_exception_return_pc(frame.return_pc);
    Some(
        frame
            .restart
            .map(LinuxSignalFrameRestore::Restart)
            .unwrap_or(LinuxSignalFrameRestore::Return),
    )
}

fn apply_current_linux_restart_block(saved_regs: usize) -> bool {
    let restart = linux_task::with_current_signal_state(|signal_state| signal_state.restart_block)
        .ok()
        .flatten();
    let Some(restart) = restart else {
        return false;
    };
    apply_linux_restart_block(saved_regs, restart);
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinuxSignalDeliveryOutcome {
    Idle,
    HandlerInstalled,
    DefaultStopped,
}

#[no_mangle]
pub extern "C" fn complete_linux_signal_syscall_return(saved_regs: usize) {
    if saved_regs == 0 {
        return;
    }
    #[cfg(target_arch = "riscv64")]
    crate::reconcile_riscv_trap_owner(saved_regs);
    #[cfg(target_arch = "riscv64")]
    crate::service_deferred_riscv_timer_work();
    #[cfg(target_arch = "riscv64")]
    crate::service_deferred_riscv_scheduler_tick();
    let sigreturn_requested =
        linux_task::with_current_signal_state(|signal_state| signal_state.sigreturn_requested)
            .unwrap_or(false);
    let restored = if sigreturn_requested {
        let Some(restored) = restore_linux_signal_frame(saved_regs) else {
            return;
        };
        Some(restored)
    } else {
        None
    };
    let return_pc = crate::kernel_lowlevel::cpu::read_exception_return_pc();
    if (0x1202_0000..0x1204_0000).contains(&return_pc) {
        crate::kobj_debug!(
            "fork",
            "complete syscall return_pc={:#x} saved_frame={:#x}",
            return_pc,
            saved_regs
        );
    }
    match deliver_next_linux_signal(saved_regs, return_pc) {
        LinuxSignalDeliveryOutcome::HandlerInstalled => return,
        LinuxSignalDeliveryOutcome::DefaultStopped => {
            if apply_current_linux_restart_block(saved_regs) {
                return;
            }
        }
        LinuxSignalDeliveryOutcome::Idle => {}
    }
    // sigsuspend keeps the temporary mask until a handler is installed.
    // If delivery did not take a handler, restore the original mask here
    // so EINTR returns with POSIX's previous mask.
    let _ = linux_task::with_current_signal_state(|signal_state| {
        if let Some(previous) = signal_state.take_suspend_restore_mask() {
            signal_state.mask = previous;
        }
    });
    if let Some(LinuxSignalFrameRestore::Restart(restart)) = restored {
        let restart_still_pending = linux_task::with_current_signal_state(|signal_state| {
            signal_state.restart_block == Some(restart)
        })
        .unwrap_or(false);
        if restart_still_pending {
            apply_linux_restart_block(saved_regs, restart);
        }
    }
}

pub fn expire_linux_real_timers_from_irq() {
    if !smros_cpu0_only_gate_allows_body!(
        crate::kernel_lowlevel::smp::LINUX_SIGNAL_STATE_CPU0_ONLY,
        crate::kernel_lowlevel::smp::is_boot_cpu()
    ) {
        return;
    }
    if linux_task::kernel_dispatch_active() {
        return;
    }
    let now = crate::kernel_lowlevel::timer::get_tick_count();
    let has_active_timer = with_initialized_memory_state(|state| {
        syscall_logic::linux_real_timer_scan_needed(
            state
                .linux_process_resources
                .iter()
                .map(|resources| resources.real_timer_deadline_tick),
            LINUX_TIMER_DISABLED,
        )
    })
    .unwrap_or(false);
    if !has_active_timer {
        return;
    }

    loop {
        let mut expired = [0usize; 1];
        let Some(expired_count) = with_initialized_memory_state(|state| {
            syscall_logic::collect_linux_expired_real_timer_pids(
                state
                    .linux_process_resources
                    .iter()
                    .map(|resources| (resources.pid, resources.real_timer_deadline_tick)),
                now,
                LINUX_TIMER_DISABLED,
                &mut expired,
            )
        }) else {
            break;
        };
        if expired_count == 0 {
            break;
        }
        let pid = expired[0];
        crate::kobj_debug!("posix-timer", "expire real timer pid={} now={}", pid, now);
        memory_state().set_linux_real_timer_deadline(pid, LINUX_TIMER_DISABLED);
        if linux_signal_disposition_for(pid, LINUX_SIGALRM)
            .is_ok_and(|disposition| disposition == LinuxSignalDisposition::Ignore)
        {
            continue;
        }
        let _ =
            queue_process_linux_signal_and_wake(pid, LinuxPendingSignal::standard(LINUX_SIGALRM));
    }
}

pub fn next_linux_posix_timer_deadline() -> Option<u64> {
    if !smros_cpu0_only_gate_allows_body!(
        crate::kernel_lowlevel::smp::LINUX_SIGNAL_STATE_CPU0_ONLY,
        crate::kernel_lowlevel::smp::is_boot_cpu()
    ) {
        return None;
    }
    let offset = LINUX_REALTIME_OFFSET_NANOS.load(Ordering::SeqCst);
    with_initialized_memory_state(|state| {
        state
            .linux_process_resources
            .iter()
            .flat_map(|resources| resources.posix_timers.iter())
            .filter_map(|timer| timer.next_hardware_deadline(offset, LINUX_SIGNAL_TICK_NANOS))
            .min()
    })
    .flatten()
}

#[no_mangle]
pub extern "C" fn deliver_linux_timer_signal_from_irq(saved_regs: usize) -> bool {
    if saved_regs == 0 {
        return false;
    }

    #[cfg(target_arch = "riscv64")]
    if linux_task::current_task().is_err() {
        return false;
    }
    if linux_task::kernel_dispatch_active() {
        return false;
    }

    expire_linux_real_timers_from_irq();
    let diagnostic_tick = LINUX_TIMER_SIGNAL_DIAGNOSTIC_TICKS.fetch_add(1, Ordering::Relaxed) + 1;
    if diagnostic_tick % 1000 == 0 {
        let pstate = unsafe { (saved_regs as *const u64).add(32).read() };
        crate::kobj_debug!(
            "posix-timer",
            "deliver irq count={} saved_frame={:#x} pstate={:#x}",
            diagnostic_tick,
            saved_regs,
            pstate
        );
    }
    #[cfg(target_arch = "riscv64")]
    {
        if !super::linux_riscv_syscall_context::install_interrupt(saved_regs) {
            let rejects = LINUX_TIMER_SIGNAL_DIAGNOSTIC_REJECTS.fetch_add(1, Ordering::Relaxed) + 1;
            if rejects % 1000 == 0 {
                crate::kobj_debug!(
                    "posix-timer",
                    "interrupt frames rejected={} saved_frame={:#x}",
                    rejects,
                    saved_regs
                );
            }
            return false;
        }
    }
    let return_pc = crate::kernel_lowlevel::cpu::read_exception_return_pc();
    let outcome = deliver_next_linux_signal(saved_regs, return_pc);
    let frame_rewritten = crate::kernel_lowlevel::cpu::read_exception_return_pc() != return_pc;
    #[cfg(target_arch = "riscv64")]
    super::linux_riscv_syscall_context::clear();
    frame_rewritten || !matches!(outcome, LinuxSignalDeliveryOutcome::Idle)
}

fn release_current_posix_timer_running_deferrals() {
    let Ok(pid) = linux_process::current_pid() else {
        return;
    };
    let _ = with_initialized_memory_state(|state| {
        if let Some(resources) = state.process_resources_mut_if_exists(pid) {
            for timer in &mut resources.posix_timers {
                timer.clear_running_deferral();
            }
        }
    });
}

pub fn deliver_linux_posix_timer_signals_from_irq() {
    if !smros_cpu0_only_gate_allows_body!(
        crate::kernel_lowlevel::smp::LINUX_SIGNAL_STATE_CPU0_ONLY,
        crate::kernel_lowlevel::smp::is_boot_cpu()
    ) {
        return;
    }
    if linux_task::kernel_dispatch_active() {
        return;
    }
    let now_monotonic = monotonic_nanos();
    let Ok(now_realtime) = linux_realtime_nanos() else {
        return;
    };
    let mut deliveries = 0usize;
    loop {
        crate::user_level::services::posix_test::poll_timeout(
            crate::kernel_lowlevel::timer::get_tick_count(),
        );
        if deliveries >= 32 || linux_task::root_timeout_armed() {
            break;
        }
        deliveries = deliveries.saturating_add(1);
        let due = with_initialized_memory_state(|state| {
            for resources in &mut state.linux_process_resources {
                for timer in &mut resources.posix_timers {
                    if timer.running_delivery_deferred(now_monotonic) {
                        continue;
                    }
                    timer.clear_running_deferral();
                    let timer_deadline = timer
                        .due_monotonic_nanos(LINUX_REALTIME_OFFSET_NANOS.load(Ordering::SeqCst));
                    let Some(deadline) = timer_deadline else {
                        continue;
                    };
                    if deadline > now_monotonic || timer.signal == 0 {
                        continue;
                    }
                    let signal = timer.signal;
                    let timer_id = timer.timer_id;
                    let overrun = timer.overrun();
                    let signal_value = timer.signal_value;
                    return Some((
                        resources.pid,
                        timer_deadline,
                        linux_timer_signal_record(
                            signal,
                            resources.pid,
                            timer_id,
                            overrun,
                            signal_value,
                        ),
                    ));
                }
            }
            None
        });
        let Some(Some((pid, timer_deadline, record))) = due else {
            break;
        };
        let queued = queue_process_linux_signal_and_wake_at(pid, record, timer_deadline);
        match syscall_logic::posix_timer_delivery_step(
            queued.is_ok(),
            matches!(queued, Err(SysError::EAGAIN)),
        ) {
            syscall_logic::LinuxPosixTimerDeliveryStep::Consume => {
                let _ = with_initialized_memory_state(|state| {
                    if let Some(resources) = state.process_resources_mut_if_exists(pid) {
                        for timer in &mut resources.posix_timers {
                            if timer.timer_id == record.timer_id {
                                let _ = timer.expire(now_monotonic, now_realtime);
                                break;
                            }
                        }
                    }
                });
            }
            syscall_logic::LinuxPosixTimerDeliveryStep::Overrun => {
                let _ = with_initialized_memory_state(|state| {
                    if let Some(resources) = state.process_resources_mut_if_exists(pid) {
                        for timer in &mut resources.posix_timers {
                            if timer.timer_id == record.timer_id {
                                timer.catch_up_overrun(now_monotonic, now_realtime);
                                break;
                            }
                        }
                    }
                });
            }
            syscall_logic::LinuxPosixTimerDeliveryStep::Retry => {
                POSIX_TIMER_DELIVERY_ERRORS.fetch_add(1, Ordering::Relaxed);
                let backoff = LINUX_SIGNAL_TICK_NANOS.saturating_mul(deliveries as u64);
                let _ = with_initialized_memory_state(|state| {
                    if let Some(resources) = state.process_resources_mut_if_exists(pid) {
                        for timer in &mut resources.posix_timers {
                            if timer.timer_id == record.timer_id {
                                timer.defer_if_already_due(
                                    now_monotonic,
                                    now_realtime,
                                    backoff.max(1_000_000),
                                );
                                break;
                            }
                        }
                    }
                });
                break;
            }
        }
    }
}

// ============================================================================
// Linux-compatible Memory Syscalls
// ============================================================================

// Linux mmap protection flags
bitflags::bitflags! {
    pub struct MmapProt: usize {
        const READ = 1 << 0;
        const WRITE = 1 << 1;
        const EXEC = 1 << 2;
    }
}

impl MmapProt {
    pub fn to_flags(&self) -> MmuFlags {
        let mut flags = MmuFlags::USER;
        if self.contains(MmapProt::READ) {
            flags |= MmuFlags::READ;
        }
        if self.contains(MmapProt::WRITE) {
            flags |= MmuFlags::WRITE;
        }
        if self.contains(MmapProt::EXEC) {
            flags |= MmuFlags::EXECUTE;
        }
        if self.is_empty() {
            flags |= MmuFlags::READ | MmuFlags::WRITE;
        }
        flags
    }
}

// Linux mmap flags
bitflags::bitflags! {
    pub struct MmapFlags: usize {
        const SHARED = 1 << 0;
        const PRIVATE = 1 << 1;
        const FIXED = 1 << 4;
        const ANONYMOUS = 1 << 5;
    }
}

const LINUX_MS_ASYNC: usize = 0x01;
const LINUX_MS_INVALIDATE: usize = 0x02;
const LINUX_MS_SYNC: usize = 0x04;
const LINUX_MS_ALLOWED_FLAGS: usize = LINUX_MS_ASYNC | LINUX_MS_INVALIDATE | LINUX_MS_SYNC;

/// Helper: check if address is page-aligned
pub fn page_aligned(addr: usize) -> bool {
    shared_page_aligned(addr, PAGE_SIZE)
}

fn fixed_linux_mmap_request_ok(addr: usize, len: usize) -> bool {
    shared_fixed_linux_mmap_request_ok(
        addr,
        len,
        PAGE_SIZE,
        linux_process_memory::LINUX_USER_BASE,
        linux_process_memory::LINUX_USER_LIMIT,
    )
}

fn linux_mlock_future_mapping_exceeds_limit(len: usize) -> bool {
    let Ok(pid) = linux_resource_pid() else {
        return false;
    };
    let Some(resources) = memory_state().process_resources(pid) else {
        return false;
    };
    if !resources.mlock_future || resources.rlimit_memlock.rlim_cur == u64::MAX {
        return false;
    }
    let len = u64::try_from(len).unwrap_or(u64::MAX);
    len > resources.rlimit_memlock.rlim_cur
}

fn linux_mmap_object_span_available(offset: u64, len: usize, object_size: usize) -> bool {
    // A regular file may extend past EOF (`object_size == usize::MAX`).
    // A shared-memory object may cover the page that holds its last byte
    // plus one following page: mmap/11-3 maps half a page as two pages and
    // expects SIGBUS on the second page. A range that goes further, such as
    // mmap/28-1, is ENXIO.
    if object_size == usize::MAX {
        return true;
    }
    let Ok(offset) = usize::try_from(offset) else {
        return false;
    };
    let Some(end) = offset.checked_add(len) else {
        return false;
    };
    let page = crate::kernel_lowlevel::memory::PAGE_SIZE;
    let rounded = object_size.saturating_add(page - 1) & !(page - 1);
    end <= rounded.saturating_add(page)
}

fn linux_read_mmap_contents(
    source: &linux_process_memory::LinuxMappingSource,
    len: usize,
) -> Result<Vec<u8>, SysError> {
    let linux_process_memory::LinuxMappingSource::File {
        fd,
        offset,
        backing_len,
        ..
    } = source
    else {
        return Ok(Vec::new());
    };
    let offset = usize::try_from(*offset).map_err(|_| SysError::EINVAL)?;
    if offset >= *backing_len {
        return Ok(Vec::new());
    }
    let read_len = core::cmp::min(len, *backing_len - offset);
    let mut contents = Vec::new();
    contents
        .try_reserve_exact(read_len)
        .map_err(|_| SysError::ENOMEM)?;
    contents.resize(read_len, 0);
    let mut file = linux_fxfs_file_for_fd(*fd, true)?;
    fxfs::position_cursor(&mut file.cursor, offset).map_err(linux_fxfs_error)?;
    fxfs::cursor_read_for_mmap(&mut file.cursor, &mut contents).map_err(linux_fxfs_error)?;
    Ok(contents)
}

fn linux_mark_mmap_access(
    source: &linux_process_memory::LinuxMappingSource,
) -> Result<(), SysError> {
    let linux_process_memory::LinuxMappingSource::File { fd, .. } = source else {
        return Ok(());
    };
    let file = linux_fxfs_file_for_fd(*fd, true)?;
    fxfs::cursor_mark_mmap_access(file.cursor).map_err(linux_fxfs_error)
}

/// Linux sys_mmap implementation
pub fn sys_mmap(
    addr: usize,
    len: usize,
    prot: usize,
    flags: usize,
    fd: usize,
    offset: u64,
) -> SysResult {
    let prot = MmapProt::from_bits_truncate(prot);
    let flags = MmapFlags::from_bits_truncate(flags);

    info!(
        "mmap: addr={:#x}, size={:#x}, prot={:?}, flags={:?}",
        addr, len, prot, flags
    );

    if len == 0 {
        return Err(SysError::EINVAL);
    }
    if flags.contains(MmapFlags::SHARED) && flags.contains(MmapFlags::PRIVATE) {
        return Err(SysError::EINVAL);
    }
    if !flags.contains(MmapFlags::SHARED) && !flags.contains(MmapFlags::PRIVATE) {
        return Err(SysError::EINVAL);
    }
    if flags.contains(MmapFlags::FIXED) && !page_aligned(addr) {
        return Err(SysError::EINVAL);
    }
    if checked_end(addr, len).is_none() {
        if flags.contains(MmapFlags::FIXED) {
            return Err(SysError::ENOMEM);
        }
        return Err(SysError::EINVAL);
    }

    let anonymous = flags.contains(MmapFlags::ANONYMOUS);
    let mut shm_object = false;
    let (source, mmap_access_updates_atime) = if anonymous {
        if offset != 0 {
            return Err(SysError::EINVAL);
        }
        (linux_process_memory::LinuxMappingSource::Anonymous, false)
    } else {
        if !page_aligned(offset as usize) {
            return Err(SysError::EINVAL);
        }
        let (record, file) = {
            let state = memory_state();
            let record = state.get_fd(fd).ok_or(SysError::EBADF)?;
            let file = state
                .linux_fxfs_file(record.handle)
                .cloned()
                .ok_or(SysError::ENODEV)?;
            (record, file)
        };
        if !syscall_logic::linux_mmap_fd_access_ok(
            record.readable,
            record.writable,
            prot.contains(MmapProt::WRITE),
            flags.contains(MmapFlags::SHARED),
        ) {
            return Err(SysError::EACCES);
        }
        if !shared_regular_file_mmap_span_ok(offset, len, u64::MAX) {
            return Err(SysError::EOVERFLOW);
        }
        let attrs = fxfs::cursor_attrs(file.cursor).map_err(linux_fxfs_error)?;
        let mmap_access_updates_atime = attrs.link_count != 0;
        shm_object = file.path.starts_with("/dev/shm/");
        (
            linux_process_memory::LinuxMappingSource::File {
                fd,
                offset,
                object_id: file.cursor.object_id(),
                path: file.path,
                backing_len: attrs.size,
            },
            mmap_access_updates_atime,
        )
    };

    if linux_mlock_future_mapping_exceeds_limit(len) {
        return Err(SysError::EAGAIN);
    }
    if flags.contains(MmapFlags::SHARED) && shm_object {
        if let linux_process_memory::LinuxMappingSource::File {
            offset,
            backing_len,
            ..
        } = &source
        {
            if !linux_mmap_object_span_available(*offset, len, *backing_len) {
                return Err(SysError::ENXIO);
            }
        }
    }

    let len = roundup_pages(len);
    let mmap_pages = len / crate::kernel_lowlevel::memory::PAGE_SIZE;
    let mmap_heap_cost = if anonymous {
        crate::kernel_lowlevel::kernel_budget::mmap_metadata_cost(mmap_pages)
            .ok_or(SysError::ENOMEM)?
    } else {
        len
    };
    if !crate::kernel_lowlevel::kernel_budget::heap_room_for(mmap_heap_cost) {
        return Err(SysError::ENOMEM);
    }
    let requested = if flags.contains(MmapFlags::FIXED) {
        if !fixed_linux_mmap_request_ok(addr, len) {
            return Err(SysError::ENOMEM);
        }
        Some(addr)
    } else if addr != 0 && page_aligned(addr) {
        Some(addr)
    } else {
        None
    };

    if mmap_access_updates_atime {
        linux_mark_mmap_access(&source)?;
    }
    let contents = if flags.contains(MmapFlags::SHARED)
        && linux_process_memory::shared_file_mmap_pages_cached(&source, len)
    {
        Vec::new()
    } else if let Some(shared) =
        linux_process_memory::copy_shared_file_mmap_contents(&source, len)
    {
        shared
    } else {
        linux_read_mmap_contents(&source, len)?
    };
    let vaddr = linux_process_memory::map_current_with_contents(
        requested,
        len,
        prot.bits(),
        flags.bits(),
        source.clone(),
        flags.contains(MmapFlags::FIXED),
        &contents,
    )?;

    Ok(vaddr)
}

/// Linux sys_mprotect implementation
pub fn sys_mprotect(addr: usize, len: usize, prot: usize) -> SysResult {
    let prot = MmapProt::from_bits_truncate(prot);

    info!(
        "mprotect: addr={:#x}, size={:#x}, prot={:?}",
        addr, len, prot
    );

    if !page_aligned(addr) || len == 0 {
        return Err(SysError::EINVAL);
    }

    linux_process_memory::protect_current(addr, roundup_pages(len), prot.bits())?;
    Ok(0)
}

/// Linux sys_munmap implementation
pub fn sys_munmap(addr: usize, len: usize) -> SysResult {
    info!("munmap: addr={:#x}, size={:#x}", addr, len);

    if !page_aligned(addr) || len == 0 {
        return Err(SysError::EINVAL);
    }

    let detached = linux_process_memory::unmap_current(addr, roundup_pages(len))?;
    for (id, _mapping_address) in detached {
        let _ = release_shared_memory_attachment_reference(id);
    }
    Ok(0)
}

/// Linux sys_msync implementation
pub fn sys_msync(addr: usize, len: usize, flags: usize) -> SysResult {
    if !page_aligned(addr)
        || flags & !LINUX_MS_ALLOWED_FLAGS != 0
        || flags & (LINUX_MS_ASYNC | LINUX_MS_SYNC) == (LINUX_MS_ASYNC | LINUX_MS_SYNC)
    {
        return Err(SysError::EINVAL);
    }
    if len == 0 {
        return Ok(0);
    }
    checked_end(addr, len).ok_or(SysError::EINVAL)?;
    let len = roundup_pages(len);
    let ranges = linux_process_memory::sync_current_file_mappings(addr, len)?;
    let mut staging = [0u8; LINUX_IO_STAGING_BYTES];
    for range in ranges {
        let mut file = linux_fxfs_file_for_fd(range.fd, false)?;
        let mut total = 0usize;
        while total < range.len {
            let chunk = core::cmp::min(staging.len(), range.len - total);
            linux_process_memory::copy_from_current(
                range.address.checked_add(total).ok_or(SysError::EFAULT)?,
                &mut staging[..chunk],
            )?;
            fxfs::position_cursor(
                &mut file.cursor,
                range
                    .file_offset
                    .checked_add(total)
                    .ok_or(SysError::EOVERFLOW)?,
            )
            .map_err(|_| SysError::EINVAL)?;
            let written = fxfs::cursor_write(&mut file.cursor, &staging[..chunk])
                .map_err(|_| SysError::EIO)?;
            if written != chunk {
                return Err(SysError::EIO);
            }
            total += chunk;
        }
    }
    if flags & LINUX_MS_SYNC != 0 {
        fxfs::force_persist().map_err(|_| SysError::EIO)?;
    }
    Ok(0)
}

pub fn sys_mlockall(flags: usize) -> SysResult {
    if flags == 0 || flags & !LINUX_MCL_ALLOWED_FLAGS != 0 {
        return Err(SysError::EINVAL);
    }
    let resources = memory_state().process_resources_mut(linux_resource_pid()?);
    resources.mlock_future = flags & LINUX_MCL_FUTURE != 0;
    Ok(0)
}

pub fn sys_munlockall() -> SysResult {
    let resources = memory_state().process_resources_mut(linux_resource_pid()?);
    resources.mlock_future = false;
    Ok(0)
}

/// Linux sys_brk implementation
///
/// The brk syscall is used to change the program break (heap end).
/// It's the traditional way to implement heap allocation in Linux.
///
/// # Arguments
/// * `new_brk` - The new program break address
///
/// # Returns
/// * On success: The current program break address
/// * On error: Negative error code
pub fn sys_brk(new_brk: usize) -> SysResult {
    info!("brk: new_brk={:#x}", new_brk);

    linux_process_memory::brk_current(new_brk)
}

/// Linux sys_mremap implementation
///
/// The mremap syscall is used to resize existing memory mappings.
///
/// # Arguments
/// * `old_address` - Current mapping address
/// * `old_size` - Current mapping size
/// * `new_size` - New desired size
/// * `flags` - Mremap flags (MREMAP_MAYMOVE, MREMAP_FIXED)
/// * `new_address` - New address if MREMAP_FIXED is set
///
/// # Returns
/// * On success: New mapping address
/// * On error: Negative error code
pub fn sys_mremap(
    old_address: usize,
    old_size: usize,
    new_size: usize,
    flags: usize,
    new_address: usize,
) -> SysResult {
    info!(
        "mremap: old_addr={:#x}, old_size={:#x}, new_size={:#x}, flags={:#x}",
        old_address, old_size, new_size, flags
    );

    const MREMAP_MAYMOVE: usize = 1 << 0;
    const MREMAP_FIXED: usize = 1 << 1;
    const MREMAP_DONTUNMAP: usize = 1 << 2;

    if old_address == 0 || new_size == 0 {
        return Err(SysError::EINVAL);
    }
    if !page_aligned(old_address) || old_size == 0 {
        return Err(SysError::EINVAL);
    }

    if flags & MREMAP_FIXED != 0 && flags & MREMAP_MAYMOVE == 0 {
        return Err(SysError::EINVAL);
    }
    if flags & MREMAP_DONTUNMAP != 0 && flags & MREMAP_MAYMOVE == 0 {
        return Err(SysError::EINVAL);
    }

    let old_len = roundup_pages(old_size);
    let new_len = roundup_pages(new_size);
    let fixed = if flags & MREMAP_FIXED != 0 {
        if new_address == 0 || !page_aligned(new_address) {
            return Err(SysError::EINVAL);
        }
        Some(new_address)
    } else {
        None
    };
    linux_process_memory::remap_current(
        old_address,
        old_len,
        new_len,
        flags & MREMAP_MAYMOVE != 0,
        fixed,
        flags & MREMAP_DONTUNMAP != 0,
    )
}

pub(crate) fn linux_fd_write_bytes(fd: usize, buf: &[u8]) -> SysResult {
    match fd {
        1 | 2 => {
            let mut serial = crate::kernel_lowlevel::serial::Serial::new();
            serial.init();
            for byte in buf {
                serial.write_byte(*byte);
            }
            Ok(buf.len())
        }
        _ => {
            let record = memory_state()
                .get_fd(fd)
                .filter(|record| record.writable)
                .ok_or(SysError::EBADF)?;
            let handle = record.handle;
            if socket::socket_table().contains(HandleValue(handle)) {
                return socket::socket_table()
                    .write(HandleValue(handle), buf)
                    .map_err(|_| SysError::EIO);
            }
            if let Some(file) = memory_state().linux_fxfs_file_mut(handle) {
                if record.status_flags & LINUX_O_APPEND != 0 {
                    let append_offset = fxfs::cursor_attrs(file.cursor)
                        .map_err(linux_fxfs_error)?
                        .size;
                    fxfs::position_cursor(&mut file.cursor, append_offset)
                        .map_err(|_| SysError::EINVAL)?;
                }
                let written =
                    fxfs::cursor_write(&mut file.cursor, buf).map_err(|_| SysError::EIO)?;
                let offset = file.cursor.offset();
                let _ = memory_state().set_description_offset(record.description_id, offset);
                return Ok(written);
            }
            let written = compat::table()
                .write_bytes(HandleValue(handle), buf)
                .map_err(|_| SysError::EIO)?;
            if record.object_type == ObjectType::LinuxPipe {
                // N-6 F2: bind first so the kobj guard drops before the wake.
                let queued = compat::table().take_queued_waiter(HandleValue(handle));
                if let Some(waiter) = queued {
                    let _ = scheduler::scheduler()
                        .wake_or_post_token(crate::kernel_lowlevel::thread::ThreadId(waiter));
                }
            }
            Ok(written)
        }
    }
}

pub(crate) fn linux_fd_read_bytes(fd: usize, out: &mut [u8]) -> SysResult {
    let record = memory_state()
        .get_fd(fd)
        .filter(|record| record.readable)
        .ok_or(SysError::EBADF)?;
    let handle = record.handle;

    if socket::socket_table().contains(HandleValue(handle)) {
        let read_result = socket::socket_table().read(HandleValue(handle), 0, out);
        return match read_result {
            Ok(read) => Ok(read),
            Err(ZxError::ErrShouldWait) => Ok(0),
            Err(_) => Err(SysError::EIO),
        };
    }

    if let Some(file) = memory_state().linux_fxfs_file_mut(handle) {
        let read = fxfs::cursor_read(&mut file.cursor, out).map_err(|_| SysError::EIO)?;
        let offset = file.cursor.offset();
        let _ = memory_state().set_description_offset(record.description_id, offset);
        return Ok(read);
    }

    loop {
        // N-6 F2: bind first; a `match` scrutinee guard would live across
        // park, block_thread and schedule below.
        let read_result = compat::table().read_bytes(HandleValue(handle), out);
        match read_result {
            Ok(read) => return Ok(read),
            Err(ZxError::ErrShouldWait) if record.object_type == ObjectType::LinuxPipe => {
                if record.status_flags & LINUX_O_NONBLOCK != 0
                    || linux_task::kernel_dispatch_active()
                {
                    return Err(SysError::EAGAIN);
                }
                let waiter = scheduler::scheduler().current();
                if compat::table().park_read_waiter(HandleValue(handle), waiter.0) {
                    match scheduler::scheduler().block_thread(waiter) {
                        scheduler::BlockThreadResult::Blocked
                        | scheduler::BlockThreadResult::Raced => {}
                        scheduler::BlockThreadResult::Failed => {
                            compat::table()
                                .remove_read_waiter(HandleValue(handle), waiter.0);
                        }
                    }
                }
                scheduler::schedule();
            }
            Err(ZxError::ErrPeerClosed) if record.object_type == ObjectType::LinuxPipe => {
                return Ok(0);
            }
            Err(ZxError::ErrShouldWait) => return Ok(0),
            Err(_) => return Err(SysError::EIO),
        }
    }
}

fn linux_datagram_socket_info(fd: usize) -> Option<socket::SocketInfo> {
    let handle = memory_state().get_fd(fd)?.handle;
    let info = socket::socket_table().info(HandleValue(handle))?;
    if info.options & socket::SOCKET_DATAGRAM != 0 {
        Some(info)
    } else {
        None
    }
}

fn linux_datagram_buffer(len: usize) -> Result<Vec<u8>, SysError> {
    if len > socket::SOCKET_SIZE {
        return Err(SysError::EIO);
    }
    let mut staging = Vec::new();
    staging
        .try_reserve_exact(len)
        .map_err(|_| SysError::ENOMEM)?;
    staging.resize(len, 0);
    Ok(staging)
}

fn linux_datagram_write(fd: usize, buf_ptr: usize, len: usize) -> SysResult {
    let mut staging = linux_datagram_buffer(len)?;
    if len != 0 {
        linux_copy_from_user(buf_ptr, &mut staging)?;
    }
    linux_fd_write_bytes(fd, &staging)
}

fn linux_datagram_read(
    fd: usize,
    buf_ptr: usize,
    len: usize,
    info: socket::SocketInfo,
) -> SysResult {
    let available = usize::try_from(info.rx_buf_available).map_err(|_| SysError::EIO)?;
    let read_len = core::cmp::min(len, core::cmp::min(available, socket::SOCKET_SIZE));
    let mut staging = linux_datagram_buffer(read_len)?;
    let read = linux_fd_read_bytes(fd, &mut staging)?;
    if read != 0 {
        linux_copy_to_user(buf_ptr, &staging[..read])?;
    }
    Ok(read)
}

fn linux_datagram_iov_len(iovecs: &[LinuxIovec]) -> Result<usize, SysError> {
    iovecs.iter().try_fold(0usize, |total, iov| {
        total.checked_add(iov.len).ok_or(SysError::EINVAL)
    })
}

fn linux_datagram_writev(fd: usize, iovecs: &[LinuxIovec]) -> SysResult {
    let len = linux_datagram_iov_len(iovecs)?;
    let mut staging = linux_datagram_buffer(len)?;
    let mut offset = 0usize;
    for iov in iovecs {
        if iov.len == 0 {
            continue;
        }
        let end = offset.checked_add(iov.len).ok_or(SysError::EINVAL)?;
        linux_copy_from_user(iov.base, &mut staging[offset..end])?;
        offset = end;
    }
    linux_fd_write_bytes(fd, &staging)
}

fn linux_datagram_readv(fd: usize, iovecs: &[LinuxIovec], info: socket::SocketInfo) -> SysResult {
    let len = linux_datagram_iov_len(iovecs)?;
    let available = usize::try_from(info.rx_buf_available).map_err(|_| SysError::EIO)?;
    let read_len = core::cmp::min(len, core::cmp::min(available, socket::SOCKET_SIZE));
    let mut staging = linux_datagram_buffer(read_len)?;
    let read = linux_fd_read_bytes(fd, &mut staging)?;
    let mut offset = 0usize;
    for iov in iovecs {
        let remaining = read.checked_sub(offset).ok_or(SysError::EIO)?;
        let count = core::cmp::min(iov.len, remaining);
        if count != 0 {
            linux_copy_to_user(iov.base, &staging[offset..offset + count])?;
            offset += count;
        }
        if offset == read {
            break;
        }
    }
    Ok(read)
}

fn linux_fd_rollback_read_bytes(fd: usize, bytes: &[u8]) -> Result<(), SysError> {
    let handle = memory_state()
        .get_fd(fd)
        .filter(|record| record.readable)
        .map(|record| record.handle)
        .ok_or(SysError::EBADF)?;

    if let Some(file) = memory_state().linux_fxfs_file_mut(handle) {
        let restored = file
            .cursor
            .offset()
            .checked_sub(bytes.len())
            .ok_or(SysError::EIO)?;
        fxfs::seek_cursor(&mut file.cursor, restored).map_err(|_| SysError::EIO)?;
        return Ok(());
    }

    if compat::table().restore_read_bytes(HandleValue(handle), bytes) {
        Ok(())
    } else {
        Err(SysError::EIO)
    }
}

/// Linux sys_write implementation
pub fn sys_write(fd: usize, buf_ptr: usize, len: usize) -> SysResult {
    info!("write: fd={}, buf={:#x}, len={:#x}", fd, buf_ptr, len);

    if len != 0 && !linux_user_buffer_readable(buf_ptr, len) {
        return Err(SysError::EFAULT);
    }
    if linux_datagram_socket_info(fd).is_some() {
        return linux_datagram_write(fd, buf_ptr, len);
    }
    if len == 0 {
        return Ok(0);
    }
    let mut staging = [0u8; LINUX_IO_STAGING_BYTES];
    let mut total = 0usize;
    while total < len {
        let chunk = core::cmp::min(staging.len(), len - total);
        linux_copy_from_user(
            buf_ptr.checked_add(total).ok_or(SysError::EFAULT)?,
            &mut staging[..chunk],
        )?;
        let written = match linux_fd_write_bytes(fd, &staging[..chunk]) {
            Ok(written) => written,
            Err(error) => return if total == 0 { Err(error) } else { Ok(total) },
        };
        total = total.saturating_add(written);
        if written < chunk {
            break;
        }
    }
    Ok(total)
}

/// Linux sys_read implementation.
pub fn sys_read(fd: usize, buf_ptr: usize, len: usize) -> SysResult {
    info!("read: fd={}, buf={:#x}, len={:#x}", fd, buf_ptr, len);

    if len != 0 && !linux_user_buffer_writable(buf_ptr, len) {
        return Err(SysError::EFAULT);
    }
    if let Some(info) = linux_datagram_socket_info(fd) {
        return linux_datagram_read(fd, buf_ptr, len, info);
    }
    if len == 0 {
        return Ok(0);
    }
    let mut staging = [0u8; LINUX_IO_STAGING_BYTES];
    let mut total = 0usize;
    while total < len {
        let chunk = core::cmp::min(staging.len(), len - total);
        let read = match linux_fd_read_bytes(fd, &mut staging[..chunk]) {
            Ok(read) => read,
            Err(error) => return if total == 0 { Err(error) } else { Ok(total) },
        };
        if let Err(error) = linux_copy_to_user(
            buf_ptr.checked_add(total).ok_or(SysError::EFAULT)?,
            &staging[..read],
        ) {
            return if total == 0 { Err(error) } else { Ok(total) };
        }
        total = total.saturating_add(read);
        if read < chunk {
            break;
        }
    }
    Ok(total)
}

/// Linux sys_close implementation.
pub fn sys_close(fd: usize) -> SysResult {
    if !close_linux_fd_for_current_process(fd) {
        return if fd <= 2 { Ok(0) } else { Err(SysError::EBADF) };
    }
    Ok(0)
}

/// Linux sys_pipe2 implementation.
pub fn sys_pipe2(fds_ptr: usize, flags: usize) -> SysResult {
    if !syscall_logic::linux_pipe_flags_valid(flags, LINUX_PIPE_ALLOWED_FLAGS) {
        return Err(SysError::EINVAL);
    }
    if !linux_user_buffer_writable(fds_ptr, core::mem::size_of::<[i32; 2]>()) {
        return Err(SysError::EFAULT);
    }
    if !crate::kernel_lowlevel::kernel_budget::heap_room_for(
        crate::kernel_lowlevel::kernel_budget::object_bytes().saturating_mul(2),
    ) {
        return Err(SysError::ENOMEM);
    }

    let (read_user, write_user) =
        compat::create_pair(ObjectType::LinuxPipe).map_err(|_| SysError::ENOMEM)?;
    // Process exit drops the handle table, then closes fds under
    // RawObjectCloseGuard. That guard returns the stored id unchanged, and
    // compat::close matches it to the raw object. The encoded user handle
    // from create_pair does not match, so the peer stays open and a blocking
    // read never sees EOF. sched_setparam/2-1 waits on that pipe.
    let read_kernel = match fd_handle_from_published(read_user.0) {
        Ok(stored) => stored,
        Err(error) => {
            let _ = sys_handle_close(read_user.0);
            let _ = sys_handle_close(write_user.0);
            return Err(error);
        }
    };
    let write_kernel = match fd_handle_from_published(write_user.0) {
        Ok(stored) => stored,
        Err(error) => {
            let _ = sys_handle_close(read_user.0);
            let _ = sys_handle_close(write_user.0);
            return Err(error);
        }
    };
    let read_fd = memory_state().alloc_fd_with_flags(
        read_kernel,
        LINUX_O_RDONLY | (flags & LINUX_O_NONBLOCK),
        flags & LINUX_O_CLOEXEC != 0,
    )?;
    let write_fd = match memory_state().alloc_fd_with_flags(
        write_kernel,
        LINUX_O_WRONLY | (flags & LINUX_O_NONBLOCK),
        flags & LINUX_O_CLOEXEC != 0,
    ) {
        Ok(fd) => fd,
        Err(error) => {
            let _ = sys_close(read_fd);
            return Err(error);
        }
    };

    if let Err(error) = linux_write_user_i32_pair(fds_ptr, read_fd as i32, write_fd as i32) {
        let _ = sys_close(read_fd);
        let _ = sys_close(write_fd);
        return Err(error);
    }

    Ok(0)
}

pub fn sys_dup(fd: usize) -> SysResult {
    let record = memory_state().get_fd(fd).ok_or(SysError::EBUSY)?;
    memory_state().alloc_fd(record.handle, record.readable, record.writable)
}

fn close_linux_fd_for_current_process(fd: usize) -> bool {
    let owner = linux_process::current_pid().ok();
    let (entry, file_id) = {
        let state = memory_state();
        let Some(record) = state.get_fd(fd) else {
            return false;
        };
        let file_id = state
            .linux_fxfs_file(record.handle)
            .map(|file| file.cursor.object_id());
        let Some(entry) = state.remove_fd_entry(fd) else {
            return false;
        };
        (entry, file_id)
    };
    if let (Some(owner), Some(file_id)) = (owner, file_id) {
        linux_record_lock::release_owner_file(owner, file_id);
    }
    linux_epoll_release(fd);
    let final_reference = memory_state().release_open_description(entry.description_id);
    if let Some(description) = final_reference {
        let handle = description.handle;
        linux_mqueue::close_handle(handle);
        memory_state().remove_linux_fxfs_file(handle);
        // The process slot is what EL0 uses to resolve this object id.
        // Dropping it before sys_handle_close makes the compatibility
        // record unreachable, so every explicit close leaks one slot.
        // ld.so closes each library fd; after MAX_COMPAT_OBJECTS (4096)
        // fills, the next library open returns ENOMEM and ld.so exits 127.
        // Named POSIX queues stay in the mqueue table until mq_unlink;
        // only the fd's compatibility object is released here.
        // `handle` is the raw compatibility id. The encoded slot, when it
        // differs, is removed after the object close so find_by_object
        // still works for that close.
        let encoded_alias = owner.and_then(|pid| {
            crate::kernel_objects::cap::with_cap_arena(|arena| {
                memory_state().process_resources(pid).and_then(|resources| {
                    resources
                        .handles
                        .encoded_handle_for_object(handle, process_object_id(arena))
                })
            })
        });
        let _ = sys_handle_close(handle);
        if let Some(owner) = owner {
            if let Some(encoded) = encoded_alias {
                if encoded != handle {
                    let _ = memory_state().forget_process_handle(owner, encoded);
                }
            }
            let _ = memory_state().forget_process_handle(owner, handle);
        }
    }
    true
}

pub fn sys_dup3(fd: usize, new_fd: usize, flags: usize) -> SysResult {
    if !syscall_logic::linux_dup3_args_valid(fd, new_fd) {
        return Err(SysError::EINVAL);
    }
    if !syscall_logic::linux_pipe_flags_valid(flags, LINUX_O_CLOEXEC) {
        return Err(SysError::EINVAL);
    }
    let record = memory_state().get_fd(fd).ok_or(SysError::EBUSY)?;
    let _ = close_linux_fd_for_current_process(new_fd);
    if !memory_state().install_fd(new_fd, record.description_id, flags & LINUX_O_CLOEXEC != 0) {
        return Err(SysError::ENOMEM);
    }
    Ok(new_fd)
}

pub fn sys_getrandom(buf_ptr: usize, len: usize, flags: u32) -> SysResult {
    if !syscall_logic::linux_getrandom_flags_valid(flags, LINUX_GETRANDOM_ALLOWED_FLAGS) {
        return Err(SysError::EINVAL);
    }
    if !syscall_logic::user_buffer_valid(buf_ptr, len) {
        return Err(SysError::EFAULT);
    }
    if len == 0 {
        return Ok(0);
    }

    if !linux_user_buffer_writable(buf_ptr, len) {
        return Err(SysError::EFAULT);
    }
    let seed = monotonic_nanos() as u8;
    let mut out = [0u8; LINUX_IO_STAGING_BYTES];
    let mut total = 0usize;
    while total < len {
        let chunk = core::cmp::min(out.len(), len - total);
        for (index, byte) in out[..chunk].iter_mut().enumerate() {
            *byte = seed
                .wrapping_add(((total + index) as u8).wrapping_mul(37))
                .wrapping_add(0xA5);
        }
        linux_copy_to_user(
            buf_ptr.checked_add(total).ok_or(SysError::EFAULT)?,
            &out[..chunk],
        )?;
        total += chunk;
    }
    Ok(len)
}

fn linux_fd_known(fd: usize) -> bool {
    fd <= 2 || memory_state().get_fd(fd).is_some()
}

fn linux_fd_is_console(fd: usize) -> bool {
    fd <= 2
}

fn linux_fd_handle(fd: usize) -> Result<u32, SysError> {
    memory_state()
        .get_fd(fd)
        .map(|record| record.handle)
        .ok_or(SysError::ENODEV)
}

fn linux_fxfs_path_for_fd(fd: usize, require_readable: bool) -> Result<String, SysError> {
    let state = memory_state();
    let record = state
        .get_fd(fd)
        .filter(|record| !require_readable || record.readable)
        .ok_or(SysError::ENODEV)?;
    let file = state
        .linux_fxfs_file(record.handle)
        .ok_or(SysError::ENODEV)?;
    Ok(file.path.clone())
}

fn linux_fxfs_file_for_fd(
    fd: usize,
    require_readable: bool,
) -> Result<LinuxFxfsFileRecord, SysError> {
    let state = memory_state();
    let record = state
        .get_fd(fd)
        .filter(|record| !require_readable || record.readable)
        .ok_or(SysError::ENODEV)?;
    state
        .linux_fxfs_file(record.handle)
        .cloned()
        .ok_or(SysError::ENODEV)
}

fn linux_fxfs_object_is_open(object_id: u64) -> bool {
    memory_state()
        .linux_fxfs_files
        .iter()
        .any(|record| record.cursor.object_id() == object_id)
}

fn linux_fd_object_type(fd: usize) -> Option<ObjectType> {
    let handle = memory_state().get_fd(fd)?.handle;
    compat::table().object_type(HandleValue(handle))
}

fn linux_fd_is_dir(fd: usize) -> bool {
    linux_fd_object_type(fd) == Some(ObjectType::LinuxDir)
}

fn linux_fd_is_file(fd: usize) -> bool {
    matches!(
        linux_fd_object_type(fd),
        Some(ObjectType::LinuxFile | ObjectType::LinuxDir | ObjectType::MemFd)
    )
}

fn linux_fd_is_file_or_pipe(fd: usize) -> bool {
    matches!(
        linux_fd_object_type(fd),
        Some(
            ObjectType::LinuxFile
                | ObjectType::LinuxDir
                | ObjectType::MemFd
                | ObjectType::LinuxPipe
        )
    )
}

fn linux_socket_object_type(domain: usize, socket_type: usize, protocol: usize) -> ObjectType {
    let socket_kind = socket_type & LINUX_SOCK_TYPE_MASK;

    match (domain, socket_kind, protocol) {
        (LINUX_AF_INET, LINUX_SOCK_STREAM, LINUX_IPPROTO_IP | LINUX_IPPROTO_TCP) => {
            ObjectType::LinuxTcpSocket
        }
        (LINUX_AF_INET, LINUX_SOCK_DGRAM, LINUX_IPPROTO_IP | LINUX_IPPROTO_UDP) => {
            ObjectType::LinuxUdpSocket
        }
        (LINUX_AF_INET | LINUX_AF_PACKET, LINUX_SOCK_RAW, _) => ObjectType::LinuxRawSocket,
        (LINUX_AF_NETLINK, _, _) => ObjectType::LinuxNetlinkSocket,
        _ => ObjectType::Socket,
    }
}

fn linux_socket_args_valid(domain: usize, socket_type: usize) -> bool {
    syscall_logic::linux_memfd_flags_valid(socket_type, LINUX_SOCK_ALLOWED_FLAGS)
        && syscall_logic::linux_socket_domain_supported(
            domain,
            LINUX_AF_UNIX,
            LINUX_AF_LOCAL,
            LINUX_AF_INET,
            LINUX_AF_NETLINK,
            LINUX_AF_PACKET,
        )
        && syscall_logic::linux_socket_type_supported(
            socket_type,
            LINUX_SOCK_TYPE_MASK,
            LINUX_SOCK_STREAM,
            LINUX_SOCK_DGRAM,
            LINUX_SOCK_RAW,
        )
        && syscall_logic::linux_socket_domain_type_supported(
            domain,
            socket_type & LINUX_SOCK_TYPE_MASK,
            LINUX_AF_UNIX,
            LINUX_AF_LOCAL,
            LINUX_AF_INET,
            LINUX_AF_NETLINK,
            LINUX_AF_PACKET,
            LINUX_SOCK_STREAM,
            LINUX_SOCK_DGRAM,
            LINUX_SOCK_RAW,
        )
}

fn linux_compat_handle_is_type(handle: u32, object_type: ObjectType) -> bool {
    compat::table().is_type(HandleValue(handle), object_type)
}

fn linux_handle_is_socket(handle: u32) -> bool {
    if socket::socket_table().contains(HandleValue(handle)) {
        return true;
    }
    matches!(
        compat::table().object_type(HandleValue(handle)),
        Some(
            ObjectType::Socket
                | ObjectType::LinuxTcpSocket
                | ObjectType::LinuxUdpSocket
                | ObjectType::LinuxRawSocket
                | ObjectType::LinuxNetlinkSocket
        )
    )
}

fn linux_socket_fd_handle(fd: usize) -> Result<u32, SysError> {
    let handle = linux_fd_handle(fd)?;
    if linux_handle_is_socket(handle) {
        Ok(handle)
    } else {
        Err(SysError::ENOTSOCK)
    }
}

fn linux_user_buffer_readable(address: usize, len: usize) -> bool {
    if !syscall_logic::user_buffer_valid(address, len) {
        return false;
    }
    #[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
    {
        return linux_user_range_readable(address, len);
    }
    #[cfg(target_arch = "x86_64")]
    true
}

fn linux_user_buffer_writable(address: usize, len: usize) -> bool {
    if !syscall_logic::user_buffer_valid(address, len) {
        return false;
    }
    #[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
    {
        return linux_user_range_writable(address, len);
    }
    #[cfg(target_arch = "x86_64")]
    true
}

/// A buffer that can be copied without taking a fatal kernel fault.
///
/// On a kernel thread with no Linux process, any non-null pointer otherwise
/// looks like a resident kernel buffer. Fuzzed pointers such as `3` are not
/// mapped. Only the registered dispatch arena, or a real user mapping, is
/// copied.
fn linux_copy_range_is_resident(address: usize, len: usize) -> bool {
    if len == 0 {
        return true;
    }
    if address == 0 || address.checked_add(len).is_none() {
        return false;
    }
    if linux_task::kernel_dispatch_range_contains(address, len) {
        return true;
    }
    if linux_process::current_pid().is_err() {
        return false;
    }
    linux_user_buffer_writable(address, len)
}

fn linux_zero_user(ptr: usize, len: usize) -> SysResult {
    if !syscall_logic::user_buffer_valid(ptr, len) {
        return Err(SysError::EFAULT);
    }
    linux_fill_user(ptr, len, 0)
}

fn linux_read_u64_user(ptr: usize) -> Result<u64, SysError> {
    if !syscall_logic::user_buffer_valid(ptr, core::mem::size_of::<u64>()) {
        return Err(SysError::EFAULT);
    }
    let mut bytes = [0u8; core::mem::size_of::<u64>()];
    linux_copy_from_user(ptr, &mut bytes)?;
    Ok(u64::from_ne_bytes(bytes))
}

#[derive(Clone, Copy)]
struct LinuxCopyOffset {
    address: usize,
    initial: u64,
}

fn linux_read_user_copy_offset(address: usize) -> Result<Option<LinuxCopyOffset>, SysError> {
    if address == 0 {
        return Ok(None);
    }
    if !linux_user_buffer_writable(address, core::mem::size_of::<u64>()) {
        return Err(SysError::EFAULT);
    }
    Ok(Some(LinuxCopyOffset {
        address,
        initial: linux_read_u64_user(address)?,
    }))
}

fn linux_positioned_fxfs_file(
    fd: usize,
    offset: Option<LinuxCopyOffset>,
    writable: bool,
) -> Result<Option<LinuxFxfsFileRecord>, SysError> {
    let Some(offset) = offset else {
        return Ok(None);
    };
    let state = memory_state();
    let record = state
        .get_fd(fd)
        .filter(|record| {
            if writable {
                record.writable
            } else {
                record.readable
            }
        })
        .ok_or(SysError::ENODEV)?;
    let mut file = state
        .linux_fxfs_file(record.handle)
        .cloned()
        .ok_or(SysError::ESPIPE)?;
    let offset = usize::try_from(offset.initial).map_err(|_| SysError::EINVAL)?;
    fxfs::position_cursor(&mut file.cursor, offset).map_err(|_| SysError::EINVAL)?;
    Ok(Some(file))
}

fn linux_rollback_copy_offsets(
    input: Option<LinuxCopyOffset>,
    output: Option<LinuxCopyOffset>,
    completed: usize,
) -> Result<(), SysError> {
    let mut result = Ok(());
    for offset in [input, output].into_iter().flatten() {
        if let Err(error) = linux_write_user_u64(
            offset.address,
            offset.initial.saturating_add(completed as u64),
        ) {
            result = Err(error);
        }
    }
    result
}

fn linux_commit_copy_offsets(
    input: Option<LinuxCopyOffset>,
    output: Option<LinuxCopyOffset>,
    completed: usize,
    next_completed: usize,
) -> Result<(), SysError> {
    for offset in [input, output].into_iter().flatten() {
        if let Err(error) = linux_write_user_u64(
            offset.address,
            offset.initial.saturating_add(next_completed as u64),
        ) {
            let _ = linux_rollback_copy_offsets(input, output, completed);
            return Err(error);
        }
    }
    Ok(())
}

fn linux_copy_file_read_bytes(
    fd: usize,
    positioned: &mut Option<LinuxFxfsFileRecord>,
    out: &mut [u8],
) -> SysResult {
    if let Some(file) = positioned.as_mut() {
        fxfs::cursor_read(&mut file.cursor, out).map_err(|_| SysError::EIO)
    } else {
        linux_fd_read_bytes(fd, out)
    }
}

fn linux_copy_file_write_bytes(
    fd: usize,
    positioned: &mut Option<LinuxFxfsFileRecord>,
    bytes: &[u8],
) -> SysResult {
    if let Some(file) = positioned.as_mut() {
        fxfs::cursor_write(&mut file.cursor, bytes).map_err(|_| SysError::EIO)
    } else {
        linux_fd_write_bytes(fd, bytes)
    }
}

fn linux_copy_file_rollback_read(
    fd: usize,
    positioned: &Option<LinuxFxfsFileRecord>,
    bytes: &[u8],
) -> Result<(), SysError> {
    if positioned.is_some() {
        Ok(())
    } else {
        linux_fd_rollback_read_bytes(fd, bytes)
    }
}

fn linux_user_handler_executable(handler: u64) -> bool {
    // SIG_DFL is 0 and SIG_IGN is 1. On AArch64 any other address must be one
    // of this process's executable user pages. Other architectures keep the
    // previous handler acceptance so this change does not alter them.
    #[cfg(target_arch = "aarch64")]
    {
        crate::kernel_lowlevel::aarch64_exception_logic_shared::el0_signal_handler_may_run(
            handler,
            linux_process_memory::current_user_executable(handler as usize),
        )
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        handler > 1
    }
}

/// Terminate the current EL0 thread after an undefined instruction, an
/// alignment fault, or any other synchronous exception that is not a
/// deliverable memory fault. Returns false when there is no Linux task, in
/// which case the caller must abandon the EL0 frame without halting.
///
/// A `true` return means an EL1 resume was prepared (the launch path) and the
/// exception return should use it. Process death of the current thread does
/// not return.
pub fn terminate_el0_synchronous_fault(signum: usize) -> bool {
    let Ok(task) = linux_task::current_task() else {
        return false;
    };
    crate::user_level::services::security_case::observe_fault(0);
    terminate_linux_process_by_signal(task.tgid, signum).is_ok()
}

fn linux_signal_user_range_readable(address: usize, len: usize) -> bool {
    linux_user_buffer_readable(address, len)
}

fn linux_signal_user_range_writable(address: usize, len: usize) -> bool {
    linux_user_buffer_writable(address, len)
}

fn linux_sleep_user_range_readable(address: usize, len: usize) -> bool {
    linux_user_buffer_readable(address, len)
}

fn linux_sleep_user_range_writable(address: usize, len: usize) -> bool {
    linux_user_buffer_writable(address, len)
}

fn linux_read_user_timespec(address: usize) -> Result<LinuxTimespec, SysError> {
    let size = core::mem::size_of::<LinuxTimespec>();
    if !linux_sleep_user_range_readable(address, size) {
        return Err(SysError::EFAULT);
    }
    let mut bytes = [0u8; core::mem::size_of::<LinuxTimespec>()];
    linux_copy_from_user(address, &mut bytes)?;
    let mut seconds = [0u8; core::mem::size_of::<i64>()];
    let mut nanoseconds = [0u8; core::mem::size_of::<i64>()];
    seconds.copy_from_slice(&bytes[..core::mem::size_of::<i64>()]);
    nanoseconds.copy_from_slice(&bytes[core::mem::size_of::<i64>()..]);
    Ok(LinuxTimespec {
        tv_sec: i64::from_ne_bytes(seconds),
        tv_nsec: i64::from_ne_bytes(nanoseconds),
    })
}

fn linux_mqueue_deadline(
    timeout: usize,
) -> Result<Option<linux_mqueue::LinuxMqueueDeadline>, SysError> {
    if timeout == 0 {
        return Ok(None);
    }
    let requested = linux_read_user_timespec(timeout)?;
    let requested_realtime =
        syscall_logic::linux_posix_timespec_nanoseconds(requested.tv_sec, requested.tv_nsec)
            .ok_or(SysError::EINVAL)?;
    let offset = LINUX_REALTIME_OFFSET_NANOS.load(Ordering::SeqCst);
    let target_monotonic = i128::from(requested_realtime) - i128::from(offset);
    let target_monotonic = if target_monotonic <= 0 {
        0
    } else {
        u64::try_from(target_monotonic).map_err(|_| SysError::EOVERFLOW)?
    };
    let ticks = target_monotonic / LINUX_SIGNAL_TICK_NANOS
        + u64::from(target_monotonic % LINUX_SIGNAL_TICK_NANOS != 0);
    Ok(Some(linux_mqueue::LinuxMqueueDeadline {
        ticks,
        absolute_realtime_nanoseconds: Some(requested_realtime),
    }))
}

fn linux_write_sleep_remaining(address: usize, wait: LinuxSleepWait) -> SysResult {
    let relative = wait.relative.ok_or(SysError::EINVAL)?;
    if address == 0 {
        return Ok(0);
    }
    let size = core::mem::size_of::<LinuxTimespec>();
    if !linux_sleep_user_range_writable(address, size) {
        return Err(SysError::EFAULT);
    }
    let now = crate::kernel_lowlevel::timer::get_tick_count();
    let (tv_sec, tv_nsec) = linux_task::linux_sleep_remaining_timespec(
        relative.started_at,
        relative.requested_nanoseconds,
        now,
        LINUX_SIGNAL_TICK_NANOS,
    )
    .ok_or(SysError::EINVAL)?;
    let mut bytes = [0u8; core::mem::size_of::<LinuxTimespec>()];
    bytes[..core::mem::size_of::<i64>()].copy_from_slice(&tv_sec.to_ne_bytes());
    bytes[core::mem::size_of::<i64>()..].copy_from_slice(&tv_nsec.to_ne_bytes());
    linux_copy_to_user(address, &bytes)?;
    Ok(0)
}

fn wake_linux_sleep_outcomes(
    expired: [Option<(usize, usize, LinuxBlockReason)>; linux_task::LINUX_TASK_LIMIT],
) {
    for identity in expired.into_iter().flatten() {
        let (tid, scheduler_thread, reason) = identity;
        if !linux_task::wake_blocked(tid, scheduler_thread, reason) {
            let _ = linux_task::cancel_sleep(tid, scheduler_thread);
        }
    }
}

fn linux_pending_signal_interrupts_sleep(signum: usize) -> bool {
    linux_signal_disposition(signum).is_ok_and(linux_task::linux_signal_interrupts_sleep)
}

fn linux_sleep_has_deliverable_pending_signal() -> Result<bool, SysError> {
    let current = linux_task::current_task()?;
    // Stop and continue are handled by parking and resuming the same deadline.
    // Only a terminating or caught signal makes nanosleep return EINTR.
    // Disposition reads the process signal lock, so collect candidates first.
    // Calling it inside either runtime lock nests that lock and deadlocks.
    let mut candidates = [0usize; 64];
    let mut count = 0usize;
    linux_task::with_current_signal_state(|state| {
        let mut pending = state.pending_mask();
        while pending != 0 && count < candidates.len() {
            let signum = pending.trailing_zeros() as usize + 1;
            let bit = linux_signal_bit(signum);
            if bit == 0 {
                break;
            }
            if state.mask & bit == 0 {
                candidates[count] = signum;
                count += 1;
            }
            pending &= !bit;
        }
    })?;
    for signum in candidates[..count].iter().copied() {
        if linux_pending_signal_interrupts_sleep(signum) {
            return Ok(true);
        }
    }
    Ok(linux_task::with_task_and_process_signals(current.tgid, |tasks, actions, pending| {
        pending
            .peek_eligible(|signum| {
                linux_task::linux_signal_interrupts_sleep(linux_task::linux_signal_disposition(
                    actions[signum].handler,
                    signum,
                )) && tasks.process_signal_target_for(current.tgid, signum) == Some(current)
            })
            .is_some()
    })
    .unwrap_or(false))
}

fn linux_sleep_until(wait: LinuxSleepWait, rem: usize) -> SysResult {
    let now = crate::kernel_lowlevel::timer::get_tick_count();
    crate::user_level::services::posix_test::poll_timeout(now);
    if linux_task::root_timeout_armed()
        && linux_task::current_task().is_ok_and(|task| task.tgid == linux_process::LINUX_ROOT_PID)
    {
        return Err(SysError::EINTR);
    }
    if wait.deadline <= now {
        return Ok(0);
    }
    if linux_task::kernel_dispatch_active() {
        return Ok(0);
    }
    if wait.relative.is_some()
        && rem != 0
        && !linux_sleep_user_range_writable(rem, core::mem::size_of::<LinuxTimespec>())
    {
        return Err(SysError::EFAULT);
    }

    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    // A timer armed with an already-expired absolute time stays deferred so
    // its signal is not consumed on the way out of timer_settime. Publish it
    // here, before deciding to block, so sleep returns EINTR and the handler
    // runs on the syscall return path.
    release_current_posix_timer_running_deferrals();
    deliver_linux_posix_timer_signals_from_irq();
    let pending = match linux_sleep_has_deliverable_pending_signal() {
        Ok(pending) => pending,
        Err(error) => {
            crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
            return Err(error);
        }
    };
    if pending {
        let remaining = if wait.relative.is_some() {
            linux_write_sleep_remaining(rem, wait)
        } else {
            Ok(0)
        };
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        remaining?;
        return Err(SysError::EINTR);
    }
    let installed = match linux_task::install_current_sleep(wait) {
        Ok(installed) => installed,
        Err(error) => {
            crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
            return Err(error);
        }
    };
    if !installed {
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        return Err(SysError::EAGAIN);
    }
    if linux_task::block_current(LinuxBlockReason::Sleep).is_err() {
        let _ = linux_task::cancel_current_sleep();
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        return Err(SysError::EAGAIN);
    }

    scheduler::schedule();
    let outcome = match linux_task::take_current_sleep_outcome() {
        Ok(outcome) => outcome,
        Err(error) => {
            let _ = linux_task::cancel_current_sleep();
            crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
            return Err(error);
        }
    };
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    match outcome {
        Some(wait) => match wait.outcome {
            LinuxSleepOutcome::Completed => Ok(0),
            LinuxSleepOutcome::Interrupted => {
                if wait.relative.is_some() {
                    linux_write_sleep_remaining(rem, wait)?;
                }
                Err(SysError::EINTR)
            }
            LinuxSleepOutcome::Waiting => {
                let _ = linux_task::cancel_current_sleep();
                Err(SysError::EAGAIN)
            }
        },
        None => {
            let _ = linux_task::cancel_current_sleep();
            Err(SysError::EAGAIN)
        }
    }
}

fn linux_high_resolution_relative_sleep_until(deadline: u64, rem: usize) -> SysResult {
    if rem != 0 && !linux_sleep_user_range_writable(rem, core::mem::size_of::<LinuxTimespec>()) {
        return Err(SysError::EFAULT);
    }
    // Same short-circuit as linux_sleep_until. A pending signal must not turn
    // a kernel-dispatch nanosleep (shell testsc, fuzzsc) into EINTR.
    if linux_task::kernel_dispatch_active() {
        return Ok(0);
    }

    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let pending = match linux_sleep_has_deliverable_pending_signal() {
        Ok(pending) => pending,
        Err(error) => {
            crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
            return Err(error);
        }
    };
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    if pending {
        let remaining = deadline.saturating_sub(monotonic_nanos());
        let write_result = if rem != 0 {
            linux_write_user_timespec(rem, linux_timespec_from_nanoseconds(remaining))
        } else {
            Ok(0)
        };
        write_result?;
        return Err(SysError::EINTR);
    }

    let now_nanoseconds = monotonic_nanos();
    if now_nanoseconds >= deadline {
        compiler_fence(Ordering::SeqCst);
        // Already past the deadline: the caller observes a near-zero sleep.
        note_notify_gate_sleep_sample(0);
        return Ok(0);
    }
    let remaining_nanoseconds = deadline.saturating_sub(now_nanoseconds);
    let now_ticks = crate::kernel_lowlevel::timer::get_tick_count();
    let tick_deadline = linux_task::linux_sleep_relative_deadline_ticks_precise(
        now_ticks,
        remaining_nanoseconds,
        LINUX_SIGNAL_TICK_NANOS,
    )
    .ok_or(SysError::EOVERFLOW)?;
    let mut wait =
        LinuxSleepWait::relative_waiting(tick_deadline, now_ticks, remaining_nanoseconds);
    wait.precision_deadline_nanoseconds = Some(deadline);
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    crate::kernel_lowlevel::timer::arm_at_nanoseconds(deadline);
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    let result = linux_sleep_until(wait, rem);
    note_notify_gate_sleep_sample(monotonic_nanos().saturating_sub(now_nanoseconds));
    result
}

fn note_notify_gate_sleep_sample(elapsed_ns: u64) {
    crate::user_level::services::security_case::note_notify_gate_sleep(elapsed_ns);
}

fn linux_hybrid_relative_sleep_until(
    deadline_nanoseconds: u64,
    requested_nanoseconds: u64,
    rem: usize,
) -> SysResult {
    if requested_nanoseconds == 0
        || requested_nanoseconds > LINUX_HYBRID_RELATIVE_SLEEP_MAX_NANOS
        || requested_nanoseconds <= LINUX_HIGH_RES_RELATIVE_SLEEP_MAX_NANOS
    {
        return Err(SysError::EINVAL);
    }
    if rem != 0 && !linux_sleep_user_range_writable(rem, core::mem::size_of::<LinuxTimespec>()) {
        return Err(SysError::EFAULT);
    }

    let coarse_nanoseconds =
        requested_nanoseconds.saturating_sub(LINUX_HYBRID_RELATIVE_SLEEP_MARGIN_NANOS);
    if coarse_nanoseconds != 0 {
        let coarse_seconds = i64::try_from(coarse_nanoseconds / LINUX_NANOS_PER_SECOND)
            .map_err(|_| SysError::EOVERFLOW)?;
        let coarse_subsecond =
            i64::try_from(coarse_nanoseconds % LINUX_NANOS_PER_SECOND).unwrap_or(0);
        let now = crate::kernel_lowlevel::timer::get_tick_count();
        let coarse_deadline = linux_task::linux_sleep_relative_deadline_ticks(
            now,
            coarse_seconds,
            coarse_subsecond,
            LINUX_SIGNAL_TICK_NANOS,
        )
        .ok_or(SysError::EOVERFLOW)?;
        if let Err(error) = linux_sleep_until(LinuxSleepWait::waiting(coarse_deadline), 0) {
            if error == SysError::EINTR && rem != 0 {
                let remaining = deadline_nanoseconds.saturating_sub(monotonic_nanos());
                linux_write_user_timespec(rem, linux_timespec_from_nanoseconds(remaining))?;
            }
            return Err(error);
        }
    }

    linux_high_resolution_relative_sleep_until(deadline_nanoseconds, rem)
}

fn linux_signal_wait_deadline(timeout: usize) -> Result<Option<u64>, SysError> {
    if timeout == 0 {
        return Ok(None);
    }
    let timeout_size = core::mem::size_of::<LinuxTimespec>();
    if !linux_signal_user_range_readable(timeout, timeout_size) {
        return Err(SysError::EFAULT);
    }
    let mut bytes = [0u8; core::mem::size_of::<LinuxTimespec>()];
    linux_copy_from_user(timeout, &mut bytes)?;
    let mut seconds = [0u8; core::mem::size_of::<i64>()];
    let mut nanoseconds = [0u8; core::mem::size_of::<i64>()];
    seconds.copy_from_slice(&bytes[..core::mem::size_of::<i64>()]);
    nanoseconds.copy_from_slice(&bytes[core::mem::size_of::<i64>()..]);
    linux_task::linux_signal_timespec_to_ticks_ceil(
        crate::kernel_lowlevel::timer::get_tick_count(),
        i64::from_ne_bytes(seconds),
        i64::from_ne_bytes(nanoseconds),
        LINUX_SIGNAL_TICK_NANOS,
    )
    .map(Some)
    .ok_or(SysError::EINVAL)
}

fn copy_linux_signal_wait_info(
    record: LinuxPendingSignal,
    output_address: usize,
) -> Result<(), SysError> {
    if output_address == 0 {
        return Ok(());
    }
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    compiler_fence(Ordering::SeqCst);
    let result = (|| {
        if !linux_signal_user_range_writable(output_address, LINUX_SIGNAL_INFO_BYTES) {
            return Err(SysError::EFAULT);
        }
        if record.has_info {
            linux_copy_to_user(output_address, &record.info)?;
        } else {
            linux_zero_user(output_address, LINUX_SIGNAL_INFO_BYTES)?;
            linux_copy_to_user(output_address, &(record.signum as i32).to_ne_bytes())?;
        }
        compiler_fence(Ordering::SeqCst);
        Ok(())
    })();
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    result
}

fn finish_linux_signal_wait(
    deliverable: LinuxDeliverableSignal,
    output_address: usize,
) -> SysResult {
    let record = deliverable.record;
    if let Err(error) = copy_linux_signal_wait_info(record, output_address) {
        requeue_linux_signal(deliverable)?;
        return Err(error);
    }
    commit_linux_signal(deliverable)?;
    Ok(record.signum)
}

fn linux_write_cstr(buf: usize, len: usize, value: &[u8]) -> SysResult {
    if len == 0 || buf == 0 {
        return Err(SysError::EFAULT);
    }
    if value.len().saturating_add(1) > len {
        return Err(SysError::EINVAL);
    }
    linux_copy_to_user(buf, value)?;
    linux_copy_to_user(buf.checked_add(value.len()).ok_or(SysError::EFAULT)?, &[0])?;
    Ok(buf)
}

fn linux_write_stat_from_attrs(
    stat_ptr: usize,
    object_id: u64,
    attrs: fxfs::FxfsAttributes,
) -> SysResult {
    const ST_DEV_OFF: usize = 0;
    const ST_INO_OFF: usize = 8;
    const ST_MODE_OFF: usize = 16;
    const ST_NLINK_OFF: usize = 20;
    const ST_UID_OFF: usize = 24;
    const ST_GID_OFF: usize = 28;
    const ST_SIZE_OFF: usize = 48;
    const ST_BLKSIZE_OFF: usize = 56;
    const ST_BLOCKS_OFF: usize = 64;
    const ST_ATIME_OFF: usize = 72;
    const ST_MTIME_OFF: usize = 88;
    const ST_CTIME_OFF: usize = 104;

    linux_zero_user(stat_ptr, core::mem::size_of::<LinuxStat>())?;
    let (device, inode) =
        syscall_logic::linux_fxfs_stat_identity(object_id).ok_or(SysError::EIO)?;

    let size = core::cmp::min(attrs.size, i64::MAX as usize) as i64;
    let blocks = ((attrs.size.saturating_add(511)) / 512) as i64;
    let atime = core::cmp::min(attrs.accessed_at, i64::MAX as u64) as i64;
    let mtime = core::cmp::min(attrs.modified_at, i64::MAX as u64) as i64;
    let ctime = core::cmp::min(attrs.modified_at, i64::MAX as u64) as i64;
    for (offset, bytes) in [
        (ST_DEV_OFF, device.to_ne_bytes()),
        (ST_INO_OFF, inode.to_ne_bytes()),
        (ST_SIZE_OFF, size.to_ne_bytes()),
        (ST_BLOCKS_OFF, blocks.to_ne_bytes()),
        (ST_ATIME_OFF, atime.to_ne_bytes()),
        (ST_MTIME_OFF, mtime.to_ne_bytes()),
        (ST_CTIME_OFF, ctime.to_ne_bytes()),
    ] {
        linux_copy_to_user(
            stat_ptr.checked_add(offset).ok_or(SysError::EFAULT)?,
            &bytes,
        )?;
    }
    for (offset, bytes) in [
        (ST_MODE_OFF, attrs.mode.to_ne_bytes()),
        (ST_NLINK_OFF, attrs.link_count.to_ne_bytes()),
        (ST_UID_OFF, attrs.uid.to_ne_bytes()),
        (ST_GID_OFF, attrs.gid.to_ne_bytes()),
        (ST_BLKSIZE_OFF, (PAGE_SIZE as i32).to_ne_bytes()),
    ] {
        linux_copy_to_user(
            stat_ptr.checked_add(offset).ok_or(SysError::EFAULT)?,
            &bytes,
        )?;
    }
    Ok(0)
}

fn linux_write_stat(stat_ptr: usize, mode: u32) -> SysResult {
    linux_write_stat_from_attrs(
        stat_ptr,
        1,
        fxfs::FxfsAttributes {
            mode,
            uid: 0,
            gid: 0,
            size: 0,
            created_at: 0,
            modified_at: 0,
            accessed_at: 0,
            link_count: 1,
        },
    )
}

fn linux_write_statfs(buf: usize) -> SysResult {
    if buf == 0 {
        return Err(SysError::EFAULT);
    }
    linux_write_user_statfs(
        buf,
        LinuxStatFs {
            f_type: 0x534d_524f,
            f_bsize: PAGE_SIZE as i64,
            f_blocks: 256,
            f_bfree: 128,
            f_bavail: 128,
            f_files: 256,
            f_ffree: 128,
            f_fsid: (0, 0),
            f_namelen: 255,
            f_frsize: PAGE_SIZE as isize,
            f_flags: 0,
            f_spare: [0; 4],
        },
    )
}

fn linux_write_uts_field(field: &mut [u8; 65], value: &[u8]) {
    let count = core::cmp::min(value.len(), field.len() - 1);
    field[..count].copy_from_slice(&value[..count]);
    field[count] = 0;
}

/// Linux sys_pipe wrapper.
pub fn sys_pipe(fds_ptr: usize) -> SysResult {
    sys_pipe2(fds_ptr, 0)
}

/// Linux sys_dup2 wrapper.
pub fn sys_dup2(fd: usize, new_fd: usize) -> SysResult {
    if fd == new_fd {
        if linux_fd_known(fd) {
            Ok(new_fd)
        } else {
            Err(SysError::ENODEV)
        }
    } else {
        sys_dup3(fd, new_fd, 0)
    }
}

pub fn sys_eventfd2(_initval: usize, flags: usize) -> SysResult {
    const LINUX_EVENTFD_ALLOWED_FLAGS: usize = 0x1 | 0x800 | 0x80000;
    if !syscall_logic::linux_memfd_flags_valid(flags, LINUX_EVENTFD_ALLOWED_FLAGS) {
        return Err(SysError::EINVAL);
    }
    let published = compat::create_object(ObjectType::EventFd).map_err(|_| SysError::ENOMEM)?;
    let stored = fd_handle_from_published(published.0)?;
    memory_state().alloc_fd(stored, true, true)
}

const LINUX_EPOLL_CTL_ADD: usize = 1;
const LINUX_EPOLL_CTL_DEL: usize = 2;
const LINUX_EPOLL_CTL_MOD: usize = 3;
const LINUX_EPOLLIN: u32 = 0x0001;
const LINUX_EPOLLOUT: u32 = 0x0004;
const LINUX_EPOLL_MAX_SETS: usize = 8;
const LINUX_EPOLL_MAX_ITEMS: usize = 8;
const LINUX_EPOLL_EVENT_BYTES: usize = 16;

#[derive(Clone, Copy)]
struct LinuxEpollItem {
    fd: i32,
    events: u32,
    data: u64,
}

#[derive(Clone, Copy)]
struct LinuxEpollSet {
    epfd: usize,
    used: bool,
    count: usize,
    items: [LinuxEpollItem; LINUX_EPOLL_MAX_ITEMS],
}

impl LinuxEpollSet {
    const EMPTY: Self = Self {
        epfd: 0,
        used: false,
        count: 0,
        items: [LinuxEpollItem {
            fd: -1,
            events: 0,
            data: 0,
        }; LINUX_EPOLL_MAX_ITEMS],
    };
}

static mut LINUX_EPOLL_SETS: [LinuxEpollSet; LINUX_EPOLL_MAX_SETS] =
    [LinuxEpollSet::EMPTY; LINUX_EPOLL_MAX_SETS];

#[allow(static_mut_refs)]
fn linux_epoll_sets() -> &'static mut [LinuxEpollSet; LINUX_EPOLL_MAX_SETS] {
    unsafe { &mut LINUX_EPOLL_SETS }
}

fn linux_epoll_reset() {
    *linux_epoll_sets() = [LinuxEpollSet::EMPTY; LINUX_EPOLL_MAX_SETS];
}

fn linux_epoll_find_set(sets: &[LinuxEpollSet], epfd: usize) -> Option<usize> {
    sets.iter().position(|set| set.used && set.epfd == epfd)
}

fn linux_epoll_alloc_set(epfd: usize) -> Result<usize, SysError> {
    let sets = linux_epoll_sets();
    if let Some(index) = linux_epoll_find_set(sets, epfd) {
        sets[index] = LinuxEpollSet {
            epfd,
            used: true,
            count: 0,
            items: LinuxEpollSet::EMPTY.items,
        };
        return Ok(index);
    }
    let Some(index) = sets.iter().position(|set| !set.used) else {
        return Err(SysError::ENOMEM);
    };
    sets[index] = LinuxEpollSet {
        epfd,
        used: true,
        count: 0,
        items: LinuxEpollSet::EMPTY.items,
    };
    Ok(index)
}

fn linux_epoll_release(epfd: usize) {
    let sets = linux_epoll_sets();
    if let Some(index) = linux_epoll_find_set(sets, epfd) {
        sets[index] = LinuxEpollSet::EMPTY;
    }
}

fn linux_epoll_fd_class(fd: usize) -> syscall_logic::LinuxEpollFdClass {
    if !linux_fd_known(fd) {
        return syscall_logic::LinuxEpollFdClass::Missing;
    }
    if linux_epoll_find_set(linux_epoll_sets(), fd).is_some() {
        syscall_logic::LinuxEpollFdClass::Epoll
    } else {
        syscall_logic::LinuxEpollFdClass::Other
    }
}

fn linux_epoll_reject_error(reject: syscall_logic::LinuxEpollReject) -> SysError {
    match reject {
        syscall_logic::LinuxEpollReject::Ebadf => SysError::EBADF,
        syscall_logic::LinuxEpollReject::Efault => SysError::EFAULT,
        syscall_logic::LinuxEpollReject::Einval => SysError::EINVAL,
    }
}

fn linux_read_user_epoll_event(address: usize) -> Result<(u32, u64), SysError> {
    let mut bytes = [0u8; LINUX_EPOLL_EVENT_BYTES];
    linux_copy_from_user(address, &mut bytes)?;
    let mut events_bytes = [0u8; 4];
    events_bytes.copy_from_slice(&bytes[0..4]);
    let mut data_bytes = [0u8; 8];
    data_bytes.copy_from_slice(&bytes[8..16]);
    Ok((
        u32::from_ne_bytes(events_bytes),
        u64::from_ne_bytes(data_bytes),
    ))
}

fn linux_write_user_epoll_event(address: usize, events: u32, data: u64) -> Result<(), SysError> {
    let mut bytes = [0u8; LINUX_EPOLL_EVENT_BYTES];
    bytes[0..4].copy_from_slice(&events.to_ne_bytes());
    bytes[8..16].copy_from_slice(&data.to_ne_bytes());
    linux_copy_to_user(address, &bytes)
}

fn linux_epoll_fd_revents(fd: usize, requested: u32) -> u32 {
    let Some(record) = memory_state().get_fd(fd) else {
        return 0x0008; // EPOLLERR
    };
    let queued = compat::queued_bytes(HandleValue(record.handle)).unwrap_or(0);
    let mut revents = 0u32;
    if requested & LINUX_EPOLLIN != 0 && record.readable && queued > 0 {
        revents |= LINUX_EPOLLIN;
    }
    if requested & LINUX_EPOLLOUT != 0 && record.writable {
        revents |= LINUX_EPOLLOUT;
    }
    revents
}

pub fn sys_epoll_create1(flags: usize) -> SysResult {
    const LINUX_EPOLL_ALLOWED_FLAGS: usize = 0x80000;
    if !syscall_logic::linux_memfd_flags_valid(flags, LINUX_EPOLL_ALLOWED_FLAGS) {
        return Err(SysError::EINVAL);
    }
    let published = compat::create_object(ObjectType::Port).map_err(|_| SysError::ENOMEM)?;
    let stored = fd_handle_from_published(published.0)?;
    let epfd = memory_state().alloc_fd(stored, true, true)?;
    linux_epoll_alloc_set(epfd)?;
    Ok(epfd)
}

pub fn sys_epoll_ctl(epfd: usize, op: usize, fd: usize, event: usize) -> SysResult {
    if let Some(reject) = syscall_logic::linux_epoll_ctl_reject(
        linux_epoll_fd_class(epfd),
        linux_fd_known(fd),
        epfd == fd,
        op,
        event,
    ) {
        return Err(linux_epoll_reject_error(reject));
    }
    let sets = linux_epoll_sets();
    let set_index = linux_epoll_find_set(sets, epfd).ok_or(SysError::EINVAL)?;
    let set = &mut sets[set_index];
    let existing = set.items[..set.count]
        .iter()
        .position(|item| item.fd == fd as i32);
    match op {
        LINUX_EPOLL_CTL_ADD => {
            if existing.is_some() {
                return Err(SysError::EEXIST);
            }
            if set.count >= LINUX_EPOLL_MAX_ITEMS {
                return Err(SysError::ENOMEM);
            }
            let (events, data) = linux_read_user_epoll_event(event)?;
            set.items[set.count] = LinuxEpollItem {
                fd: fd as i32,
                events,
                data,
            };
            set.count += 1;
            Ok(0)
        }
        LINUX_EPOLL_CTL_MOD => {
            let index = existing.ok_or(SysError::ENOENT)?;
            let (events, data) = linux_read_user_epoll_event(event)?;
            set.items[index].events = events;
            set.items[index].data = data;
            Ok(0)
        }
        LINUX_EPOLL_CTL_DEL => {
            let index = existing.ok_or(SysError::ENOENT)?;
            set.count -= 1;
            if index < set.count {
                set.items[index] = set.items[set.count];
            }
            set.items[set.count] = LinuxEpollItem {
                fd: -1,
                events: 0,
                data: 0,
            };
            Ok(0)
        }
        _ => Err(SysError::EINVAL),
    }
}

pub fn sys_epoll_pwait(
    epfd: usize,
    events: usize,
    maxevents: usize,
    _timeout: isize,
    _sigmask: usize,
) -> SysResult {
    if let Some(reject) =
        syscall_logic::linux_epoll_pwait_reject(linux_epoll_fd_class(epfd), events, maxevents)
    {
        return Err(linux_epoll_reject_error(reject));
    }
    let byte_len = maxevents
        .checked_mul(LINUX_EPOLL_EVENT_BYTES)
        .ok_or(SysError::EINVAL)?;
    if !linux_user_buffer_writable(events, byte_len) {
        return Err(SysError::EFAULT);
    }
    let sets = linux_epoll_sets();
    let set_index = linux_epoll_find_set(sets, epfd).ok_or(SysError::EINVAL)?;
    let set = sets[set_index];
    let mut filled = 0usize;
    for item in set.items[..set.count].iter() {
        if filled >= maxevents {
            break;
        }
        let revents = linux_epoll_fd_revents(item.fd as usize, item.events);
        if revents == 0 {
            continue;
        }
        linux_write_user_epoll_event(
            events
                .checked_add(filled * LINUX_EPOLL_EVENT_BYTES)
                .ok_or(SysError::EFAULT)?,
            revents,
            item.data,
        )?;
        filled += 1;
    }
    Ok(filled)
}

/// Linux epoll_pwait2. `timeout == 0` is a NULL timespec (wait indefinitely).
/// A present timespec is checked for `EINVAL` / `EFAULT`, then the call
/// reports events that are already ready. This kernel does not sleep in the
/// dispatcher, matching epoll_pwait's modeled timeout.
pub fn sys_epoll_pwait2(
    epfd: usize,
    events: usize,
    maxevents: usize,
    timeout: usize,
    sigmask: usize,
) -> SysResult {
    if timeout != 0 {
        let requested = linux_read_user_timespec(timeout)?;
        if let Some(reject) = syscall_logic::linux_epoll_pwait2_timeout_reject(
            false,
            requested.tv_sec,
            requested.tv_nsec,
        ) {
            return Err(linux_epoll_reject_error(reject));
        }
    }
    sys_epoll_pwait(epfd, events, maxevents, 0, sigmask)
}

/// Linux sys_open wrapper.
pub fn sys_open(path: usize, flags: usize, mode: usize) -> SysResult {
    sys_openat(usize::MAX - 99, path, flags, mode)
}

/// Linux sys_openat compatibility implementation.
pub fn sys_openat(dirfd: usize, path: usize, flags: usize, mode: usize) -> SysResult {
    if path == 0 {
        return Err(SysError::EFAULT);
    }
    if dirfd != usize::MAX - 99
        && !syscall_logic::linux_fd_target_valid(dirfd, LINUX_STDIO_FD_MAX)
        && !linux_fd_is_dir(dirfd)
    {
        return Err(SysError::ENODEV);
    }
    if !syscall_logic::linux_open_access_mode_valid(
        flags,
        LINUX_O_ACCMODE,
        LINUX_O_RDONLY,
        LINUX_O_WRONLY,
        LINUX_O_RDWR,
    ) || !syscall_logic::linux_open_flags_valid(flags, LINUX_OPEN_ALLOWED_FLAGS)
    {
        return Err(SysError::EINVAL);
    }

    let object_type = if syscall_logic::linux_open_is_directory(flags, LINUX_O_DIRECTORY) {
        ObjectType::LinuxDir
    } else {
        ObjectType::LinuxFile
    };
    let path_str = linux_user_cstr(path, LINUX_PATH_MAX_BYTES)?;
    if let Some(error) = linux_shm_path_error(&path_str) {
        return Err(error);
    }
    let access_mode = flags & LINUX_O_ACCMODE;
    let cached_handle = path_str
        .starts_with(LINUX_SHM_ROOT_PATH)
        .then(|| memory_state().linux_shm_cached_handle(&path_str))
        .flatten();
    let create_exclusive = flags & (LINUX_O_CREAT | LINUX_O_EXCL) == (LINUX_O_CREAT | LINUX_O_EXCL);
    if cached_handle.is_some() && create_exclusive {
        return Err(SysError::EEXIST);
    }
    let existed_in_fxfs = cached_handle.is_some() || fxfs::attrs(&path_str).is_ok();
    if path_str.starts_with(LINUX_SHM_ROOT_PATH) && existed_in_fxfs {
        let _ = linux_shm_check_open_permissions(&path_str, access_mode)?;
    }
    if cached_handle.is_some()
        && path_str.starts_with(LINUX_SHM_ROOT_PATH)
        && flags & LINUX_O_TRUNC != 0
    {
        if access_mode == LINUX_O_RDONLY {
            return Err(SysError::EINVAL);
        }
        fxfs::write_file(&path_str, &[]).map_err(linux_fxfs_error)?;
    }
    if object_type == ObjectType::LinuxFile
        && access_mode == LINUX_O_RDONLY
        && flags & LINUX_O_CREAT == 0
        && !linux_path_visible(&path_str)
    {
        return Err(SysError::ENOENT);
    }
    if memory_state()
        .process_resources(linux_resource_pid()?)
        .is_some_and(|resources| resources.descriptors.len() >= LINUX_MAX_OPEN_FDS)
    {
        return Err(SysError::EMFILE);
    }
    let fxfs_cursor = match cached_handle {
        Some((_, _, cursor)) => Some(cursor),
        None => linux_prepare_fxfs_cursor(&path_str, object_type, flags, access_mode)?,
    };
    if object_type == ObjectType::LinuxFile && !existed_in_fxfs && flags & LINUX_O_CREAT != 0 {
        linux_apply_creation_attributes(&path_str, mode)?;
    }
    let handle = match cached_handle {
        Some((handle, _, _)) => HandleValue(handle),
        None => {
            let published = compat::create_object(object_type).map_err(|_| SysError::ENOMEM)?;
            match fd_handle_from_published(published.0) {
                Ok(stored) => HandleValue(stored),
                Err(error) => {
                    let _ = sys_handle_close(published.0);
                    return Err(error);
                }
            }
        }
    };
    let state = memory_state();
    let status_flags = flags & (LINUX_O_ACCMODE | LINUX_FCNTL_STATUS_ALLOWED_FLAGS);
    let close_on_exec = flags & LINUX_O_CLOEXEC != 0;
    let fd = match cached_handle {
        Some((_, description_id, _)) => {
            state.alloc_fd_for_description(description_id, status_flags, close_on_exec)?
        }
        None => state.alloc_fd_with_flags(handle.0, status_flags, close_on_exec)?,
    };
    if let Some(cursor) = fxfs_cursor {
        state.bind_linux_fxfs_file(handle.0, String::from(path_str.as_str()), cursor);
        if path_str.starts_with(LINUX_SHM_ROOT_PATH) && cached_handle.is_none() {
            let description_id = state
                .get_fd(fd)
                .map(|record| record.description_id)
                .ok_or(SysError::ENODEV)?;
            state.cache_linux_shm_handle(path_str.as_str(), handle.0, description_id, cursor);
        }
    }
    Ok(fd)
}

pub fn sys_access(path: usize, mode: usize) -> SysResult {
    sys_faccessat(usize::MAX - 99, path, mode, 0)
}

pub fn sys_xattr_path(path: usize, _name: usize, value: usize, size: usize) -> SysResult {
    if path == 0 {
        return Err(SysError::EFAULT);
    }
    if size != 0 && value == 0 {
        return Err(SysError::EFAULT);
    }
    Ok(0)
}

pub fn sys_xattr_fd(fd: usize, _name: usize, value: usize, size: usize) -> SysResult {
    if !linux_fd_known(fd) {
        return Err(SysError::ENODEV);
    }
    if size != 0 && value == 0 {
        return Err(SysError::EFAULT);
    }
    Ok(0)
}

pub fn sys_faccessat(_dirfd: usize, path: usize, mode: usize, _flags: usize) -> SysResult {
    if path == 0 {
        return Err(SysError::EFAULT);
    }
    if !syscall_logic::linux_path_mode_valid(mode, LINUX_ACCESS_MODE_MASK) {
        return Err(SysError::EINVAL);
    }
    let path_str = linux_user_cstr(path, LINUX_PATH_MAX_BYTES)?;
    if !linux_path_visible(&path_str) {
        return Err(SysError::ENOENT);
    }
    Ok(0)
}

pub fn sys_faccessat2(dirfd: usize, path: usize, mode: usize, flags: usize) -> SysResult {
    if !syscall_logic::linux_stat_flags_valid(flags, LINUX_STAT_ALLOWED_FLAGS) {
        return Err(SysError::EINVAL);
    }
    sys_faccessat(dirfd, path, mode, flags)
}

pub fn sys_path_noop(path: usize) -> SysResult {
    if path == 0 {
        Err(SysError::EFAULT)
    } else {
        Ok(0)
    }
}

pub fn sys_getcwd(buf: usize, len: usize) -> SysResult {
    let pid = linux_resource_pid()?;
    let cwd = memory_state()
        .process_resources(pid)
        .map(|resources| resources.cwd.as_bytes())
        .unwrap_or(b"/");
    linux_write_cstr(buf, len, cwd)
}

pub fn sys_chdir(path: usize) -> SysResult {
    let path = linux_user_cstr(path, LINUX_PATH_MAX_BYTES)?;
    memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .cwd = path;
    Ok(0)
}

pub fn sys_fchdir(fd: usize) -> SysResult {
    if !linux_fd_is_dir(fd) {
        return Err(SysError::ENODEV);
    }
    if let Ok(path) = linux_fxfs_path_for_fd(fd, false) {
        memory_state()
            .process_resources_mut(linux_resource_pid()?)
            .cwd = path;
    }
    Ok(0)
}

pub fn sys_chroot(path: usize) -> SysResult {
    let root = linux_user_cstr(path, LINUX_PATH_MAX_BYTES)?;
    let resources = memory_state().process_resources_mut(linux_resource_pid()?);
    resources.root = root;
    resources.container.chrooted = true;
    Ok(0)
}

pub fn sys_mount(
    source: usize,
    target: usize,
    filesystemtype: usize,
    flags: usize,
    _data: usize,
) -> SysResult {
    if target == 0 {
        return Err(SysError::EFAULT);
    }
    let propagation_only = source == 0 && filesystemtype == 0 && flags != 0;
    if source == 0 && filesystemtype == 0 && !propagation_only {
        return Err(SysError::EFAULT);
    }
    if flags & !LINUX_MOUNT_ALLOWED_FLAGS != 0 {
        return Err(SysError::EINVAL);
    }
    memory_state().record_linux_mount(flags)
}

pub fn sys_umount2(target: usize, flags: usize) -> SysResult {
    if target == 0 {
        return Err(SysError::EFAULT);
    }
    if flags & !LINUX_UMOUNT_ALLOWED_FLAGS != 0 {
        return Err(SysError::EINVAL);
    }
    memory_state().record_linux_umount();
    Ok(0)
}

pub fn sys_pivot_root(new_root: usize, put_old: usize) -> SysResult {
    if new_root == 0 || put_old == 0 {
        return Err(SysError::EFAULT);
    }
    memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .container
        .pivot_rooted = true;
    Ok(0)
}

pub fn sys_mkdir(path: usize, mode: usize) -> SysResult {
    sys_mkdirat(usize::MAX - 99, path, mode)
}

pub fn sys_mkdirat(_dirfd: usize, path: usize, _mode: usize) -> SysResult {
    if path == 0 {
        Err(SysError::EFAULT)
    } else {
        Ok(0)
    }
}

pub fn sys_mknodat(_dirfd: usize, path: usize, _mode: usize, _dev: usize) -> SysResult {
    if path == 0 {
        Err(SysError::EFAULT)
    } else {
        Ok(0)
    }
}

pub fn sys_rmdir(path: usize) -> SysResult {
    if path == 0 {
        Err(SysError::EFAULT)
    } else {
        Ok(0)
    }
}

pub fn sys_link(oldpath: usize, newpath: usize) -> SysResult {
    sys_linkat(usize::MAX - 99, oldpath, usize::MAX - 99, newpath, 0)
}

pub fn sys_linkat(
    _olddirfd: usize,
    oldpath: usize,
    _newdirfd: usize,
    newpath: usize,
    flags: usize,
) -> SysResult {
    if oldpath == 0 || newpath == 0 {
        return Err(SysError::EFAULT);
    }
    if flags != 0 {
        return Err(SysError::EINVAL);
    }
    let old_path = linux_user_cstr(oldpath, LINUX_PATH_MAX_BYTES)?;
    let new_path = linux_user_cstr(newpath, LINUX_PATH_MAX_BYTES)?;
    fxfs::link_file(old_path.as_str(), new_path.as_str()).map_err(linux_fxfs_error)?;
    Ok(0)
}

pub fn sys_symlinkat(oldpath: usize, _newdirfd: usize, newpath: usize) -> SysResult {
    if oldpath == 0 || newpath == 0 {
        Err(SysError::EFAULT)
    } else {
        Ok(0)
    }
}

pub fn sys_unlink(path: usize) -> SysResult {
    sys_unlinkat(usize::MAX - 99, path, 0)
}

pub fn sys_unlinkat(_dirfd: usize, path: usize, flags: usize) -> SysResult {
    if path == 0 {
        return Err(SysError::EFAULT);
    }
    if !syscall_logic::linux_unlink_flags_valid(flags, LINUX_UNLINK_ALLOWED_FLAGS) {
        return Err(SysError::EINVAL);
    }
    if flags & LINUX_AT_REMOVEDIR != 0 {
        return Err(SysError::EISDIR);
    }
    let path = linux_user_cstr(path, LINUX_PATH_MAX_BYTES)?;
    if let Some(error) = linux_shm_path_error(&path) {
        return Err(error);
    }
    linux_shm_check_unlink_permissions(&path)?;
    let object_id = fxfs::unlink_file(path.as_str()).map_err(linux_fxfs_error)?;
    if path.starts_with(LINUX_SHM_ROOT_PATH) {
        memory_state().remove_linux_shm_cached_path(path.as_str());
    }
    if !linux_fxfs_object_is_open(object_id) {
        fxfs::release_unlinked_file(object_id).map_err(linux_fxfs_error)?;
    }
    Ok(0)
}

pub fn sys_rename(oldpath: usize, newpath: usize) -> SysResult {
    sys_renameat(usize::MAX - 99, oldpath, usize::MAX - 99, newpath)
}

pub fn sys_renameat(
    _olddirfd: usize,
    oldpath: usize,
    _newdirfd: usize,
    newpath: usize,
) -> SysResult {
    if oldpath == 0 || newpath == 0 {
        Err(SysError::EFAULT)
    } else {
        Ok(0)
    }
}

pub fn sys_renameat2(
    olddirfd: usize,
    oldpath: usize,
    newdirfd: usize,
    newpath: usize,
    flags: usize,
) -> SysResult {
    if !syscall_logic::linux_rename_flags_valid(flags, LINUX_RENAME_ALLOWED_FLAGS) {
        return Err(SysError::EINVAL);
    }
    sys_renameat(olddirfd, oldpath, newdirfd, newpath)
}

pub fn sys_readlink(path: usize, buf: usize, len: usize) -> SysResult {
    sys_readlinkat(usize::MAX - 99, path, buf, len)
}

pub fn sys_readlinkat(_dirfd: usize, path: usize, buf: usize, len: usize) -> SysResult {
    if path == 0 {
        return Err(SysError::EFAULT);
    }
    if len != 0 && buf == 0 {
        return Err(SysError::EFAULT);
    }
    let path_str = linux_user_cstr(path, LINUX_PATH_MAX_BYTES)?;
    if path_str == "/proc/self/exe" {
        let Some(exec_path) = crate::user_level::run_elf::active_exec_path() else {
            return Err(SysError::ENOENT);
        };
        let bytes = exec_path.as_bytes();
        let write_len = core::cmp::min(len, bytes.len());
        linux_copy_to_user(buf, &bytes[..write_len])?;
        return Ok(write_len);
    }
    if !linux_path_visible(&path_str) {
        return Err(SysError::ENOENT);
    }
    Ok(0)
}

pub fn sys_stat(path: usize, stat_ptr: usize) -> SysResult {
    sys_fstatat(usize::MAX - 99, path, stat_ptr, 0)
}

pub fn sys_lstat(path: usize, stat_ptr: usize) -> SysResult {
    sys_fstatat(usize::MAX - 99, path, stat_ptr, 0)
}

pub fn sys_fstat(fd: usize, stat_ptr: usize) -> SysResult {
    if linux_fd_is_console(fd) {
        return linux_write_stat(stat_ptr, 0o020666);
    }
    if !linux_fd_is_file_or_pipe(fd) && !linux_fd_is_dir(fd) {
        return Err(SysError::ENODEV);
    }
    if let Ok(path) = linux_fxfs_path_for_fd(fd, false) {
        if let Ok((object_id, attrs)) = fxfs::attrs_with_object_id(path.as_str()) {
            return linux_write_stat_from_attrs(stat_ptr, object_id, attrs);
        }
    }
    let mode = if linux_fd_is_dir(fd) {
        0o040755
    } else {
        0o100644
    };
    linux_write_stat(stat_ptr, mode)
}

pub fn sys_fstatat(_dirfd: usize, path: usize, stat_ptr: usize, flags: usize) -> SysResult {
    if path == 0 {
        return Err(SysError::EFAULT);
    }
    if !syscall_logic::linux_stat_flags_valid(flags, LINUX_STAT_ALLOWED_FLAGS) {
        return Err(SysError::EINVAL);
    }
    let path_str = linux_user_cstr(path, LINUX_PATH_MAX_BYTES)?;
    if let Ok((object_id, attrs)) = fxfs::attrs_with_object_id(&path_str) {
        return linux_write_stat_from_attrs(stat_ptr, object_id, attrs);
    }
    if !linux_path_visible(&path_str) {
        return Err(SysError::ENOENT);
    }
    linux_write_stat(stat_ptr, 0o100644)
}

pub fn sys_statfs(path: usize, buf: usize) -> SysResult {
    if path == 0 {
        return Err(SysError::EFAULT);
    }
    linux_write_statfs(buf)
}

pub fn sys_fstatfs(fd: usize, buf: usize) -> SysResult {
    if !linux_fd_is_file_or_pipe(fd) && !linux_fd_is_dir(fd) {
        return Err(SysError::ENODEV);
    }
    linux_write_statfs(buf)
}

struct LinuxMetaCred {
    euid: usize,
    egid: usize,
}

fn linux_meta_cred() -> LinuxMetaCred {
    let (credentials, _) = linux_shm_current_credentials();
    LinuxMetaCred {
        euid: credentials.effective_uid,
        egid: credentials.effective_gid,
    }
}

fn linux_normalize_path(path: &str) -> Result<String, SysError> {
    if path.is_empty() || path.len() > LINUX_PATH_MAX_BYTES || !path.starts_with('/') {
        return Err(SysError::ENOENT);
    }
    let mut parts = Vec::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            parts.pop();
            continue;
        }
        if part.len() > LINUX_NAME_MAX_BYTES {
            return Err(SysError::ENAMETOOLONG);
        }
        parts.push(part);
    }
    if parts.is_empty() {
        return Ok(String::from("/"));
    }
    let mut out = String::new();
    for part in parts {
        out.push('/');
        out.push_str(part);
    }
    if out.len() > LINUX_PATH_MAX_BYTES {
        return Err(SysError::ENAMETOOLONG);
    }
    Ok(out)
}

fn linux_join_dir(dir: &str, relative: &str) -> Result<String, SysError> {
    if relative.starts_with('/') {
        return linux_normalize_path(relative);
    }
    let mut combined = String::from(if dir.is_empty() { "/" } else { dir });
    if !combined.ends_with('/') {
        combined.push('/');
    }
    combined.push_str(relative);
    linux_normalize_path(&combined)
}

fn linux_cwd_path() -> Result<String, SysError> {
    let pid = linux_resource_pid()?;
    Ok(memory_state()
        .process_resources(pid)
        .map(|resources| resources.cwd.clone())
        .filter(|cwd| !cwd.is_empty())
        .unwrap_or_else(|| String::from("/")))
}

fn linux_dirfd_directory(dirfd: usize) -> Result<String, SysError> {
    if dirfd == LINUX_AT_FDCWD {
        return linux_cwd_path();
    }
    if memory_state().get_fd(dirfd).is_none() {
        return Err(SysError::EBADF);
    }
    if !linux_fd_is_dir(dirfd) {
        return Err(SysError::ENOTDIR);
    }
    linux_fxfs_path_for_fd(dirfd, false).map_err(|_| SysError::EBADF)
}

fn linux_fd_inode_path(fd: usize) -> Result<String, SysError> {
    if fd == LINUX_AT_FDCWD || memory_state().get_fd(fd).is_none() {
        return Err(SysError::EBADF);
    }
    linux_fxfs_path_for_fd(fd, false).map_err(|_| SysError::EINVAL)
}

/// Resolve `dirfd` + `path`. Absolute paths ignore `dirfd`. An empty path, or
/// a null path when `empty_path` is set, names the inode already open on `dirfd`.
fn linux_at_path(dirfd: usize, path: usize, flags: usize) -> Result<String, SysError> {
    let empty_path = flags & LINUX_AT_EMPTY_PATH != 0;
    if path == 0 {
        if empty_path {
            return linux_fd_inode_path(dirfd);
        }
        return Err(SysError::EFAULT);
    }
    let text = linux_user_cstr(path, LINUX_PATH_MAX_BYTES)?;
    if text.is_empty() {
        if empty_path {
            return linux_fd_inode_path(dirfd);
        }
        return Err(SysError::ENOENT);
    }
    if text.starts_with('/') {
        return linux_normalize_path(&text);
    }
    linux_join_dir(&linux_dirfd_directory(dirfd)?, &text)
}

fn linux_metadata_lookup(path: &str) -> Result<(String, fxfs::FxfsAttributes), SysError> {
    let normalized = linux_normalize_path(path)?;
    let cred = linux_meta_cred();
    let root = fxfs::attrs("/").map_err(linux_fxfs_error)?;
    if !syscall_logic::linux_mode_permission_allowed(
        root.mode,
        root.uid as usize,
        root.gid as usize,
        cred.euid,
        cred.egid,
        false,
        false,
        true,
    ) {
        return Err(SysError::EACCES);
    }
    if normalized == "/" {
        return Ok((normalized, root));
    }
    let mut walked = String::new();
    let parts: Vec<&str> = normalized
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    for (index, part) in parts.iter().enumerate() {
        walked.push('/');
        walked.push_str(part);
        let attrs = fxfs::attrs(&walked).map_err(linux_fxfs_error)?;
        if index + 1 == parts.len() {
            return Ok((walked, attrs));
        }
        if attrs.mode & syscall_logic::LINUX_S_IFMT != syscall_logic::LINUX_S_IFDIR {
            return Err(SysError::ENOTDIR);
        }
        if !syscall_logic::linux_mode_permission_allowed(
            attrs.mode,
            attrs.uid as usize,
            attrs.gid as usize,
            cred.euid,
            cred.egid,
            false,
            false,
            true,
        ) {
            return Err(SysError::EACCES);
        }
    }
    Err(SysError::ENOENT)
}

fn linux_apply_chmod(path: &str, mode: usize) -> SysResult {
    let (path, attrs) = linux_metadata_lookup(path)?;
    let cred = linux_meta_cred();
    if !syscall_logic::linux_chmod_allowed(attrs.uid, cred.euid) {
        return Err(SysError::EPERM);
    }
    let clear_setgid = syscall_logic::linux_chmod_clear_setgid(attrs.gid, cred.egid, cred.euid);
    let new_mode = syscall_logic::linux_chmod_mode(attrs.mode, mode as u32, clear_setgid);
    // ctime and mtime share one inode field. Skip an unchanged mode so a
    // no-op chmod does not move the reported mtime or rewrite the image.
    if new_mode == attrs.mode {
        return Ok(0);
    }
    fxfs::patch_attrs(&path, Some(new_mode), None, None, None, None).map_err(linux_fxfs_error)?;
    Ok(0)
}

fn linux_apply_chown(path: &str, uid: usize, gid: usize) -> SysResult {
    let (path, attrs) = linux_metadata_lookup(path)?;
    let cred = linux_meta_cred();
    let update = syscall_logic::linux_chown_update(
        attrs.uid, attrs.gid, attrs.mode, uid, gid, cred.euid, cred.egid,
    )
    .map_err(|reject| match reject {
        syscall_logic::LinuxChownReject::Eperm => SysError::EPERM,
        syscall_logic::LinuxChownReject::Einval => SysError::EINVAL,
    })?;
    if update.uid == attrs.uid && update.gid == attrs.gid && update.mode == attrs.mode {
        return Ok(0);
    }
    fxfs::patch_attrs(
        &path,
        Some(update.mode),
        Some(update.uid),
        Some(update.gid),
        None,
        None,
    )
    .map_err(linux_fxfs_error)?;
    Ok(0)
}

fn linux_utime_error(reject: syscall_logic::LinuxUtimeReject) -> SysError {
    match reject {
        syscall_logic::LinuxUtimeReject::Einval => SysError::EINVAL,
        syscall_logic::LinuxUtimeReject::Eperm => SysError::EPERM,
        syscall_logic::LinuxUtimeReject::Eacces => SysError::EACCES,
    }
}

fn linux_apply_utimens(path: &str, times: usize) -> SysResult {
    let (path, attrs) = linux_metadata_lookup(path)?;
    let (atime_field, mtime_field) = if times == 0 {
        (
            syscall_logic::LinuxUtimeField::Now,
            syscall_logic::LinuxUtimeField::Now,
        )
    } else {
        let atime = linux_read_user_timespec(times)?;
        let mtime_addr = times
            .checked_add(core::mem::size_of::<LinuxTimespec>())
            .ok_or(SysError::EFAULT)?;
        let mtime = linux_read_user_timespec(mtime_addr)?;
        (
            syscall_logic::linux_utime_field(atime.tv_sec, atime.tv_nsec)
                .map_err(linux_utime_error)?,
            syscall_logic::linux_utime_field(mtime.tv_sec, mtime.tv_nsec)
                .map_err(linux_utime_error)?,
        )
    };
    let cred = linux_meta_cred();
    let owner_or_root = cred.euid == 0 || attrs.uid as usize == cred.euid;
    let writable = syscall_logic::linux_mode_permission_allowed(
        attrs.mode,
        attrs.uid as usize,
        attrs.gid as usize,
        cred.euid,
        cred.egid,
        false,
        true,
        false,
    );
    if let Some(reject) =
        syscall_logic::linux_utime_reject(atime_field, mtime_field, owner_or_root, writable)
    {
        return Err(linux_utime_error(reject));
    }
    let needs_now = matches!(atime_field, syscall_logic::LinuxUtimeField::Now)
        || matches!(mtime_field, syscall_logic::LinuxUtimeField::Now);
    let now = if needs_now {
        Some(linux_realtime_nanos()? / 1_000_000_000)
    } else {
        None
    };
    let accessed_at = match atime_field {
        syscall_logic::LinuxUtimeField::Set(seconds) => Some(seconds),
        syscall_logic::LinuxUtimeField::Now => now,
        syscall_logic::LinuxUtimeField::Omit => None,
    };
    let modified_at = match mtime_field {
        syscall_logic::LinuxUtimeField::Set(seconds) => Some(seconds),
        syscall_logic::LinuxUtimeField::Now => now,
        syscall_logic::LinuxUtimeField::Omit => None,
    };
    if accessed_at.is_none() && modified_at.is_none() {
        return Ok(0);
    }
    fxfs::patch_attrs(&path, None, None, None, accessed_at, modified_at)
        .map_err(linux_fxfs_error)?;
    Ok(0)
}

pub fn sys_truncate(path: usize, len: usize) -> SysResult {
    if path == 0 {
        return Err(SysError::EFAULT);
    }
    if len > i64::MAX as usize {
        return Err(SysError::EINVAL);
    }
    let path = linux_user_cstr(path, LINUX_PATH_MAX_BYTES)?;
    let (path, attrs) = linux_metadata_lookup(&path)?;
    if attrs.mode & syscall_logic::LINUX_S_IFMT == syscall_logic::LINUX_S_IFDIR {
        return Err(SysError::EISDIR);
    }
    if attrs.mode & syscall_logic::LINUX_S_IFMT != syscall_logic::LINUX_S_IFREG {
        return Err(SysError::EINVAL);
    }
    let cred = linux_meta_cred();
    if !syscall_logic::linux_mode_permission_allowed(
        attrs.mode,
        attrs.uid as usize,
        attrs.gid as usize,
        cred.euid,
        cred.egid,
        false,
        true,
        false,
    ) {
        return Err(SysError::EACCES);
    }
    if attrs.size == len {
        return Ok(0);
    }
    fxfs::truncate_file(&path, len).map_err(linux_fxfs_error)?;
    Ok(0)
}

pub fn sys_ftruncate(fd: usize, len: usize) -> SysResult {
    let record = memory_state().get_fd(fd).ok_or(SysError::EBADF)?;
    if !record.writable {
        if record.object_type == ObjectType::LinuxFile
            && linux_fxfs_path_for_fd(fd, false)
                .map(|path| path.starts_with("/dev/shm/"))
                .unwrap_or(false)
        {
            return Err(SysError::EINVAL);
        }
        return Err(SysError::EBADF);
    }
    if len > i64::MAX as usize {
        return Err(SysError::EINVAL);
    }

    match record.object_type {
        ObjectType::LinuxFile => {
            let file = linux_fxfs_file_for_fd(fd, false)?;
            fxfs::truncate_cursor(file.cursor, len).map_err(linux_fxfs_error)?;
            Ok(0)
        }
        ObjectType::MemFd | ObjectType::SharedMemory => {
            if !compat::table().set_property(HandleValue(record.handle), len as u64) {
                return Err(SysError::ENODEV);
            }
            Ok(0)
        }
        _ => Err(SysError::EINVAL),
    }
}

pub fn sys_fallocate(fd: usize, mode: usize, offset: usize, len: usize) -> SysResult {
    if !linux_fd_is_file(fd) {
        return Err(SysError::ENODEV);
    }
    // Hole punch, collapse, and zero-range are not implemented. Reporting
    // success would claim the range had been punched.
    if mode != 0 {
        return Err(SysError::EOPNOTSUPP);
    }
    let end = offset.checked_add(len).ok_or(SysError::EINVAL)?;
    if end > i64::MAX as usize {
        return Err(SysError::EINVAL);
    }
    let path = linux_fd_inode_path(fd)?;
    let attrs = fxfs::attrs(&path).map_err(linux_fxfs_error)?;
    if attrs.mode & syscall_logic::LINUX_S_IFMT == syscall_logic::LINUX_S_IFDIR {
        return Err(SysError::EISDIR);
    }
    if end > attrs.size {
        fxfs::truncate_file(&path, end).map_err(linux_fxfs_error)?;
    }
    Ok(0)
}

pub fn sys_chmod(path: usize, mode: usize) -> SysResult {
    sys_fchmodat(LINUX_AT_FDCWD, path, mode, 0)
}

pub fn sys_fchmod(fd: usize, mode: usize) -> SysResult {
    linux_apply_chmod(&linux_fd_inode_path(fd)?, mode)
}

/// `fchmodat` (53) is the historical 3-argument syscall. glibc leaves the
/// fourth register uninitialized when `flag == 0`, so those bits are ignored.
/// `fchmodat2` validates them.
pub fn sys_fchmodat(dirfd: usize, path: usize, mode: usize, flags: usize) -> SysResult {
    linux_fchmodat(dirfd, path, mode, flags, false)
}

pub fn sys_fchmodat2(dirfd: usize, path: usize, mode: usize, flags: usize) -> SysResult {
    linux_fchmodat(dirfd, path, mode, flags, true)
}

fn linux_fchmodat(
    dirfd: usize,
    path: usize,
    mode: usize,
    flags: usize,
    check_flags: bool,
) -> SysResult {
    if check_flags && !syscall_logic::linux_metadata_flags_valid(flags, LINUX_AT_METADATA_FLAGS) {
        return Err(SysError::EINVAL);
    }
    let flags = if check_flags { flags } else { 0 };
    linux_apply_chmod(&linux_at_path(dirfd, path, flags)?, mode)
}

pub fn sys_chown(path: usize, uid: usize, gid: usize) -> SysResult {
    sys_fchownat(LINUX_AT_FDCWD, path, uid, gid, 0)
}

pub fn sys_fchown(fd: usize, uid: usize, gid: usize) -> SysResult {
    linux_apply_chown(&linux_fd_inode_path(fd)?, uid, gid)
}

/// `lchown` has no aarch64 number. glibc calls `fchownat` with
/// `AT_SYMLINK_NOFOLLOW`. This filesystem has no symlink inodes, so that flag
/// names the same inode as a following lookup.
pub fn sys_fchownat(dirfd: usize, path: usize, uid: usize, gid: usize, flags: usize) -> SysResult {
    if !syscall_logic::linux_metadata_flags_valid(flags, LINUX_AT_METADATA_FLAGS) {
        return Err(SysError::EINVAL);
    }
    linux_apply_chown(&linux_at_path(dirfd, path, flags)?, uid, gid)
}

pub fn sys_sync() -> SysResult {
    let _ = fxfs::force_persist();
    Ok(0)
}

/// `syncfs(2)` persists the one filesystem when `fd` is open. A missing fd is
/// `EBADF`. The old stub returned 0 for every argument, including a bad fd.
pub fn sys_syncfs(fd: usize) -> SysResult {
    if !linux_fd_known(fd) {
        return Err(SysError::EBADF);
    }
    let _ = fxfs::force_persist();
    Ok(0)
}

pub fn sys_fsync(fd: usize) -> SysResult {
    if !linux_fd_known(fd) {
        return Err(SysError::EBADF);
    }
    if !linux_fd_is_file(fd) {
        return Err(SysError::EINVAL);
    }
    fxfs::force_persist().map_err(|_| SysError::EIO)?;
    Ok(0)
}

pub fn sys_fdatasync(fd: usize) -> SysResult {
    sys_fsync(fd)
}

pub fn sys_sync_file_range(fd: usize, _offset: usize, _nbytes: usize, _flags: usize) -> SysResult {
    sys_fsync(fd)
}

/// `utimes` and `futimes` have no aarch64 numbers. glibc turns them into
/// `utimensat`. A null path names the inode open on `dirfd` (the historical
/// `futimens` shape) and is not a bad pointer.
pub fn sys_utimensat(dirfd: usize, path: usize, times: usize, flags: usize) -> SysResult {
    if !syscall_logic::linux_metadata_flags_valid(flags, LINUX_AT_METADATA_FLAGS) {
        return Err(SysError::EINVAL);
    }
    let resolved = if path == 0 {
        linux_fd_inode_path(dirfd)?
    } else {
        linux_at_path(dirfd, path, flags)?
    };
    linux_apply_utimens(&resolved, times)
}

pub fn sys_signalfd4(_fd: usize, mask: usize, sizemask: usize, flags: usize) -> SysResult {
    const LINUX_SIGNALFD_ALLOWED_FLAGS: usize = 0x800 | 0x80000;
    if !syscall_logic::linux_memfd_flags_valid(flags, LINUX_SIGNALFD_ALLOWED_FLAGS) {
        return Err(SysError::EINVAL);
    }
    if !syscall_logic::linux_sigset_size_valid(sizemask, LINUX_SIGSET_SIZE) {
        return Err(SysError::EINVAL);
    }
    if !syscall_logic::user_buffer_valid(mask, sizemask) {
        return Err(SysError::EFAULT);
    }
    let published = compat::create_object(ObjectType::SignalFd).map_err(|_| SysError::ENOMEM)?;
    let stored = fd_handle_from_published(published.0)?;
    memory_state().alloc_fd(stored, true, false)
}

pub fn sys_inotify_init1(_flags: usize) -> SysResult {
    let published = compat::create_object(ObjectType::Inotify).map_err(|_| SysError::ENOMEM)?;
    let stored = fd_handle_from_published(published.0)?;
    memory_state().alloc_fd(stored, true, false)
}

pub fn sys_inotify_add_watch(fd: usize, path: usize, _mask: usize) -> SysResult {
    if !linux_fd_known(fd) {
        return Err(SysError::ENODEV);
    }
    if path == 0 {
        return Err(SysError::EFAULT);
    }
    Ok(1)
}

pub fn sys_inotify_rm_watch(fd: usize, _wd: usize) -> SysResult {
    if linux_fd_known(fd) {
        Ok(0)
    } else {
        Err(SysError::ENODEV)
    }
}

pub fn sys_ioctl(
    fd: usize,
    _request: usize,
    _arg1: usize,
    _arg2: usize,
    _arg3: usize,
) -> SysResult {
    if linux_fd_known(fd) {
        Ok(0)
    } else {
        Err(SysError::ENODEV)
    }
}

pub fn sys_flock(fd: usize, _operation: usize) -> SysResult {
    if linux_fd_known(fd) {
        Ok(0)
    } else {
        Err(SysError::ENODEV)
    }
}

fn linux_fcntl_record_lock(fd: usize, cmd: usize, arg: usize) -> SysResult {
    const F_GETLK: usize = 5;
    const F_SETLK: usize = 6;
    const F_SETLKW: usize = 7;
    const F_RDLCK: i16 = 0;
    const F_WRLCK: i16 = 1;
    const F_UNLCK: i16 = 2;
    const SEEK_SET: i16 = 0;

    let (readable, writable, file_id, offset, file_size) = {
        let state = memory_state();
        let record = state.get_fd(fd).ok_or(SysError::EBADF)?;
        if record.object_type != ObjectType::LinuxFile {
            return Err(SysError::EINVAL);
        }
        let file = state
            .linux_fxfs_file(record.handle)
            .ok_or(SysError::EINVAL)?;
        let file_size = fxfs::cursor_attrs(file.cursor)
            .map_err(linux_fxfs_error)?
            .size;
        (
            record.readable,
            record.writable,
            file.cursor.object_id(),
            record.offset,
            file_size,
        )
    };
    let owner = linux_process::current_pid()?;

    let mut flock = linux_read_flock(arg)?;
    let kind = match flock.l_type {
        F_RDLCK => Some(linux_record_lock::LinuxRecordLockKind::Read),
        F_WRLCK => Some(linux_record_lock::LinuxRecordLockKind::Write),
        F_UNLCK if cmd != F_GETLK => None,
        _ => return Err(SysError::EINVAL),
    };

    if cmd != F_GETLK {
        match kind {
            Some(linux_record_lock::LinuxRecordLockKind::Read) if !readable => {
                return Err(SysError::EBADF);
            }
            Some(linux_record_lock::LinuxRecordLockKind::Write) if !writable => {
                return Err(SysError::EBADF);
            }
            _ => {}
        }
    }

    let cursor_offset = u64::try_from(offset).map_err(|_| SysError::EOVERFLOW)?;
    let file_size = u64::try_from(file_size).map_err(|_| SysError::EOVERFLOW)?;
    let range = linux_record_lock::normalize_linux_record_lock_range(
        flock.l_whence,
        flock.l_start,
        flock.l_len,
        cursor_offset,
        file_size,
    )
    .map_err(|error| match error {
        linux_record_lock::LinuxRecordLockRangeError::Invalid => SysError::EINVAL,
        linux_record_lock::LinuxRecordLockRangeError::Overflow => SysError::EOVERFLOW,
    })?;
    if cmd == F_GETLK {
        let kind = kind.expect("F_GETLK accepts only read and write locks");
        if let Some(conflict) = linux_record_lock::first_conflict(file_id, owner, kind, range) {
            flock.l_type = match conflict.kind {
                linux_record_lock::LinuxRecordLockKind::Read => F_RDLCK,
                linux_record_lock::LinuxRecordLockKind::Write => F_WRLCK,
            };
            flock.l_whence = SEEK_SET;
            flock.l_start = i64::try_from(conflict.range.start).map_err(|_| SysError::EOVERFLOW)?;
            flock.l_len = if conflict.range.end == linux_record_lock::LINUX_RECORD_LOCK_END_OF_FILE
            {
                0
            } else {
                i64::try_from(conflict.range.end - conflict.range.start)
                    .map_err(|_| SysError::EOVERFLOW)?
            };
            flock.l_pid = i32::try_from(conflict.owner).map_err(|_| SysError::EOVERFLOW)?;
        } else {
            flock.l_type = F_UNLCK;
        }
        linux_write_flock(arg, flock)?;
        return Ok(0);
    }

    let map_nonblocking_error = |error| match error {
        linux_record_lock::LinuxRecordLockRuntimeError::Conflict => SysError::EAGAIN,
        linux_record_lock::LinuxRecordLockRuntimeError::Capacity => SysError::ENOLCK,
    };
    if cmd == F_SETLK || kind.is_none() {
        linux_record_lock::set_nonblocking(file_id, owner, kind, range)
            .map_err(map_nonblocking_error)?;
        return Ok(0);
    }
    if cmd == F_SETLKW {
        linux_record_lock::set_blocking(
            file_id,
            owner,
            kind.expect("F_SETLKW unlocks use the nonblocking path"),
            range,
        )?;
        return Ok(0);
    }
    Err(SysError::EINVAL)
}

pub fn sys_fcntl(fd: usize, cmd: usize, arg: usize) -> SysResult {
    const F_DUPFD: usize = 0;
    const F_GETFD: usize = 1;
    const F_SETFD: usize = 2;
    const F_GETFL: usize = 3;
    const F_SETFL: usize = 4;
    const F_GETLK: usize = 5;
    const F_SETLK: usize = 6;
    const F_SETLKW: usize = 7;
    const F_DUPFD_CLOEXEC: usize = 1030;

    if !syscall_logic::linux_fcntl_cmd_supported(
        cmd,
        F_DUPFD,
        F_GETFD,
        F_SETFD,
        F_GETFL,
        F_SETFL,
        F_GETLK,
        F_SETLK,
        F_SETLKW,
        F_DUPFD_CLOEXEC,
    ) {
        return Err(SysError::EINVAL);
    }

    match cmd {
        F_GETLK | F_SETLK | F_SETLKW => linux_fcntl_record_lock(fd, cmd, arg),
        F_DUPFD | F_DUPFD_CLOEXEC => {
            let record = memory_state().get_fd(fd).ok_or(SysError::EBADF)?;
            let duplicated = memory_state().alloc_fd_from(
                arg,
                record.handle,
                record.readable,
                record.writable,
            )?;
            if cmd == F_DUPFD_CLOEXEC {
                let _ = memory_state().set_fd_close_on_exec(duplicated, true);
            }
            Ok(duplicated)
        }
        F_GETFD => memory_state()
            .get_fd(fd)
            .map(|record| usize::from(record.close_on_exec))
            .ok_or(SysError::EBADF),
        F_GETFL => memory_state()
            .get_fd(fd)
            .map(|record| record.status_flags)
            .ok_or(SysError::EBADF),
        F_SETFD => {
            if !linux_fd_known(fd) {
                return Err(SysError::EBADF);
            }
            if arg & !1 != 0 {
                return Err(SysError::EINVAL);
            }
            let _ = memory_state().set_fd_close_on_exec(fd, arg & 1 != 0);
            Ok(0)
        }
        F_SETFL => {
            if !linux_fd_known(fd) {
                return Err(SysError::EBADF);
            }
            if !syscall_logic::linux_fcntl_flags_valid(arg, LINUX_FCNTL_STATUS_ALLOWED_FLAGS) {
                return Err(SysError::EINVAL);
            }
            let description_id = memory_state()
                .get_fd(fd)
                .map(|record| record.description_id)
                .ok_or(SysError::EBADF)?;
            let _ = memory_state().set_description_status_flags(description_id, arg);
            Ok(0)
        }
        _ => Err(SysError::EINVAL),
    }
}

pub fn sys_getdents64(fd: usize, buf: usize, len: usize) -> SysResult {
    if !linux_fd_is_dir(fd) {
        return Err(SysError::ENODEV);
    }
    if !syscall_logic::user_buffer_valid(buf, len) {
        return Err(SysError::EFAULT);
    }
    linux_zero_user(buf, len)?;
    Ok(0)
}

fn linux_lseek_target(base: usize, offset: i64) -> Option<usize> {
    if offset >= 0 {
        base.checked_add(offset as usize)
    } else {
        base.checked_sub(offset.checked_neg()? as usize)
    }
}

pub fn sys_lseek(fd: usize, offset: i64, whence: usize) -> SysResult {
    if !syscall_logic::linux_lseek_whence_valid(whence, LINUX_SEEK_MAX_WHENCE) {
        return Err(SysError::EINVAL);
    }
    let state = memory_state();
    let record = state.get_fd(fd).ok_or(SysError::EBADF)?;
    if let Some(file) = state.linux_fxfs_file_mut(record.handle) {
        const SEEK_SET: usize = 0;
        const SEEK_CUR: usize = 1;
        const SEEK_END: usize = 2;

        let base = match whence {
            SEEK_SET => 0,
            SEEK_CUR => file.cursor.offset(),
            SEEK_END => {
                fxfs::attrs(file.path.as_str())
                    .map_err(|_| SysError::EIO)?
                    .size
            }
            _ => return Err(SysError::EINVAL),
        };
        let target = linux_lseek_target(base, offset).ok_or(SysError::EINVAL)?;
        fxfs::seek_cursor(&mut file.cursor, target).map_err(|_| SysError::EINVAL)?;
        let _ = state.set_description_offset(record.description_id, target);
        return Ok(target);
    }

    Ok(linux_lseek_target(0, offset).unwrap_or(0))
}

pub fn sys_pread(fd: usize, buf: usize, len: usize, offset: u64) -> SysResult {
    if len == 0 {
        return Ok(0);
    }
    if buf == 0 {
        return Err(SysError::EFAULT);
    }

    let file = {
        let state = memory_state();
        let record = state
            .get_fd(fd)
            .filter(|record| record.readable)
            .ok_or(SysError::EBADF)?;
        state.linux_fxfs_file(record.handle).cloned()
    };

    if let Some(mut file) = file {
        if !linux_user_buffer_writable(buf, len) {
            return Err(SysError::EFAULT);
        }
        let offset = usize::try_from(offset).map_err(|_| SysError::EINVAL)?;
        fxfs::position_cursor(&mut file.cursor, offset).map_err(|_| SysError::EINVAL)?;
        let mut staging = [0u8; LINUX_IO_STAGING_BYTES];
        let mut total = 0usize;
        while total < len {
            let chunk = core::cmp::min(staging.len(), len - total);
            let read = match fxfs::cursor_read(&mut file.cursor, &mut staging[..chunk]) {
                Ok(read) => read,
                Err(_) => {
                    return if total == 0 {
                        Err(SysError::EIO)
                    } else {
                        Ok(total)
                    }
                }
            };
            if let Err(error) = linux_copy_to_user(
                buf.checked_add(total).ok_or(SysError::EFAULT)?,
                &staging[..read],
            ) {
                return if total == 0 { Err(error) } else { Ok(total) };
            }
            total = total.saturating_add(read);
            if read < chunk {
                break;
            }
        }
        return Ok(total);
    }

    sys_read(fd, buf, len)
}

pub fn sys_pwrite(fd: usize, buf: usize, len: usize, offset: u64) -> SysResult {
    if len == 0 {
        return Ok(0);
    }
    if buf == 0 {
        return Err(SysError::EFAULT);
    }

    let (file, append) = {
        let state = memory_state();
        let record = state
            .get_fd(fd)
            .filter(|record| record.writable)
            .ok_or(SysError::EBADF)?;
        let append = record.status_flags & LINUX_O_APPEND != 0;
        (state.linux_fxfs_file(record.handle).cloned(), append)
    };

    if let Some(mut file) = file {
        if !linux_user_buffer_readable(buf, len) {
            return Err(SysError::EFAULT);
        }
        let offset = usize::try_from(offset).map_err(|_| SysError::EINVAL)?;
        if !append {
            fxfs::position_cursor(&mut file.cursor, offset).map_err(|_| SysError::EINVAL)?;
        }
        let mut staging = [0u8; LINUX_IO_STAGING_BYTES];
        let mut total = 0usize;
        while total < len {
            let chunk = core::cmp::min(staging.len(), len - total);
            linux_copy_from_user(
                buf.checked_add(total).ok_or(SysError::EFAULT)?,
                &mut staging[..chunk],
            )?;
            if append {
                let append_offset = fxfs::cursor_attrs(file.cursor)
                    .map_err(linux_fxfs_error)?
                    .size;
                fxfs::position_cursor(&mut file.cursor, append_offset)
                    .map_err(|_| SysError::EINVAL)?;
            }
            let written = match fxfs::cursor_write(&mut file.cursor, &staging[..chunk]) {
                Ok(written) => written,
                Err(_) => {
                    return if total == 0 {
                        Err(SysError::EIO)
                    } else {
                        Ok(total)
                    }
                }
            };
            total = total.saturating_add(written);
            if written < chunk {
                break;
            }
        }
        return Ok(total);
    }

    sys_write(fd, buf, len)
}

pub fn sys_preadv(fd: usize, iov_ptr: usize, iov_count: usize, _offset: u64) -> SysResult {
    sys_readv(fd, iov_ptr, iov_count)
}

pub fn sys_pwritev(fd: usize, iov_ptr: usize, iov_count: usize, _offset: u64) -> SysResult {
    sys_writev(fd, iov_ptr, iov_count)
}

pub fn sys_readv(fd: usize, iov_ptr: usize, iov_count: usize) -> SysResult {
    let iovecs = linux_read_user_iovecs(iov_ptr, iov_count, true)?;
    if let Some(info) = linux_datagram_socket_info(fd) {
        return linux_datagram_readv(fd, &iovecs, info);
    }

    let mut total = 0usize;
    for iov in iovecs {
        if iov.len == 0 {
            continue;
        }
        let read = sys_read(fd, iov.base, iov.len)?;
        total = total.saturating_add(read);
        if read < iov.len {
            break;
        }
    }
    Ok(total)
}

pub fn sys_writev(fd: usize, iov_ptr: usize, iov_count: usize) -> SysResult {
    let iovecs = linux_read_user_iovecs(iov_ptr, iov_count, false)?;
    if linux_datagram_socket_info(fd).is_some() {
        return linux_datagram_writev(fd, &iovecs);
    }

    let mut total = 0usize;
    for iov in iovecs {
        if iov.len == 0 {
            continue;
        }
        total = total.saturating_add(sys_write(fd, iov.base, iov.len)?);
    }
    Ok(total)
}

pub fn sys_sendfile(out_fd: usize, in_fd: usize, offset_ptr: usize, count: usize) -> SysResult {
    sys_copy_file_range(in_fd, offset_ptr, out_fd, 0, count, 0)
}

pub fn sys_copy_file_range(
    in_fd: usize,
    in_offset: usize,
    out_fd: usize,
    out_offset: usize,
    count: usize,
    flags: usize,
) -> SysResult {
    if !syscall_logic::linux_copy_flags_valid(flags, 0) {
        return Err(SysError::EINVAL);
    }
    if !linux_fd_is_file_or_pipe(in_fd) || !linux_fd_is_file_or_pipe(out_fd) {
        return Err(SysError::ENODEV);
    }
    let input_offset = linux_read_user_copy_offset(in_offset)?;
    let output_offset = linux_read_user_copy_offset(out_offset)?;
    let mut positioned_input = linux_positioned_fxfs_file(in_fd, input_offset, false)?;
    let mut positioned_output = linux_positioned_fxfs_file(out_fd, output_offset, true)?;
    let mut buffer = [0u8; 256];
    let mut total = 0usize;
    while total < count {
        let chunk = core::cmp::min(buffer.len(), count - total);
        let read = linux_copy_file_read_bytes(in_fd, &mut positioned_input, &mut buffer[..chunk])?;
        if read == 0 {
            break;
        }
        let next_total = total.saturating_add(read);
        if let Err(error) =
            linux_commit_copy_offsets(input_offset, output_offset, total, next_total)
        {
            linux_copy_file_rollback_read(in_fd, &positioned_input, &buffer[..read])?;
            return if total == 0 { Err(error) } else { Ok(total) };
        }
        let written =
            match linux_copy_file_write_bytes(out_fd, &mut positioned_output, &buffer[..read]) {
                Ok(written) => written,
                Err(error) => {
                    linux_rollback_copy_offsets(input_offset, output_offset, total)?;
                    linux_copy_file_rollback_read(in_fd, &positioned_input, &buffer[..read])?;
                    return if total == 0 { Err(error) } else { Ok(total) };
                }
            };
        if written > read {
            return Err(SysError::EIO);
        }
        if written < read {
            let next_written = total.saturating_add(written);
            let offset_result =
                linux_rollback_copy_offsets(input_offset, output_offset, next_written);
            let read_result =
                linux_copy_file_rollback_read(in_fd, &positioned_input, &buffer[written..read]);
            offset_result?;
            read_result?;
            total = next_written;
            break;
        }
        total = next_total;
        if read < chunk {
            break;
        }
    }
    Ok(total)
}

pub fn sys_splice(
    in_fd: usize,
    in_offset: usize,
    out_fd: usize,
    out_offset: usize,
    len: usize,
    flags: usize,
) -> SysResult {
    if !syscall_logic::linux_copy_flags_valid(flags, 0) {
        return Err(SysError::EINVAL);
    }
    sys_copy_file_range(in_fd, in_offset, out_fd, out_offset, len, 0)
}

pub fn sys_tee(in_fd: usize, out_fd: usize, len: usize, flags: usize) -> SysResult {
    if !syscall_logic::linux_copy_flags_valid(flags, 0) {
        return Err(SysError::EINVAL);
    }
    sys_copy_file_range(in_fd, 0, out_fd, 0, len, 0)
}

pub fn sys_vmsplice(fd: usize, iov_ptr: usize, iov_count: usize, flags: usize) -> SysResult {
    if !syscall_logic::linux_copy_flags_valid(flags, 0) {
        return Err(SysError::EINVAL);
    }
    sys_writev(fd, iov_ptr, iov_count)
}

pub fn sys_poll(fds: usize, nfds: usize, _timeout: isize) -> SysResult {
    if !syscall_logic::linux_poll_count_valid(nfds, LINUX_MAX_POLL_FDS) {
        return Err(SysError::EINVAL);
    }
    if nfds == 0 {
        return Ok(0);
    }
    let byte_len = nfds
        .checked_mul(core::mem::size_of::<LinuxPollFd>())
        .ok_or(SysError::EINVAL)?;
    if !syscall_logic::user_buffer_valid(fds, byte_len) {
        return Err(SysError::EFAULT);
    }
    let mut poll_fds = Vec::new();
    poll_fds
        .try_reserve_exact(nfds)
        .map_err(|_| SysError::ENOMEM)?;
    for index in 0..nfds {
        poll_fds.push(linux_read_user_poll_fd(
            fds.checked_add(index * core::mem::size_of::<LinuxPollFd>())
                .ok_or(SysError::EFAULT)?,
        )?);
    }
    let mut ready = 0usize;
    for poll_fd in poll_fds.iter_mut() {
        poll_fd.revents = 0;
        if poll_fd.fd < 0 {
            continue;
        }
        if !syscall_logic::linux_poll_events_valid(poll_fd.events, LINUX_POLL_ALLOWED_EVENTS) {
            return Err(SysError::EINVAL);
        }
        let fd = poll_fd.fd as usize;
        if !linux_fd_known(fd) {
            poll_fd.revents = 0x0020;
            ready = ready.saturating_add(1);
            continue;
        }
        let record = memory_state().get_fd(fd).ok_or(SysError::ENODEV)?;
        if record.readable && (poll_fd.events & 0x0001) != 0 {
            poll_fd.revents |= 0x0001;
        }
        if record.writable && (poll_fd.events & 0x0004) != 0 {
            poll_fd.revents |= 0x0004;
        }
        if poll_fd.revents != 0 {
            ready = ready.saturating_add(1);
        }
    }
    for (index, poll_fd) in poll_fds.into_iter().enumerate() {
        linux_write_user_poll_fd(
            fds.checked_add(index * core::mem::size_of::<LinuxPollFd>())
                .ok_or(SysError::EFAULT)?,
            poll_fd,
        )?;
    }
    Ok(ready)
}

pub fn sys_ppoll(fds: usize, nfds: usize, _timeout: usize, _sigmask: usize) -> SysResult {
    sys_poll(fds, nfds, 0)
}

fn linux_select_timeout_wait(timeout: usize) -> SysResult {
    if timeout == 0 {
        return Ok(0);
    }
    let timeval = linux_read_user_timeval(timeout)?;
    if timeval.tv_sec < 0 || timeval.tv_usec < 0 || timeval.tv_usec >= 1_000_000 {
        return Err(SysError::EINVAL);
    }
    if linux_timeval_is_zero(timeval) {
        return Ok(0);
    }
    let requested_nanoseconds =
        linux_task::linux_sleep_timespec_nanoseconds(timeval.tv_sec, timeval.tv_usec * 1000)
            .ok_or(SysError::EINVAL)?;
    let now = crate::kernel_lowlevel::timer::get_tick_count();
    let deadline = now
        .checked_add(linux_timeval_to_ticks(timeval).max(1))
        .ok_or(SysError::EOVERFLOW)?;
    let wait = LinuxSleepWait::relative_waiting(deadline, now, requested_nanoseconds);
    linux_sleep_until(wait, 0)
}

pub fn sys_select(
    nfds: usize,
    readfds: usize,
    writefds: usize,
    exceptfds: usize,
    timeout: usize,
) -> SysResult {
    if nfds == 0 {
        return linux_select_timeout_wait(timeout);
    }
    let word_bits = usize::BITS as usize;
    let words = nfds.checked_add(word_bits - 1).ok_or(SysError::EINVAL)? / word_bits;
    let bytes = words
        .checked_mul(core::mem::size_of::<usize>())
        .ok_or(SysError::EINVAL)?;
    if (readfds != 0 && !syscall_logic::user_buffer_valid(readfds, bytes))
        || (writefds != 0 && !syscall_logic::user_buffer_valid(writefds, bytes))
        || (exceptfds != 0 && !syscall_logic::user_buffer_valid(exceptfds, bytes))
    {
        return Err(SysError::EFAULT);
    }
    Ok(0)
}

pub fn sys_pselect6(
    nfds: usize,
    readfds: usize,
    writefds: usize,
    exceptfds: usize,
    timeout: usize,
    _sigmask: usize,
) -> SysResult {
    sys_select(nfds, readfds, writefds, exceptfds, timeout)
}

pub fn sys_socket(domain: usize, socket_type: usize, protocol: usize) -> SysResult {
    if !linux_socket_args_valid(domain, socket_type) {
        return Err(SysError::EINVAL);
    }
    if !crate::kernel_lowlevel::kernel_budget::heap_room_for(
        crate::kernel_lowlevel::kernel_budget::object_bytes(),
    ) {
        return Err(SysError::ENOMEM);
    }
    let published = compat::create_object(linux_socket_object_type(domain, socket_type, protocol))
        .map_err(|_| SysError::ENOMEM)?;
    let stored = fd_handle_from_published(published.0)?;
    memory_state().alloc_fd(stored, true, true)
}

pub fn sys_socketpair(
    domain: usize,
    socket_type: usize,
    protocol: usize,
    fds_ptr: usize,
) -> SysResult {
    if !linux_user_buffer_writable(fds_ptr, core::mem::size_of::<[i32; 2]>()) {
        return Err(SysError::EFAULT);
    }
    if !linux_socket_args_valid(domain, socket_type) {
        return Err(SysError::EINVAL);
    }
    if !crate::kernel_lowlevel::kernel_budget::heap_room_for(
        crate::kernel_lowlevel::kernel_budget::object_bytes().saturating_mul(2),
    ) {
        return Err(SysError::ENOMEM);
    }
    let socket_kind = socket_type & LINUX_SOCK_TYPE_MASK;
    let (left, right) = if (domain == LINUX_AF_UNIX || domain == LINUX_AF_LOCAL)
        && socket_kind == LINUX_SOCK_STREAM
    {
        socket::socket_table()
            .create_pair(0)
            .map_err(|_| SysError::ENOMEM)?
    } else if (domain == LINUX_AF_UNIX || domain == LINUX_AF_LOCAL)
        && socket_kind == LINUX_SOCK_DGRAM
    {
        socket::socket_table()
            .create_pair(socket::SOCKET_DATAGRAM)
            .map_err(|_| SysError::ENOMEM)?
    } else {
        compat::create_pair(linux_socket_object_type(domain, socket_type, protocol))
            .map_err(|_| SysError::ENOMEM)?
    };
    let left_stored = match fd_handle_from_published(left.0) {
        Ok(stored) => stored,
        Err(error) => {
            let _ = sys_handle_close(left.0);
            let _ = sys_handle_close(right.0);
            return Err(error);
        }
    };
    let right_stored = match fd_handle_from_published(right.0) {
        Ok(stored) => stored,
        Err(error) => {
            let _ = sys_handle_close(left.0);
            let _ = sys_handle_close(right.0);
            return Err(error);
        }
    };
    let left_fd = memory_state().alloc_fd(left_stored, true, true)?;
    let right_fd = match memory_state().alloc_fd(right_stored, true, true) {
        Ok(fd) => fd,
        Err(error) => {
            let _ = sys_close(left_fd);
            return Err(error);
        }
    };

    if let Err(error) = linux_write_user_i32_pair(fds_ptr, left_fd as i32, right_fd as i32) {
        let _ = sys_close(left_fd);
        let _ = sys_close(right_fd);
        return Err(error);
    }

    Ok(0)
}

pub fn sys_bind(sockfd: usize, addr: usize, addrlen: usize) -> SysResult {
    linux_socket_fd_handle(sockfd)?;
    if !syscall_logic::linux_socket_addr_valid(addr, addrlen) {
        return Err(SysError::EFAULT);
    }
    Ok(0)
}

pub fn sys_connect(sockfd: usize, addr: usize, addrlen: usize) -> SysResult {
    sys_bind(sockfd, addr, addrlen)
}

pub fn sys_listen(sockfd: usize, _backlog: usize) -> SysResult {
    linux_socket_fd_handle(sockfd).map(|_| 0)
}

pub fn sys_accept(sockfd: usize, addr: usize, addrlen: usize) -> SysResult {
    let handle = linux_socket_fd_handle(sockfd)?;
    if addrlen != 0 && addr == 0 {
        return Err(SysError::EFAULT);
    }
    if addrlen != 0 {
        linux_write_user_u32(addrlen, 0)?;
    }
    if addr != 0 {
        linux_zero_user(addr, 16)?;
    }
    let record = memory_state().get_fd(sockfd).ok_or(SysError::ENODEV)?;
    memory_state().alloc_fd(handle, record.readable, record.writable)
}

pub fn sys_getsockname(sockfd: usize, addr: usize, addrlen: usize) -> SysResult {
    linux_socket_fd_handle(sockfd)?;
    if addr == 0 || addrlen == 0 {
        return Err(SysError::EFAULT);
    }
    let len = linux_read_user_u32(addrlen)? as usize;
    linux_zero_user(addr, len)?;
    linux_write_user_u32(addrlen, 0)?;
    Ok(0)
}

pub fn sys_getpeername(sockfd: usize, addr: usize, addrlen: usize) -> SysResult {
    sys_getsockname(sockfd, addr, addrlen)
}

pub fn sys_setsockopt(
    sockfd: usize,
    _level: usize,
    _optname: usize,
    optval: usize,
    optlen: usize,
) -> SysResult {
    linux_socket_fd_handle(sockfd)?;
    if !syscall_logic::linux_socket_addr_valid(optval, optlen) {
        return Err(SysError::EFAULT);
    }
    Ok(0)
}

pub fn sys_getsockopt(
    sockfd: usize,
    _level: usize,
    _optname: usize,
    optval: usize,
    optlen: usize,
) -> SysResult {
    linux_socket_fd_handle(sockfd)?;
    if optlen == 0 {
        return Err(SysError::EFAULT);
    }
    let len = linux_read_user_u32(optlen)? as usize;
    if optval == 0 && len != 0 {
        return Err(SysError::EFAULT);
    }
    if optval != 0 && len >= core::mem::size_of::<u32>() {
        linux_write_user_u32(optval, 0)?;
        linux_write_user_u32(optlen, core::mem::size_of::<u32>() as u32)?;
    } else {
        linux_write_user_u32(optlen, 0)?;
    }
    Ok(0)
}

pub fn sys_sendto(
    sockfd: usize,
    buf: usize,
    len: usize,
    _flags: usize,
    dest_addr: usize,
    addrlen: usize,
) -> SysResult {
    linux_socket_fd_handle(sockfd)?;
    if dest_addr != 0 && !syscall_logic::linux_socket_addr_valid(dest_addr, addrlen) {
        return Err(SysError::EFAULT);
    }
    sys_write(sockfd, buf, len)
}

fn linux_recvfrom_source_length(
    src_addr: usize,
    addrlen: usize,
) -> Result<Option<usize>, SysError> {
    if src_addr == 0 {
        return if addrlen == 0 {
            Ok(None)
        } else {
            Err(SysError::EFAULT)
        };
    }
    if !linux_user_buffer_writable(addrlen, core::mem::size_of::<u32>()) {
        return Err(SysError::EFAULT);
    }
    let length = linux_read_user_u32(addrlen)? as usize;
    if length != 0 && !linux_user_buffer_writable(src_addr, length) {
        return Err(SysError::EFAULT);
    }
    Ok(Some(length))
}

pub fn sys_recvfrom(
    sockfd: usize,
    buf: usize,
    len: usize,
    _flags: usize,
    src_addr: usize,
    addrlen: usize,
) -> SysResult {
    linux_socket_fd_handle(sockfd)?;
    let source_length = linux_recvfrom_source_length(src_addr, addrlen)?;
    let read = sys_read(sockfd, buf, len)?;
    if let Some(source_length) = source_length {
        linux_zero_user(src_addr, source_length)?;
        linux_write_user_u32(addrlen, 0)?;
    }
    Ok(read)
}

pub fn sys_recvmsg(sockfd: usize, msg: usize, _flags: usize) -> SysResult {
    linux_socket_fd_handle(sockfd)?;
    if msg == 0 {
        Err(SysError::EFAULT)
    } else {
        Ok(0)
    }
}

pub fn sys_sendmsg(sockfd: usize, msg: usize, _flags: usize) -> SysResult {
    linux_socket_fd_handle(sockfd)?;
    if msg == 0 {
        Err(SysError::EFAULT)
    } else {
        Ok(0)
    }
}

const LINUX_MSGHDR_BYTES: usize = 56;
const LINUX_MMSGHDR_BYTES: usize = 64;
const LINUX_UIO_MAXIOV: usize = 1024;

/// `sendmmsg(2)` as a loop over `sendmsg`. The return value is the number of
/// messages accepted. A missing socket fd fails the same way `sendmsg` fails,
/// instead of reporting that zero messages were sent.
pub fn sys_sendmmsg(sockfd: usize, msgvec: usize, vlen: usize, flags: usize) -> SysResult {
    let vlen = (vlen as u32) as usize;
    let flags = (flags as u32) as usize;
    linux_socket_fd_handle(sockfd)?;
    let vlen = core::cmp::min(vlen, LINUX_UIO_MAXIOV);
    let mut sent = 0usize;
    for index in 0..vlen {
        let entry = msgvec
            .checked_add(index * LINUX_MMSGHDR_BYTES)
            .ok_or(SysError::EFAULT)?;
        if !linux_copy_range_is_resident(entry, LINUX_MMSGHDR_BYTES) {
            if sent == 0 {
                return Err(SysError::EFAULT);
            }
            break;
        }
        let nbytes = match sys_sendmsg(sockfd, entry, flags) {
            Ok(nbytes) => nbytes,
            Err(error) => {
                if sent == 0 {
                    return Err(error);
                }
                break;
            }
        };
        let msg_len = u32::try_from(nbytes).unwrap_or(u32::MAX);
        if linux_write_user_u32(entry + LINUX_MSGHDR_BYTES, msg_len).is_err() {
            if sent == 0 {
                return Err(SysError::EFAULT);
            }
            break;
        }
        sent += 1;
    }
    Ok(sent)
}

pub fn sys_recvmmsg(
    sockfd: usize,
    msgvec: usize,
    vlen: usize,
    flags: usize,
    _timeout: usize,
) -> SysResult {
    if vlen == 0 {
        return Ok(0);
    }
    sys_recvmsg(sockfd, msgvec, flags).map(|_| 0)
}

pub fn sys_shutdown(sockfd: usize, _howto: usize) -> SysResult {
    linux_socket_fd_handle(sockfd)?;
    Ok(0)
}

pub fn sys_semget(_key: usize, nsems: usize, _flags: usize) -> SysResult {
    if !syscall_logic::linux_ipc_count_valid(nsems, LINUX_MAX_SEMAPHORES) {
        return Err(SysError::EINVAL);
    }
    let handle = compat::create_object(ObjectType::Semaphore).map_err(|_| SysError::ENOMEM)?;
    // System V semaphore ids have no separate reap table. Tie the object to
    // the caller the same way msgget does, so the last process exit releases
    // it instead of leaving it in the compatibility table forever.
    if memory_state()
        .register_process_object(handle.0, ObjectType::Semaphore)
        .is_none()
    {
        let _ = sys_handle_close(handle.0);
        return Err(SysError::ENOMEM);
    }
    Ok(handle.0 as usize)
}

pub fn sys_semctl(id: usize, _num: usize, _cmd: usize, _arg: usize) -> SysResult {
    if linux_compat_handle_is_type(id as u32, ObjectType::Semaphore) {
        Ok(0)
    } else {
        Err(SysError::EINVAL)
    }
}

pub fn sys_semop(id: usize, ops: usize, num_ops: usize) -> SysResult {
    if !linux_compat_handle_is_type(id as u32, ObjectType::Semaphore) {
        return Err(SysError::EINVAL);
    }
    if num_ops != 0 && ops == 0 {
        return Err(SysError::EFAULT);
    }
    Ok(0)
}

fn linux_mqueue_fd(fd: usize, readable: bool, writable: bool) -> Result<LinuxFdRecord, SysError> {
    let record = memory_state().get_fd(fd).ok_or(SysError::EBADF)?;
    if record.object_type != ObjectType::MessageQueue {
        return Err(SysError::EBADF);
    }
    if readable && !record.readable || writable && !record.writable {
        return Err(SysError::EBADF);
    }
    Ok(record)
}

fn linux_mqueue_deliver_notification(notification: linux_mqueue::LinuxMqueueNotification) {
    if notification.signum == 0 {
        return;
    }
    let _ = queue_process_linux_signal_and_wake(
        notification.pid,
        LinuxPendingSignal::standard(notification.signum),
    );
}

pub fn sys_mq_open(name: usize, flags: usize, _mode: usize, attr: usize) -> SysResult {
    if !syscall_logic::linux_open_access_mode_valid(
        flags,
        LINUX_O_ACCMODE,
        LINUX_O_RDONLY,
        LINUX_O_WRONLY,
        LINUX_O_RDWR,
    ) || !syscall_logic::linux_open_flags_valid(flags, LINUX_MQUEUE_ALLOWED_FLAGS)
    {
        return Err(SysError::EINVAL);
    }
    let name = linux_mqueue_user_name(name)?;
    let create = flags & LINUX_O_CREAT != 0;
    let exclusive = flags & LINUX_O_EXCL != 0;
    let requested_attr = if create && attr != 0 {
        Some(linux_read_user_mq_attr(attr)?)
    } else {
        None
    };

    let published =
        compat::create_object(ObjectType::MessageQueue).map_err(|_| SysError::ENOMEM)?;
    // `create_object` returns the per-process encoded handle. A fork-cloned
    // table mints that same encoding for the next slot, so the global mqueue
    // table must be keyed by the raw compatibility id instead.
    let kernel = fd_handle_from_published(published.0)?;
    let opened = match linux_mqueue::open_named(&name, kernel, create, exclusive, requested_attr) {
        Ok(opened) => opened,
        Err(error) => {
            let _ = sys_handle_close(kernel);
            if let Ok(pid) = linux_process::current_pid() {
                memory_state().forget_encoded_publish_alias(pid, kernel);
            }
            return Err(error);
        }
    };
    let _ = (opened.created, opened.attr);

    let fd = match memory_state().alloc_fd_with_flags(
        kernel,
        flags & (LINUX_O_ACCMODE | LINUX_O_NONBLOCK),
        flags & LINUX_O_CLOEXEC != 0,
    ) {
        Ok(fd) => fd,
        Err(error) => {
            linux_mqueue::close_handle(kernel);
            let _ = sys_handle_close(kernel);
            if let Ok(pid) = linux_process::current_pid() {
                memory_state().forget_encoded_publish_alias(pid, kernel);
            }
            return Err(error);
        }
    };
    Ok(fd)
}

pub fn sys_mq_unlink(name: usize) -> SysResult {
    let name = linux_mqueue_user_name(name)?;
    linux_mqueue::unlink(&name)
}

pub fn sys_mq_timedsend(
    mqd: usize,
    msg_ptr: usize,
    msg_len: usize,
    msg_prio: usize,
    abs_timeout: usize,
) -> SysResult {
    let record = linux_mqueue_fd(mqd, false, true)?;
    if msg_len != 0 && !linux_user_buffer_readable(msg_ptr, msg_len) {
        return Err(SysError::EFAULT);
    }
    let mut bytes = linux_kernel_buffer(msg_len)?;
    if msg_len != 0 {
        linux_copy_from_user(msg_ptr, &mut bytes)?;
    }
    let nonblock = record.status_flags & LINUX_O_NONBLOCK != 0;
    let mut deadline = None;
    let mut deadline_loaded = false;
    loop {
        match linux_mqueue::send(record.handle, &bytes, msg_prio) {
            Ok(outcome) => {
                if let Some(notification) = outcome.notification {
                    linux_mqueue_deliver_notification(notification);
                }
                return Ok(0);
            }
            Err(SysError::EAGAIN) if nonblock => return Err(SysError::EAGAIN),
            Err(SysError::EAGAIN) => {
                if !deadline_loaded {
                    deadline = linux_mqueue_deadline(abs_timeout)?;
                    deadline_loaded = true;
                }
                match linux_mqueue::wait(
                    record.handle,
                    linux_mqueue::LinuxMqueueWaitKind::Send,
                    deadline,
                )? {
                    linux_mqueue::LinuxMqueueWaitOutcome::Woken => {}
                    linux_mqueue::LinuxMqueueWaitOutcome::TimedOut => {
                        return Err(SysError::ETIMEDOUT);
                    }
                    linux_mqueue::LinuxMqueueWaitOutcome::Interrupted => {
                        return Err(SysError::EINTR);
                    }
                    linux_mqueue::LinuxMqueueWaitOutcome::Waiting => return Err(SysError::EAGAIN),
                }
            }
            Err(error) => return Err(error),
        }
    }
}

pub fn sys_mq_timedreceive(
    mqd: usize,
    msg_ptr: usize,
    msg_len: usize,
    msg_prio: usize,
    abs_timeout: usize,
) -> SysResult {
    let record = linux_mqueue_fd(mqd, true, false)?;
    if msg_len != 0 && !linux_user_buffer_writable(msg_ptr, msg_len) {
        return Err(SysError::EFAULT);
    }
    if msg_prio != 0 && !linux_user_buffer_writable(msg_prio, core::mem::size_of::<u32>()) {
        return Err(SysError::EFAULT);
    }
    let nonblock = record.status_flags & LINUX_O_NONBLOCK != 0;
    let mut deadline = None;
    let mut deadline_loaded = false;
    loop {
        match linux_mqueue::receive(record.handle, msg_len) {
            Ok(outcome) => {
                if !outcome.message.bytes.is_empty() {
                    linux_copy_to_user(msg_ptr, &outcome.message.bytes)?;
                }
                if msg_prio != 0 {
                    linux_copy_to_user(msg_prio, &(outcome.message.priority as u32).to_ne_bytes())?;
                }
                return Ok(outcome.message.bytes.len());
            }
            Err(SysError::EAGAIN) if nonblock => return Err(SysError::EAGAIN),
            Err(SysError::EAGAIN) => {
                if !deadline_loaded {
                    deadline = linux_mqueue_deadline(abs_timeout)?;
                    deadline_loaded = true;
                }
                match linux_mqueue::wait(
                    record.handle,
                    linux_mqueue::LinuxMqueueWaitKind::Receive,
                    deadline,
                )? {
                    linux_mqueue::LinuxMqueueWaitOutcome::Woken => {}
                    linux_mqueue::LinuxMqueueWaitOutcome::TimedOut => {
                        return Err(SysError::ETIMEDOUT);
                    }
                    linux_mqueue::LinuxMqueueWaitOutcome::Interrupted => {
                        return Err(SysError::EINTR);
                    }
                    linux_mqueue::LinuxMqueueWaitOutcome::Waiting => return Err(SysError::EAGAIN),
                }
            }
            Err(error) => return Err(error),
        }
    }
}

pub fn sys_mq_notify(mqd: usize, notification: usize) -> SysResult {
    let record = linux_mqueue_fd(mqd, false, false)?;
    if notification == 0 {
        return linux_mqueue::notify(record.handle, None);
    }
    let event = linux_read_user_sigevent(notification)?;
    if event.sigev_notify != LINUX_SIGEV_SIGNAL
        || !syscall_logic::linux_signal_valid(event.sigev_signo as usize, LINUX_MAX_SIGNAL)
    {
        return Err(SysError::EINVAL);
    }
    let notification = linux_mqueue::LinuxMqueueNotification {
        handle: record.handle,
        pid: linux_process::current_pid()?,
        signum: event.sigev_signo as usize,
    };
    linux_mqueue::notify(record.handle, Some(notification))
}

pub fn sys_mq_getsetattr(mqd: usize, newattr: usize, oldattr: usize) -> SysResult {
    let record = linux_mqueue_fd(mqd, false, false)?;
    let current = linux_mqueue::getattr(record.handle, record.status_flags & LINUX_O_NONBLOCK)?;
    if oldattr != 0 {
        linux_write_user_mq_attr(oldattr, current)?;
    }
    if newattr != 0 {
        let requested_flags = linux_read_user_mq_flags(newattr)?;
        let new_flags = if requested_flags & LINUX_O_NONBLOCK != 0 {
            record.status_flags | LINUX_O_NONBLOCK
        } else {
            record.status_flags & !LINUX_O_NONBLOCK
        };
        let _ = memory_state().set_description_status_flags(record.description_id, new_flags);
    }
    Ok(0)
}

pub fn sys_msgget(_key: usize, _flags: usize) -> SysResult {
    let handle = compat::create_object(ObjectType::MessageQueue).map_err(|_| SysError::ENOMEM)?;
    if memory_state()
        .register_process_object(handle.0, ObjectType::MessageQueue)
        .is_none()
    {
        let _ = compat::close_handle(handle);
        return Err(SysError::ENOMEM);
    }
    Ok(handle.0 as usize)
}

pub fn sys_msgctl(id: usize, _cmd: usize, buffer: usize) -> SysResult {
    if !linux_compat_handle_is_type(id as u32, ObjectType::MessageQueue) {
        return Err(SysError::EINVAL);
    }
    if buffer != 0 {
        linux_zero_user(buffer, 128)?;
    }
    Ok(0)
}

pub fn sys_msgsnd(id: usize, msg_ptr: usize, msg_size: usize, _flags: usize) -> SysResult {
    if !linux_compat_handle_is_type(id as u32, ObjectType::MessageQueue) {
        return Err(SysError::EINVAL);
    }
    if !syscall_logic::linux_msg_size_valid(msg_size, LINUX_MAX_MSG_BYTES) {
        return Err(SysError::EINVAL);
    }
    if !syscall_logic::user_buffer_valid(msg_ptr, msg_size) {
        return Err(SysError::EFAULT);
    }
    let mut bytes = linux_kernel_buffer(msg_size)?;
    linux_copy_from_user(msg_ptr, &mut bytes)?;
    compat::table()
        .write_bytes(HandleValue(id as u32), &bytes)
        .map(|_| 0)
        .map_err(|_| SysError::EIO)
}

pub fn sys_msgrcv(
    id: usize,
    msg_ptr: usize,
    msg_size: usize,
    _msg_type: isize,
    _flags: usize,
) -> SysResult {
    if !linux_compat_handle_is_type(id as u32, ObjectType::MessageQueue) {
        return Err(SysError::EINVAL);
    }
    if !syscall_logic::linux_msg_size_valid(msg_size, LINUX_MAX_MSG_BYTES) {
        return Err(SysError::EINVAL);
    }
    if !syscall_logic::user_buffer_valid(msg_ptr, msg_size) {
        return Err(SysError::EFAULT);
    }
    if msg_size != 0 && !linux_user_buffer_writable(msg_ptr, msg_size) {
        return Err(SysError::EFAULT);
    }
    let mut out = linux_kernel_buffer(msg_size)?;
    let read_result = compat::table().read_bytes(HandleValue(id as u32), &mut out);
    match read_result {
        Ok(read) => {
            linux_copy_to_user(msg_ptr, &out[..read])?;
            Ok(read)
        }
        Err(ZxError::ErrShouldWait) | Err(ZxError::ErrPeerClosed) => Ok(0),
        Err(_) => Err(SysError::EIO),
    }
}

pub fn sys_shmget(_key: usize, size: usize, _shmflg: usize) -> SysResult {
    if !syscall_logic::linux_ipc_size_valid(size, LINUX_MAX_IPC_BYTES) {
        return Err(SysError::EINVAL);
    }
    let handle = compat::create_object(ObjectType::SharedMemory).map_err(|_| SysError::ENOMEM)?;
    let _ = compat::table().set_property(handle, size as u64);
    let Some(id) =
        memory_state().register_shared_memory(handle.0, roundup_pages(size.max(PAGE_SIZE)))
    else {
        let _ = compat::close_handle(handle);
        return Err(SysError::ENOMEM);
    };
    if memory_state()
        .register_process_object(handle.0, ObjectType::SharedMemory)
        .is_none()
    {
        let _ = memory_state().release_shared_memory_reference(id);
        let _ = compat::close_handle(handle);
        return Err(SysError::ENOMEM);
    }
    Ok(id as usize)
}

pub fn sys_shmat(id: usize, addr: usize, _shmflg: usize) -> SysResult {
    let handle = memory_state()
        .shared_memory_handle(id as u32)
        .map(HandleValue)
        .ok_or(SysError::EINVAL)?;
    if !compat::table().is_type(handle, ObjectType::SharedMemory) {
        return Err(SysError::EINVAL);
    }
    let size = compat::table()
        .property(handle)
        .map(|value| value as usize)
        .unwrap_or(PAGE_SIZE)
        .max(PAGE_SIZE);
    let size = roundup_pages(size);
    let flags = MmapFlags::SHARED.bits() | MmapFlags::ANONYMOUS.bits();
    let mapped = sys_mmap(
        addr,
        size,
        MmapProt::READ.bits() | MmapProt::WRITE.bits(),
        flags,
        0,
        0,
    )
    .or_else(|_| {
        sys_mmap(
            0,
            size,
            MmapProt::READ.bits() | MmapProt::WRITE.bits(),
            flags,
            0,
            0,
        )
    })?;
    if !linux_process_memory::mark_shared(mapped, size, id as u32) {
        let _ = linux_process_memory::unmap_current(mapped, size);
        return Err(SysError::EINVAL);
    }
    if !acquire_shared_memory_attachment_reference(id as u32) {
        let _ = linux_process_memory::unmap_current(mapped, size);
        return Err(SysError::ENOMEM);
    }
    Ok(mapped)
}

pub fn sys_shmdt(id: usize, addr: usize, _shmflg: usize) -> SysResult {
    if addr == 0 {
        return Err(SysError::EINVAL);
    }
    let detach_id = (id != 0).then_some(id as u32);
    let (_, len) =
        linux_process_memory::shared_attachment_current(detach_id, addr).ok_or(SysError::EINVAL)?;
    sys_munmap(addr, len)
}

pub fn sys_shmctl(id: usize, cmd: usize, buffer: usize) -> SysResult {
    let handle = memory_state()
        .shared_memory_handle(id as u32)
        .map(HandleValue)
        .ok_or(SysError::EINVAL)?;
    if !compat::table().is_type(handle, ObjectType::SharedMemory) {
        return Err(SysError::EINVAL);
    }
    if buffer != 0 {
        let _ = linux_zero_user(buffer, 128)?;
    }
    const IPC_RMID: usize = 0;
    if cmd == IPC_RMID {
        if !memory_state().remove_shared_memory_name(id as u32) {
            return Err(SysError::EINVAL);
        }
        linux_process_memory::remove_shared_page_name(id as u32);
    }
    Ok(0)
}

pub fn sys_rt_sigaction(signum: usize, act: usize, oldact: usize, sigsetsize: usize) -> SysResult {
    #[cfg(target_arch = "riscv64")]
    const LINUX_SIGACTION_MASK_OFFSET: usize = 16;
    #[cfg(not(target_arch = "riscv64"))]
    const LINUX_SIGACTION_MASK_OFFSET: usize = 24;

    if !syscall_logic::linux_signal_action_valid(signum, LINUX_MAX_SIGNAL)
        || !syscall_logic::linux_sigset_size_valid(sigsetsize, LINUX_SIGSET_SIZE)
    {
        return Err(SysError::EINVAL);
    }
    if oldact != 0 {
        let action = linux_signal_action(signum)?;
        let mut bytes = [0u8; core::mem::size_of::<LinuxKernelSigaction>()];
        bytes[0..8].copy_from_slice(&action.handler.to_ne_bytes());
        bytes[8..16].copy_from_slice(&action.flags.to_ne_bytes());
        if LINUX_SIGACTION_MASK_OFFSET == 24 {
            bytes[16..24].copy_from_slice(&action.restorer.to_ne_bytes());
        }
        bytes[LINUX_SIGACTION_MASK_OFFSET..LINUX_SIGACTION_MASK_OFFSET + 8]
            .copy_from_slice(&action.mask.to_ne_bytes());
        linux_copy_to_user(oldact, &bytes)?;
    }
    if act != 0 {
        let mut bytes = [0u8; core::mem::size_of::<LinuxKernelSigaction>()];
        linux_copy_from_user(act, &mut bytes)?;
        let mut fields = [0u64; 4];
        for (field, chunk) in fields.iter_mut().zip(bytes.chunks_exact(8)) {
            let mut encoded = [0u8; 8];
            encoded.copy_from_slice(chunk);
            *field = u64::from_ne_bytes(encoded);
        }
        let action = LinuxKernelSigaction {
            handler: fields[0],
            flags: fields[1],
            restorer: if LINUX_SIGACTION_MASK_OFFSET == 24 {
                fields[2]
            } else {
                0
            },
            mask: if LINUX_SIGACTION_MASK_OFFSET == 24 {
                fields[3]
            } else {
                fields[2]
            },
        };
        if action.handler != LINUX_SIG_DFL && action.handler != LINUX_SIG_IGN {
            let _ = ensure_linux_signal_trampoline()?;
        }
        store_linux_signal_action(signum, action)?;
    }
    Ok(0)
}

pub fn sys_rt_sigprocmask(how: isize, set: usize, oldset: usize, sigsetsize: usize) -> SysResult {
    if !syscall_logic::linux_sigset_size_valid(sigsetsize, LINUX_SIGSET_SIZE) {
        return Err(SysError::EINVAL);
    }
    if oldset != 0 {
        let current = linux_task::with_current_signal_state(|signal_state| signal_state.mask)?;
        linux_copy_to_user(oldset, &current.to_ne_bytes())?;
    }
    if set != 0 {
        if !matches!(how, LINUX_SIG_BLOCK | LINUX_SIG_UNBLOCK | LINUX_SIG_SETMASK) {
            return Err(SysError::EINVAL);
        }
        let requested = linux_read_u64_user(set)? & !linux_uncatchable_signal_mask();
        linux_task::with_current_signal_state(|signal_state| match how {
            LINUX_SIG_BLOCK => signal_state.mask |= requested,
            LINUX_SIG_UNBLOCK => signal_state.mask &= !requested,
            LINUX_SIG_SETMASK => signal_state.mask = requested,
            _ => unreachable!(),
        })?;
    }
    Ok(0)
}

pub fn sys_rt_sigreturn() -> SysResult {
    let requested =
        linux_task::with_current_signal_state(|signal_state| signal_state.request_sigreturn())?;
    if !requested {
        return Err(SysError::EINVAL);
    }
    Ok(0)
}

pub fn sys_rt_sigpending(set: usize, sigsetsize: usize) -> SysResult {
    if !syscall_logic::linux_sigset_size_valid(sigsetsize, LINUX_SIGSET_SIZE) {
        return Err(SysError::EINVAL);
    }
    let task_pending =
        linux_task::with_current_signal_state(|signal_state| signal_state.pending_mask())?;
    linux_copy_to_user(
        set,
        &(task_pending | process_pending_linux_signal_mask()).to_ne_bytes(),
    )?;
    Ok(0)
}

pub fn sys_rt_sigtimedwait(
    set: usize,
    info: usize,
    timeout: usize,
    sigsetsize: usize,
) -> SysResult {
    if !syscall_logic::linux_sigset_size_valid(sigsetsize, LINUX_SIGSET_SIZE) {
        return Err(SysError::EINVAL);
    }
    if !linux_signal_user_range_readable(set, sigsetsize) {
        return Err(SysError::EFAULT);
    }
    if info != 0 && !linux_signal_user_range_writable(info, LINUX_SIGNAL_INFO_BYTES) {
        return Err(SysError::EFAULT);
    }
    let wait_mask = linux_read_u64_user(set)? & !linux_uncatchable_signal_mask();
    let deadline = linux_signal_wait_deadline(timeout)?;

    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let task_pending = match linux_task::peek_current_matching_signal(wait_mask) {
        Ok(record) => record,
        Err(error) => {
            crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
            return Err(error);
        }
    };
    let process_pending = peek_process_linux_signal_matching(wait_mask);
    let selected = select_linux_pending_signal(task_pending, process_pending);
    let immediate = match selected {
        Some((source, record)) => match take_selected_linux_signal(source, record.signum) {
            Ok(record) => record,
            Err(error) => {
                crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
                return Err(error);
            }
        },
        None => None,
    };
    if let Some(deliverable) = immediate {
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        return finish_linux_signal_wait(deliverable, info);
    }
    if deadline.is_some_and(|deadline| deadline <= crate::kernel_lowlevel::timer::get_tick_count())
    {
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        return Err(SysError::EAGAIN);
    }
    let wait = LinuxSignalWait::timed(wait_mask, deadline, info);
    // PR-A3 model W1+W2+W3: check pending, install, and Linux-block in one
    // `with_runtime`. See `verification/signal/signal_wake.c` `waiter_prepare`.
    let prepared = match linux_task::prepare_signal_wait(
        wait,
        None,
        LinuxBlockReason::SignalWait,
    ) {
        Ok(prepared) => prepared,
        Err(error) => {
            crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
            return Err(error);
        }
    };
    match prepared {
        linux_task::LinuxPrepareSignalWait::Taken {
            source,
            record,
            reservation,
        } => {
            crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
            return finish_linux_signal_wait(
                LinuxDeliverableSignal {
                    record,
                    source,
                    reservation: Some(reservation),
                },
                info,
            );
        }
        linux_task::LinuxPrepareSignalWait::Pending { source, record } => {
            let immediate = match take_selected_linux_signal(source, record.signum) {
                Ok(record) => record,
                Err(error) => {
                    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
                    return Err(error);
                }
            };
            crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
            return match immediate {
                Some(deliverable) => finish_linux_signal_wait(deliverable, info),
                None => Err(SysError::EAGAIN),
            };
        }
        linux_task::LinuxPrepareSignalWait::Installed => {}
    }
    let outcome = loop {
        match linux_task::block_signal_waiter(LinuxBlockReason::SignalWait) {
            Ok(linux_task::SignalBlock::Slept) => scheduler::schedule(),
            Ok(linux_task::SignalBlock::Raced) => {}
            Ok(linux_task::SignalBlock::Decided(wait)) => break Some(wait),
            Err(error) => {
                crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
                return Err(error);
            }
        }
        match poll_current_signal_wait_after_wake() {
            Ok(linux_task::SignalWaitPoll::Break(wait)) => break Some(wait),
            Ok(linux_task::SignalWaitPoll::ReturnEintr { decided }) => {
                let release = decided.map_or(Ok(()), release_aborted_signal_wait);
                crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
                release?;
                return Err(SysError::EINTR);
            }
            Ok(linux_task::SignalWaitPoll::Respin) => {
                linux_task::note_spurious_signal_wake();
                let _ = linux_task::reblock_current_signal_wait(LinuxBlockReason::SignalWait);
            }
            Err(error) => {
                crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
                return Err(error);
            }
        }
    };
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    match outcome {
        Some(wait) if wait.outcome == LinuxSignalWaitOutcome::Signal => {
            let (Some(source), Some(reservation)) = (wait.signal_source, wait.signal_reservation)
            else {
                return Err(SysError::EAGAIN);
            };
            finish_linux_signal_wait(
                LinuxDeliverableSignal {
                    record: wait.signal,
                    source,
                    reservation: Some(reservation),
                },
                wait.output_address,
            )
        }
        Some(wait) if wait.outcome == LinuxSignalWaitOutcome::TimedOut => Err(SysError::EAGAIN),
        Some(wait) if wait.outcome == LinuxSignalWaitOutcome::Interrupted => Err(SysError::EINTR),
        Some(_) | None => Err(SysError::EAGAIN),
    }
}

pub fn sys_rt_sigsuspend(mask: usize, sigsetsize: usize) -> SysResult {
    if !syscall_logic::linux_sigset_size_valid(sigsetsize, LINUX_SIGSET_SIZE) {
        return Err(SysError::EINVAL);
    }
    if !linux_signal_user_range_readable(mask, sigsetsize) {
        return Err(SysError::EFAULT);
    }
    let replacement_mask = linux_read_u64_user(mask)? & !linux_uncatchable_signal_mask();
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let previous_mask =
        match linux_task::with_current_signal_state(|signal_state| signal_state.mask) {
            Ok(previous_mask) => previous_mask,
            Err(error) => {
                crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
                return Err(error);
            }
        };
    let wait = LinuxSignalWait::suspend(!replacement_mask, previous_mask);
    // PR-A3 model W1+W2+W3 for SignalSuspend. Same prepare as sigtimedwait.
    let prepared = match linux_task::prepare_signal_wait(
        wait,
        Some(replacement_mask),
        LinuxBlockReason::SignalSuspend,
    ) {
        Ok(prepared) => prepared,
        Err(error) => {
            crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
            return Err(error);
        }
    };
    match prepared {
        linux_task::LinuxPrepareSignalWait::Pending { .. }
        | linux_task::LinuxPrepareSignalWait::Taken { .. } => {
            crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
            return Err(SysError::EINTR);
        }
        linux_task::LinuxPrepareSignalWait::Installed => {}
    }
    let outcome = loop {
        match linux_task::block_signal_waiter(LinuxBlockReason::SignalSuspend) {
            Ok(linux_task::SignalBlock::Slept) => scheduler::schedule(),
            Ok(linux_task::SignalBlock::Raced) => {}
            Ok(linux_task::SignalBlock::Decided(wait)) => break Some(wait),
            Err(error) => {
                crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
                return Err(error);
            }
        }
        match poll_current_signal_wait_after_wake() {
            Ok(linux_task::SignalWaitPoll::Break(wait)) => break Some(wait),
            Ok(linux_task::SignalWaitPoll::ReturnEintr { decided }) => {
                let release = decided.map_or(Ok(()), release_aborted_signal_wait);
                crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
                release?;
                return Err(SysError::EINTR);
            }
            Ok(linux_task::SignalWaitPoll::Respin) => {
                linux_task::note_spurious_signal_wake();
                let _ = linux_task::reblock_current_signal_wait(LinuxBlockReason::SignalSuspend);
            }
            Err(error) => {
                crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
                return Err(error);
            }
        }
    };
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    match outcome {
        Some(wait) if wait.outcome == LinuxSignalWaitOutcome::Interrupted => Err(SysError::EINTR),
        Some(_) | None => Err(SysError::EINTR),
    }
}

pub fn sys_rt_sigqueueinfo(pid: usize, sig: usize, info: usize) -> SysResult {
    if !syscall_logic::linux_signal_valid(sig, LINUX_MAX_SIGNAL) {
        return Err(SysError::EINVAL);
    }
    if linux_process::by_pid(pid).is_none() {
        return Err(SysError::ESRCH);
    }
    linux_kill_permission(pid)?;
    if sig == 0 {
        return Ok(0);
    }
    if sig == LINUX_SIGKILL {
        return terminate_linux_process_by_signal(pid, sig);
    }
    match linux_signal_disposition_for(pid, sig)? {
        LinuxSignalDisposition::Ignore => Ok(0),
        LinuxSignalDisposition::Stop
        | LinuxSignalDisposition::Continue
        | LinuxSignalDisposition::Terminate
        | LinuxSignalDisposition::Handled => {
            let record = linux_signal_record_from_user(sig, info)?;
            queue_process_linux_signal_and_wake(pid, record)?;
            Ok(0)
        }
    }
}

pub fn sys_rt_tgsigqueueinfo(tgid: usize, tid: usize, sig: usize, info: usize) -> SysResult {
    if !syscall_logic::linux_signal_valid(sig, LINUX_MAX_SIGNAL) {
        return Err(SysError::EINVAL);
    }
    queue_directed_linux_signal(Some(tgid), tid, sig, || {
        linux_signal_record_from_user(sig, info)
    })
}

pub fn sys_sigaltstack(ss: usize, old_ss: usize) -> SysResult {
    if old_ss != 0 {
        let current = linux_task::with_current_signal_state(|signal_state| signal_state.alt_stack)?;
        linux_write_user_signal_stack(old_ss, current)?;
    }
    if ss != 0 {
        let requested = linux_read_user_signal_stack(ss)?;
        if requested.flags as u64 & !LINUX_SS_DISABLE != 0 {
            return Err(SysError::EINVAL);
        }
        if requested.flags as u64 & LINUX_SS_DISABLE == 0 {
            if requested.sp == 0 {
                return Err(SysError::EFAULT);
            }
            if requested.size < LINUX_MINSIGSTKSZ {
                return Err(SysError::ENOMEM);
            }
        }
        linux_task::with_current_signal_state(|signal_state| -> Result<(), SysError> {
            if signal_state.alt_stack.flags as u64 & LINUX_SS_ONSTACK != 0 {
                return Err(SysError::EPERM);
            }
            signal_state.alt_stack = if requested.flags as u64 & LINUX_SS_DISABLE != 0 {
                LinuxSignalStack::DISABLED
            } else {
                LinuxSignalStack {
                    flags: 0,
                    ..requested
                }
            };
            Ok(())
        })??;
    }
    Ok(0)
}

pub fn sys_tkill(tid: usize, signum: usize) -> SysResult {
    if !syscall_logic::linux_signal_valid(signum, LINUX_MAX_SIGNAL) {
        return Err(SysError::EINVAL);
    }
    queue_directed_linux_signal(None, tid, signum, || {
        Ok(LinuxPendingSignal::standard(signum))
    })
}

pub fn sys_tgkill(tgid: usize, tid: usize, signum: usize) -> SysResult {
    if !syscall_logic::linux_signal_valid(signum, LINUX_MAX_SIGNAL) {
        return Err(SysError::EINVAL);
    }
    queue_directed_linux_signal(Some(tgid), tid, signum, || {
        Ok(LinuxPendingSignal::standard(signum))
    })
}

pub fn sys_set_priority(_priority: usize) -> SysResult {
    Ok(0)
}

pub fn sys_get_priority(_which: usize, _who: usize) -> SysResult {
    Ok(0)
}

pub fn sys_sched_getaffinity(pid: usize, len: usize, mask: usize) -> SysResult {
    let _ = linux_sched_target_pid(pid)?;
    if !syscall_logic::user_buffer_valid(mask, len) {
        return Err(SysError::EFAULT);
    }
    let mut offset = 0usize;
    let mut bytes = [0u8; 64];
    while offset < len {
        let chunk = core::cmp::min(bytes.len(), len - offset);
        let mut index = 0usize;
        while index < chunk {
            bytes[index] = syscall_logic::linux_sched_affinity_byte(offset + index);
            index += 1;
        }
        linux_copy_to_user(
            mask.checked_add(offset).ok_or(SysError::EFAULT)?,
            &bytes[..chunk],
        )?;
        offset += chunk;
    }
    Ok(len)
}

fn linux_sched_online_cpu_count() -> usize {
    core::cmp::min(
        core::cmp::max(crate::kernel_lowlevel::smp::online_cpu_count() as usize, 1),
        scheduler::MAX_CPUS,
    )
}

pub fn sys_sched_setaffinity(pid: usize, len: usize, mask: usize) -> SysResult {
    let target = linux_sched_target_task(pid)?;
    if len == 0 {
        return Err(SysError::EINVAL);
    }
    if !syscall_logic::user_buffer_valid(mask, len) {
        return Err(SysError::EFAULT);
    }
    let mut offset = 0usize;
    let mut bytes = [0u8; 64];
    let mut has_cpu0 = false;
    let mut any_cpu = false;
    while offset < len {
        let chunk = core::cmp::min(bytes.len(), len - offset);
        linux_copy_from_user(
            mask.checked_add(offset).ok_or(SysError::EFAULT)?,
            &mut bytes[..chunk],
        )?;
        if syscall_logic::linux_sched_affinity_mask_intersects_at(&bytes[..chunk], offset) {
            has_cpu0 = true;
        }
        if bytes[..chunk].iter().any(|byte| *byte != 0)
            || syscall_logic::linux_sched_affinity_mask_intersects(&bytes[..chunk])
        {
            any_cpu = true;
        }
        offset += chunk;
    }
    if !syscall_logic::linux_sched_affinity_keeps_cpu0(has_cpu0, !any_cpu) {
        return Err(SysError::EINVAL);
    }
    if !scheduler::scheduler().set_thread_cpu_affinity(
        crate::kernel_lowlevel::thread::ThreadId(target.scheduler_thread),
        Some(0),
    ) {
        return Err(SysError::ESRCH);
    }
    Ok(0)
}

fn linux_read_user_sched_param(param: usize) -> Result<i32, SysError> {
    let mut priority = [0u8; core::mem::size_of::<i32>()];
    linux_copy_from_user(param, &mut priority)?;
    Ok(i32::from_ne_bytes(priority))
}

fn linux_write_user_sched_param(param: usize, priority: i32) -> Result<(), SysError> {
    linux_copy_to_user(param, &priority.to_ne_bytes())
}

#[derive(Clone, Copy)]
struct LinuxSchedTarget {
    tid: usize,
    tgid: usize,
    scheduler_thread: usize,
}

fn linux_sched_target_task(pid: usize) -> Result<LinuxSchedTarget, SysError> {
    let task = if pid == 0 {
        linux_task::current_task()?
    } else {
        linux_task::by_tid(pid).ok_or(SysError::ESRCH)?
    };
    Ok(LinuxSchedTarget {
        tid: task.tid,
        tgid: task.tgid,
        scheduler_thread: task.scheduler_thread,
    })
}

fn linux_sched_target_pid(pid: usize) -> Result<usize, SysError> {
    linux_sched_target_task(pid).map(|target| target.tgid)
}

fn linux_sched_permission_allowed(requested_pid: usize, target: LinuxSchedTarget) -> bool {
    let Ok(sender_pid) = linux_resource_pid() else {
        return false;
    };
    let sender = memory_state()
        .process_resources(sender_pid)
        .map(|resources| resources.credentials)
        .unwrap_or_default();
    if sender.effective_uid == 0 {
        return true;
    }
    if target.tgid == sender_pid {
        return true;
    }
    if requested_pid == linux_process::LINUX_ROOT_PID
        && target.tgid == linux_process::LINUX_ROOT_PID
    {
        return false;
    }
    /* SMROS launches the current ELF as the Linux root process (PID 1).
     * Keep PID 1 protected from other processes after it drops credentials,
     * while preserving the process's access to its own scheduler state. */
    if target.tgid == linux_process::LINUX_ROOT_PID {
        return false;
    }
    let target = memory_state()
        .process_resources(target.tgid)
        .map(|resources| resources.credentials)
        .unwrap_or_default();
    sender.real_uid == target.real_uid
        || sender.real_uid == target.saved_uid
        || sender.effective_uid == target.real_uid
        || sender.effective_uid == target.saved_uid
}

fn linux_sched_write_permission_allowed(
    requested_pid: usize,
    target: LinuxSchedTarget,
    current: LinuxTaskSchedParam,
    requested: LinuxTaskSchedParam,
) -> bool {
    let Ok(sender_pid) = linux_resource_pid() else {
        return false;
    };
    let sender = memory_state()
        .process_resources(sender_pid)
        .map(|resources| resources.credentials)
        .unwrap_or_default();
    if sender.effective_uid == 0 {
        return true;
    }
    if requested.policy != current.policy || requested.priority > current.priority {
        return false;
    }
    if target.tgid == sender_pid && requested_pid != linux_process::LINUX_ROOT_PID {
        return true;
    }
    if requested_pid == linux_process::LINUX_ROOT_PID
        && target.tgid == linux_process::LINUX_ROOT_PID
    {
        return false;
    }
    if target.tgid == linux_process::LINUX_ROOT_PID {
        return false;
    }
    let target = memory_state()
        .process_resources(target.tgid)
        .map(|resources| resources.credentials)
        .unwrap_or_default();
    sender.real_uid == target.real_uid
        || sender.real_uid == target.saved_uid
        || sender.effective_uid == target.real_uid
        || sender.effective_uid == target.saved_uid
}

fn linux_apply_sched_priority_to_thread(
    scheduler_thread: usize,
    policy: usize,
    priority: i32,
) -> SysResult {
    let kernel_priority =
        syscall_logic::linux_sched_kernel_priority(policy, priority).ok_or(SysError::EINVAL)?;
    if scheduler::scheduler().set_thread_priority(
        crate::kernel_lowlevel::thread::ThreadId(scheduler_thread),
        kernel_priority,
    ) {
        Ok(0)
    } else {
        Err(SysError::ESRCH)
    }
}

pub(crate) fn apply_linux_task_scheduler_priority(
    scheduler_thread: usize,
    param: LinuxTaskSchedParam,
) -> SysResult {
    linux_apply_sched_priority_to_thread(scheduler_thread, param.policy, param.priority)
}

fn linux_apply_sched_priority_to_process(pid: usize, policy: usize, priority: i32) -> SysResult {
    let process = linux_process::by_pid(pid).ok_or(SysError::ESRCH)?;
    linux_apply_sched_priority_to_thread(process.root_scheduler_thread, policy, priority)
}

pub(crate) fn apply_linux_resource_scheduler_priority(
    pid: usize,
    scheduler_thread: usize,
) -> SysResult {
    let (policy, priority) = memory_state()
        .process_resources(pid)
        .map(|resources| (resources.scheduler_policy, resources.scheduler_priority))
        .ok_or(SysError::ESRCH)?;
    linux_apply_sched_priority_to_thread(scheduler_thread, policy, priority).and_then(|_| {
        if linux_task::set_sched_param(
            pid,
            scheduler_thread,
            LinuxTaskSchedParam { policy, priority },
        ) {
            Ok(0)
        } else {
            Err(SysError::ESRCH)
        }
    })
}

fn linux_reschedule_after_sched_change() {
    // The target may be a different process, so the current-thread priority
    // snapshot can be stale when the update completes. Yield unconditionally
    // to make a newly runnable higher-priority target observable immediately.
    // fuzzsc/hermes dispatch on the kernel shell; yielding there can schedule
    // away from the campaign thread after sched_setparam lowers its priority.
    if linux_task::kernel_dispatch_active() {
        return;
    }
    scheduler::yield_now();
}

fn linux_sched_target_param(target: LinuxSchedTarget) -> LinuxTaskSchedParam {
    linux_task::sched_param(target.tid, target.scheduler_thread)
        .or_else(|| {
            memory_state()
                .process_resources(target.tgid)
                .map(|resources| LinuxTaskSchedParam {
                    policy: resources.scheduler_policy,
                    priority: resources.scheduler_priority,
                })
        })
        .unwrap_or(LinuxTaskSchedParam::DEFAULT)
}

fn linux_set_sched_target_param(target: LinuxSchedTarget, param: LinuxTaskSchedParam) -> SysResult {
    linux_apply_sched_priority_to_thread(target.scheduler_thread, param.policy, param.priority)?;
    if !linux_task::set_sched_param(target.tid, target.scheduler_thread, param) {
        return Err(SysError::ESRCH);
    }
    if target.tid == target.tgid {
        let resources = memory_state().process_resources_mut(target.tgid);
        resources.scheduler_policy = param.policy;
        resources.scheduler_priority = param.priority;
    }
    linux_reschedule_after_sched_change();
    Ok(0)
}

pub fn sys_sched_getparam(pid: usize, param: usize) -> SysResult {
    let target = linux_sched_target_task(pid)?;
    if !linux_sched_permission_allowed(pid, target) {
        return Err(SysError::EPERM);
    }
    linux_write_user_sched_param(param, linux_sched_target_param(target).priority)?;
    Ok(0)
}

pub fn sys_sched_setparam(pid: usize, param: usize) -> SysResult {
    let priority = linux_read_user_sched_param(param)?;
    let target = linux_sched_target_task(pid)?;
    let current = linux_sched_target_param(target);
    let policy = current.policy;
    if !syscall_logic::linux_sched_priority_valid(policy, priority) {
        return Err(SysError::EINVAL);
    }
    let requested = LinuxTaskSchedParam { policy, priority };
    if !linux_sched_write_permission_allowed(pid, target, current, requested) {
        return Err(SysError::EPERM);
    }
    linux_set_sched_target_param(target, requested)
}

pub fn sys_sched_getscheduler(pid: usize) -> SysResult {
    let target = linux_sched_target_task(pid)?;
    if !linux_sched_permission_allowed(pid, target) {
        return Err(SysError::EPERM);
    }
    Ok(linux_sched_target_param(target).policy)
}

fn linux_sched_attr_bytes(policy: usize, priority: i32) -> [u8; 48] {
    let mut bytes = [0u8; 48];
    bytes[0..4].copy_from_slice(&48u32.to_ne_bytes());
    let policy_bits = u32::try_from(policy).unwrap_or(0);
    bytes[4..8].copy_from_slice(&policy_bits.to_ne_bytes());
    let rt_priority = if policy == 0 {
        0u32
    } else {
        u32::try_from(priority).unwrap_or(0)
    };
    bytes[20..24].copy_from_slice(&rt_priority.to_ne_bytes());
    bytes
}

/// `sched_getattr(2)` reads the policy and priority `sched_getscheduler` /
/// `sched_getparam` already store. A zero-sized or null buffer is `EINVAL`,
/// not a successful empty query.
pub fn sys_sched_getattr(pid: usize, attr: usize, size: usize, flags: usize) -> SysResult {
    if let Some(errno) = syscall_logic::linux_sched_getattr_reject(pid, attr, size, flags) {
        return linux_errno_result(errno);
    }
    if !linux_copy_range_is_resident(attr, size) {
        return Err(SysError::EFAULT);
    }
    let pid = (pid as u32) as usize;
    let target = linux_sched_target_task(pid)?;
    if !linux_sched_permission_allowed(pid, target) {
        return Err(SysError::EPERM);
    }
    let param = linux_sched_target_param(target);
    let bytes = linux_sched_attr_bytes(param.policy, param.priority);
    linux_copy_to_user(attr, &bytes)?;
    if size > bytes.len() {
        linux_zero_user(attr + bytes.len(), size - bytes.len())?;
    }
    Ok(0)
}

pub fn sys_sched_setscheduler(pid: usize, policy: usize, param: usize) -> SysResult {
    let priority = linux_read_user_sched_param(param)?;
    if !syscall_logic::linux_sched_priority_valid(policy, priority) {
        return Err(SysError::EINVAL);
    }
    let target = linux_sched_target_task(pid)?;
    let current = linux_sched_target_param(target);
    let requested = LinuxTaskSchedParam { policy, priority };
    if !linux_sched_write_permission_allowed(pid, target, current, requested) {
        return Err(SysError::EPERM);
    }
    linux_set_sched_target_param(target, requested)
}

pub fn sys_sched_get_priority_max(policy: usize) -> SysResult {
    syscall_logic::linux_sched_priority_bounds(policy)
        .map(|(_, max)| max as usize)
        .ok_or(SysError::EINVAL)
}

pub fn sys_sched_get_priority_min(policy: usize) -> SysResult {
    syscall_logic::linux_sched_priority_bounds(policy)
        .map(|(min, _)| min as usize)
        .ok_or(SysError::EINVAL)
}

pub fn sys_sched_rr_get_interval(pid: usize, tp: usize) -> SysResult {
    let _ = linux_sched_target_pid(pid)?;
    linux_zero_user(tp, core::mem::size_of::<LinuxTimespec>())
}

pub fn sys_yield() -> SysResult {
    sys_sched_yield()
}

pub fn sys_arch_prctl(code: i32, _addr: usize) -> SysResult {
    const ARCH_SET_FS: i32 = 0x1002;
    const ARCH_GET_FS: i32 = 0x1003;
    match code {
        ARCH_SET_FS | ARCH_GET_FS => Ok(0),
        _ => Err(SysError::EINVAL),
    }
}

pub fn sys_uname(buf: usize) -> SysResult {
    if buf == 0 {
        return Err(SysError::EFAULT);
    }
    let mut uts = LinuxUtsname {
        sysname: [0; 65],
        nodename: [0; 65],
        release: [0; 65],
        version: [0; 65],
        machine: [0; 65],
        domainname: [0; 65],
    };
    linux_write_uts_field(&mut uts.sysname, b"Linux");
    linux_write_uts_field(&mut uts.nodename, b"smros");
    linux_write_uts_field(&mut uts.release, b"0.1-smros");
    linux_write_uts_field(&mut uts.version, b"SMROS");
    linux_write_uts_field(&mut uts.machine, b"aarch64");
    linux_write_uts_field(&mut uts.domainname, b"localdomain");
    linux_write_user_utsname(buf, &uts)
}

pub fn sys_time(time_ptr: usize) -> SysResult {
    let seconds = (linux_realtime_nanos()? / 1_000_000_000) as usize;
    if time_ptr != 0 {
        linux_write_user_usize(time_ptr, seconds)?;
    }
    Ok(seconds)
}

pub fn sys_getitimer(which: usize, curr_value: usize) -> SysResult {
    if which > LINUX_ITIMER_MAX {
        return Err(SysError::EINVAL);
    }
    let mut current = LinuxItimerval {
        it_interval: LinuxTimeval {
            tv_sec: 0,
            tv_usec: 0,
        },
        it_value: LinuxTimeval {
            tv_sec: 0,
            tv_usec: 0,
        },
    };
    if which == LINUX_ITIMER_REAL {
        let deadline = memory_state().linux_real_timer_deadline(linux_resource_pid()?);
        if deadline != LINUX_TIMER_DISABLED {
            let now = crate::kernel_lowlevel::timer::get_tick_count();
            let remaining_ticks = deadline.saturating_sub(now);
            let remaining = linux_timeval_from_ticks(remaining_ticks);
            current.it_value = remaining;
        }
    }
    linux_write_user_itimerval(curr_value, current)
}

pub fn sys_setitimer(which: usize, new_value: usize, old_value: usize) -> SysResult {
    if which > LINUX_ITIMER_MAX {
        return Err(SysError::EINVAL);
    }
    if new_value == 0 {
        return Err(SysError::EFAULT);
    }
    if old_value != 0 {
        sys_getitimer(which, old_value)?;
    }
    let timer = linux_read_user_itimerval(new_value)?;
    if which == LINUX_ITIMER_REAL {
        let pid = linux_resource_pid()?;
        if linux_timeval_is_zero(timer.it_value) {
            memory_state().set_linux_real_timer_deadline(pid, LINUX_TIMER_DISABLED);
        } else {
            let ticks = linux_timeval_to_ticks(timer.it_value).max(1);
            let deadline = crate::kernel_lowlevel::timer::get_tick_count()
                .saturating_add(ticks)
                .saturating_add(1);
            crate::kobj_debug!(
                "posix-timer",
                "setitimer pid={} value={}.{} ticks={} now={} deadline={}",
                pid,
                timer.it_value.tv_sec,
                timer.it_value.tv_usec,
                ticks,
                crate::kernel_lowlevel::timer::get_tick_count(),
                deadline
            );
            memory_state().set_linux_real_timer_deadline(pid, deadline);
        }
    }
    Ok(0)
}

pub fn sys_timerfd_create(_clockid: usize, _flags: usize) -> SysResult {
    let published = compat::create_object(ObjectType::TimerFd).map_err(|_| SysError::ENOMEM)?;
    let stored = fd_handle_from_published(published.0)?;
    memory_state().alloc_fd(stored, true, true)
}

pub fn sys_timerfd_settime(
    fd: usize,
    _flags: usize,
    new_value: usize,
    old_value: usize,
) -> SysResult {
    if !linux_fd_known(fd) {
        return Err(SysError::ENODEV);
    }
    if new_value == 0 {
        return Err(SysError::EFAULT);
    }
    if old_value != 0 {
        linux_zero_user(old_value, 32)?;
    }
    Ok(0)
}

pub fn sys_timerfd_gettime(fd: usize, curr_value: usize) -> SysResult {
    if !linux_fd_known(fd) {
        return Err(SysError::ENODEV);
    }
    linux_zero_user(curr_value, 32)
}

pub fn sys_linux_timer_create(clockid: usize, sevp: usize, timerid: usize) -> SysResult {
    if !linux_user_buffer_writable(timerid, core::mem::size_of::<i32>()) {
        return Err(SysError::EFAULT);
    }
    if !crate::kernel_lowlevel::kernel_budget::heap_room_for(
        crate::kernel_lowlevel::kernel_budget::object_bytes(),
    ) {
        return Err(SysError::ENOMEM);
    }
    let clock = linux_posix_timer_clock_for_current(clockid).ok_or(SysError::EINVAL)?;
    let (signal, signal_value) = if sevp == 0 {
        (LINUX_SIGALRM, 0)
    } else {
        let event = linux_read_user_sigevent(sevp)?;
        let signal = match event.sigev_notify {
            LINUX_SIGEV_NONE => 0,
            LINUX_SIGEV_SIGNAL | LINUX_SIGEV_THREAD_ID => {
                if !(1..=LINUX_MAX_SIGNAL).contains(&(event.sigev_signo as usize)) {
                    return Err(SysError::EINVAL);
                }
                event.sigev_signo as usize
            }
            LINUX_SIGEV_THREAD => {
                if (1..=LINUX_MAX_SIGNAL).contains(&(event.sigev_signo as usize)) {
                    event.sigev_signo as usize
                } else {
                    0
                }
            }
            _ => return Err(SysError::EINVAL),
        };
        (signal, event.sigev_value)
    };
    let handle = compat::create_object(ObjectType::Timer).map_err(|_| SysError::ENOMEM)?;
    let timer_id = handle.0 & i32::MAX as u32;
    let pid = linux_resource_pid()?;
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let registered =
        memory_state().register_linux_timer(pid, handle.0, timer_id, clock, signal, signal_value);
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    if !registered {
        let _ = sys_handle_close(handle.0);
        return Err(SysError::ENOMEM);
    }
    if let Err(error) = linux_write_user_i32(timerid, timer_id as i32) {
        let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
        memory_state().remove_linux_timer(pid, timer_id);
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        let _ = sys_handle_close(handle.0);
        return Err(error);
    }
    Ok(0)
}

pub fn sys_linux_timer_settime(
    timerid: usize,
    flags: usize,
    new_value: usize,
    old_value: usize,
) -> SysResult {
    let pid = linux_resource_pid()?;
    let handle = memory_state().linux_timer_handle(pid, timerid as u32);
    if !memory_state().linux_timer_owned(pid, timerid as u32)
        || !handle.is_some_and(|handle| compat::handle_known(HandleValue(handle)))
    {
        return Err(SysError::EINVAL);
    }
    if flags & !LINUX_TIMER_ABSTIME != 0 {
        return Err(SysError::EINVAL);
    }
    let new_timer = linux_read_user_itimerspec(new_value)?;
    let spec = LinuxPosixTimerSpec {
        interval: syscall_logic::linux_posix_timespec_nanoseconds(
            new_timer.it_interval.tv_sec,
            new_timer.it_interval.tv_nsec,
        )
        .ok_or(SysError::EINVAL)?,
        value: syscall_logic::linux_posix_timespec_nanoseconds(
            new_timer.it_value.tv_sec,
            new_timer.it_value.tv_nsec,
        )
        .ok_or(SysError::EINVAL)?,
    };
    if old_value != 0
        && !linux_user_buffer_writable(old_value, core::mem::size_of::<LinuxItimerspec>())
    {
        return Err(SysError::EFAULT);
    }

    let now_monotonic = monotonic_nanos();
    let now_realtime = linux_realtime_nanos()?;
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let result = (|| {
        let mut timer = *memory_state()
            .linux_timer(pid, timerid as u32)
            .ok_or(SysError::EINVAL)?;
        let previous = timer.snapshot(now_monotonic, now_realtime);
        if old_value != 0 {
            linux_write_user_itimerspec(old_value, linux_itimerspec_from_timer_spec(previous))?;
        }
        let arm_now_monotonic = monotonic_nanos();
        let arm_now_realtime = linux_realtime_nanos()?;
        let arm_result = timer.arm(flags & LINUX_TIMER_ABSTIME != 0, arm_now_monotonic, spec);
        arm_result.ok_or(SysError::EOVERFLOW)?;
        timer.defer_if_already_due(
            arm_now_monotonic,
            arm_now_realtime,
            LINUX_ALREADY_DUE_TIMER_DEFER_NANOS,
        );
        *memory_state()
            .linux_timer_mut(pid, timerid as u32)
            .ok_or(SysError::EINVAL)? = timer;
        Ok(0)
    })();
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    if result.is_ok() {
        if let Some(deadline) = next_linux_posix_timer_deadline() {
            if crate::kernel_lowlevel::lowlevel_logic::timer_rearm_decision(
                Some(deadline),
                monotonic_nanos(),
                LINUX_SIGNAL_TICK_NANOS,
            ) == crate::kernel_lowlevel::lowlevel_logic::TimerRearmDecision::Arm
            {
                crate::kernel_lowlevel::timer::arm_at_nanoseconds(deadline);
            }
        }
    }
    result
}

pub fn sys_linux_timer_gettime(timerid: usize, curr_value: usize) -> SysResult {
    let pid = linux_resource_pid()?;
    let handle = memory_state().linux_timer_handle(pid, timerid as u32);
    if !memory_state().linux_timer_owned(pid, timerid as u32)
        || !handle.is_some_and(|handle| compat::handle_known(HandleValue(handle)))
    {
        return Err(SysError::EINVAL);
    }
    if !linux_user_buffer_writable(curr_value, core::mem::size_of::<LinuxItimerspec>()) {
        return Err(SysError::EFAULT);
    }
    let now_monotonic = monotonic_nanos();
    let now_realtime = linux_realtime_nanos()?;
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let snapshot = memory_state()
        .linux_timer(pid, timerid as u32)
        .map(|timer| timer.snapshot(now_monotonic, now_realtime));
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    let snapshot = snapshot.ok_or(SysError::EINVAL)?;
    // RISC-V timer notifications are sampled on the 100 Hz scheduler tick.
    // Report the remaining value at that effective resolution, preserving
    // the POSIX guarantee that a non-expired timer is never reported early.
    #[cfg(target_arch = "riscv64")]
    let snapshot = LinuxPosixTimerSpec {
        interval: snapshot.interval,
        value: syscall_logic::linux_posix_timer_remaining_rounded(
            snapshot.value,
            LINUX_SIGNAL_TICK_NANOS,
        ),
    };
    linux_write_user_itimerspec(curr_value, linux_itimerspec_from_timer_spec(snapshot))
}

pub fn sys_linux_timer_getoverrun(timerid: usize) -> SysResult {
    let pid = linux_resource_pid()?;
    let handle = memory_state().linux_timer_handle(pid, timerid as u32);
    if memory_state().linux_timer_owned(pid, timerid as u32)
        && handle.is_some_and(|handle| compat::handle_known(HandleValue(handle)))
    {
        let now_monotonic = monotonic_nanos();
        let now_realtime = linux_realtime_nanos()?;
        let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
        let overrun = memory_state()
            .linux_timer_mut(pid, timerid as u32)
            .map(|timer| {
                timer.catch_up_overrun(now_monotonic, now_realtime);
                timer.overrun()
            });
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        let overrun = overrun.ok_or(SysError::EINVAL)?;
        Ok(overrun.min(i32::MAX as u64) as usize)
    } else {
        Err(SysError::EINVAL)
    }
}

pub fn sys_linux_timer_delete(timerid: usize) -> SysResult {
    let pid = linux_resource_pid()?;
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let handle = memory_state().linux_timer_handle(pid, timerid as u32);
    let result = if !memory_state().linux_timer_owned(pid, timerid as u32) {
        Err(SysError::EINVAL)
    } else if handle.is_some_and(|handle| compat::close_handle(HandleValue(handle))) {
        memory_state().remove_linux_timer(pid, timerid as u32);
        Ok(0)
    } else {
        Err(SysError::EINVAL)
    };
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    result
}

pub fn sys_clock_settime(clockid: usize, tp: usize) -> SysResult {
    if !linux_posix_clock_settable_for_current(clockid) {
        return Err(SysError::EINVAL);
    }
    let requested = linux_read_user_timespec(tp)?;
    let requested_nanos =
        syscall_logic::linux_posix_timespec_nanoseconds(requested.tv_sec, requested.tv_nsec)
            .ok_or(SysError::EINVAL)?;
    if clockid == CLOCK_PROCESS_CPUTIME_ID
        || clockid == CLOCK_THREAD_CPUTIME_ID
        || linux_cpu_clock_id_valid_for_current(clockid)
    {
        set_linux_current_cpu_clock_nanos(requested_nanos)?;
        return Ok(0);
    }
    let offset = syscall_logic::linux_realtime_offset_for_set(
        monotonic_nanos(),
        requested.tv_sec,
        requested.tv_nsec,
    )
    .ok_or(SysError::EOVERFLOW)?;
    if !linux_current_can_set_system_time() {
        return Err(SysError::EPERM);
    }
    apply_linux_realtime_offset(offset);
    Ok(0)
}

/// Publish a new realtime offset and move the waits that are anchored to it.
///
/// Timer signals are delivered before due sleeps are woken. A forward jump
/// can make a `SIGEV_THREAD` timer and a later absolute sleep due together;
/// the timer-tick path arms the notify gate first, and this path does too.
/// Sleeps the gate still holds keep their new deadline and stay blocked.
fn apply_linux_realtime_offset(offset: i64) {
    LINUX_REALTIME_OFFSET_NANOS.store(offset, Ordering::SeqCst);
    deliver_linux_posix_timer_signals_from_irq();
    let now = crate::kernel_lowlevel::timer::get_tick_count();
    linux_task::retarget_realtime_sleep_deadlines(offset, LINUX_SIGNAL_TICK_NANOS);
    // Absolute CLOCK_REALTIME waits keep a monotonic tick deadline so the
    // scheduler can expire them. A forward jump must wake them now, and a
    // backward jump must push the deadline out, before the next 10 ms tick.
    linux_futex::refresh_realtime_waiters(now, offset);
    linux_mqueue::refresh_realtime_timeouts(now, offset, LINUX_SIGNAL_TICK_NANOS);
    let expired = linux_task::complete_due_realtime_sleeps_gated(now, LINUX_SIGNAL_TICK_NANOS);
    wake_linux_sleep_outcomes(expired);
    // Re-arm only a deadline that is already due or due within one tick.
    // A far CLOCK_REALTIME deadline must not replace a stale periodic compare:
    // that programs the timer for the far value and stops the 100 Hz tick.
    if let Some(deadline) = next_linux_posix_timer_deadline() {
        if crate::kernel_lowlevel::lowlevel_logic::timer_rearm_decision(
            Some(deadline),
            monotonic_nanos(),
            LINUX_SIGNAL_TICK_NANOS,
        ) == crate::kernel_lowlevel::lowlevel_logic::TimerRearmDecision::Arm
        {
            crate::kernel_lowlevel::timer::arm_at_nanoseconds(deadline);
        }
    }
}

const LINUX_TIMEX_BYTES: usize = 208;
const LINUX_ADJ_NANO: u32 = 0x2000;
const LINUX_STA_UNSYNC: i32 = 0x0040;

fn linux_put_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_ne_bytes());
}

fn linux_put_i32(bytes: &mut [u8], offset: usize, value: i32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_ne_bytes());
}

fn linux_put_i64(bytes: &mut [u8], offset: usize, value: i64) {
    bytes[offset..offset + 8].copy_from_slice(&value.to_ne_bytes());
}

/// Unsynchronized `timex` image. Adjustment fields stay zero because this
/// kernel does not steer the clock. `time` is the current realtime clock.
fn linux_timex_unsynchronized(modes: u32, realtime_nanos: u64) -> [u8; LINUX_TIMEX_BYTES] {
    let mut bytes = [0u8; LINUX_TIMEX_BYTES];
    let seconds = (realtime_nanos / 1_000_000_000) as i64;
    let nanos = (realtime_nanos % 1_000_000_000) as i64;
    let fraction = if modes & LINUX_ADJ_NANO != 0 {
        nanos
    } else {
        nanos / 1000
    };
    linux_put_u32(&mut bytes, 0, modes);
    linux_put_i64(&mut bytes, 24, 16_000_000);
    linux_put_i64(&mut bytes, 32, 16_000_000);
    linux_put_i32(&mut bytes, 40, LINUX_STA_UNSYNC);
    linux_put_i64(&mut bytes, 56, 1);
    linux_put_i64(&mut bytes, 72, seconds);
    linux_put_i64(&mut bytes, 80, fraction);
    linux_put_i64(&mut bytes, 88, 10_000);
    bytes
}

fn sys_adjtimex_common(clock_id: usize, tx: usize) -> SysResult {
    if tx == 0 || !linux_copy_range_is_resident(tx, LINUX_TIMEX_BYTES) {
        return Err(SysError::EFAULT);
    }
    if let Some(errno) = syscall_logic::linux_clock_adjtime_reject(clock_id) {
        return match errno {
            syscall_logic::LINUX_ERRNO_EOPNOTSUPP => Err(SysError::EOPNOTSUPP),
            _ => Err(SysError::EINVAL),
        };
    }
    let modes = linux_read_user_u32(tx)?;
    match syscall_logic::linux_adjtimex_effect(modes) {
        syscall_logic::LinuxAdjtimexEffect::Read => {
            let image = linux_timex_unsynchronized(modes, linux_realtime_nanos()?);
            linux_copy_to_user(tx, &image)?;
            Ok(syscall_logic::LINUX_TIME_ERROR as usize)
        }
        syscall_logic::LinuxAdjtimexEffect::Eperm => Err(SysError::EPERM),
        syscall_logic::LinuxAdjtimexEffect::Einval => Err(SysError::EINVAL),
    }
}

/// `settimeofday(2)`. Both pointers null is the Linux no-op. A timeval uses
/// the same `CAP_SYS_TIME` check as `clock_settime(CLOCK_REALTIME)`. This
/// kernel does not store a timezone; a privileged timezone-only call succeeds
/// without moving the clock.
pub fn sys_settimeofday(tv: usize, tz: usize) -> SysResult {
    if tv == 0 && tz == 0 {
        return Ok(0);
    }
    let requested = if tv != 0 {
        if !linux_copy_range_is_resident(tv, core::mem::size_of::<LinuxTimeval>()) {
            return Err(SysError::EFAULT);
        }
        let requested = linux_read_user_timeval(tv)?;
        if requested.tv_sec < 0 || !(0..1_000_000).contains(&requested.tv_usec) {
            return Err(SysError::EINVAL);
        }
        Some(requested)
    } else {
        None
    };
    if tz != 0 {
        if !linux_copy_range_is_resident(tz, 8) {
            return Err(SysError::EFAULT);
        }
        let mut zone = [0u8; 8];
        linux_copy_from_user(tz, &mut zone)?;
    }
    if !linux_current_can_set_system_time() {
        return Err(SysError::EPERM);
    }
    if let Some(requested) = requested {
        let nanos = (requested.tv_usec as u64).saturating_mul(1_000);
        let offset = syscall_logic::linux_realtime_offset_for_set(
            monotonic_nanos(),
            requested.tv_sec,
            nanos as i64,
        )
        .ok_or(SysError::EOVERFLOW)?;
        apply_linux_realtime_offset(offset);
    }
    Ok(0)
}

pub fn sys_adjtimex(tx: usize) -> SysResult {
    sys_adjtimex_common(CLOCK_REALTIME, tx)
}

pub fn sys_clock_adjtime(clock_id: usize, tx: usize) -> SysResult {
    sys_adjtimex_common(clock_id, tx)
}

pub fn sys_clock_nanosleep(clockid: usize, flags: usize, req: usize, rem: usize) -> SysResult {
    if !syscall_logic::linux_clock_id_supported(clockid)
        || !syscall_logic::linux_clock_nanosleep_flags_valid(flags, LINUX_TIMER_ABSTIME)
    {
        return Err(SysError::EINVAL);
    }
    let requested = linux_read_user_timespec(req)?;
    let absolute = flags & LINUX_TIMER_ABSTIME != 0;
    let now = crate::kernel_lowlevel::timer::get_tick_count();
    let requested_nanoseconds =
        linux_task::linux_sleep_timespec_nanoseconds(requested.tv_sec, requested.tv_nsec)
            .ok_or(SysError::EINVAL)?;
    if !absolute && requested_nanoseconds != 0 {
        let start_nanoseconds = monotonic_nanos();
        let deadline = start_nanoseconds
            .checked_add(requested_nanoseconds)
            .ok_or(SysError::EOVERFLOW)?;
        if requested_nanoseconds <= LINUX_HIGH_RES_RELATIVE_SLEEP_MAX_NANOS {
            return linux_high_resolution_relative_sleep_until(deadline, rem);
        }
        if syscall_logic::linux_hybrid_sleep_uses_precision_tail(requested_nanoseconds)
            && requested_nanoseconds <= LINUX_HYBRID_RELATIVE_SLEEP_MAX_NANOS
        {
            return linux_hybrid_relative_sleep_until(deadline, requested_nanoseconds, rem);
        }
    }
    let deadline = if absolute {
        if clockid == CLOCK_REALTIME || clockid == CLOCK_REALTIME_COARSE {
            linux_task::linux_sleep_realtime_deadline_ticks(
                requested_nanoseconds,
                LINUX_REALTIME_OFFSET_NANOS.load(Ordering::SeqCst),
                LINUX_SIGNAL_TICK_NANOS,
            )
        } else {
            linux_task::linux_sleep_absolute_deadline_ticks(
                requested.tv_sec,
                requested.tv_nsec,
                LINUX_SIGNAL_TICK_NANOS,
            )
        }
    } else {
        linux_task::linux_sleep_relative_deadline_ticks(
            now,
            requested.tv_sec,
            requested.tv_nsec,
            LINUX_SIGNAL_TICK_NANOS,
        )
    }
    .ok_or(SysError::EINVAL)?;
    let wait = if absolute {
        if clockid == CLOCK_REALTIME || clockid == CLOCK_REALTIME_COARSE {
            LinuxSleepWait::absolute_realtime_waiting(deadline, requested_nanoseconds)
        } else {
            LinuxSleepWait::waiting(deadline)
        }
    } else {
        LinuxSleepWait::relative_waiting(deadline, now, requested_nanoseconds)
    };
    linux_sleep_until(wait, rem)
}

pub fn sys_block_in_kernel() -> SysResult {
    Ok(0)
}

pub fn sys_futex(
    uaddr: usize,
    op: u32,
    val: u32,
    val2: usize,
    uaddr2: usize,
    val3: u32,
) -> SysResult {
    linux_futex::sys_futex(uaddr, op, val, val2, uaddr2, val3)
}

fn zircon_read_iovec(vector: usize, index: usize) -> ZxResult<ZirconIovec> {
    let offset = index
        .checked_mul(core::mem::size_of::<ZirconIovec>())
        .ok_or(ZxError::ErrInvalidArgs)?;
    let address = vector.checked_add(offset).ok_or(ZxError::ErrInvalidArgs)?;
    zx_read_pod(address)
}

fn zircon_read_iovecs(vector: usize, vector_size: usize) -> ZxResult<Vec<ZirconIovec>> {
    if vector_size == 0 {
        return Ok(Vec::new());
    }
    if vector_size > ZIRCON_MAX_IOV {
        return Err(ZxError::ErrInvalidArgs);
    }
    let byte_len = vector_size
        .checked_mul(core::mem::size_of::<ZirconIovec>())
        .ok_or(ZxError::ErrInvalidArgs)?;
    if !syscall_logic::user_buffer_valid(vector, byte_len) {
        return Err(ZxError::ErrInvalidArgs);
    }
    let mut iovecs = Vec::new();
    iovecs
        .try_reserve_exact(vector_size)
        .map_err(|_| ZxError::ErrNoMemory)?;
    for index in 0..vector_size {
        let iov = zircon_read_iovec(vector, index)?;
        if iov.len != 0 && (iov.base == 0 || iov.base.checked_add(iov.len).is_none()) {
            return Err(ZxError::ErrInvalidArgs);
        }
        iovecs.push(iov);
    }
    Ok(iovecs)
}

fn zircon_iov_write_compat(handle: u32, vector: usize, vector_size: usize) -> ZxResult<usize> {
    let iovecs = zircon_read_iovecs(vector, vector_size)?;
    let mut staging = [0u8; ZIRCON_IO_STAGING_BYTES];
    let mut total = 0usize;
    for iov in iovecs {
        let mut offset = 0usize;
        while offset < iov.len {
            let chunk = core::cmp::min(staging.len(), iov.len - offset);
            let source = iov
                .base
                .checked_add(offset)
                .ok_or(ZxError::ErrInvalidArgs)?;
            linux_copy_from_user(source, &mut staging[..chunk]).map_err(zx_from_sys)?;
            let written = {
                let write_result =
                    compat::table().write_bytes(HandleValue(handle), &staging[..chunk]);
                match write_result {
                    Ok(written) => written,
                    Err(_) if total != 0 => return Ok(total),
                    Err(error) => return Err(error),
                }
            };
            total = total.saturating_add(written);
            offset += written;
            if written < chunk {
                return Ok(total);
            }
        }
    }
    Ok(total)
}

fn zircon_iov_read_compat(handle: u32, vector: usize, vector_size: usize) -> ZxResult<usize> {
    let iovecs = zircon_read_iovecs(vector, vector_size)?;
    let mut staging = [0u8; ZIRCON_IO_STAGING_BYTES];
    let mut total = 0usize;
    for iov in iovecs {
        let mut offset = 0usize;
        while offset < iov.len {
            let chunk = core::cmp::min(staging.len(), iov.len - offset);
            let read_result = compat::table().read_bytes(HandleValue(handle), &mut staging[..chunk]);
            match read_result {
                Ok(read) => {
                    let destination = iov
                        .base
                        .checked_add(offset)
                        .ok_or(ZxError::ErrInvalidArgs)?;
                    linux_copy_to_user(destination, &staging[..read]).map_err(zx_from_sys)?;
                    total = total.saturating_add(read);
                    offset += read;
                    if read < chunk {
                        return Ok(total);
                    }
                }
                Err(ZxError::ErrShouldWait) if total != 0 => return Ok(total),
                Err(err) => return Err(err),
            }
        }
    }
    Ok(total)
}

// ============================================================================
// Zircon VMO Syscalls
// ============================================================================

fn vmo_create_size(size: u64) -> ZxResult<usize> {
    let size = usize::try_from(size).map_err(|_| ZxError::ErrOutOfRange)?;
    let page_count = pages(size);
    page_count
        .checked_mul(crate::kernel_lowlevel::memory::PAGE_SIZE)
        .filter(|bytes| *bytes <= crate::kernel_objects::vmo::ZX_VMO_MAX_SIZE)
        .ok_or(ZxError::ErrOutOfRange)
}

fn vmo_account_create(size: usize) -> ZxResult<(usize, usize)> {
    if size == 0 {
        return Ok((0, 0));
    }
    if !crate::kernel_lowlevel::kernel_budget::heap_room_for(size) {
        return Err(ZxError::ErrNoMemory);
    }
    let pid = linux_process::current_pid().unwrap_or(0);
    if pid == 0 {
        if crate::syscall::uaccess::el0_syscall_active() {
            return Err(ZxError::ErrNoMemory);
        }
        return Ok((0, 0));
    }
    if !crate::kernel_lowlevel::kernel_budget::try_account_process(pid, size) {
        return Err(ZxError::ErrNoMemory);
    }
    Ok((pid, size))
}

fn vmo_publish(mut vmo: Vmo, accounted_pid: usize, accounted_bytes: usize) -> ZxResult<u32> {
    let state = memory_state();
    if state.vmos.try_reserve(1).is_err() {
        if accounted_bytes != 0 && accounted_pid != 0 {
            crate::kernel_lowlevel::kernel_budget::forget_process(accounted_pid, accounted_bytes);
        }
        return Err(ZxError::ErrNoMemory);
    }
    let handle = state.alloc_object_handle(ObjectType::Vmo);
    if handle == 0 {
        if accounted_bytes != 0 && accounted_pid != 0 {
            crate::kernel_lowlevel::kernel_budget::forget_process(accounted_pid, accounted_bytes);
        }
        return Err(ZxError::ErrNoMemory);
    }
    let object = state
        .handle_record(handle)
        .map(|record| record.object_handle)
        .unwrap_or(handle);
    vmo.handle = HandleValue(object);
    state.vmos.push(VmoRecord {
        handle: object,
        vmo,
        accounted_pid,
        accounted_bytes,
    });
    Ok(handle)
}

/// Zircon sys_vmo_create implementation
pub fn sys_vmo_create(size: u64, options: u32, out_handle: &mut u32) -> ZxResult {
    info!("vmo.create: size={:#x?}, options={:#x?}", size, options);

    // Options flags:
    // bit 0: resizable
    // bit 1: physical (if set, creates physical VMO)
    // bit 2: contiguous (if set, creates contiguous VMO)

    let resizable = options & 1 != 0;
    let is_physical = options & 2 != 0;
    let is_contiguous = options & 4 != 0;

    if is_physical && is_contiguous {
        return Err(ZxError::ErrInvalidArgs);
    }

    if resizable && (is_physical || is_contiguous) {
        return Err(ZxError::ErrInvalidArgs);
    }

    let size = vmo_create_size(size)?;
    let page_count = pages(size);
    let accounted = vmo_account_create(size)?;
    let vmo = if is_physical {
        let mut vmo = match Vmo::new_contiguous(size) {
            Some(vmo) => vmo,
            None => {
                if accounted.1 != 0 {
                    crate::kernel_lowlevel::kernel_budget::forget_process(accounted.0, accounted.1);
                }
                return Err(ZxError::ErrNoMemory);
            }
        };
        vmo.vmo_type = VmoType::Physical;
        vmo
    } else if is_contiguous {
        match Vmo::new_contiguous(size) {
            Some(vmo) => vmo,
            None => {
                if accounted.1 != 0 {
                    crate::kernel_lowlevel::kernel_budget::forget_process(accounted.0, accounted.1);
                }
                return Err(ZxError::ErrNoMemory);
            }
        }
    } else {
        match Vmo::new_paged_with_resizable(resizable, page_count) {
            Some(vmo) => vmo,
            None => {
                if accounted.1 != 0 {
                    crate::kernel_lowlevel::kernel_budget::forget_process(accounted.0, accounted.1);
                }
                return Err(ZxError::ErrNoMemory);
            }
        }
    };

    *out_handle = vmo_publish(vmo, accounted.0, accounted.1)?;
    Ok(())
}

pub fn sys_vmo_create_sparse(size: usize, out_handle: &mut u32) -> ZxResult {
    if size == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    let size = vmo_create_size(size as u64)?;
    let accounted = vmo_account_create(size)?;
    let vmo = match Vmo::new_sparse(size) {
        Some(vmo) => vmo,
        None => {
            if accounted.1 != 0 {
                crate::kernel_lowlevel::kernel_budget::forget_process(accounted.0, accounted.1);
            }
            return Err(ZxError::ErrNoMemory);
        }
    };
    *out_handle = vmo_publish(vmo, accounted.0, accounted.1)?;
    Ok(())
}

/// Zircon sys_vmo_read implementation
pub fn sys_vmo_read(handle: u32, buf: &mut [u8], offset: u64) -> ZxResult<usize> {
    info!("vmo.read: handle={:#x?}, offset={:#x?}", handle, offset);

    let state = memory_state();
    let _ = state.require_process_object(handle, ObjectType::Vmo, Rights::Read as u32)?;
    let vmo = state.get_vmo(handle).ok_or(ZxError::ErrBadHandle)?;
    vmo.read(offset as usize, buf)?;
    Ok(buf.len())
}

/// Zircon sys_vmo_write implementation
pub fn sys_vmo_write(handle: u32, buf: &[u8], offset: u64) -> ZxResult<usize> {
    info!("vmo.write: handle={:#x?}, offset={:#x?}", handle, offset);

    let state = memory_state();
    let _ = state.require_process_object(handle, ObjectType::Vmo, Rights::Write as u32)?;
    let vmo = state.get_vmo_mut(handle).ok_or(ZxError::ErrBadHandle)?;
    vmo.write(offset as usize, buf)?;
    Ok(buf.len())
}

/// Zircon sys_vmo_get_size implementation
pub fn sys_vmo_get_size(handle: u32, out_size: &mut usize) -> ZxResult {
    info!("vmo.get_size: handle={:?}", handle);

    let state = memory_state();
    if !state.handle_has_rights(handle, Rights::GetProperty as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let vmo = state.get_vmo(handle).ok_or(ZxError::ErrNotFound)?;
    *out_size = vmo.len();
    Ok(())
}

/// Zircon sys_vmo_set_size implementation
pub fn sys_vmo_set_size(handle: u32, size: usize) -> ZxResult {
    info!("vmo.set_size: handle={:#x}, size={:#x}", handle, size);

    let size = vmo_create_size(size as u64)?;
    let state = memory_state();
    if !state.handle_has_rights(handle, Rights::Resize as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let object = state
        .resolve_handle(handle, ObjectType::Vmo)
        .ok_or(ZxError::ErrNotFound)?;
    let index = state
        .vmos
        .iter()
        .position(|record| record.handle == object)
        .ok_or(ZxError::ErrNotFound)?;
    let current = state.vmos[index].vmo.len();
    if size > current {
        let extra = size - current;
        let pid = state.vmos[index].accounted_pid;
        if pid != 0
            && extra != 0
            && !crate::kernel_lowlevel::kernel_budget::try_account_process(pid, extra)
        {
            return Err(ZxError::ErrNoMemory);
        }
        if let Err(error) = state.vmos[index].vmo.set_len(size) {
            if pid != 0 && extra != 0 {
                crate::kernel_lowlevel::kernel_budget::forget_process(pid, extra);
            }
            return Err(error);
        }
        if pid != 0 {
            state.vmos[index].accounted_bytes =
                state.vmos[index].accounted_bytes.saturating_add(extra);
        }
        return Ok(());
    }
    if size < current {
        let released = current - size;
        state.vmos[index].vmo.set_len(size)?;
        let pid = state.vmos[index].accounted_pid;
        if pid != 0 && released != 0 {
            crate::kernel_lowlevel::kernel_budget::forget_process(pid, released);
            state.vmos[index].accounted_bytes =
                state.vmos[index].accounted_bytes.saturating_sub(released);
        }
        return Ok(());
    }
    Ok(())
}

/// Zircon sys_vmo_op_range implementation
pub fn sys_vmo_op_range(handle: u32, op: u32, offset: usize, len: usize) -> ZxResult<usize> {
    info!(
        "vmo.op_range: handle={:#x}, op={:#X}, offset={:#x}, len={:#x}",
        handle, op, offset, len
    );

    let op = VmoOpType::try_from(op).or(Err(ZxError::ErrInvalidArgs))?;
    let state = memory_state();
    let required_right = match op {
        VmoOpType::Commit
        | VmoOpType::Decommit
        | VmoOpType::Zero
        | VmoOpType::Lock
        | VmoOpType::Unlock => Rights::Write as u32,
        VmoOpType::CacheSync
        | VmoOpType::CacheInvalidate
        | VmoOpType::CacheClean
        | VmoOpType::CacheCleanInvalidate => Rights::Read as u32,
    };
    if !state.handle_has_rights(handle, required_right) {
        return Err(ZxError::ErrAccessDenied);
    }
    let vmo = state.get_vmo_mut(handle).ok_or(ZxError::ErrNotFound)?;

    if checked_end(offset, len)
        .filter(|end| *end <= vmo.len())
        .is_none()
    {
        return Err(ZxError::ErrOutOfRange);
    }

    match op {
        VmoOpType::Commit => {
            if !page_aligned(offset) || !page_aligned(len) {
                return Err(ZxError::ErrInvalidArgs);
            }
            vmo.commit(offset, len)?;
            Ok(0)
        }
        VmoOpType::Decommit => {
            if !page_aligned(offset) || !page_aligned(len) {
                return Err(ZxError::ErrInvalidArgs);
            }
            vmo.decommit(offset, len)?;
            Ok(0)
        }
        VmoOpType::Zero => {
            vmo.zero(offset, len)?;
            Ok(0)
        }
        VmoOpType::Lock
        | VmoOpType::Unlock
        | VmoOpType::CacheSync
        | VmoOpType::CacheInvalidate
        | VmoOpType::CacheClean
        | VmoOpType::CacheCleanInvalidate => Ok(0),
    }
}

/// Zircon sys_vmo_create_child implementation.
pub fn sys_vmo_create_child(
    handle: u32,
    options: u32,
    offset: usize,
    size: usize,
    out_handle: &mut u32,
) -> ZxResult {
    info!(
        "vmo.create_child: handle={:#x}, options={:#x}, offset={:#x}, size={:#x}",
        handle, options, offset, size
    );

    let flags = VmoCloneFlags::from_bits(options).ok_or(ZxError::ErrInvalidArgs)?;
    let resizable = flags.contains(VmoCloneFlags::RESIZABLE);
    let is_slice = flags.contains(VmoCloneFlags::SLICE);

    let size = vmo_create_size(size as u64)?;
    let accounted = vmo_account_create(size)?;
    let child = {
        let state = memory_state();
        if !state.handle_has_rights(handle, Rights::Duplicate as u32 | Rights::Read as u32) {
            if accounted.1 != 0 {
                crate::kernel_lowlevel::kernel_budget::forget_process(accounted.0, accounted.1);
            }
            return Err(ZxError::ErrAccessDenied);
        }
        let parent = match state.get_vmo(handle) {
            Some(parent) => parent,
            None => {
                if accounted.1 != 0 {
                    crate::kernel_lowlevel::kernel_budget::forget_process(accounted.0, accounted.1);
                }
                return Err(ZxError::ErrNotFound);
            }
        };
        if checked_end(offset, size)
            .filter(|end| *end <= parent.len())
            .is_none()
        {
            if accounted.1 != 0 {
                crate::kernel_lowlevel::kernel_budget::forget_process(accounted.0, accounted.1);
            }
            return Err(ZxError::ErrOutOfRange);
        }

        let child = if is_slice {
            parent.create_slice(offset, size)
        } else {
            parent.create_child(resizable, offset, size)
        };
        match child {
            Ok(child) => child,
            Err(error) => {
                if accounted.1 != 0 {
                    crate::kernel_lowlevel::kernel_budget::forget_process(accounted.0, accounted.1);
                }
                return Err(error);
            }
        }
    };
    *out_handle = vmo_publish(child, accounted.0, accounted.1)?;
    Ok(())
}

/// Zircon sys_vmo_create_physical implementation.
///
/// Kernel/fuzz dispatch may name a page-aligned physical range. EL0 still
/// needs a live resource handle; an unprivileged caller is denied.
/// Reject physical-VMO source ranges that overflow, overlap DRAM, or hit
/// kernel-owned MMIO (GIC, virtio). A missing `memory_reg()` fails closed.
/// A Resource handle must be MMIO (or ROOT) and its recorded range must
/// cover the request, like Zircon. See sys_vmo_create_physical (SMROS-SEC A2).
const ZX_RSRC_KIND_MMIO: u32 = 0;
const ZX_RSRC_KIND_ROOT: u32 = 3;
const ZX_RSRC_KIND_COUNT: u32 = 6;
const ZX_RSRC_KIND_MASK: u32 = 0xFFFF;

fn physical_vmo_range_allowed(paddr: u64, size: usize) -> ZxResult {
    let start = paddr as usize;
    let _end = start.checked_add(size).ok_or(ZxError::ErrOutOfRange)?;
    if crate::kernel_lowlevel::drivers::memory_reg().is_none() {
        return Err(ZxError::ErrAccessDenied);
    }
    if Vmo::physical_range_allowed(paddr, size) {
        Ok(())
    } else {
        Err(ZxError::ErrAccessDenied)
    }
}

fn physical_resource_authorizes(resource: u32, paddr: u64, size: usize) -> ZxResult {
    let handle = HandleValue(resource);
    let kind = compat::table()
        .options(handle)
        .unwrap_or(0)
        & ZX_RSRC_KIND_MASK;
    if kind == ZX_RSRC_KIND_ROOT {
        return Ok(());
    }
    if kind != ZX_RSRC_KIND_MMIO {
        return Err(ZxError::ErrAccessDenied);
    }
    let base = compat::table().property(handle).unwrap_or(0) as usize;
    let span = compat::table().state_value(handle).unwrap_or(0) as usize;
    if crate::kernel_objects::object_logic::range_within(paddr as usize, size, base, span) {
        Ok(())
    } else {
        Err(ZxError::ErrAccessDenied)
    }
}

pub fn sys_vmo_create_physical(
    resource: u32,
    paddr: u64,
    size: usize,
    out_handle: &mut u32,
) -> ZxResult {
    if size == 0 || !page_aligned(paddr as usize) || !page_aligned(size) {
        return Err(ZxError::ErrInvalidArgs);
    }
    // SMROS-SEC H1: resource 0 is ZX_HANDLE_INVALID. It is not a root key
    // and must not skip the type, whitelist, or range checks below.
    if crate::syscall::uaccess::el0_syscall_active() {
        let _ = memory_state().require_process_object(resource, ObjectType::Resource, 0)?;
        return Err(ZxError::ErrAccessDenied);
    }
    match handle_known_type(resource) {
        Some(ObjectType::Resource) => {}
        Some(_) => return Err(ZxError::ErrWrongType),
        None => return Err(ZxError::ErrBadHandle),
    }
    let size = vmo_create_size(size as u64)?;
    physical_vmo_range_allowed(paddr, size)?;
    physical_resource_authorizes(resource, paddr, size)?;
    if !Vmo::physical_range_allowed(paddr, size) {
        return Err(ZxError::ErrAccessDenied);
    }
    let accounted = vmo_account_create(size)?;
    let vmo = match Vmo::new_physical(paddr, size) {
        Some(vmo) => vmo,
        None => {
            if accounted.1 != 0 {
                crate::kernel_lowlevel::kernel_budget::forget_process(accounted.0, accounted.1);
            }
            return Err(ZxError::ErrNoMemory);
        }
    };
    *out_handle = vmo_publish(vmo, accounted.0, accounted.1)?;
    Ok(())
}

/// Zircon sys_vmo_create_contiguous implementation.
pub fn sys_vmo_create_contiguous(
    _bti: u32,
    size: usize,
    _alignment_log2: u32,
    out_handle: &mut u32,
) -> ZxResult {
    info!("vmo.create_contiguous: size={:#x}", size);

    if size == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }

    let size = vmo_create_size(size as u64)?;
    let accounted = vmo_account_create(size)?;
    let vmo = match Vmo::new_contiguous(size) {
        Some(vmo) => vmo,
        None => {
            if accounted.1 != 0 {
                crate::kernel_lowlevel::kernel_budget::forget_process(accounted.0, accounted.1);
            }
            return Err(ZxError::ErrNoMemory);
        }
    };
    *out_handle = vmo_publish(vmo, accounted.0, accounted.1)?;
    Ok(())
}

/// Zircon sys_vmo_replace_as_executable implementation.
pub fn sys_vmo_replace_as_executable(handle: u32, _vmex: u32, out_handle: &mut u32) -> ZxResult {
    info!("vmo.replace_as_executable: handle={:#x}", handle);

    let state = memory_state();
    if state.get_vmo(handle).is_none() {
        return Err(ZxError::ErrNotFound);
    }

    let source_rights = state.handle_rights(handle).ok_or(ZxError::ErrNotFound)?;
    let executable_rights = source_rights | Rights::Execute as u32;
    if !crate::kernel_objects::rights_are_valid(executable_rights) {
        return Err(ZxError::ErrInvalidArgs);
    }
    let object_handle = state
        .resolve_handle(handle, ObjectType::Vmo)
        .ok_or(ZxError::ErrNotFound)?;
    let executable_handle = state.alloc_handle();
    let koid = state
        .handle_record(handle)
        .map(|record| record.koid)
        .unwrap_or(object_handle as u64);
    if !state.register_handle(
        executable_handle,
        object_handle,
        koid,
        ObjectType::Vmo,
        executable_rights,
    ) {
        return Err(ZxError::ErrNoMemory);
    }
    if !state.release_handle(handle) {
        let _ = state.release_handle(executable_handle);
        return Err(ZxError::ErrNotFound);
    }
    *out_handle = executable_handle;
    Ok(())
}

/// Zircon sys_vmo_set_cache_policy implementation.
pub fn sys_vmo_set_cache_policy(handle: u32, policy: u32) -> ZxResult {
    let policy = match policy {
        0 => CachePolicy::Cached,
        1 => CachePolicy::Uncached,
        2 => CachePolicy::UncachedDevice,
        3 => CachePolicy::WriteCombining,
        _ => return Err(ZxError::ErrInvalidArgs),
    };

    let state = memory_state();
    if !state.handle_has_rights(handle, Rights::SetProperty as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let vmo = state.get_vmo_mut(handle).ok_or(ZxError::ErrNotFound)?;
    vmo.set_cache_policy(policy)
}

/// Zircon compatibility alias used by the sample syscall crate.
pub fn sys_vmo_cache_policy(handle: u32, policy: u32) -> ZxResult {
    sys_vmo_set_cache_policy(handle, policy)
}

// ============================================================================
// Zircon VMAR Syscalls
// ============================================================================

/// Zircon sys_vmar_map implementation
#[allow(clippy::too_many_arguments)]
pub fn sys_vmar_map(
    vmar_handle: u32,
    options: u32,
    vmar_offset: usize,
    vmo_handle: u32,
    vmo_offset: usize,
    len: usize,
    out_addr: &mut usize,
) -> ZxResult {
    info!(
        "vmar.map: vmar={:#x}, offset={:#x}, vmo={:#x}, len={:#x}",
        vmar_handle, vmar_offset, vmo_handle, len
    );

    let options = VmOptions::from_bits(options).ok_or(ZxError::ErrInvalidArgs)?;

    let len = roundup_pages(len);
    if len == 0 || !page_aligned(vmo_offset) {
        return Err(ZxError::ErrInvalidArgs);
    }

    let vmo_len = {
        let state = memory_state();
        let mut vmo_required_rights = Rights::Map as u32;
        if options.contains(VmOptions::PERM_READ) {
            vmo_required_rights |= Rights::Read as u32;
        }
        if options.contains(VmOptions::PERM_WRITE) {
            vmo_required_rights |= Rights::Write as u32;
        }
        if options.contains(VmOptions::PERM_EXECUTE) {
            vmo_required_rights |= Rights::Execute as u32;
        }
        if !state.handle_has_rights(vmar_handle, Rights::Map as u32)
            || !state.handle_has_rights(vmo_handle, vmo_required_rights)
        {
            return Err(ZxError::ErrAccessDenied);
        }
        let vmo = state.get_vmo(vmo_handle).ok_or(ZxError::ErrNotFound)?;
        vmo.len()
    };

    if checked_end(vmo_offset, len)
        .filter(|end| *end <= vmo_len)
        .is_none()
    {
        return Err(ZxError::ErrOutOfRange);
    }

    let overwrite = options.contains(VmOptions::SPECIFIC_OVERWRITE);
    let specific = options.contains(VmOptions::SPECIFIC) || overwrite;
    let requested_offset = if specific { Some(vmar_offset) } else { None };
    let flags = mmu_flags_from_vm_options(options);
    let state = memory_state();
    if !state.handle_has_rights(vmar_handle, Rights::OpChildren as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let vmar = state
        .get_vmar_mut(vmar_handle)
        .ok_or(ZxError::ErrNotFound)?;
    *out_addr = vmar.map_ext(
        requested_offset,
        HandleValue(vmo_handle),
        vmo_offset,
        len,
        flags,
        flags,
        overwrite,
        options.contains(VmOptions::MAP_RANGE),
    )?;
    Ok(())
}

/// Zircon sys_vmar_unmap implementation
pub fn sys_vmar_unmap(vmar_handle: u32, addr: usize, len: usize) -> ZxResult {
    info!(
        "vmar.unmap: vmar={:#x}, addr={:#x}, len={:#x}",
        vmar_handle, addr, len
    );

    if !page_aligned(addr) || len == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }

    let state = memory_state();
    if !state.handle_has_rights(vmar_handle, Rights::OpChildren as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let vmar = state
        .get_vmar_mut(vmar_handle)
        .ok_or(ZxError::ErrNotFound)?;
    vmar.unmap(addr, roundup_pages(len))
}

/// Zircon sys_vmar_protect implementation
pub fn sys_vmar_protect(vmar_handle: u32, options: u32, addr: u64, len: u64) -> ZxResult {
    let raw_options = options;
    let options = VmOptions::from_bits(options).ok_or(ZxError::ErrInvalidArgs)?;

    info!(
        "vmar.protect: vmar={:#x}, options={:#x}, addr={:#x}, len={:#x}",
        vmar_handle, raw_options, addr, len
    );

    if !page_aligned(addr as usize) || len == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }

    let state = memory_state();
    if !state.handle_has_rights(vmar_handle, Rights::Map as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let vmar = state
        .get_vmar_mut(vmar_handle)
        .ok_or(ZxError::ErrNotFound)?;
    vmar.protect(
        addr as usize,
        roundup_pages(len as usize),
        mmu_flags_from_vm_options(options),
    )
}

/// Zircon sys_vmar_allocate implementation
pub fn sys_vmar_allocate(
    parent_vmar: u32,
    options: u32,
    offset: u64,
    size: u64,
    out_child_vmar: &mut u32,
    out_child_addr: &mut usize,
) -> ZxResult {
    let flags = VmarFlags::from_bits(options).ok_or(ZxError::ErrInvalidArgs)?;

    info!(
        "vmar.allocate: parent={:#x?}, options={:#x?}, offset={:#x?}, size={:#x?}",
        parent_vmar, options, offset, size,
    );

    let size = roundup_pages(size as usize);
    if size == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }

    let requested_offset = if flags.contains(VmarFlags::SPECIFIC) || offset != 0 {
        Some(offset as usize)
    } else {
        None
    };

    let (child_handle, child_addr) = {
        let state = memory_state();
        if !state.handle_has_rights(parent_vmar, Rights::OpChildren as u32) {
            return Err(ZxError::ErrAccessDenied);
        }
        let child_handle = state.alloc_object_handle(ObjectType::Vmar);
        let parent = state
            .get_vmar_mut(parent_vmar)
            .ok_or(ZxError::ErrNotFound)?;
        let child_addr = parent.allocate(requested_offset, size, flags, PAGE_SIZE)?;
        parent.mappings.push(VmarMapping {
            vaddr: child_addr,
            size,
            vmo_handle: HandleValue(child_handle),
            vmo_offset: 0,
            mmu_flags: MmuFlags::empty(),
            valid: true,
        });
        parent.children.push(child_handle as usize);
        (child_handle, child_addr)
    };

    let mut child_vmar = Vmar::new(child_addr, size);
    child_vmar.handle = HandleValue(child_handle);
    child_vmar.parent_idx = Some(parent_vmar as usize);

    let state = memory_state();
    state.vmars.push(VmarRecord {
        handle: child_handle,
        vmar: child_vmar,
    });

    *out_child_vmar = child_handle;
    *out_child_addr = child_addr;
    Ok(())
}

/// Zircon sys_vmar_destroy implementation
pub fn sys_vmar_destroy(vmar_handle: u32) -> ZxResult {
    info!("vmar.destroy: handle={:#x?}", vmar_handle);

    let state = memory_state();
    if !state.handle_has_rights(vmar_handle, Rights::OpChildren as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    if state.remove_vmar(vmar_handle) {
        Ok(())
    } else {
        Err(ZxError::ErrNotFound)
    }
}

/// Zircon sys_vmar_unmap_handle_close_thread_exit implementation
///
/// This is a special Zircon syscall that unmaps a region and handles
/// closing threads that are exiting. It's used when a thread is exiting
/// and needs to clean up its stack mapping.
///
/// # Arguments
/// * `vmar_handle` - VMAR handle
/// * `addr` - Address to unmap
/// * `len` - Length of region to unmap
///
/// # Returns
/// * On success: Ok(())
/// * On error: ZxError
pub fn sys_vmar_unmap_handle_close_thread_exit(
    vmar_handle: u32,
    addr: usize,
    len: usize,
) -> ZxResult {
    info!(
        "vmar.unmap_handle_close_thread_exit: vmar={:#x}, addr={:#x}, len={:#x}",
        vmar_handle, addr, len
    );

    if addr == 0 || len == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }

    if !page_aligned(addr) {
        return Err(ZxError::ErrInvalidArgs);
    }

    let state = memory_state();
    if !state.handle_has_rights(vmar_handle, Rights::OpChildren as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let vmar = state
        .get_vmar_mut(vmar_handle)
        .ok_or(ZxError::ErrNotFound)?;
    vmar.unmap_handle_close_thread_exit(addr, roundup_pages(len))
}

// ============================================================================
// Linux Process/Task Syscalls
// ============================================================================

/// Linux sys_fork implementation
pub fn sys_fork() -> SysResult {
    info!("fork");
    let result = sys_fork_with_namespace_flags(0, LINUX_SIGCHLD);
    crate::kobj_debug!(
        "posix-fork",
        "return parent={} result={:?}",
        linux_process::current_pid().unwrap_or(0),
        result
    );
    result
}

fn sys_fork_with_namespace_flags(namespace_flags: usize, child_exit_signal: usize) -> SysResult {
    sys_fork_with_child_tid(namespace_flags, child_exit_signal, None, 0)
}

fn sys_fork_with_child_tid(
    namespace_flags: usize,
    child_exit_signal: usize,
    set_child_tid: Option<usize>,
    clear_child_tid: usize,
) -> SysResult {
    #[cfg(target_arch = "x86_64")]
    {
        let _ = (
            namespace_flags,
            child_exit_signal,
            set_child_tid,
            clear_child_tid,
        );
        Err(SysError::ENOSYS)
    }
    #[cfg(target_arch = "aarch64")]
    {
        let context = linux_syscall_context::current().ok_or(SysError::EINVAL)?;
        let parent_pid = linux_process::current_pid()?;
        let child_pid = linux_process::run_fork_transaction(
            context,
            namespace_flags,
            child_exit_signal,
            set_child_tid,
            clear_child_tid,
        );
        let child_pid = child_pid?;
        debug_assert_ne!(child_pid, parent_pid);
        Ok(child_pid)
    }
    #[cfg(target_arch = "riscv64")]
    {
        let context = super::linux_riscv_syscall_context::current_riscv_syscall_context()
            .ok_or(SysError::EINVAL)?;
        let parent_pid = linux_process::current_pid()?;
        let child_pid = linux_process::run_riscv_fork_transaction(
            context,
            namespace_flags,
            child_exit_signal,
            set_child_tid,
            clear_child_tid,
        )?;
        crate::kobj_debug!(
            "posix-fork",
            "riscv syscall return parent={} child={}",
            parent_pid,
            child_pid
        );
        debug_assert_ne!(child_pid, parent_pid);
        Ok(child_pid)
    }
}

/// Linux sys_vfork implementation
pub fn sys_vfork() -> SysResult {
    info!("vfork");
    sys_fork()
}

/// Linux sys_clone implementation
pub fn sys_clone(
    flags: usize,
    newsp: usize,
    parent_tid: usize,
    newtls: usize,
    child_tid: usize,
) -> SysResult {
    info!("clone: flags={:#x}, newsp={:#x}", flags, newsp);
    #[cfg(target_arch = "riscv64")]
    crate::kobj_debug!(
        "posix-clone",
        "sys_clone flags={:#x} newsp={:#x} parent_tid={:#x} tls={:#x} child_tid={:#x} current={} pid={}",
        flags,
        newsp,
        parent_tid,
        newtls,
        child_tid,
        scheduler::scheduler().current().0,
        linux_process::current_pid().unwrap_or(0)
    );
    if flags & CLONE_THREAD == 0 {
        if flags & (CLONE_VM | CLONE_FILES | CLONE_SIGHAND) != 0 {
            return Err(SysError::ENOSYS);
        }
        if !syscall_logic::linux_signal_valid(flags & 0xff, LINUX_MAX_SIGNAL) {
            return Err(SysError::EINVAL);
        }
        let allowed =
            0xff | LINUX_CONTAINER_NAMESPACE_FLAGS | (CLONE_CHILD_SETTID | CLONE_CHILD_CLEARTID);
        if flags & !allowed != 0 {
            return Err(SysError::EINVAL);
        }
        let set_child_tid = flags & CLONE_CHILD_SETTID != 0;
        let clear_child_tid = flags & CLONE_CHILD_CLEARTID != 0;
        #[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
        if (set_child_tid || clear_child_tid) && !linux_clone_tid_destination_valid(child_tid) {
            return Err(SysError::EFAULT);
        }
        let result = sys_fork_with_child_tid(
            flags & LINUX_CONTAINER_NAMESPACE_FLAGS,
            flags & 0xff,
            set_child_tid.then_some(child_tid),
            if clear_child_tid { child_tid } else { 0 },
        );
        crate::kobj_debug!(
            "posix-fork",
            "clone return parent={} flags={:#x} child_tid={:#x} result={:?}",
            linux_process::current_pid().unwrap_or(0),
            flags,
            child_tid,
            result
        );
        return result;
    }

    #[cfg(not(any(target_arch = "aarch64", target_arch = "riscv64")))]
    {
        return Err(SysError::ENOSYS);
    }

    #[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
    {
        #[cfg(target_arch = "aarch64")]
        let context = linux_syscall_context::current().ok_or(SysError::EINVAL)?;
        #[cfg(target_arch = "riscv64")]
        let context = super::linux_riscv_syscall_context::current_riscv_syscall_context()
            .ok_or(SysError::EINVAL)?;
        let request = LinuxCloneRequest::validate(flags, newsp, parent_tid, newtls, child_tid)
            .map_err(|error| match error {
                LinuxCloneValidationError::Flags
                | LinuxCloneValidationError::Stack
                | LinuxCloneValidationError::Tls => SysError::EINVAL,
                LinuxCloneValidationError::ParentTid | LinuxCloneValidationError::ChildTid => {
                    SysError::EFAULT
                }
            })?;
        if !linux_clone_tid_destinations_valid(&request) {
            return Err(SysError::EFAULT);
        }
        let place = crate::kernel_objects::scheduler::el0_place_cpu();
        let scheduler_id = match scheduler::scheduler().create_suspended_thread_on_cpu(
            linux_task::linux_clone_child_entry,
            "linux_thread",
            place,
        ) {
            Some(id) => id,
            None => {
                crate::kobj_debug!(
                    "posix-clone",
                    "scheduler-thread-allocation-failed current={}",
                    scheduler::scheduler().current().0
                );
                return Err(SysError::EAGAIN);
            }
        };
        if let Ok(pid) = linux_process::current_pid() {
            if !crate::kernel_lowlevel::kernel_budget::bind_thread_pid(scheduler_id.0, pid) {
                let _ = scheduler::scheduler().terminate_thread(scheduler_id);
                return Err(SysError::EAGAIN);
            }
        }
        let reservation = match linux_task::reserve_clone(scheduler_id, request, context) {
            Ok(reservation) => reservation,
            Err(error) => {
                let _ = scheduler::scheduler().terminate_thread(scheduler_id);
                return Err(error);
            }
        };
        if let Err(error) = linux_task::copy_clone_tids(reservation) {
            linux_task::rollback_clone(reservation);
            let _ = scheduler::scheduler().terminate_thread(scheduler_id);
            return Err(error);
        }
        if let Err(error) = linux_task::commit_clone(reservation) {
            linux_task::restore_clone_tid_destinations(reservation);
            linux_task::rollback_clone(reservation);
            let _ = scheduler::scheduler().terminate_thread(scheduler_id);
            return Err(error);
        }
        Ok(reservation.tid)
    }
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
fn linux_clone_tid_destinations_valid(request: &LinuxCloneRequest) -> bool {
    request
        .parent_tid
        .into_iter()
        .chain(request.child_tid)
        .all(linux_clone_tid_destination_valid)
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
pub(crate) fn linux_clone_tid_destination_valid(pointer: usize) -> bool {
    pointer & (core::mem::align_of::<u32>() - 1) == 0
        && linux_user_range_writable(pointer, core::mem::size_of::<u32>())
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
fn linux_user_range_writable(address: usize, len: usize) -> bool {
    linux_process_memory::user_range_writable(address, len)
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
pub(crate) fn linux_user_range_readable(address: usize, len: usize) -> bool {
    linux_process_memory::user_range_readable(address, len)
}

/// Linux `clone3` compatibility shim.
///
/// The POSIX runtime only needs the common thread-clone fields. Decode the
/// versioned user structure through the process-memory helpers, then route it
/// through `sys_clone` so flag, stack, TLS, and TID validation stays in one
/// place. Unsupported clone3-only features remain rejected by that validator.
pub fn sys_clone3(args: usize, size: usize) -> SysResult {
    #[cfg(not(any(target_arch = "aarch64", target_arch = "riscv64")))]
    {
        let _ = (args, size);
        return Err(SysError::ENOSYS);
    }

    #[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
    {
        const CLONE_ARGS_MIN_SIZE: usize = 64;
        const CLONE_ARGS_KNOWN_SIZE: usize = 88;
        if args == 0 || size < CLONE_ARGS_MIN_SIZE {
            return Err(SysError::EINVAL);
        }
        let read_size = core::cmp::min(size, CLONE_ARGS_KNOWN_SIZE);
        if !linux_user_range_readable(args, read_size) {
            return Err(SysError::EFAULT);
        }
        let pid = linux_process::current_pid()?;
        let mut bytes = [0u8; CLONE_ARGS_KNOWN_SIZE];
        linux_process_memory::copy_from_process(pid, args, &mut bytes[..read_size])?;
        let field = |offset: usize| -> u64 {
            let mut value = [0u8; core::mem::size_of::<u64>()];
            value.copy_from_slice(&bytes[offset..offset + core::mem::size_of::<u64>()]);
            u64::from_ne_bytes(value)
        };

        let flags = usize::try_from(field(0)).map_err(|_| SysError::EINVAL)?;
        let parent_tid = usize::try_from(field(24)).map_err(|_| SysError::EFAULT)?;
        let child_tid = usize::try_from(field(16)).map_err(|_| SysError::EFAULT)?;
        let exit_signal = usize::try_from(field(32)).map_err(|_| SysError::EINVAL)?;
        if exit_signal & !0xff != 0 {
            return Err(SysError::EINVAL);
        }
        let stack = usize::try_from(field(40)).map_err(|_| SysError::EINVAL)?;
        let stack_size = usize::try_from(field(48)).map_err(|_| SysError::EINVAL)?;
        let newsp = if stack == 0 {
            0
        } else {
            stack.checked_add(stack_size).ok_or(SysError::EINVAL)?
        };
        let newtls = usize::try_from(field(56)).map_err(|_| SysError::EINVAL)?;

        sys_clone(flags | exit_signal, newsp, parent_tid, newtls, child_tid)
    }
}

fn linux_exec_sleep_utility(seconds: u64) -> SysResult {
    let pid = linux_process::current_pid()?;
    prepare_linux_exec_transition(pid);
    if seconds != 0 {
        let seconds = i64::try_from(seconds).map_err(|_| SysError::EOVERFLOW)?;
        let requested_nanoseconds =
            linux_task::linux_sleep_timespec_nanoseconds(seconds, 0).ok_or(SysError::EOVERFLOW)?;
        let now = crate::kernel_lowlevel::timer::get_tick_count();
        let deadline = linux_task::linux_sleep_relative_deadline_ticks(
            now,
            seconds,
            0,
            LINUX_SIGNAL_TICK_NANOS,
        )
        .ok_or(SysError::EOVERFLOW)?;
        linux_sleep_until(
            LinuxSleepWait::relative_waiting(deadline, now, requested_nanoseconds),
            0,
        )?;
    }
    sys_exit_group(0)
}

/// Linux sys_execve implementation
pub fn sys_execve(path: usize, argv: usize, _envp: usize) -> SysResult {
    info!("execve: path={:#x}", path);

    let path = linux_user_cstr(path, LINUX_PATH_MAX_BYTES)?;
    let arg1 = linux_user_argv_string(argv, 1, LINUX_PATH_MAX_BYTES)?;
    if let Some(exit_code) = syscall_logic::linux_exec_builtin_exit_code(path.as_str()) {
        let pid = linux_process::current_pid()?;
        prepare_linux_exec_transition(pid);
        linux_process::reset_current_signal_state()?;
        linux_task::with_current_signal_state(|signal_state| signal_state.reset_in_place())?;
        return sys_exit_group(exit_code);
    }
    if let Some(seconds) =
        syscall_logic::linux_exec_sleep_duration_seconds(path.as_str(), arg1.as_deref())
    {
        return linux_exec_sleep_utility(seconds);
    }

    if linux_path_visible(path.as_str()) {
        Err(SysError::ENOSYS)
    } else {
        Err(SysError::ENOENT)
    }
}

/// Linux sys_wait4 implementation
pub fn sys_wait4(pid: i32, wstatus: usize, options: u32) -> SysResult {
    info!("wait4: pid={}, options={:#x}", pid, options);

    if !linux_process::linux_wait_options_valid(options) {
        return Err(SysError::EINVAL);
    }
    let process = linux_process::current()?;
    let selector =
        linux_process::linux_wait_selector(pid, process.process_group).ok_or(SysError::EINVAL)?;
    let nohang = options & linux_process::LINUX_WAIT_WNOHANG != 0;
    let include_stopped = options & linux_process::LINUX_WAIT_WUNTRACED != 0;
    let include_continued = options & linux_process::LINUX_WAIT_WCONTINUED != 0;
    crate::kobj_debug!(
        "posix-wait",
        "enter parent={} selector={} options={:#x}",
        process.pid,
        pid,
        options
    );
    loop {
        match linux_process::wait_current(selector, nohang, include_stopped, include_continued)? {
            linux_process::LinuxWaitOutcome::Ready { pid, status } => {
                crate::kobj_debug!(
                    "posix-wait",
                    "ready parent={} child={} status={:#x}",
                    process.pid,
                    pid,
                    status
                );
                if let Some(reaped_pid) = linux_process::complete_wait_current(
                    selector,
                    pid,
                    status,
                    wstatus,
                    include_stopped,
                    include_continued,
                )? {
                    crate::kobj_debug!(
                        "posix-wait",
                        "riscv wait complete parent={} child={}",
                        process.pid,
                        reaped_pid
                    );
                    crate::kobj_debug!(
                        "posix-wait",
                        "reaped parent={} child={}",
                        process.pid,
                        reaped_pid
                    );
                    return Ok(reaped_pid);
                }
            }
            linux_process::LinuxWaitOutcome::WouldBlock => {
                crate::kobj_debug!(
                    "posix-wait",
                    "would-block parent={} nohang={}",
                    process.pid,
                    nohang
                );
                return Ok(0);
            }
            linux_process::LinuxWaitOutcome::NoChildren => {
                crate::kobj_debug!("posix-wait", "no-children parent={}", process.pid);
                return Err(SysError::ECHILD);
            }
        }
    }
}

fn exit_current_linux_process(
    exit_code: i32,
    entire_group: bool,
) -> Result<Option<usize>, SysError> {
    if linux_process::current().is_err() {
        return Ok(None);
    }
    let outcome = linux_process::exit_current_process(
        linux_process::linux_wait_status_exit(exit_code),
        entire_group,
    )?;
    if outcome == linux_process::LinuxProcessExitOutcome::LaunchRoot {
        if crate::user_level::services::security_case::case_active() {
            linux_task::finish_current_without_el0_return();
        }
        return crate::user_level::run_elf::prepare_run_elf_return(exit_code)
            .map(Some)
            .ok_or(SysError::ESRCH);
    }
    linux_task::finish_current_without_el0_return();
}

/// Exit the launch root when the guest POSIX runner's per-test deadline fired.
///
/// Only the launch root may take this path. A descendant exit would reach
/// `finish_current_without_el0_return` and never come back to the trap frame.
pub(crate) fn abort_armed_posix_timeout() -> Option<usize> {
    if !linux_task::root_timeout_armed() {
        return None;
    }
    let task = linux_task::current_task().ok()?;
    if task.tgid != linux_process::LINUX_ROOT_PID {
        return None;
    }
    match exit_current_linux_process(0, true) {
        Ok(Some(launch_id)) => Some(launch_id),
        _ => None,
    }
}

/// User-mode timer return hook. Patches the trap frame so `eret`/`sret`
/// enters the ELF launcher with the launch id instead of resuming the hung test.
#[no_mangle]
pub extern "C" fn abort_posix_test_timeout_from_user(saved_regs: usize) {
    if saved_regs == 0 || linux_task::kernel_dispatch_active() {
        return;
    }
    let Some(launch_id) = abort_armed_posix_timeout() else {
        return;
    };
    #[cfg(target_arch = "aarch64")]
    unsafe {
        (saved_regs as *mut u64).write(launch_id as u64);
    }
    #[cfg(target_arch = "riscv64")]
    unsafe {
        let mut sepc: u64;
        let mut sstatus: u64;
        core::arch::asm!("csrr {sepc}, sepc", sepc = out(reg) sepc, options(nomem, nostack));
        core::arch::asm!(
            "csrr {sstatus}, sstatus",
            sstatus = out(reg) sstatus,
            options(nomem, nostack)
        );
        let frame = saved_regs as *mut u64;
        frame.add(8).write(launch_id as u64);
        frame.add(30).write(sepc);
        frame.add(32).write(sstatus);
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "riscv64")))]
    {
        let _ = launch_id;
    }
}

fn terminate_linux_process_by_signal(tgid: usize, signum: usize) -> SysResult {
    if linux_task::kernel_dispatch_active() {
        return Ok(0);
    }
    let terminating_current = linux_task::current_task().is_ok_and(|task| task.tgid == tgid);
    let outcome = linux_process::terminate_by_signal(tgid, signum)?;
    crate::kobj_debug!(
        "posix-timer",
        "terminate signal tgid={} signum={} current={} outcome={:?}",
        tgid,
        signum,
        terminating_current,
        outcome
    );
    if outcome == linux_process::LinuxProcessExitOutcome::LaunchRoot {
        if crate::user_level::services::security_case::case_active() {
            crate::user_level::services::security_case::observe_terminated();
            linux_task::finish_current_without_el0_return();
        }
        let exit_code = 128 + signum as i32;
        let launch_id = crate::user_level::run_elf::prepare_run_elf_return(exit_code);
        crate::kobj_debug!(
            "posix-timer",
            "prepare run-elf return exit_code={} launch_id={:?}",
            exit_code,
            launch_id
        );
        return launch_id.ok_or(SysError::ESRCH);
    }
    if terminating_current {
        linux_task::finish_current_without_el0_return();
    }
    Ok(0)
}

/// Linux sys_exit implementation
pub fn sys_exit(exit_code: i32) -> SysResult {
    crate::user_level::services::security_case::observe_exit(exit_code);
    let exit_code = syscall_logic::linux_exit_status(exit_code);
    info!("exit: code={}", exit_code);
    crate::kobj_debug!(
        "posix-exit",
        "sys_exit pid={} code={}",
        linux_process::current_pid().unwrap_or(0),
        exit_code
    );
    if let Some(launch_id) = exit_current_linux_process(exit_code, false)? {
        return Ok(launch_id);
    }

    if crate::user_level::user_test::prepare_el0_test_kernel_return(exit_code) {
        return Ok(0);
    }

    if crate::user_level::component::prepare_component_return(exit_code) {
        return Ok(0);
    }

    Ok(0)
}

/// Linux sys_exit_group implementation
pub fn sys_exit_group(exit_code: i32) -> SysResult {
    crate::user_level::services::security_case::observe_exit(exit_code);
    let exit_code = syscall_logic::linux_exit_status(exit_code);
    info!("exit_group: code={}", exit_code);
    crate::kobj_debug!(
        "posix-exit",
        "sys_exit_group pid={} code={}",
        linux_process::current_pid().unwrap_or(0),
        exit_code
    );

    if let Some(launch_id) = exit_current_linux_process(exit_code, true)? {
        return Ok(launch_id);
    }
    sys_exit(exit_code)
}

/// Linux sys_getpid implementation
pub fn sys_getpid() -> SysResult {
    if let Ok(pid) = linux_process::current_pid() {
        return Ok(pid);
    }
    if crate::syscall::uaccess::el0_syscall_active() {
        return Err(SysError::ESRCH);
    }
    Ok(linux_process::LINUX_KERNEL_PRIVATE_PID)
}

/// Linux sys_getppid implementation
pub fn sys_getppid() -> SysResult {
    Ok(linux_process::current_parent_pid().unwrap_or(0))
}

/// Linux sys_gettid implementation
pub fn sys_gettid() -> SysResult {
    if let Ok(tid) = linux_task::current_tid() {
        return Ok(tid);
    }
    if crate::syscall::uaccess::el0_syscall_active() {
        return Err(SysError::ESRCH);
    }
    Ok(linux_process::LINUX_KERNEL_PRIVATE_PID)
}

pub fn sys_getuid() -> SysResult {
    Ok(memory_state()
        .process_resources(linux_resource_pid()?)
        .map(|resources| resources.credentials.real_uid)
        .unwrap_or(0))
}

pub fn sys_geteuid() -> SysResult {
    Ok(memory_state()
        .process_resources(linux_resource_pid()?)
        .map(|resources| resources.credentials.effective_uid)
        .unwrap_or(0))
}

pub fn sys_getgid() -> SysResult {
    Ok(memory_state()
        .process_resources(linux_resource_pid()?)
        .map(|resources| resources.credentials.real_gid)
        .unwrap_or(0))
}

pub fn sys_getegid() -> SysResult {
    Ok(memory_state()
        .process_resources(linux_resource_pid()?)
        .map(|resources| resources.credentials.effective_gid)
        .unwrap_or(0))
}

pub fn sys_setuid(uid: usize) -> SysResult {
    let credentials = &mut memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .credentials;
    credentials.set_resuid(uid, uid, uid);
    Ok(0)
}

pub fn sys_setgid(gid: usize) -> SysResult {
    let credentials = &mut memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .credentials;
    credentials.set_resgid(gid, gid, gid);
    Ok(0)
}

pub fn sys_setreuid(ruid: usize, euid: usize) -> SysResult {
    let credentials = &mut memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .credentials;
    let real = linux_id_or_current(ruid, credentials.real_uid);
    let effective = linux_id_or_current(euid, credentials.effective_uid);
    credentials.set_resuid(real, effective, effective);
    Ok(0)
}

pub fn sys_setregid(rgid: usize, egid: usize) -> SysResult {
    let credentials = &mut memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .credentials;
    let real = linux_id_or_current(rgid, credentials.real_gid);
    let effective = linux_id_or_current(egid, credentials.effective_gid);
    credentials.set_resgid(real, effective, effective);
    Ok(0)
}

pub fn sys_setresuid(ruid: usize, euid: usize, suid: usize) -> SysResult {
    let credentials = &mut memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .credentials;
    let real = linux_id_or_current(ruid, credentials.real_uid);
    let effective = linux_id_or_current(euid, credentials.effective_uid);
    let saved = linux_id_or_current(suid, credentials.saved_uid);
    credentials.set_resuid(real, effective, saved);
    Ok(0)
}

pub fn sys_getresuid(ruid: usize, euid: usize, suid: usize) -> SysResult {
    let credentials = memory_state()
        .process_resources(linux_resource_pid()?)
        .map(|resources| resources.credentials)
        .unwrap_or_default();
    if ruid != 0 {
        linux_write_user_u32(ruid, credentials.real_uid as u32)?;
    }
    if euid != 0 {
        linux_write_user_u32(euid, credentials.effective_uid as u32)?;
    }
    if suid != 0 {
        linux_write_user_u32(suid, credentials.saved_uid as u32)?;
    }
    Ok(0)
}

pub fn sys_setresgid(rgid: usize, egid: usize, sgid: usize) -> SysResult {
    let credentials = &mut memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .credentials;
    let real = linux_id_or_current(rgid, credentials.real_gid);
    let effective = linux_id_or_current(egid, credentials.effective_gid);
    let saved = linux_id_or_current(sgid, credentials.saved_gid);
    credentials.set_resgid(real, effective, saved);
    Ok(0)
}

pub fn sys_getresgid(rgid: usize, egid: usize, sgid: usize) -> SysResult {
    let credentials = memory_state()
        .process_resources(linux_resource_pid()?)
        .map(|resources| resources.credentials)
        .unwrap_or_default();
    if rgid != 0 {
        linux_write_user_u32(rgid, credentials.real_gid as u32)?;
    }
    if egid != 0 {
        linux_write_user_u32(egid, credentials.effective_gid as u32)?;
    }
    if sgid != 0 {
        linux_write_user_u32(sgid, credentials.saved_gid as u32)?;
    }
    Ok(0)
}

pub fn sys_setfsuid(uid: usize) -> SysResult {
    Ok(memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .credentials
        .set_filesystem_uid(uid))
}

pub fn sys_setfsgid(gid: usize) -> SysResult {
    Ok(memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .credentials
        .set_filesystem_gid(gid))
}

fn linux_id_or_current(requested: usize, current: usize) -> usize {
    if requested == u32::MAX as usize || requested == usize::MAX {
        current
    } else {
        requested
    }
}

fn linux_pid_t_arg(value: usize) -> isize {
    (value as u32 as i32) as isize
}

fn linux_process_group_or_current(process_group: usize) -> Result<usize, SysError> {
    if process_group != 0 {
        return Ok(process_group);
    }
    linux_process::current().map(|process| process.process_group)
}

fn linux_kill_targets(pid: isize) -> Result<Vec<usize>, SysError> {
    let targets = if pid > 0 {
        let target_pid = pid as usize;
        linux_process::by_pid(target_pid).ok_or(SysError::ESRCH)?;
        let mut targets = Vec::new();
        targets.push(target_pid);
        targets
    } else if pid == 0 {
        let process_group = linux_process_group_or_current(0)?;
        linux_process::pids_in_process_group(process_group)
    } else if pid == -1 {
        linux_process::visible_pids()
    } else if pid < -1 {
        let process_group = pid.checked_neg().ok_or(SysError::ESRCH)? as usize;
        linux_process::pids_in_process_group(process_group)
    } else {
        Vec::new()
    };

    if targets.is_empty() {
        Err(SysError::ESRCH)
    } else {
        Ok(targets)
    }
}

fn linux_kill_permission(target_pid: usize) -> Result<(), SysError> {
    let sender_pid = linux_resource_pid()?;
    let sender = memory_state()
        .process_resources(sender_pid)
        .map(|resources| resources.credentials)
        .unwrap_or_default();
    if sender.effective_uid == 0 {
        return Ok(());
    }
    if target_pid == linux_process::LINUX_ROOT_PID {
        return Err(SysError::EPERM);
    }
    let target = memory_state()
        .process_resources(target_pid)
        .map(|resources| resources.credentials)
        .unwrap_or_default();
    if sender.real_uid == target.real_uid
        || sender.real_uid == target.saved_uid
        || sender.effective_uid == target.real_uid
        || sender.effective_uid == target.saved_uid
    {
        Ok(())
    } else {
        Err(SysError::EPERM)
    }
}

fn linux_deliver_kill_to_target(target_pid: usize, signum: usize) -> SysResult {
    linux_process::by_pid(target_pid).ok_or(SysError::ESRCH)?;
    if signum == 0 {
        return Ok(0);
    }

    if signum == LINUX_SIGKILL {
        return terminate_linux_process_by_signal(target_pid, signum);
    }
    let disposition = linux_signal_disposition_for(target_pid, signum)?;
    match disposition {
        LinuxSignalDisposition::Ignore => Ok(0),
        LinuxSignalDisposition::Stop
        | LinuxSignalDisposition::Continue
        | LinuxSignalDisposition::Terminate
        | LinuxSignalDisposition::Handled => {
            queue_process_linux_signal_and_wake(target_pid, LinuxPendingSignal::standard(signum))?;
            Ok(0)
        }
    }
}

/// Linux sys_kill implementation
pub fn sys_kill(pid: isize, signum: usize) -> SysResult {
    info!("kill: pid={}, signal={}", pid, signum);

    if !syscall_logic::linux_signal_valid(signum, LINUX_MAX_SIGNAL) {
        return Err(SysError::EINVAL);
    }
    if signum == 0 && linux_process::current_pid().is_err() {
        return Ok(0);
    }
    let targets = linux_kill_targets(pid)?;
    let mut denied = false;
    let mut delivered = false;
    for target_pid in targets {
        match linux_kill_permission(target_pid) {
            Ok(()) => {
                linux_deliver_kill_to_target(target_pid, signum)?;
                delivered = true;
                if signum != 0 {
                    scheduler::yield_now();
                }
            }
            Err(SysError::EPERM) => denied = true,
            Err(error) => return Err(error),
        }
    }
    if delivered {
        Ok(0)
    } else if denied {
        Err(SysError::EPERM)
    } else {
        Err(SysError::ESRCH)
    }
}

pub fn sys_set_tid_address(tidptr: usize) -> SysResult {
    match linux_task::set_current_clear_child_tid(tidptr) {
        Ok(tid) => Ok(tid),
        Err(SysError::ESRCH) if crate::syscall::uaccess::el0_syscall_active() => {
            Err(SysError::ESRCH)
        }
        Err(SysError::ESRCH) => Ok(linux_process::LINUX_ROOT_PID),
        Err(error) => Err(error),
    }
}

pub fn sys_set_robust_list(head: usize, len: usize) -> SysResult {
    if !syscall_logic::user_buffer_valid(head, len) {
        return Err(SysError::EFAULT);
    }
    Ok(0)
}

pub fn sys_get_robust_list(_pid: isize, head_ptr: usize, len_ptr: usize) -> SysResult {
    if head_ptr == 0 || len_ptr == 0 {
        return Err(SysError::EFAULT);
    }
    linux_write_user_usize(head_ptr, 0)?;
    linux_write_user_usize(len_ptr, 0)?;
    Ok(0)
}

pub fn sys_sched_yield() -> SysResult {
    if linux_task::kernel_dispatch_active() {
        return Ok(0);
    }
    scheduler::yield_now();
    Ok(0)
}

pub fn sys_umask(mask: usize) -> SysResult {
    let resources = memory_state().process_resources_mut(linux_resource_pid()?);
    let previous = resources.umask;
    resources.umask = mask & 0o777;
    Ok(previous)
}

pub fn sys_setpgid(pid: usize, pgid: usize) -> SysResult {
    let current = match linux_process::current() {
        Ok(current) => current,
        Err(SysError::ESRCH) => return Ok(0),
        Err(error) => return Err(error),
    };
    let target = if pid == 0 { current.pid } else { pid };
    let group = if pgid == 0 { target } else { pgid };
    linux_process::set_process_group(target, group)?;
    Ok(0)
}

pub fn sys_getpgid(pid: usize) -> SysResult {
    let target = if pid == 0 {
        match linux_process::current_pid() {
            Ok(pid) => pid,
            Err(SysError::ESRCH) if crate::syscall::uaccess::el0_syscall_active() => {
                return Err(SysError::ESRCH);
            }
            Err(SysError::ESRCH) => return Ok(linux_process::LINUX_ROOT_PID),
            Err(error) => return Err(error),
        }
    } else {
        pid
    };
    match linux_process::by_pid(target) {
        Some(process) => Ok(process.process_group),
        None if crate::syscall::uaccess::el0_syscall_active() => Err(SysError::ESRCH),
        None if linux_process::current_pid().is_err() => Ok(linux_process::LINUX_ROOT_PID),
        None => Err(SysError::ESRCH),
    }
}

pub fn sys_getsid(_pid: usize) -> SysResult {
    Ok(1)
}

pub fn sys_setsid() -> SysResult {
    Ok(1)
}

pub fn sys_getgroups(size: usize, list: usize) -> SysResult {
    if size != 0 && list == 0 {
        Err(SysError::EFAULT)
    } else {
        Ok(0)
    }
}

pub fn sys_setgroups(size: usize, list: usize) -> SysResult {
    if size != 0 && list == 0 {
        Err(SysError::EFAULT)
    } else {
        Ok(0)
    }
}

pub fn sys_capget(header: usize, data: usize) -> SysResult {
    if header == 0 || data == 0 {
        return Err(SysError::EFAULT);
    }
    let stats = linux_container_stats();
    let requested = linux_read_user_cap_header(header)?.version;
    if requested != 0 && requested != LINUX_CAPABILITY_VERSION_3 {
        return Err(SysError::EINVAL);
    }
    linux_write_user_cap_header(
        header,
        LinuxCapUserHeader {
            version: LINUX_CAPABILITY_VERSION_3,
            pid: 0,
        },
    )?;
    linux_write_user_cap_data(
        data,
        LinuxCapUserData {
            effective: stats.cap_effective as u32,
            permitted: stats.cap_permitted as u32,
            inheritable: stats.cap_inheritable as u32,
        },
    )?;
    linux_write_user_cap_data(
        data.checked_add(core::mem::size_of::<LinuxCapUserData>())
            .ok_or(SysError::EFAULT)?,
        LinuxCapUserData {
            effective: (stats.cap_effective >> 32) as u32,
            permitted: (stats.cap_permitted >> 32) as u32,
            inheritable: (stats.cap_inheritable >> 32) as u32,
        },
    )?;
    Ok(0)
}

pub fn sys_capset(header: usize, data: usize) -> SysResult {
    if header == 0 || data == 0 {
        return Err(SysError::EFAULT);
    }
    let version = linux_read_user_cap_header(header)?.version;
    if version != LINUX_CAPABILITY_VERSION_3 {
        return Err(SysError::EINVAL);
    }
    let lo = linux_read_user_cap_data(data)?;
    let hi = linux_read_user_cap_data(
        data.checked_add(core::mem::size_of::<LinuxCapUserData>())
            .ok_or(SysError::EFAULT)?,
    )?;
    let container = &mut memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .container;
    container.cap_effective =
        (((hi.effective as u64) << 32) | lo.effective as u64) & LINUX_CAP_FULL_SET;
    container.cap_permitted =
        (((hi.permitted as u64) << 32) | lo.permitted as u64) & LINUX_CAP_FULL_SET;
    container.cap_inheritable =
        (((hi.inheritable as u64) << 32) | lo.inheritable as u64) & LINUX_CAP_FULL_SET;
    Ok(0)
}

pub fn sys_sethostname(name: usize, len: usize) -> SysResult {
    if !syscall_logic::user_buffer_valid(name, len) || len > LINUX_UTS_NAME_MAX {
        return Err(SysError::EFAULT);
    }
    memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .container
        .hostname_set = true;
    Ok(0)
}

pub fn sys_setdomainname(name: usize, len: usize) -> SysResult {
    if !syscall_logic::user_buffer_valid(name, len) || len > LINUX_UTS_NAME_MAX {
        return Err(SysError::EFAULT);
    }
    memory_state()
        .process_resources_mut(linux_resource_pid()?)
        .container
        .domainname_set = true;
    Ok(0)
}

pub fn sys_prctl(
    option: usize,
    arg2: usize,
    _arg3: usize,
    _arg4: usize,
    _arg5: usize,
) -> SysResult {
    use syscall_logic::{linux_prctl_decision, linux_prctl_reject_errno, LinuxPrctlDecision};

    let decision = linux_prctl_decision(option);
    if let Some(errno) = linux_prctl_reject_errno(decision) {
        return linux_errno_result(errno);
    }
    match decision {
        LinuxPrctlDecision::SetNoNewPrivs => {
            if arg2 > 1 {
                return Err(SysError::EINVAL);
            }
            memory_state()
                .process_resources_mut(linux_resource_pid()?)
                .container
                .no_new_privs = arg2 != 0;
            Ok(0)
        }
        LinuxPrctlDecision::GetNoNewPrivs => Ok(linux_container_stats().no_new_privs as usize),
        // The mode stays disabled. A query must not report a filter that was never installed.
        LinuxPrctlDecision::GetSeccomp => Ok(linux_container_stats().seccomp_mode),
        LinuxPrctlDecision::SetName => {
            if arg2 == 0 {
                Err(SysError::EFAULT)
            } else {
                Ok(0)
            }
        }
        LinuxPrctlDecision::GetName => linux_write_cstr(arg2, 16, b"smros-docker").map(|_| 0),
        LinuxPrctlDecision::CapbsetRead => {
            if arg2 > LINUX_CAP_LAST_CAP as usize {
                Err(SysError::EINVAL)
            } else {
                Ok(1)
            }
        }
        // Dumpable stays at the Linux default. SET is rejected above.
        LinuxPrctlDecision::GetDumpable => Ok(1),
        LinuxPrctlDecision::SetSeccomp
        | LinuxPrctlDecision::CapbsetDrop
        | LinuxPrctlDecision::SetDumpable
        | LinuxPrctlDecision::Reject => Err(SysError::EINVAL),
    }
}

pub fn sys_getcpu(cpu: usize, node: usize, _cache: usize) -> SysResult {
    if cpu != 0 {
        linux_write_user_u32(cpu, crate::kernel_lowlevel::smp::current_cpu_id())?;
    }
    if node != 0 {
        linux_write_user_u32(node, 0)?;
    }
    Ok(0)
}

pub fn sys_madvise(_addr: usize, _len: usize, _advice: usize) -> SysResult {
    Ok(0)
}

pub fn sys_waitid(
    _which: usize,
    _pid: usize,
    infop: usize,
    _options: usize,
    _rusage: usize,
) -> SysResult {
    if infop != 0 {
        linux_zero_user(infop, 128)?;
    }
    Ok(0)
}

pub fn sys_close_range(first: usize, last: usize, _flags: usize) -> SysResult {
    if !syscall_logic::linux_fd_range_valid(first, last) {
        return Err(SysError::EINVAL);
    }
    for fd in first..=last {
        if fd > 1024 {
            break;
        }
        let _ = sys_close(fd);
    }
    Ok(0)
}

pub fn sys_memfd_create(name: usize, flags: usize) -> SysResult {
    if name == 0 {
        return Err(SysError::EFAULT);
    }
    if !syscall_logic::linux_memfd_flags_valid(flags, LINUX_MEMFD_ALLOWED_FLAGS) {
        return Err(SysError::EINVAL);
    }
    let published = compat::create_object(ObjectType::MemFd).map_err(|_| SysError::ENOMEM)?;
    let stored = fd_handle_from_published(published.0)?;
    memory_state().alloc_fd(stored, true, true)
}

pub fn sys_membarrier(_cmd: usize, flags: usize, _cpu_id: usize) -> SysResult {
    if flags != 0 {
        return Err(SysError::EINVAL);
    }
    Ok(0)
}

/// Kernel-thread Linux syscall copies (docker/runc, the user shell).
///
/// The registered range covers every non-null pointer for the current
/// scheduler thread only. Fuzzing still uses a tighter FuzzState range.
pub fn enter_kernel_service_copy() {
    linux_task::enter_kernel_dispatch();
    linux_task::register_kernel_dispatch_range(1, usize::MAX - 1);
}

pub fn leave_kernel_service_copy() {
    linux_task::leave_kernel_dispatch();
}

/// Attach a non-root Linux identity and copy range so kernel-thread callers
/// such as `testsc` can exercise in-process Linux syscalls without SVC.
pub fn prepare_kernel_thread_linux() -> SysResult {
    enter_kernel_service_copy();
    let pid = linux_process::ensure_dispatch_identity()?;
    if let Err(error) = linux_process_memory::ensure_dispatch_memory(pid) {
        if pid == linux_process::LINUX_DISPATCH_PID {
            linux_process::abandon_dispatch_identity();
        }
        return Err(error);
    }
    Ok(pid)
}

pub fn sys_unshare(flags: usize) -> SysResult {
    if !syscall_logic::linux_namespace_flags_valid(flags, LINUX_CONTAINER_NAMESPACE_FLAGS) {
        return Err(SysError::EINVAL);
    }
    memory_state().apply_linux_namespace_flags(flags);
    Ok(0)
}

pub fn sys_setns(fd: usize, nstype: usize) -> SysResult {
    if !linux_fd_known(fd) {
        return Err(SysError::ENODEV);
    }
    if nstype != 0
        && !syscall_logic::linux_namespace_flags_valid(nstype, LINUX_CONTAINER_NAMESPACE_FLAGS)
    {
        return Err(SysError::EINVAL);
    }
    memory_state().record_linux_setns(nstype);
    Ok(0)
}

pub fn sys_seccomp(_operation: usize, _flags: usize, _args: usize) -> SysResult {
    // seccomp(2): ENOSYS when the kernel has no seccomp implementation.
    // Do not record a mode or report that an action is available.
    Err(SysError::ENOSYS)
}

pub fn sys_statx(
    _dirfd: usize,
    path: usize,
    flags: usize,
    mask: usize,
    statxbuf: usize,
) -> SysResult {
    if path == 0 || statxbuf == 0 {
        return Err(SysError::EFAULT);
    }
    if !syscall_logic::linux_stat_flags_valid(flags, LINUX_STAT_ALLOWED_FLAGS)
        || !syscall_logic::linux_stat_mask_valid(mask, LINUX_STATX_BASIC_STATS)
    {
        return Err(SysError::EINVAL);
    }
    linux_zero_user(statxbuf, 256)
}

pub fn sys_memory_noop(addr: usize, len: usize) -> SysResult {
    if !syscall_logic::user_buffer_valid(addr, len) {
        Err(SysError::EFAULT)
    } else {
        Ok(0)
    }
}

pub fn sys_mincore(addr: usize, len: usize, vec: usize) -> SysResult {
    if !syscall_logic::user_buffer_valid(addr, len)
        || !syscall_logic::user_buffer_valid(vec, pages(len))
    {
        return Err(SysError::EFAULT);
    }
    linux_fill_user(vec, pages(len), 1)?;
    Ok(0)
}

pub fn sys_readahead(fd: usize, _offset: usize, _count: usize) -> SysResult {
    if linux_fd_known(fd) {
        Ok(0)
    } else {
        Err(SysError::ENODEV)
    }
}

pub fn sys_fadvise64(fd: usize, _offset: usize, _len: usize, _advice: usize) -> SysResult {
    sys_readahead(fd, 0, 0)
}

// ============================================================================
// Zircon Process/Task Syscalls
// ============================================================================

fn process_profile_from_user_name(
    name_ptr: usize,
    name_len: usize,
) -> ZxResult<(ProcessRightProfile, &'static str)> {
    if !right::process_right_config_initialized() {
        return Err(ZxError::ErrBadState);
    }

    if name_ptr != 0 && name_len != 0 {
        let len = name_len.min(right::MAX_PROCESS_NAME_BYTES);
        let bytes = zx_read_bytes(name_ptr, len)?;
        let end = bytes
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(bytes.len());
        if let Ok(name) = core::str::from_utf8(&bytes[..end]) {
            if !name.is_empty() {
                let profile = right::process_right_profile_for_name_checked(name)?;
                return Ok((profile, right::canonical_process_name(profile.kind)));
            }
        }
    }

    let profile = right::process_right_profile_for_name_checked("zircon_proc")?;
    Ok((profile, right::canonical_process_name(profile.kind)))
}

/// Zircon sys_process_create implementation
pub fn sys_process_create(
    job_handle: u32,
    name_ptr: usize,
    name_len: usize,
    options: u32,
    out_proc_handle: &mut u32,
    out_vmar_handle: &mut u32,
) -> ZxResult {
    info!(
        "process.create: job={:#x}, name_len={}",
        job_handle, name_len
    );

    if options != 0 || !syscall_logic::user_buffer_valid(name_ptr, name_len) {
        return Err(ZxError::ErrInvalidArgs);
    }
    if job_handle == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    {
        let state = memory_state();
        if state.get_job(job_handle).is_none() {
            return Err(ZxError::ErrNotFound);
        }
        if !state.handle_has_rights(job_handle, Rights::ManageProcess as u32) {
            return Err(ZxError::ErrAccessDenied);
        }
    }

    let (right_profile, process_name) = process_profile_from_user_name(name_ptr, name_len)?;
    if !right_profile.rights_valid() {
        return Err(ZxError::ErrInvalidArgs);
    }

    let pid = process_manager().create_process(process_name).unwrap_or(0);

    let state = memory_state();
    let proc_handle =
        state.alloc_object_handle_with_rights(ObjectType::Process, right_profile.process_rights)?;
    let vmar_handle =
        state.alloc_object_handle_with_rights(ObjectType::Vmar, right_profile.root_vmar_rights)?;
    let mut root_vmar = Vmar::new(ZIRCON_ROOT_VMAR_BASE, ZIRCON_ROOT_VMAR_SIZE);
    root_vmar.handle = HandleValue(vmar_handle);

    state.vmars.push(VmarRecord {
        handle: vmar_handle,
        vmar: root_vmar,
    });
    state.processes.push(ProcessRecord::new(
        proc_handle,
        job_handle,
        pid,
        vmar_handle,
        right_profile,
    ));
    if let Some(job) = state.get_job_mut(job_handle) {
        job.add_child();
    }

    *out_proc_handle = proc_handle;
    *out_vmar_handle = vmar_handle;
    Ok(())
}

/// Zircon sys_process_exit implementation
pub fn sys_process_exit(handle: u32, exit_code: i32) -> ZxResult {
    info!("process.exit: handle={:#x}, code={}", handle, exit_code);

    let state = memory_state();
    if !state.handle_has_rights(handle, Rights::Signal as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let root_vmar_handle = state
        .get_process_mut(handle)
        .map(|proc| proc.root_vmar_handle)
        .unwrap_or(0);
    let pid_to_terminate = {
        let proc = state.get_process_mut(handle).ok_or(ZxError::ErrNotFound)?;
        proc.mark_exited(exit_code)
    };
    if let Some(pid) = pid_to_terminate {
        let _ = process_manager().terminate_process(pid);
    }
    if root_vmar_handle != 0 {
        let root_vmar_alias = state
            .handles
            .iter()
            .find(|entry| {
                entry.obj_type == ObjectType::Vmar && entry.object_handle == root_vmar_handle
            })
            .map(|entry| entry.handle);
        if let Some(root_vmar_alias) = root_vmar_alias {
            let _ = state.remove_vmar(root_vmar_alias);
        }
    }
    state.update_signal_value(handle, 0, ZX_SIGNAL_TERMINATED);
    Ok(())
}

/// Zircon sys_thread_create implementation
pub fn sys_thread_create(
    proc_handle: u32,
    name_ptr: usize,
    name_len: usize,
    entry_point: usize,
    _stack_size: usize,
    out_thread_handle: &mut u32,
) -> ZxResult {
    info!(
        "thread.create: proc={:#x}, name_len={}, entry={:#x}",
        proc_handle, name_len, entry_point
    );

    let state = memory_state();
    if !state.process_handle_known(proc_handle)
        || !syscall_logic::user_buffer_valid(name_ptr, name_len)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !state.handle_has_rights(proc_handle, Rights::ManageThread as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let process_object = state
        .resolve_handle(proc_handle, ObjectType::Process)
        .ok_or(ZxError::ErrInvalidArgs)?;
    let thread_rights = state
        .get_process_by_object(process_object)
        .map(|process| process.right_profile.thread_rights)
        .unwrap_or(Rights::DefaultThread as u32);
    let handle = state.alloc_object_handle_with_rights(ObjectType::Thread, thread_rights)?;
    state
        .threads
        .push(ThreadRecord::new(handle, process_object, entry_point));
    *out_thread_handle = handle;
    Ok(())
}

/// Zircon sys_thread_start implementation
pub fn sys_thread_start(
    thread_handle: u32,
    entry_point: usize,
    _stack_top: usize,
    _arg1: usize,
    _arg2: usize,
) -> ZxResult {
    info!(
        "thread.start: handle={:#x}, entry={:#x}",
        thread_handle, entry_point
    );

    let state = memory_state();
    if !state.handle_has_rights(thread_handle, Rights::Write as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let thread = state
        .get_thread_mut(thread_handle)
        .ok_or(ZxError::ErrNotFound)?;
    if !thread.start(entry_point, _stack_top, _arg1, _arg2) {
        return Err(ZxError::ErrBadState);
    }
    Ok(())
}

/// Zircon sys_thread_exit implementation
pub fn sys_thread_exit() -> ZxResult {
    info!("thread.exit");
    Ok(())
}

/// Zircon sys_thread_read_state placeholder.
pub fn sys_thread_read_state(
    thread_handle: u32,
    _kind: u32,
    buffer: usize,
    buffer_size: usize,
) -> ZxResult {
    let state = memory_state();
    if !syscall_logic::user_buffer_valid(buffer, buffer_size) {
        return Err(ZxError::ErrInvalidArgs);
    }
    if state.get_thread_mut(thread_handle).is_none() {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !state.handle_has_rights(thread_handle, Rights::Read as u32) {
        return Err(ZxError::ErrAccessDenied);
    }

    if buffer_size >= core::mem::size_of::<u64>() {
        zx_write_pod(buffer, &(thread_handle as u64))?;
    }
    Ok(())
}

/// Zircon sys_thread_write_state placeholder.
pub fn sys_thread_write_state(
    thread_handle: u32,
    _kind: u32,
    buffer: usize,
    buffer_size: usize,
) -> ZxResult {
    let state = memory_state();
    if !syscall_logic::user_buffer_valid(buffer, buffer_size) {
        return Err(ZxError::ErrInvalidArgs);
    }
    if state.get_thread_mut(thread_handle).is_none() {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !state.handle_has_rights(thread_handle, Rights::Write as u32) {
        return Err(ZxError::ErrAccessDenied);
    }

    Ok(())
}

/// Zircon sys_task_kill implementation
pub fn sys_task_kill(task_handle: u32) -> ZxResult {
    info!("task.kill: handle={:#x}", task_handle);

    {
        let state = memory_state();
        if state.task_handle_known(task_handle)
            && !state.handle_has_rights(task_handle, Rights::Destroy as u32)
        {
            return Err(ZxError::ErrAccessDenied);
        }
        if let Some(proc) = state.get_process_mut(task_handle) {
            let root_vmar_handle = proc.root_vmar_handle;
            let pid_to_terminate = proc.mark_exited(0);
            if let Some(pid) = pid_to_terminate {
                let _ = process_manager().terminate_process(pid);
            }
            let root_vmar_alias = state
                .handles
                .iter()
                .find(|entry| {
                    entry.obj_type == ObjectType::Vmar && entry.object_handle == root_vmar_handle
                })
                .map(|entry| entry.handle);
            if let Some(root_vmar_alias) = root_vmar_alias {
                let _ = state.remove_vmar(root_vmar_alias);
            }
            state.update_signal_value(task_handle, 0, ZX_SIGNAL_TERMINATED);
            return Ok(());
        }
        if let Some(thread) = state.get_thread_mut(task_handle) {
            thread.mark_exited();
            state.update_signal_value(task_handle, 0, ZX_SIGNAL_TERMINATED);
            return Ok(());
        }
    }

    sys_handle_close(task_handle)
}

/// Zircon sys_process_start placeholder.
pub fn sys_process_start(
    proc_handle: u32,
    thread_handle: u32,
    entry: usize,
    stack: usize,
    arg1: usize,
    arg2: usize,
) -> ZxResult {
    let state = memory_state();
    if !state.process_handle_known(proc_handle) {
        return Err(ZxError::ErrNotFound);
    }
    if !state.handle_has_rights(proc_handle, Rights::ManageThread as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let Some(thread_record) = state.handle_record(thread_handle) else {
        return Err(ZxError::ErrNotFound);
    };
    let proc_object = state
        .resolve_handle(proc_handle, ObjectType::Process)
        .ok_or(ZxError::ErrNotFound)?;
    if thread_record.obj_type != ObjectType::Thread {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !state.threads.iter().any(|thread| {
        thread.handle == thread_record.object_handle && thread.process_handle == proc_object
    }) {
        return Err(ZxError::ErrInvalidArgs);
    }
    sys_thread_start(thread_handle, entry, stack, arg1, arg2)
}

const ZX_PROCESS_MEMORY_MAX: usize = 64 << 20;

fn process_memory_guard(
    proc_handle: u32,
    vaddr: usize,
    buffer: usize,
    len: usize,
    right: u32,
) -> ZxResult {
    match handle_known_type(proc_handle) {
        None => return Err(ZxError::ErrBadHandle),
        Some(ObjectType::Process) => {}
        Some(_) => return Err(ZxError::ErrWrongType),
    }
    let state = memory_state();
    if !state.process_handle_known(proc_handle) {
        return Err(ZxError::ErrBadHandle);
    }
    if !state.handle_has_rights(proc_handle, right) {
        return Err(ZxError::ErrAccessDenied);
    }
    if len > ZX_PROCESS_MEMORY_MAX
        || vaddr.checked_add(len).is_none()
        || !syscall_logic::user_buffer_valid(buffer, len)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    Ok(())
}

/// Zircon `zx_process_read_memory` placeholder (M2).
///
/// Does not translate `vaddr` in the target process. A rights-checked caller
/// receives `len` zero bytes. This is not a memory peek. The zero fill does
/// not allocate: a 64 KiB read must not touch the kernel heap.
pub fn sys_process_read_memory(
    proc_handle: u32,
    vaddr: usize,
    buffer: usize,
    len: usize,
) -> ZxResult<usize> {
    process_memory_guard(proc_handle, vaddr, buffer, len, Rights::Read as u32)?;
    // Word stores, not a byte loop. A byte-indexed volatile loop was widened
    // into word accesses that kept the byte trip count and walked off the buffer.
    let mut offset = 0usize;
    while offset + 8 <= len {
        let address = buffer.checked_add(offset).ok_or(ZxError::ErrInvalidArgs)?;
        unsafe {
            core::ptr::write_volatile(address as *mut u64, 0);
        }
        offset += 8;
    }
    while offset < len {
        let address = buffer.checked_add(offset).ok_or(ZxError::ErrInvalidArgs)?;
        unsafe {
            core::ptr::write_volatile(address as *mut u8, 0);
        }
        offset += 1;
    }
    Ok(len)
}

/// Zircon `zx_process_write_memory` placeholder (M2).
///
/// Copies `len` bytes out of the caller, then discards them. The target
/// process is not written.
pub fn sys_process_write_memory(
    proc_handle: u32,
    vaddr: usize,
    buffer: usize,
    len: usize,
) -> ZxResult<usize> {
    process_memory_guard(proc_handle, vaddr, buffer, len, Rights::Write as u32)?;
    if crate::syscall::uaccess::el0_syscall_active() {
        let mut offset = 0usize;
        let mut chunk = [0u8; 64];
        while offset < len {
            let count = core::cmp::min(chunk.len(), len - offset);
            let address = buffer.checked_add(offset).ok_or(ZxError::ErrInvalidArgs)?;
            linux_copy_from_user(address, &mut chunk[..count]).map_err(zx_from_sys)?;
            offset += count;
        }
    }
    Ok(len)
}

/// Zircon sys_job_create implementation.
pub fn sys_job_create(parent_job: u32, options: u32, out_handle: &mut u32) -> ZxResult {
    if options != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    if parent_job != 0 {
        let state = memory_state();
        if state.get_job(parent_job).is_none() {
            return Err(ZxError::ErrNotFound);
        }
        if !state.handle_has_rights(parent_job, Rights::ManageJob as u32) {
            return Err(ZxError::ErrAccessDenied);
        }
    }

    let state = memory_state();
    let parent_object = if parent_job == 0 {
        None
    } else {
        state.resolve_handle(parent_job, ObjectType::Job)
    };
    let handle = state.alloc_object_handle(ObjectType::Job);
    state.jobs.push(JobRecord::new(handle, parent_object));
    if parent_job != 0 {
        if let Some(parent) = state.get_job_mut(parent_job) {
            parent.add_child();
        }
    }
    *out_handle = handle;
    Ok(())
}

pub fn sys_job_set_policy(
    job_handle: u32,
    _options: u32,
    _topic: u32,
    policy_ptr: usize,
    policy_count: usize,
) -> ZxResult {
    if !syscall_logic::user_buffer_valid(policy_ptr, policy_count) {
        return Err(ZxError::ErrInvalidArgs);
    }
    let state = memory_state();
    if !state.handle_has_rights(job_handle, Rights::SetPolicy as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let Some(job) = state.get_job_mut(job_handle) else {
        return Err(ZxError::ErrNotFound);
    };
    job.set_policy_count(policy_count);
    Ok(())
}

pub fn sys_job_set_critical(job_handle: u32, _options: u32, proc_handle: u32) -> ZxResult {
    let state = memory_state();
    if !state.process_handle_known(proc_handle) {
        return Err(ZxError::ErrInvalidArgs);
    }
    if state.get_job(job_handle).is_none() {
        return Err(ZxError::ErrNotFound);
    }
    if !state.handle_has_rights(job_handle, Rights::SetPolicy as u32)
        || !state.handle_has_rights(proc_handle, Rights::GetProperty as u32)
    {
        return Err(ZxError::ErrAccessDenied);
    }
    let proc_object = state
        .resolve_handle(proc_handle, ObjectType::Process)
        .ok_or(ZxError::ErrInvalidArgs)?;
    if let Some(job) = state.get_job_mut(job_handle) {
        job.set_critical_process(proc_object);
    }
    Ok(())
}

pub fn sys_task_bind_exception_port(
    task_handle: u32,
    port_handle: u32,
    _key: u64,
    options: u32,
) -> ZxResult {
    if !syscall_logic::zircon_exception_channel_options_valid(
        options,
        ZX_EXCEPTION_CHANNEL_OPTIONS_MASK,
    ) {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !kernel_object_handle_known(task_handle)
        || (port_handle != INVALID_HANDLE && !kernel_object_handle_known(port_handle))
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !handle_has_rights(task_handle, Rights::Inspect as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    if port_handle != INVALID_HANDLE && !handle_has_rights(port_handle, Rights::Write as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    Ok(())
}

pub fn sys_task_resume_from_exception(task_handle: u32, exception: u32, options: u32) -> ZxResult {
    if options != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !kernel_object_handle_known(task_handle)
        || !compat::table().is_type(HandleValue(exception), ObjectType::Exception)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !handle_has_rights(task_handle, Rights::Inspect as u32)
        || !handle_has_rights(exception, Rights::Inspect as u32)
    {
        return Err(ZxError::ErrAccessDenied);
    }
    let _ = compat::table().update_signals(HandleValue(exception), ZX_USER_SIGNAL_0, 0);
    Ok(())
}

pub fn sys_task_suspend_token(task_handle: u32, out_handle: &mut u32) -> ZxResult {
    if !kernel_object_handle_known(task_handle) {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !handle_has_rights(task_handle, Rights::Inspect as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    *out_handle = compat::create_object(ObjectType::SuspendToken)?.0;
    Ok(())
}

// ============================================================================
// Handle Syscalls (Zircon)
// ============================================================================

/// Zircon sys_handle_close implementation
pub fn sys_handle_close(handle: u32) -> ZxResult {
    info!("handle.close: handle={:#x}", handle);

    if syscall_logic::handle_invalid(handle, INVALID_HANDLE) {
        return Err(ZxError::ErrInvalidArgs);
    }

    if memory_state().release_handle(handle) {
        revoke_created_handle(handle);
        return Ok(());
    }

    if channel::channel_table().remove_channel(HandleValue(handle))
        || fifo::fifo_table().close(HandleValue(handle))
        || port::port_table().close(HandleValue(handle))
        || socket::socket_table().close(HandleValue(handle))
    {
        memory_state().clear_external_handle_state(handle);
        revoke_created_handle(handle);
        return Ok(());
    }

    if compat::close_handle(HandleValue(handle)) {
        memory_state().release_compat_handle(handle);
        memory_state().clear_external_handle_state(handle);
        revoke_created_handle(handle);
        return Ok(());
    }

    Err(ZxError::ErrNotFound)
}

/// Zircon sys_handle_close_many implementation
pub fn sys_handle_close_many(handles_ptr: usize, num_handles: usize) -> ZxResult {
    info!(
        "handle.close_many: ptr={:#x}, count={}",
        handles_ptr, num_handles
    );

    if num_handles == 0 {
        return Ok(());
    }
    if handles_ptr == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }

    let bytes = zx_read_bytes(
        handles_ptr,
        num_handles.saturating_mul(core::mem::size_of::<u32>()),
    )?;
    if bytes.len() != num_handles * core::mem::size_of::<u32>() {
        return Err(ZxError::ErrInvalidArgs);
    }
    for chunk in bytes.chunks_exact(core::mem::size_of::<u32>()) {
        let handle = u32::from_ne_bytes(chunk.try_into().map_err(|_| ZxError::ErrInvalidArgs)?);
        sys_handle_close(handle)?;
    }

    Ok(())
}

/// Zircon sys_handle_duplicate implementation
pub fn sys_handle_duplicate(handle: u32, rights: u32, out_handle: &mut u32) -> ZxResult {
    info!(
        "handle.duplicate: handle={:#x}, rights={:#x}",
        handle, rights
    );

    if !kernel_object_handle_known(handle) {
        return Err(ZxError::ErrInvalidArgs);
    }
    if memory_state().live_handle_known(handle) {
        *out_handle = memory_state().duplicate_handle(handle, rights)?;
        return Ok(());
    }
    if channel_handle_known(handle) {
        return Err(ZxError::ErrNotSupported);
    }
    let existing_rights = handle_known_rights(handle).ok_or(ZxError::ErrInvalidArgs)?;
    if !crate::kernel_objects::object_logic::duplicate_rights_allowed(
        existing_rights,
        rights,
        Rights::Duplicate as u32,
        RIGHT_SAME_RIGHTS,
        crate::kernel_objects::RIGHTS_ALL,
    ) {
        return Err(ZxError::ErrAccessDenied);
    }
    Err(ZxError::ErrNotSupported)
}

/// Zircon sys_handle_replace implementation
pub fn sys_handle_replace(handle: u32, rights: u32, out_handle: &mut u32) -> ZxResult {
    info!("handle.replace: handle={:#x}, rights={:#x}", handle, rights);

    if !kernel_object_handle_known(handle) {
        return Err(ZxError::ErrInvalidArgs);
    }
    if memory_state().live_handle_known(handle) {
        *out_handle = memory_state().replace_handle(handle, rights)?;
        return Ok(());
    }
    if channel_handle_known(handle) {
        channel::channel_table().duplicate_endpoint_rights(HandleValue(handle), rights, true)?;
        *out_handle = handle;
        return Ok(());
    }
    let existing_rights = handle_known_rights(handle).ok_or(ZxError::ErrInvalidArgs)?;
    if !crate::kernel_objects::object_logic::replace_rights_allowed(
        existing_rights,
        rights,
        RIGHT_SAME_RIGHTS,
        crate::kernel_objects::RIGHTS_ALL,
    ) {
        return Err(ZxError::ErrAccessDenied);
    }
    Err(ZxError::ErrNotSupported)
}

pub fn sys_channel_write_etc(
    handle: u32,
    options: u32,
    bytes_ptr: usize,
    bytes_count: usize,
    handles_ptr: usize,
    handles_count: usize,
) -> ZxResult {
    sys_channel_write(
        handle,
        options,
        bytes_ptr,
        bytes_count,
        handles_ptr,
        handles_count,
    )
}

pub fn sys_channel_call_finish(
    _deadline: u64,
    _args: usize,
    _actual_bytes: usize,
    _actual_handles: usize,
) -> ZxResult {
    Ok(())
}

// ============================================================================
// Object Syscalls (Zircon)
// ============================================================================

/// Zircon sys_object_wait_one implementation
pub fn sys_object_wait_one(
    handle: u32,
    signals: u32,
    deadline: u64,
    out_pending: &mut u32,
) -> ZxResult {
    info!(
        "object.wait_one: handle={:#x}, signals={:#x}",
        handle, signals
    );

    let observed = object_signal_state(handle)?;
    if !handle_has_rights(handle, Rights::Wait as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    *out_pending = observed;

    if syscall_logic::wait_satisfied(observed, signals) || deadline != 0 {
        Ok(())
    } else {
        Err(ZxError::ErrTimedOut)
    }
}

/// Zircon sys_object_wait_many implementation
pub fn sys_object_wait_many(items_ptr: usize, count: usize, deadline: u64) -> ZxResult {
    info!(
        "object.wait_many: count={}, deadline={:#x}",
        count, deadline
    );

    if count == 0 {
        return Ok(());
    }
    let mut items = Vec::new();
    items
        .try_reserve_exact(count)
        .map_err(|_| ZxError::ErrNoMemory)?;
    for index in 0..count {
        let address = items_ptr
            .checked_add(index * core::mem::size_of::<ZxWaitItem>())
            .ok_or(ZxError::ErrInvalidArgs)?;
        items.push(zx_read_pod::<ZxWaitItem>(address)?);
    }
    let mut satisfied = false;

    for (index, item) in items.iter_mut().enumerate() {
        if !handle_has_rights(item.handle, Rights::Wait as u32) {
            return Err(ZxError::ErrAccessDenied);
        }
        let observed = object_signal_state(item.handle)?;
        item.pending = observed;
        let address = items_ptr
            .checked_add(index * core::mem::size_of::<ZxWaitItem>())
            .ok_or(ZxError::ErrInvalidArgs)?;
        zx_write_pod(address, item)?;
        if syscall_logic::wait_satisfied(observed, item.waitfor) {
            satisfied = true;
        }
    }

    if satisfied || deadline != 0 {
        Ok(())
    } else {
        Err(ZxError::ErrTimedOut)
    }
}

/// Zircon sys_object_signal implementation
pub fn sys_object_signal(handle: u32, clear_mask: u32, set_mask: u32) -> ZxResult {
    info!(
        "object.signal: handle={:#x}, clear={:#x}, set={:#x}",
        handle, clear_mask, set_mask
    );

    if !handle_has_rights(handle, Rights::Signal as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    set_object_signal_state(handle, clear_mask, set_mask).map(|_| ())
}

/// Zircon sys_object_signal_peer implementation.
pub fn sys_object_signal_peer(handle: u32, clear_mask: u32, set_mask: u32) -> ZxResult {
    info!(
        "object.signal_peer: handle={:#x}, clear={:#x}, set={:#x}",
        handle, clear_mask, set_mask
    );

    if !handle_has_rights(handle, Rights::SignalPeer as u32) {
        return Err(ZxError::ErrAccessDenied);
    }

    if socket::socket_table().contains(HandleValue(handle)) {
        if !syscall_logic::signal_mask_allowed(
            clear_mask,
            set_mask,
            syscall_logic::user_signal_mask(),
        ) {
            return Err(ZxError::ErrInvalidArgs);
        }
        return socket::socket_table()
            .signal_peer(HandleValue(handle), clear_mask, set_mask)
            .map(|_| ());
    }
    if fifo::fifo_table().contains(HandleValue(handle)) {
        if !syscall_logic::signal_mask_allowed(
            clear_mask,
            set_mask,
            syscall_logic::user_signal_mask(),
        ) {
            return Err(ZxError::ErrInvalidArgs);
        }
        return fifo::fifo_table()
            .signal_peer(HandleValue(handle), clear_mask, set_mask)
            .map(|_| ());
    }

    compat::table()
        .signal_peer(HandleValue(handle), clear_mask, set_mask)
        .map(|_| ())
}

/// Zircon sys_object_wait_async implementation.
pub fn sys_object_wait_async(
    handle: u32,
    port_handle: u32,
    key: u64,
    signals: u32,
    options: u32,
) -> ZxResult {
    info!(
        "object.wait_async: handle={:#x}, port={:#x}, signals={:#x}",
        handle, port_handle, signals
    );

    if !crate::kernel_objects::port_logic::wait_async_options_valid(
        options,
        port::WAIT_ASYNC_OPTIONS_MASK,
        port::WAIT_ASYNC_TIMESTAMP,
        port::WAIT_ASYNC_BOOT_TIMESTAMP,
    ) || !kernel_object_handle_known(handle)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !handle_has_rights(handle, Rights::Wait as u32)
        || !handle_has_rights(port_handle, Rights::Write as u32)
    {
        return Err(ZxError::ErrAccessDenied);
    }

    let observed = object_signal_state(handle)?;
    port::port_table()
        .queue_signal(
            HandleValue(port_handle),
            HandleValue(handle),
            key,
            observed,
            signals,
            options,
        )
        .map(|_| ())
        .map_err(|err| {
            if err == ZxError::ErrNotFound {
                ZxError::ErrInvalidArgs
            } else {
                err
            }
        })?;
    Ok(())
}

/// Zircon sys_object_get_child placeholder.
pub fn sys_object_get_child(
    handle: u32,
    koid: u64,
    _rights: u32,
    out_handle: &mut u32,
) -> ZxResult {
    if !kernel_object_handle_known(handle) {
        return Err(ZxError::ErrNotFound);
    }
    if !handle_has_rights(handle, Rights::Inspect as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    if koid == 0 || koid == handle as u64 {
        *out_handle = handle;
        Ok(())
    } else {
        Err(ZxError::ErrNotFound)
    }
}

/// Zircon sys_object_get_info implementation
pub fn sys_object_get_info(
    handle: u32,
    topic: u32,
    buffer: usize,
    buffer_size: usize,
    out_actual_size: &mut usize,
) -> ZxResult {
    info!("object.get_info: handle={:#x}, topic={:#x}", handle, topic);

    if !kernel_object_handle_known(handle) || !syscall_logic::user_buffer_valid(buffer, buffer_size)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !handle_has_rights(handle, Rights::Inspect as u32) {
        return Err(ZxError::ErrAccessDenied);
    }

    if topic == socket::OBJECT_INFO_TOPIC_SOCKET {
        let info = socket::socket_table()
            .info(HandleValue(handle))
            .ok_or(ZxError::ErrNotFound)?;
        let info_size = core::mem::size_of::<socket::SocketInfo>();
        *out_actual_size = info_size;
        if buffer_size >= info_size {
            zx_write_pod(buffer, &info)?;
        }
        return Ok(());
    }

    *out_actual_size = core::mem::size_of::<u64>();
    if buffer_size >= core::mem::size_of::<u64>() {
        zx_write_pod(buffer, &(((topic as u64) << 32) | handle as u64))?;
    }
    Ok(())
}

/// Zircon sys_object_get_property implementation
pub fn sys_object_get_property(
    handle: u32,
    prop_id: u32,
    buffer: usize,
    buffer_size: usize,
) -> ZxResult {
    info!(
        "object.get_property: handle={:#x}, prop={:#x}",
        handle, prop_id
    );

    if !kernel_object_handle_known(handle)
        || !syscall_logic::user_buffer_valid(buffer, buffer_size)
        || buffer_size < core::mem::size_of::<u64>()
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !handle_has_rights(handle, Rights::GetProperty as u32) {
        return Err(ZxError::ErrAccessDenied);
    }

    let value = socket::socket_table()
        .property(HandleValue(handle), prop_id)
        .or_else(|| compat::table().property(HandleValue(handle)))
        .unwrap_or_else(|| memory_state().get_property_value(handle));
    zx_write_pod(buffer, &value)?;
    Ok(())
}

/// Zircon sys_object_set_property implementation
pub fn sys_object_set_property(
    handle: u32,
    prop_id: u32,
    buffer: usize,
    buffer_size: usize,
) -> ZxResult {
    info!(
        "object.set_property: handle={:#x}, prop={:#x}",
        handle, prop_id
    );

    if !kernel_object_handle_known(handle)
        || !syscall_logic::user_buffer_valid(buffer, buffer_size)
        || buffer_size < core::mem::size_of::<u64>()
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !handle_has_rights(handle, Rights::SetProperty as u32) {
        return Err(ZxError::ErrAccessDenied);
    }

    let value = zx_read_pod::<u64>(buffer)?;
    match socket::socket_table().set_property(HandleValue(handle), prop_id, value) {
        Ok(true) => return Ok(()),
        Ok(false) => {}
        Err(e) => return Err(e),
    }
    if !compat::table().set_property(HandleValue(handle), value) {
        memory_state().set_property_value(handle, value);
    }
    Ok(())
}

pub fn sys_object_set_profile(handle: u32, profile: u32, _options: u32) -> ZxResult {
    if !kernel_object_handle_known(handle) || !kernel_object_handle_known(profile) {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !handle_has_rights(handle, Rights::SetProperty as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    Ok(())
}

// ============================================================================
// Lightweight Zircon Compatibility Objects
// ============================================================================

pub fn sys_event_create(options: u32, out_handle: &mut u32) -> ZxResult {
    if options != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    *out_handle = compat::create_object(ObjectType::Event)?.0;
    Ok(())
}

pub fn sys_eventpair_create(
    options: u32,
    out_handle0: &mut u32,
    out_handle1: &mut u32,
) -> ZxResult {
    if options != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    let (h0, h1) = compat::create_pair(ObjectType::EventPair)?;
    *out_handle0 = h0.0;
    *out_handle1 = h1.0;
    Ok(())
}

pub fn sys_socket_create(options: u32, out_handle0: &mut u32, out_handle1: &mut u32) -> ZxResult {
    let (h0, h1) = socket::socket_table().create_pair(options)?;
    *out_handle0 = h0.0;
    *out_handle1 = h1.0;
    Ok(())
}

pub fn sys_socket_write(
    handle: u32,
    options: u32,
    buffer: usize,
    len: usize,
    out_actual: &mut usize,
) -> ZxResult {
    if options != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    let bytes = zx_read_bytes(buffer, len)?;
    *out_actual = socket::socket_table().write(HandleValue(handle), &bytes)?;
    Ok(())
}

pub fn sys_socket_read(
    handle: u32,
    options: u32,
    buffer: usize,
    len: usize,
    out_actual: &mut usize,
) -> ZxResult {
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| ZxError::ErrNoMemory)?;
    out.resize(len, 0);
    *out_actual = socket::socket_table().read(HandleValue(handle), options, &mut out)?;
    if *out_actual != 0 {
        zx_write_bytes(buffer, &out[..*out_actual])?;
    }
    Ok(())
}

pub fn sys_socket_share(handle: u32, socket_to_share: u32) -> ZxResult {
    socket::socket_table().share(HandleValue(handle), HandleValue(socket_to_share))
}

pub fn sys_socket_accept(handle: u32, out_handle: &mut u32) -> ZxResult {
    *out_handle = socket::socket_table().accept(HandleValue(handle))?.0;
    Ok(())
}

pub fn sys_socket_shutdown(handle: u32, options: u32) -> ZxResult {
    socket::socket_table().shutdown(HandleValue(handle), options)
}

pub fn sys_fifo_create(
    elem_count: usize,
    elem_size: usize,
    options: u32,
    out_handle0: &mut u32,
    out_handle1: &mut u32,
) -> ZxResult {
    let (h0, h1) = fifo::fifo_table().create_pair(elem_count, elem_size, options)?;
    *out_handle0 = h0.0;
    *out_handle1 = h1.0;
    Ok(())
}

pub fn sys_fifo_write(
    handle: u32,
    elem_size: usize,
    buffer: usize,
    count: usize,
    out_actual: &mut usize,
) -> ZxResult {
    let byte_len = fifo_logic::transfer_bytes(elem_size, count).ok_or(ZxError::ErrOutOfRange)?;
    if elem_size == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    let bytes = zx_read_bytes(buffer, byte_len)?;
    *out_actual = fifo::fifo_table().write(HandleValue(handle), elem_size, &bytes)?;
    Ok(())
}

pub fn sys_fifo_read(
    handle: u32,
    elem_size: usize,
    buffer: usize,
    count: usize,
    out_actual: &mut usize,
) -> ZxResult {
    let byte_len = fifo_logic::transfer_bytes(elem_size, count).ok_or(ZxError::ErrOutOfRange)?;
    if elem_size == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    let mut out = Vec::new();
    out.try_reserve_exact(byte_len)
        .map_err(|_| ZxError::ErrNoMemory)?;
    out.resize(byte_len, 0);
    *out_actual = fifo::fifo_table().read(HandleValue(handle), elem_size, &mut out)?;
    let written = (*out_actual).saturating_mul(elem_size);
    if written != 0 {
        zx_write_bytes(buffer, &out[..written.min(out.len())])?;
    }
    Ok(())
}

pub fn sys_port_create(options: u32, out_handle: &mut u32) -> ZxResult {
    *out_handle = port::port_table().create(options)?.0;
    Ok(())
}

pub fn sys_port_queue(port_handle: u32, packet: usize) -> ZxResult {
    if !port::port_table().contains(HandleValue(port_handle))
        || !crate::kernel_objects::port_logic::packet_ptr_valid(packet, port::PORT_PACKET_SIZE)
        || !syscall_logic::user_buffer_valid(packet, port::PORT_PACKET_SIZE)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    let queued = zx_read_pod::<port::PortPacket>(packet)?;
    port::port_table().queue(HandleValue(port_handle), queued)?;
    Ok(())
}

pub fn sys_port_wait(port_handle: u32, deadline: u64, packet: usize) -> ZxResult {
    if !port::port_table().contains(HandleValue(port_handle))
        || !crate::kernel_objects::port_logic::packet_ptr_valid(packet, port::PORT_PACKET_SIZE)
        || !syscall_logic::user_buffer_valid(packet, port::PORT_PACKET_SIZE)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    let received = port::port_table().wait(HandleValue(port_handle), deadline)?;
    zx_write_pod(packet, &received)?;
    Ok(())
}

pub fn sys_port_cancel(port_handle: u32, source: u32, key: u64) -> ZxResult<u32> {
    if !port::port_table().contains(HandleValue(port_handle)) || !kernel_object_handle_known(source)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    port::port_table().cancel(HandleValue(port_handle), HandleValue(source), key)
}

pub fn sys_profile_create(
    _root_resource: u32,
    options: u32,
    _profile: usize,
    out_handle: &mut u32,
) -> ZxResult {
    if options != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    *out_handle = compat::create_object(ObjectType::Profile)?.0;
    Ok(())
}

pub fn sys_timer_create(options: u32, _clock_id: u32, out_handle: &mut u32) -> ZxResult {
    if !syscall_logic::zircon_timer_options_valid(options, ZX_TIMER_OPTIONS_MASK) {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !crate::kernel_lowlevel::kernel_budget::heap_room_for(
        crate::kernel_lowlevel::kernel_budget::object_bytes(),
    ) {
        return Err(ZxError::ErrNoMemory);
    }
    *out_handle = compat::create_object_with_options(ObjectType::Timer, options)?.0;
    Ok(())
}

pub fn sys_timer_set(handle: u32, deadline: u64, slack: i64) -> ZxResult {
    if slack < 0 || !compat::table().is_type(HandleValue(handle), ObjectType::Timer) {
        return Err(ZxError::ErrInvalidArgs);
    }

    let now = monotonic_nanos();
    let set_mask = if syscall_logic::zircon_timer_deadline_expired(deadline, now) {
        ZX_TIMER_SIGNALED
    } else {
        0
    };

    if !compat::table().set_state_value(HandleValue(handle), deadline) {
        return Err(ZxError::ErrNotFound);
    }
    compat::table()
        .update_signals(HandleValue(handle), ZX_TIMER_SIGNALED, set_mask)
        .ok_or(ZxError::ErrNotFound)?;
    Ok(())
}

pub fn sys_timer_cancel(handle: u32) -> ZxResult {
    if !compat::table().is_type(HandleValue(handle), ObjectType::Timer) {
        return Err(ZxError::ErrInvalidArgs);
    }
    let _ = compat::table().set_state_value(HandleValue(handle), 0);
    if compat::table()
        .update_signals(HandleValue(handle), ZX_TIMER_SIGNALED, 0)
        .is_some()
    {
        Ok(())
    } else {
        Err(ZxError::ErrNotFound)
    }
}

pub fn sys_debuglog_create(_resource: u32, options: u32, out_handle: &mut u32) -> ZxResult {
    if !syscall_logic::zircon_debuglog_create_options_valid(
        options,
        ZX_DEBUGLOG_CREATE_OPTIONS_MASK,
    ) {
        return Err(ZxError::ErrInvalidArgs);
    }
    *out_handle = compat::create_object_with_options(ObjectType::DebugLog, options)?.0;
    Ok(())
}

pub fn sys_debuglog_write(handle: u32, options: u32, buffer: usize, len: usize) -> ZxResult {
    if !syscall_logic::zircon_debuglog_io_options_valid(options, ZX_DEBUGLOG_OPTIONS_MASK)
        || !compat::table().is_type(HandleValue(handle), ObjectType::DebugLog)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    let bytes = zx_read_bytes(buffer, len)?;
    let _ = compat::table().write_bytes(HandleValue(handle), &bytes)?;
    Ok(())
}

pub fn sys_debuglog_read(handle: u32, options: u32, buffer: usize, len: usize) -> ZxResult<usize> {
    if !syscall_logic::zircon_debuglog_io_options_valid(options, ZX_DEBUGLOG_OPTIONS_MASK)
        || !compat::table().is_type(HandleValue(handle), ObjectType::DebugLog)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| ZxError::ErrNoMemory)?;
    out.resize(len, 0);
    let read = compat::table().read_bytes(HandleValue(handle), &mut out)?;
    if read != 0 {
        zx_write_bytes(buffer, &out[..read.min(out.len())])?;
    }
    Ok(read)
}

pub fn sys_resource_create(
    parent: u32,
    options: u32,
    base: u64,
    size: usize,
    _name: usize,
    name_len: usize,
    out_handle: &mut u32,
) -> ZxResult {
    if options & !ZX_RSRC_KIND_MASK != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    let kind = options & ZX_RSRC_KIND_MASK;
    if kind >= ZX_RSRC_KIND_COUNT {
        return Err(ZxError::ErrInvalidArgs);
    }
    if kind == ZX_RSRC_KIND_ROOT {
        return Err(ZxError::ErrAccessDenied);
    }
    if parent == 0 && crate::syscall::uaccess::el0_syscall_active() {
        return Err(ZxError::ErrAccessDenied);
    }
    let Ok(base_usize) = usize::try_from(base) else {
        return Err(ZxError::ErrInvalidArgs);
    };
    if base_usize.checked_add(size).is_none() {
        return Err(ZxError::ErrInvalidArgs);
    }
    if parent != 0 {
        match handle_known_type(parent) {
            Some(ObjectType::Resource) => {
                let parent_handle = HandleValue(parent);
                let parent_kind = compat::table()
                    .options(parent_handle)
                    .unwrap_or(0)
                    & ZX_RSRC_KIND_MASK;
                if parent_kind != ZX_RSRC_KIND_ROOT && parent_kind != kind {
                    return Err(ZxError::ErrAccessDenied);
                }
                if parent_kind != ZX_RSRC_KIND_ROOT {
                    let parent_base = compat::table().property(parent_handle).unwrap_or(0) as usize;
                    let parent_size =
                        compat::table().state_value(parent_handle).unwrap_or(0) as usize;
                    if !crate::kernel_objects::object_logic::range_within(
                        base as usize,
                        size,
                        parent_base,
                        parent_size,
                    ) {
                        return Err(ZxError::ErrAccessDenied);
                    }
                }
            }
            Some(_) => return Err(ZxError::ErrWrongType),
            None => return Err(ZxError::ErrBadHandle),
        }
    }
    if name_len > 32 {
        return Err(ZxError::ErrOutOfRange);
    }
    let handle = compat::create_object_with_options(ObjectType::Resource, kind)?;
    let _ = compat::table().set_property(handle, base);
    let _ = compat::table().set_state_value(handle, size as u64);
    *out_handle = handle.0;
    Ok(())
}

pub fn sys_cprng_draw_once(buffer: usize, len: usize) -> ZxResult {
    if len == 0 {
        return Ok(());
    }
    let seed = monotonic_nanos() as u8;
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| ZxError::ErrNoMemory)?;
    for index in 0..len {
        out.push(
            seed.wrapping_add((index as u8).wrapping_mul(17))
                .wrapping_add(0x5A),
        );
    }
    zx_write_bytes(buffer, &out)
}

pub fn sys_cprng_add_entropy(buffer: usize, len: usize) -> ZxResult {
    if syscall_logic::user_buffer_valid(buffer, len) {
        Ok(())
    } else {
        Err(ZxError::ErrInvalidArgs)
    }
}

pub fn sys_debug_read(buffer: usize, len: usize) -> ZxResult<usize> {
    if len != 0 {
        let mut zeros = Vec::new();
        zeros
            .try_reserve_exact(len)
            .map_err(|_| ZxError::ErrNoMemory)?;
        zeros.resize(len, 0);
        zx_write_bytes(buffer, &zeros)?;
    }
    Ok(0)
}

pub fn sys_debug_write(buffer: usize, len: usize) -> ZxResult {
    if !syscall_logic::user_buffer_valid(buffer, len) {
        return Err(ZxError::ErrInvalidArgs);
    }
    sys_write(1, buffer, len)
        .map(|_| ())
        .map_err(|_| ZxError::ErrInvalidArgs)
}

pub fn sys_debug_send_command(buffer: usize, len: usize) -> ZxResult {
    if syscall_logic::user_buffer_valid(buffer, len) {
        Ok(())
    } else {
        Err(ZxError::ErrInvalidArgs)
    }
}

pub fn sys_ktrace_read(handle: u32, buffer: usize, len: usize, out_actual: &mut usize) -> ZxResult {
    if handle != 0 && !kernel_object_handle_known(handle) {
        return Err(ZxError::ErrNotFound);
    }
    *out_actual = sys_debug_read(buffer, len)?;
    Ok(())
}

pub fn sys_ktrace_control(_handle: u32, _action: u32, _options: u32, _ptr: usize) -> ZxResult {
    Ok(())
}

pub fn sys_ktrace_write(_handle: u32, _id: u32, _arg0: u64, _arg1: u64) -> ZxResult {
    Ok(())
}

pub fn sys_mtrace_control(
    _handle: u32,
    _kind: u32,
    _action: u32,
    _options: u32,
    _ptr: usize,
) -> ZxResult {
    Ok(())
}

pub fn sys_system_get_event(
    _root_resource: u32,
    event_kind: u32,
    out_handle: &mut u32,
) -> ZxResult {
    if !syscall_logic::zircon_system_event_kind_valid(event_kind, ZX_SYSTEM_EVENT_KIND_MAX) {
        return Err(ZxError::ErrInvalidArgs);
    }
    *out_handle = compat::create_object(ObjectType::Event)?.0;
    Ok(())
}

pub fn sys_create_exception_channel(task: u32, options: u32, out_handle: &mut u32) -> ZxResult {
    if !syscall_logic::zircon_exception_channel_options_valid(
        options,
        ZX_EXCEPTION_CHANNEL_OPTIONS_MASK,
    ) || !kernel_object_handle_known(task)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    let mut h0 = 0u32;
    let mut h1 = 0u32;
    sys_channel_create(0, &mut h0, &mut h1)?;
    let exception = match compat::create_object(ObjectType::Exception) {
        Ok(handle) => handle.0,
        Err(error) => {
            let _ = sys_handle_close(h0);
            let _ = sys_handle_close(h1);
            return Err(error);
        }
    };
    // Deliver a stub exception report so kernel-thread `testsc` can exercise
    // get_thread/get_process/resume without waiting for a real fault.
    let packet = [0u8; 8];
    if let Err(error) = sys_channel_write(
        h1,
        0,
        packet.as_ptr() as usize,
        packet.len(),
        &exception as *const u32 as usize,
        1,
    ) {
        let _ = sys_handle_close(h0);
        let _ = sys_handle_close(h1);
        let _ = sys_handle_close(exception);
        return Err(error);
    }
    let _ = sys_handle_close(h1);
    *out_handle = h0;
    Ok(())
}

pub fn sys_exception_get_thread(exception: u32, out_handle: &mut u32) -> ZxResult {
    if !compat::table().is_type(HandleValue(exception), ObjectType::Exception) {
        return Err(ZxError::ErrNotFound);
    }
    *out_handle = compat::create_object(ObjectType::Thread)?.0;
    Ok(())
}

pub fn sys_exception_get_process(exception: u32, out_handle: &mut u32) -> ZxResult {
    if !compat::table().is_type(HandleValue(exception), ObjectType::Exception) {
        return Err(ZxError::ErrNotFound);
    }
    *out_handle = compat::create_object(ObjectType::Process)?.0;
    Ok(())
}

pub fn sys_iommu_create(
    _resource: u32,
    type_: u32,
    desc: usize,
    desc_size: usize,
    out_handle: &mut u32,
) -> ZxResult {
    if desc_size != 0 && desc == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    if type_ != 0 {
        return Err(ZxError::ErrNotSupported);
    }
    *out_handle = compat::create_object(ObjectType::Iommu)?.0;
    Ok(())
}

pub fn sys_bti_create(iommu: u32, options: u32, _bti_id: u64, out_handle: &mut u32) -> ZxResult {
    if options != 0 || !kernel_object_handle_known(iommu) {
        return Err(ZxError::ErrInvalidArgs);
    }
    *out_handle = compat::create_object(ObjectType::Bti)?.0;
    Ok(())
}

const ZX_BTI_PERM_READ: u32 = 1 << 0;
const ZX_BTI_PERM_WRITE: u32 = 1 << 1;
const ZX_BTI_PIN_OPTIONS_MASK: u32 = 0x1F;

pub fn sys_bti_pin(
    bti: u32,
    options: u32,
    vmo: u32,
    offset: usize,
    size: usize,
    addrs: usize,
    addrs_count: usize,
    out_handle: &mut u32,
) -> ZxResult {
    // M1: there is no IOMMU map yet. EL0 must not pin, and a non-BTI handle
    // must not be treated as one. Kernel callers still get the offset list.
    if crate::syscall::uaccess::el0_syscall_active() {
        return Err(ZxError::ErrNotSupported);
    }
    match handle_known_type(bti) {
        Some(ObjectType::Bti) => {}
        Some(_) => return Err(ZxError::ErrWrongType),
        None => return Err(ZxError::ErrBadHandle),
    }
    if options & !ZX_BTI_PIN_OPTIONS_MASK != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !compat::table().has_rights(HandleValue(bti), Rights::Map as u32) {
        return Err(ZxError::ErrAccessDenied);
    }
    let vmo_len = memory_state()
        .get_vmo(vmo)
        .map(|object| object.size)
        .ok_or(ZxError::ErrNotFound)?;
    let mut required = Rights::Map as u32;
    if options & ZX_BTI_PERM_READ != 0 {
        required |= Rights::Read as u32;
    }
    if options & ZX_BTI_PERM_WRITE != 0 {
        required |= Rights::Write as u32;
    }
    if !memory_state().handle_has_rights(vmo, required) {
        return Err(ZxError::ErrAccessDenied);
    }
    if size == 0 || !page_aligned(offset) || !page_aligned(size) {
        return Err(ZxError::ErrInvalidArgs);
    }
    match offset.checked_add(size) {
        Some(end) if end <= vmo_len => {}
        _ => return Err(ZxError::ErrOutOfRange),
    }
    if addrs_count != 0 && (addrs == 0 || addrs_count != size / PAGE_SIZE) {
        return Err(ZxError::ErrInvalidArgs);
    }
    for index in 0..addrs_count {
        let slot = addrs
            .checked_add(index.saturating_mul(core::mem::size_of::<u64>()))
            .ok_or(ZxError::ErrInvalidArgs)?;
        let phys = offset
            .checked_add(index.saturating_mul(PAGE_SIZE))
            .ok_or(ZxError::ErrInvalidArgs)?;
        zx_write_pod(slot, &(phys as u64))?;
    }
    *out_handle = compat::create_object(ObjectType::Pmt)?.0;
    Ok(())
}

pub fn sys_pmt_unpin(pmt: u32) -> ZxResult {
    sys_handle_close(pmt).or(Ok(()))
}

pub fn sys_bti_release_quarantine(bti: u32) -> ZxResult {
    if kernel_object_handle_known(bti) {
        Ok(())
    } else {
        Err(ZxError::ErrNotFound)
    }
}

pub fn sys_pc_firmware_tables(_resource: u32, acpi_rsdp_ptr: usize, smbios_ptr: usize) -> ZxResult {
    if acpi_rsdp_ptr != 0 {
        zx_write_pod(acpi_rsdp_ptr, &0u64)?;
    }
    if smbios_ptr != 0 {
        zx_write_pod(smbios_ptr, &0u64)?;
    }
    Ok(())
}

pub fn sys_framebuffer_get_info(info: usize) -> ZxResult {
    if info == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    zx_zero(info, 32)?;
    Ok(())
}

pub fn sys_framebuffer_set_range(_vmo: u32, _len: usize, _format: u32) -> ZxResult {
    Ok(())
}

pub fn sys_interrupt_create(
    _resource: u32,
    _src_num: usize,
    _options: u32,
    out_handle: &mut u32,
) -> ZxResult {
    *out_handle = compat::create_object(ObjectType::Interrupt)?.0;
    Ok(())
}

pub fn sys_interrupt_bind(interrupt: u32, port: u32, _key: u64, _options: u32) -> ZxResult {
    if !kernel_object_handle_known(interrupt) || !kernel_object_handle_known(port) {
        return Err(ZxError::ErrInvalidArgs);
    }
    Ok(())
}

pub fn sys_interrupt_bind_vcpu(interrupt: u32, vcpu: u32, _options: u32) -> ZxResult {
    if !kernel_object_handle_known(interrupt) || !kernel_object_handle_known(vcpu) {
        return Err(ZxError::ErrInvalidArgs);
    }
    Ok(())
}

pub fn sys_interrupt_trigger(interrupt: u32, _options: u32, _timestamp: i64) -> ZxResult {
    if compat::table()
        .update_signals(HandleValue(interrupt), 0, ZX_USER_SIGNAL_0)
        .is_some()
    {
        Ok(())
    } else {
        Err(ZxError::ErrNotFound)
    }
}

pub fn sys_interrupt_ack(interrupt: u32) -> ZxResult {
    if compat::table()
        .update_signals(HandleValue(interrupt), ZX_USER_SIGNAL_0, 0)
        .is_some()
    {
        Ok(())
    } else {
        Err(ZxError::ErrNotFound)
    }
}

pub fn sys_interrupt_destroy(interrupt: u32) -> ZxResult {
    sys_handle_close(interrupt)
}

pub fn sys_interrupt_wait(interrupt: u32, out_timestamp: usize) -> ZxResult {
    if !kernel_object_handle_known(interrupt) {
        return Err(ZxError::ErrNotFound);
    }
    if out_timestamp != 0 {
        zx_write_pod(out_timestamp, &(monotonic_nanos() as i64))?;
    }
    Ok(())
}

pub fn sys_pci_add_subtract_io_range(
    _handle: u32,
    _mmio: bool,
    _base: u64,
    _len: u64,
    _add: bool,
) -> ZxResult {
    Ok(())
}

pub fn sys_pci_cfg_pio_rw(
    _handle: u32,
    _bus: u8,
    _dev: u8,
    _func: u8,
    _offset: u8,
    _value_ptr: usize,
    _width: usize,
    _write: bool,
) -> ZxResult {
    Ok(())
}

pub fn sys_pci_init(_handle: u32, _init_buf: usize, _len: u32) -> ZxResult {
    Ok(())
}

pub fn sys_pci_map_interrupt(_dev: u32, _irq: i32, out_handle: &mut u32) -> ZxResult {
    *out_handle = compat::create_object(ObjectType::Interrupt)?.0;
    Ok(())
}

pub fn sys_pci_get_nth_device(
    _handle: u32,
    _index: u32,
    out_info: usize,
    out_handle: &mut u32,
) -> ZxResult {
    if out_info != 0 {
        zx_zero(out_info, 64)?;
    }
    *out_handle = compat::create_object(ObjectType::PciDevice)?.0;
    Ok(())
}

pub fn sys_pci_get_bar(
    handle: u32,
    _bar_num: u32,
    out_bar: usize,
    out_handle: &mut u32,
) -> ZxResult {
    if !kernel_object_handle_known(handle) {
        return Err(ZxError::ErrNotFound);
    }
    if out_bar != 0 {
        zx_zero(out_bar, 24)?;
    }
    let mut vmo = 0u32;
    sys_vmo_create(PAGE_SIZE as u64, 0, &mut vmo)?;
    *out_handle = vmo;
    Ok(())
}

pub fn sys_pci_enable_bus_master(handle: u32, _enable: bool) -> ZxResult {
    if kernel_object_handle_known(handle) {
        Ok(())
    } else {
        Err(ZxError::ErrNotFound)
    }
}

pub fn sys_pci_query_irq_mode(handle: u32, _mode: u32, out_max_irqs: usize) -> ZxResult {
    if !kernel_object_handle_known(handle) {
        return Err(ZxError::ErrNotFound);
    }
    if out_max_irqs != 0 {
        zx_write_pod(out_max_irqs, &1u32)?;
    }
    Ok(())
}

pub fn sys_pci_set_irq_mode(handle: u32, _mode: u32, _requested_irq_count: u32) -> ZxResult {
    if kernel_object_handle_known(handle) {
        Ok(())
    } else {
        Err(ZxError::ErrNotFound)
    }
}

pub fn sys_pci_reset_device(handle: u32) -> ZxResult {
    if kernel_object_handle_known(handle) {
        Ok(())
    } else {
        Err(ZxError::ErrNotFound)
    }
}

pub fn sys_pci_config_read(handle: u32, _offset: usize, _width: usize, out_val: usize) -> ZxResult {
    if !kernel_object_handle_known(handle) {
        return Err(ZxError::ErrNotFound);
    }
    if out_val != 0 {
        zx_write_pod(out_val, &0u32)?;
    }
    Ok(())
}

pub fn sys_pci_config_write(handle: u32, _offset: usize, _width: usize, _value: u32) -> ZxResult {
    if kernel_object_handle_known(handle) {
        Ok(())
    } else {
        Err(ZxError::ErrNotFound)
    }
}

pub fn sys_smc_call(handle: u32, parameters: usize, out_smc_result: usize) -> ZxResult {
    if handle != 0 && !compat::table().is_type(HandleValue(handle), ObjectType::Resource) {
        return Err(ZxError::ErrNotFound);
    }
    if !syscall_logic::user_buffer_valid(parameters, ZX_SMC_PARAMETERS_SIZE)
        || !syscall_logic::user_buffer_valid(out_smc_result, ZX_SMC_RESULT_SIZE)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    zx_zero(out_smc_result, ZX_SMC_RESULT_SIZE)?;
    Ok(())
}

pub fn sys_guest_create(
    _resource: u32,
    options: u32,
    guest_handle: &mut u32,
    vmar_handle: &mut u32,
) -> ZxResult {
    if !syscall_logic::zircon_hypervisor_options_valid(options, ZX_HYPERVISOR_OPTIONS_MASK) {
        return Err(ZxError::ErrInvalidArgs);
    }
    *guest_handle = compat::create_object_with_options(ObjectType::Guest, options)?.0;
    let state = memory_state();
    let handle = state.alloc_object_handle(ObjectType::Vmar);
    let mut guest_vmar = Vmar::new(0, ZX_GUEST_PHYS_LIMIT as usize);
    guest_vmar.handle = HandleValue(handle);
    state.vmars.push(VmarRecord {
        handle,
        vmar: guest_vmar,
    });
    *vmar_handle = handle;
    Ok(())
}

pub fn sys_guest_set_trap(
    handle: u32,
    kind: u32,
    addr: u64,
    size: u64,
    port_handle: u32,
    key: u64,
) -> ZxResult {
    if !compat::table().is_type(HandleValue(handle), ObjectType::Guest) {
        return Err(ZxError::ErrNotFound);
    }
    if !syscall_logic::zircon_guest_trap_kind_valid(kind, ZX_GUEST_TRAP_KIND_MAX)
        || !syscall_logic::zircon_guest_trap_range_valid(addr, size, ZX_GUEST_PHYS_LIMIT)
        || !syscall_logic::zircon_guest_trap_alignment_valid(
            kind,
            addr,
            size,
            ZX_GUEST_TRAP_BELL,
            ZX_GUEST_TRAP_MEM,
            PAGE_SIZE as u64,
        )
        || (port_handle != INVALID_HANDLE && !port::port_table().contains(HandleValue(port_handle)))
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    let trap_is_page_backed = syscall_logic::zircon_guest_trap_is_bell(kind, ZX_GUEST_TRAP_BELL)
        || syscall_logic::zircon_guest_trap_is_mem(kind, ZX_GUEST_TRAP_MEM);
    let trap_encoding = ((kind as u64) << 56) | (key & 0x00ff_ffff_ffff_ffff);
    let modeled_trap = if trap_is_page_backed {
        trap_encoding | 1
    } else {
        trap_encoding
    };
    let _ = compat::table().set_state_value(HandleValue(handle), modeled_trap);
    Ok(())
}

pub fn sys_vcpu_create(
    guest_handle: u32,
    options: u32,
    entry: u64,
    out_handle: &mut u32,
) -> ZxResult {
    if !syscall_logic::zircon_hypervisor_options_valid(options, ZX_HYPERVISOR_OPTIONS_MASK)
        || !compat::table().is_type(HandleValue(guest_handle), ObjectType::Guest)
        || !syscall_logic::zircon_vcpu_entry_valid(entry, ZX_VCPU_ENTRY_ALIGNMENT)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    let handle = compat::create_object_with_options(ObjectType::Vcpu, options)?;
    let _ = compat::table().set_state_value(handle, entry);
    *out_handle = handle.0;
    Ok(())
}

pub fn sys_vcpu_resume(handle: u32, user_packet: usize) -> ZxResult {
    if !compat::table().is_type(HandleValue(handle), ObjectType::Vcpu) {
        return Err(ZxError::ErrNotFound);
    }
    if !syscall_logic::user_buffer_valid(user_packet, ZX_VCPU_PACKET_SIZE) {
        return Err(ZxError::ErrInvalidArgs);
    }
    if user_packet != 0 {
        zx_zero(user_packet, ZX_VCPU_PACKET_SIZE)?;
    }
    Ok(())
}

pub fn sys_vcpu_interrupt(handle: u32, vector: u32) -> ZxResult {
    if !compat::table().is_type(HandleValue(handle), ObjectType::Vcpu) {
        Err(ZxError::ErrNotFound)
    } else if !syscall_logic::zircon_vcpu_interrupt_vector_valid(
        vector,
        ZX_VCPU_INTERRUPT_VECTOR_MAX,
    ) {
        Err(ZxError::ErrInvalidArgs)
    } else {
        let _ = compat::table().set_state_value(HandleValue(handle), vector as u64);
        Ok(())
    }
}

pub fn sys_vcpu_read_state(
    handle: u32,
    kind: u32,
    user_buffer: usize,
    buffer_size: usize,
) -> ZxResult {
    if !compat::table().is_type(HandleValue(handle), ObjectType::Vcpu)
        || !syscall_logic::zircon_vcpu_read_state_args_valid(
            kind,
            buffer_size,
            ZX_VCPU_STATE,
            ZX_VCPU_STATE_SIZE,
        )
        || !syscall_logic::user_buffer_valid(user_buffer, buffer_size)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    if buffer_size != 0 {
        zx_zero(user_buffer, buffer_size)?;
    }
    Ok(())
}

pub fn sys_vcpu_write_state(
    handle: u32,
    kind: u32,
    user_buffer: usize,
    buffer_size: usize,
) -> ZxResult {
    if !compat::table().is_type(HandleValue(handle), ObjectType::Vcpu)
        || !syscall_logic::zircon_vcpu_write_state_args_valid(
            kind,
            buffer_size,
            ZX_VCPU_STATE,
            ZX_VCPU_STATE_SIZE,
            ZX_VCPU_IO,
            ZX_VCPU_IO_SIZE,
        )
        || !syscall_logic::user_buffer_valid(user_buffer, buffer_size)
    {
        return Err(ZxError::ErrInvalidArgs);
    }
    let _ = compat::table().set_state_value(HandleValue(handle), kind as u64);
    Ok(())
}

pub fn sys_system_mexec(_kernel_vmo: u32, _bootimage_vmo: u32) -> ZxResult {
    Ok(())
}

pub fn sys_system_mexec_payload_get(_buffer: usize, _buffer_size: usize) -> ZxResult {
    Ok(())
}

pub fn sys_system_powerctl(_resource: u32, _cmd: u32, _arg: usize) -> ZxResult {
    Ok(())
}

pub fn sys_pager_create(options: u32, out_handle: &mut u32) -> ZxResult {
    if options != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    *out_handle = compat::create_object(ObjectType::Pager)?.0;
    Ok(())
}

pub fn sys_pager_create_vmo(
    pager: u32,
    options: u32,
    _port: u32,
    _key: u64,
    size: usize,
    out_handle: &mut u32,
) -> ZxResult {
    if options != 0 || !kernel_object_handle_known(pager) {
        return Err(ZxError::ErrInvalidArgs);
    }
    sys_vmo_create(size as u64, 0, out_handle)
}

pub fn sys_pager_detach_vmo(pager: u32, vmo: u32) -> ZxResult {
    if !kernel_object_handle_known(pager) || memory_state().get_vmo(vmo).is_none() {
        return Err(ZxError::ErrNotFound);
    }
    Ok(())
}

pub fn sys_pager_supply_pages(
    pager: u32,
    pager_vmo: u32,
    _offset: usize,
    _len: usize,
    aux_vmo: u32,
    _aux_offset: usize,
) -> ZxResult {
    if !kernel_object_handle_known(pager)
        || memory_state().get_vmo(pager_vmo).is_none()
        || memory_state().get_vmo(aux_vmo).is_none()
    {
        return Err(ZxError::ErrNotFound);
    }
    Ok(())
}

pub fn sys_stream_create(
    options: u32,
    vmo_handle: u32,
    _seek: usize,
    out_handle: &mut u32,
) -> ZxResult {
    if options & !0b11 != 0 || memory_state().get_vmo(vmo_handle).is_none() {
        return Err(ZxError::ErrInvalidArgs);
    }
    *out_handle = compat::create_object(ObjectType::Stream)?.0;
    Ok(())
}

pub fn sys_stream_seek(handle: u32, _whence: u32, offset: i64, out_seek: &mut usize) -> ZxResult {
    if !compat::handle_known(HandleValue(handle)) {
        return Err(ZxError::ErrNotFound);
    }
    *out_seek = if offset < 0 { 0 } else { offset as usize };
    Ok(())
}

pub fn sys_stream_writev(
    handle: u32,
    options: u32,
    vector: usize,
    vector_size: usize,
    actual_count: usize,
) -> ZxResult {
    if options & !1 != 0 || !compat::handle_known(HandleValue(handle)) {
        return Err(ZxError::ErrInvalidArgs);
    }
    let written = zircon_iov_write_compat(handle, vector, vector_size)?;
    if actual_count != 0 {
        zx_write_pod(actual_count, &written)?;
    }
    Ok(())
}

pub fn sys_stream_writev_at(
    handle: u32,
    options: u32,
    _offset: usize,
    vector: usize,
    vector_size: usize,
    actual_count: usize,
) -> ZxResult {
    if options != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    sys_stream_writev(handle, 0, vector, vector_size, actual_count)
}

pub fn sys_stream_readv(
    handle: u32,
    options: u32,
    vector: usize,
    vector_size: usize,
    actual_count: usize,
) -> ZxResult {
    if options != 0 || !compat::handle_known(HandleValue(handle)) {
        return Err(ZxError::ErrInvalidArgs);
    }
    let read = zircon_iov_read_compat(handle, vector, vector_size)?;
    if actual_count != 0 {
        zx_write_pod(actual_count, &read)?;
    }
    Ok(())
}

pub fn sys_stream_readv_at(
    handle: u32,
    options: u32,
    _offset: usize,
    vector: usize,
    vector_size: usize,
    actual_count: usize,
) -> ZxResult {
    if options != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    sys_stream_readv(handle, 0, vector, vector_size, actual_count)
}

pub fn sys_futex_wait(
    value_ptr: usize,
    current_value: i32,
    new_owner: u32,
    deadline: u64,
) -> ZxResult {
    futex::FutexTable::validate_ptr(value_ptr)?;
    let observed = observed_futex_i32(value_ptr)?;
    futex::futex_table().wait_with_observed(
        value_ptr,
        observed,
        current_value,
        new_owner,
        deadline,
    )
}

pub fn sys_futex_wake(value_ptr: usize, count: u32) -> ZxResult<u32> {
    futex::futex_table().wake(value_ptr, count)
}

pub fn sys_futex_wake_single_owner(value_ptr: usize) -> ZxResult<u32> {
    sys_futex_wake(value_ptr, 1)
}

pub fn sys_futex_requeue(
    value_ptr: usize,
    wake_count: u32,
    current_value: i32,
    requeue_ptr: usize,
    requeue_count: u32,
    new_requeue_owner: u32,
) -> ZxResult<(u32, u32)> {
    futex::FutexTable::validate_ptr(value_ptr)?;
    let observed = observed_futex_i32(value_ptr)?;
    futex::futex_table().requeue_with_observed(
        value_ptr,
        observed,
        wake_count,
        current_value,
        requeue_ptr,
        requeue_count,
        new_requeue_owner,
    )
}

pub fn sys_futex_get_owner(value_ptr: usize) -> ZxResult<u32> {
    futex::futex_table().get_owner(value_ptr)
}

// ============================================================================
// Time Syscalls
// ============================================================================

/// Zircon sys_clock_get_monotonic implementation
pub fn sys_clock_get_monotonic() -> ZxResult<u64> {
    Ok(monotonic_nanos())
}

pub fn sys_clock_create(options: u32, _args: usize, out_handle: &mut u32) -> ZxResult {
    if !syscall_logic::zircon_clock_create_options_valid(options, ZX_CLOCK_OPT_AUTO_START) {
        return Err(ZxError::ErrInvalidArgs);
    }
    let handle = compat::create_object_with_options(ObjectType::Clock, options)?;
    let synthetic_time = if options & ZX_CLOCK_OPT_AUTO_START != 0 {
        monotonic_nanos()
    } else {
        0
    };
    let _ = compat::table().set_state_value(handle, synthetic_time);
    *out_handle = handle.0;
    Ok(())
}

pub fn sys_clock_get(clock_id: u32, out_time: usize) -> ZxResult {
    if !syscall_logic::zircon_clock_id_supported(clock_id) || out_time == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    zx_write_pod(out_time, &monotonic_nanos())?;
    Ok(())
}

pub fn sys_clock_read(handle: u32, out_time: usize) -> ZxResult {
    if !compat::table().is_type(HandleValue(handle), ObjectType::Clock) || out_time == 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    let stored = compat::table()
        .state_value(HandleValue(handle))
        .unwrap_or(0);
    let value = stored.max(monotonic_nanos());
    zx_write_pod(out_time, &value)?;
    Ok(())
}

pub fn sys_clock_adjust(_resource: u32, clock_id: u32, _offset: u64) -> ZxResult {
    if !syscall_logic::zircon_clock_id_supported(clock_id) {
        Err(ZxError::ErrInvalidArgs)
    } else {
        Ok(())
    }
}

pub fn sys_clock_update(handle: u32, options: u64, _args: usize) -> ZxResult {
    if !syscall_logic::zircon_clock_update_options_valid(options, ZX_CLOCK_UPDATE_OPTIONS_MASK) {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !compat::table().is_type(HandleValue(handle), ObjectType::Clock) {
        return Err(ZxError::ErrNotFound);
    }
    let value = if options & ZX_CLOCK_UPDATE_OPTION_SYNTHETIC_VALUE_VALID != 0 {
        monotonic_nanos()
    } else {
        compat::table()
            .state_value(HandleValue(handle))
            .unwrap_or(0)
    };
    let _ = compat::table().set_state_value(HandleValue(handle), value);
    Ok(())
}

/// Zircon sys_nanosleep implementation
pub fn sys_nanosleep(deadline: u64) -> ZxResult {
    info!("nanosleep: deadline={:#x}", deadline);
    Ok(())
}

/// Linux sys_clock_gettime implementation
pub fn sys_clock_gettime(clock: usize, buf: usize) -> SysResult {
    if !linux_clock_id_valid_for_current(clock) {
        return Err(SysError::EINVAL);
    }
    if buf == 0 {
        return Err(SysError::EFAULT);
    }

    let now = linux_clock_nanoseconds(clock)?;
    let timespec = LinuxTimespec {
        tv_sec: (now / 1_000_000_000) as i64,
        tv_nsec: (now % 1_000_000_000) as i64,
    };
    linux_write_user_timespec_clock_gettime(buf, timespec)
}

pub fn sys_clock_getres(clock: usize, buf: usize) -> SysResult {
    if !linux_clock_id_valid_for_current(clock) {
        return Err(SysError::EINVAL);
    }
    if buf != 0 {
        linux_write_user_timespec(
            buf,
            LinuxTimespec {
                tv_sec: 0,
                tv_nsec: syscall_logic::linux_clock_resolution_nanoseconds(),
            },
        )?;
    }
    Ok(0)
}

pub fn sys_gettimeofday(tv: usize, _tz: usize) -> SysResult {
    if tv != 0 {
        let now = linux_realtime_nanos()?;
        linux_write_user_timeval(
            tv,
            LinuxTimeval {
                tv_sec: (now / 1_000_000_000) as i64,
                tv_usec: ((now % 1_000_000_000) / 1_000) as i64,
            },
        )?;
    }
    Ok(0)
}

pub fn sys_times(buf: usize) -> SysResult {
    let ticks = scheduler::scheduler().get_tick_count() as isize;
    if buf != 0 {
        let pid = linux_resource_pid()?;
        let process_ticks = linux_process_elapsed_ticks(pid);
        let (child_user_ticks, child_system_ticks) = memory_state()
            .process_resources(pid)
            .map(|resources| (resources.child_user_ticks, resources.child_system_ticks))
            .unwrap_or((0, 0));
        linux_write_user_tms(
            buf,
            LinuxTms {
                tms_utime: process_ticks,
                tms_stime: 0,
                tms_cutime: child_user_ticks,
                tms_cstime: child_system_ticks,
            },
        )?;
    }
    Ok(ticks as usize)
}

pub fn sys_getrusage(_who: usize, usage: usize) -> SysResult {
    if usage == 0 {
        return Err(SysError::EFAULT);
    }
    let now = monotonic_nanos().max(1);
    let timeval = LinuxTimeval {
        tv_sec: (now / 1_000_000_000) as i64,
        tv_usec: ((now % 1_000_000_000) / 1_000) as i64,
    };
    linux_write_user_rusage(
        usage,
        LinuxRusage {
            ru_utime: timeval,
            ru_stime: timeval,
            rest: [0; 14],
        },
    )
}

pub fn sys_prlimit64(
    _pid: usize,
    resource: usize,
    new_limit: usize,
    old_limit: usize,
) -> SysResult {
    let old = match resource {
        LINUX_RLIMIT_MEMLOCK => memory_state()
            .process_resources(linux_resource_pid()?)
            .map(|resources| resources.rlimit_memlock)
            .unwrap_or(LINUX_RLIMIT64_UNLIMITED),
        _ => LINUX_RLIMIT64_UNLIMITED,
    };
    let new = if new_limit != 0 {
        let new = linux_read_user_rlimit64(new_limit)?;
        if new.rlim_cur > new.rlim_max {
            return Err(SysError::EINVAL);
        }
        Some(new)
    } else {
        None
    };
    if old_limit != 0 {
        linux_write_user_rlimit64(old_limit, old)?;
    }
    if let Some(new) = new {
        if resource == LINUX_RLIMIT_MEMLOCK {
            let resources = memory_state().process_resources_mut(linux_resource_pid()?);
            resources.rlimit_memlock = new;
        }
    }
    Ok(0)
}

pub fn sys_getrlimit(resource: usize, old_limit: usize) -> SysResult {
    sys_prlimit64(0, resource, 0, old_limit)
}

pub fn sys_setrlimit(resource: usize, new_limit: usize) -> SysResult {
    sys_prlimit64(0, resource, new_limit, 0)
}

pub fn sys_sysinfo(info: usize) -> SysResult {
    if info == 0 {
        return Err(SysError::EFAULT);
    }
    linux_write_user_sysinfo(
        info,
        LinuxSysinfo {
            uptime: (monotonic_nanos() / 1_000_000_000) as isize,
            loads: [0; 3],
            totalram: 1024 * 1024,
            freeram: 512 * 1024,
            sharedram: 0,
            bufferram: 0,
            totalswap: 0,
            freeswap: 0,
            procs: 1,
            pad: 0,
            totalhigh: 0,
            freehigh: 0,
            mem_unit: 1,
        },
    )
}

/// Linux sys_nanosleep implementation
pub fn sys_nanosleep_linux(req: usize) -> SysResult {
    sys_nanosleep_linux_with_rem(req, 0)
}

fn sys_nanosleep_linux_with_rem(req: usize, rem: usize) -> SysResult {
    let requested = linux_read_user_timespec(req)?;
    let now = crate::kernel_lowlevel::timer::get_tick_count();
    let requested_nanoseconds =
        linux_task::linux_sleep_timespec_nanoseconds(requested.tv_sec, requested.tv_nsec)
            .ok_or(SysError::EINVAL)?;
    if requested_nanoseconds != 0 {
        let start_nanoseconds = monotonic_nanos();
        let deadline = start_nanoseconds
            .checked_add(requested_nanoseconds)
            .ok_or(SysError::EOVERFLOW)?;
        if requested_nanoseconds <= LINUX_HIGH_RES_RELATIVE_SLEEP_MAX_NANOS {
            return linux_high_resolution_relative_sleep_until(deadline, rem);
        }
        if syscall_logic::linux_hybrid_sleep_uses_precision_tail(requested_nanoseconds)
            && requested_nanoseconds <= LINUX_HYBRID_RELATIVE_SLEEP_MAX_NANOS
        {
            return linux_hybrid_relative_sleep_until(deadline, requested_nanoseconds, rem);
        }
    }
    let deadline = linux_task::linux_sleep_relative_deadline_ticks(
        now,
        requested.tv_sec,
        requested.tv_nsec,
        LINUX_SIGNAL_TICK_NANOS,
    )
    .ok_or(SysError::EINVAL)?;
    let wait = LinuxSleepWait::relative_waiting(deadline, now, requested_nanoseconds);
    linux_sleep_until(wait, rem)
}

// ============================================================================
// Syscall Number Definitions
// ============================================================================

/// Linux syscall numbers
///
/// The active ARM64 dispatch path uses the explicit `ARM64_SYS_*` constants above for
/// syscalls implemented in SMROS. This enum is kept as a broad name catalog plus the
/// legacy synthetic fork/vfork entries used by direct dispatcher tests.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxSyscall {
    IoSetup = 0,
    IoDestroy = 1,
    IoSubmit = 2,
    IoCancel = 3,
    IoGetevents = 4,
    Setxattr = 5,
    Lsetxattr = 6,
    Fsetxattr = 7,
    Getxattr = 8,
    Lgetxattr = 9,
    Fgetxattr = 10,
    Listxattr = 11,
    Llistxattr = 12,
    Flistxattr = 13,
    Removexattr = 14,
    Lremovexattr = 15,
    Fremovexattr = 16,
    Getcwd = 17,
    LookupDcookie = 18,
    Eventfd2 = 19,
    EpollCreate1 = 20,
    EpollCtl = 21,
    EpollPwait = 22,
    Dup = 23,
    Dup3 = 24,
    Fcntl = 25,
    InotifyInit1 = 26,
    InotifyAddWatch = 27,
    InotifyRmWatch = 28,
    Ioctl = 29,
    IoprioSet = 30,
    IoprioGet = 31,
    Flock = 32,
    Mknodat = 33,
    Mkdirat = 34,
    Unlinkat = 35,
    Symlinkat = 36,
    Linkat = 37,
    Renameat = 38,
    Umount = 39,
    Mount = 40,
    PivotRoot = 41,
    Nfsservctl = 42,
    Statfs = 43,
    Fstatfs = 44,
    Truncate = 45,
    Ftruncate = 46,
    Fallocate = 47,
    Faccessat = 48,
    Chdir = 49,
    Fchdir = 50,
    Chroot = 51,
    Fchmod = 52,
    Fchmodat = 53,
    Fchownat = 54,
    Fchown = 55,
    Openat = 56,
    Close = 57,
    Vhangup = 58,
    Pipe2 = 59,
    Quotactl = 60,
    Getdents64 = 61,
    Lseek = 62,
    Read = 63,
    Write = 64,
    Readv = 65,
    Writev = 66,
    Pread64 = 67,
    Pwrite64 = 68,
    Preadv = 69,
    Pwritev = 70,
    Sendfile = 71,
    Pselect6 = 72,
    Ppoll = 73,
    Signalfd4 = 74,
    Vmsplice = 75,
    Splice = 76,
    Tee = 77,
    Readlinkat = 78,
    Fstatat = 79,
    Fstat = 80,
    Sync = 81,
    Fsync = 82,
    Fdatasync = 83,
    SyncFileRange = 84,
    TimerfdCreate = 85,
    TimerfdSettime = 86,
    TimerfdGettime = 87,
    Utimensat = 88,
    Acct = 89,
    Capget = 90,
    Capset = 91,
    Personality = 92,
    Exit = 93,
    ExitGroup = 94,
    Waitid = 95,
    SetTidAddress = 96,
    Unshare = 97,
    Futex = 98,
    SetRobustList = 99,
    GetRobustList = 100,
    Nanosleep = 101,
    Getitimer = 102,
    Setitimer = 103,
    KexecLoad = 104,
    InitModule = 105,
    DeleteModule = 106,
    TimerCreate = 107,
    TimerGettime = 108,
    TimerGetoverrun = 109,
    TimerDelete = 110,
    ClockSettime = 111,
    ClockGettime = 112,
    ClockGetres = 113,
    ClockNanosleep = 114,
    Syslog = 115,
    Ptrace = 116,
    SchedSetparam = 117,
    SchedSetscheduler = 118,
    SchedGetscheduler = 119,
    SchedGetparam = 120,
    SchedSetaffinity = 121,
    SchedAffinity = 122,
    SchedYield = 123,
    SchedGetPriorityMax = 124,
    SchedGetPriorityMin = 125,
    SchedRrGetInterval = 126,
    RestartSyscall = 127,
    Kill = 128,
    Tkill = 129,
    Tgkill = 130,
    Sigaltstack = 131,
    RtSigaction = 132,
    RtSigprocmask = 133,
    RtSigpending = 134,
    RtSigtimedwait = 135,
    RtSigqueueinfo = 136,
    RtSigreturn = 137,
    Setpriority = 138,
    Getpriority = 139,
    Reboot = 140,
    Setregid = 141,
    Setgid = 142,
    Setreuid = 143,
    Setuid = 144,
    Setresuid = 145,
    Getresuid = 146,
    Setresgid = 147,
    Getresgid = 148,
    Setfsuid = 149,
    Setfsgid = 150,
    Times = 151,
    Setpgid = 152,
    Getpgid = 153,
    Getsid = 154,
    Setsid = 155,
    Getgroups = 156,
    Setgroups = 157,
    Uname = 158,
    Sethostname = 159,
    Setdomainname = 160,
    Getrlimit = 161,
    Setrlimit = 162,
    Getrusage = 163,
    Umask = 164,
    Prctl = 165,
    Getcpu = 166,
    Gettimeofday = 167,
    Settimeofday = 168,
    Adjtimex = 169,
    Getpid = 170,
    Getppid = 171,
    Getuid = 172,
    Geteuid = 173,
    Getgid = 174,
    Getegid = 175,
    Gettid = 176,
    Sysinfo = 177,
    MqOpen = 178,
    MqUnlink = 179,
    MqTimedsend = 180,
    MqTimedreceive = 181,
    MqNotify = 182,
    MqGetsetattr = 183,
    Msgget = 184,
    Msgctl = 185,
    Msgsnd = 186,
    Msgrcv = 187,
    Semget = 188,
    Semctl = 189,
    Semtimedop = 190,
    Semop = 191,
    Shmget = 192,
    Shmctl = 193,
    Shmat = 194,
    Shmdt = 195,
    Socket = 196,
    Socketpair = 197,
    Bind = 198,
    Listen = 199,
    Accept = 200,
    Connect = 201,
    Getsockname = 202,
    Getpeername = 203,
    Sendto = 204,
    Recvfrom = 205,
    Setsockopt = 206,
    Getsockopt = 207,
    Shutdown = 208,
    Sendmsg = 209,
    Recvmsg = 210,
    Readahead = 211,
    Brk = 212,
    Munmap = 213,
    Clone = 214,
    Execve = 215,
    Mmap = 216, // Note: actual number may differ
    Mprotect = 217,
    Mremap = 218,
    Msync = 219,
    Mincore = 220,
    Madvise = 221,
    Accept4 = 222,
    Recvmsg2 = 223,
    // ARM64 specific
    Fork = 1000,
    Vfork = 1001,
}

/// Zircon syscall numbers
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZirconSyscall {
    ClockGet = 0,
    ClockGetNew = 1,
    ClockGetMonotonic = 2,
    Nanosleep = 3,
    ClockAdjust = 4,
    SystemGetEvent = 5,
    HandleClose = 6,
    HandleCloseMany = 7,
    HandleDuplicate = 8,
    HandleReplace = 9,
    ObjectWaitOne = 10,
    ObjectWaitMany = 11,
    ObjectWaitAsync = 12,
    ObjectSignal = 13,
    ObjectSignalPeer = 14,
    ObjectGetProperty = 15,
    ObjectSetProperty = 16,
    ObjectGetInfo = 17,
    ObjectGetChild = 18,
    ObjectSetProfile = 19,
    ChannelCreate = 20,
    ChannelRead = 21,
    ChannelReadEtc = 22,
    ChannelWrite = 23,
    ChannelWriteEtc = 24,
    ChannelCallNoretry = 25,
    ChannelCallFinish = 26,
    SocketCreate = 27,
    SocketWrite = 28,
    SocketRead = 29,
    SocketShare = 30,
    SocketAccept = 31,
    SocketShutdown = 32,
    ThreadExit = 33,
    ThreadCreate = 34,
    ThreadStart = 35,
    ThreadReadState = 36,
    ThreadWriteState = 37,
    ProcessExit = 38,
    ProcessCreate = 39,
    ProcessStart = 40,
    ProcessReadMemory = 41,
    ProcessWriteMemory = 42,
    JobCreate = 43,
    JobSetPolicy = 44,
    TaskBindExceptionPort = 45,
    TaskSuspend = 46,
    TaskSuspendToken = 47,
    TaskResumeFromException = 48,
    TaskCreateExceptionChannel = 49,
    TaskKill = 50,
    ExceptionGetThread = 51,
    ExceptionGetProcess = 52,
    EventCreate = 53,
    EventpairCreate = 54,
    FutexWait = 55,
    FutexWake = 56,
    FutexRequeue = 57,
    FutexWakeSingleOwner = 58,
    FutexRequeueSingleOwner = 59,
    FutexGetOwner = 60,
    PortCreate = 61,
    PortQueue = 62,
    PortWait = 63,
    PortCancel = 64,
    TimerCreate = 65,
    TimerSet = 66,
    TimerCancel = 67,
    VmoCreate = 68,
    VmoRead = 69,
    VmoWrite = 70,
    VmoGetSize = 71,
    VmoSetSize = 72,
    VmoOpRange = 73,
    VmoCreateChild = 74,
    VmoSetCachePolicy = 75,
    VmoReplaceAsExecutable = 76,
    VmarAllocate = 77,
    VmarDestroy = 78,
    VmarMap = 79,
    VmarUnmap = 80,
    VmarProtect = 81,
    CprngDrawOnce = 82,
    CprngAddEntropy = 83,
    FifoCreate = 84,
    FifoRead = 85,
    FifoWrite = 86,
    ProfileCreate = 87,
    DebuglogCreate = 88,
    DebuglogWrite = 89,
    DebuglogRead = 90,
    KtraceRead = 91,
    KtraceControl = 92,
    KtraceWrite = 93,
    MtraceControl = 94,
    DebugRead = 95,
    DebugWrite = 96,
    DebugSendCommand = 97,
    InterruptCreate = 98,
    InterruptBind = 99,
    InterruptWait = 100,
    InterruptDestroy = 101,
    InterruptAck = 102,
    InterruptTrigger = 103,
    InterruptBindVcpu = 104,
    IoportsRequest = 105,
    VmoCreateContiguous = 106,
    VmoCreatePhysical = 107,
    IommuCreate = 108,
    BtiCreate = 109,
    BtiPin = 110,
    BtiReleaseQuarantine = 111,
    PmtUnpin = 112,
    FramebufferGetInfo = 113,
    FramebufferSetRange = 114,
    PciGetNthDevice = 115,
    PciEnableBusMaster = 116,
    PciResetDevice = 117,
    PciConfigRead = 118,
    PciConfigWrite = 119,
    PciCfgPioRw = 120,
    PciGetBar = 121,
    PciMapInterrupt = 122,
    PciQueryIrqMode = 123,
    PciSetIrqMode = 124,
    PciInit = 125,
    PciAddSubtractIoRange = 126,
    PcFirmwareTables = 127,
    SmcCall = 128,
    ResourceCreate = 129,
    GuestCreate = 130,
    GuestSetTrap = 131,
    VcpuCreate = 132,
    VcpuResume = 133,
    VcpuInterrupt = 134,
    VcpuReadState = 135,
    VcpuWriteState = 136,
    SystemMexec = 137,
    SystemMexecPayloadGet = 138,
    SystemPowerctl = 139,
    PagerCreate = 140,
    PagerCreateVmo = 141,
    PagerDetachVmo = 142,
    PagerSupplyPages = 143,
    SyscallTest0 = 144,
    SyscallTest1 = 145,
    SyscallTest2 = 146,
    SyscallTest3 = 147,
    SyscallTest4 = 148,
    SyscallTest5 = 149,
    SyscallTest6 = 150,
    SyscallTest7 = 151,
    SyscallTest8 = 152,
    SyscallTestWrapper = 153,
    Count = 154,
    JobSetCritical = 183,
    StreamCreate = 187,
    StreamWritev = 188,
    StreamWritevAt = 189,
    StreamReadv = 190,
    StreamReadvAt = 191,
    StreamSeek = 192,
    ClockCreate = 197,
    ClockRead = 198,
    ClockUpdate = 199,
    FutexWakeHandleCloseThreadExit = 200,
    VmarUnmapHandleCloseThreadExit = 201,
    SystemGetEventCompat = 202,
    TaskCreateExceptionChannelCompat = 203,
    BtiReleaseQuarantineCompat = 204,
    PcFirmwareTablesCompat = 205,
    InterruptTriggerCompat = 206,
    InterruptDestroyCompat = 207,
    InterruptAckCompat = 208,
    ExceptionGetThreadCompat = 209,
    ExceptionGetProcessCompat = 210,
    IoportsRequestCompat = 211,
}

// ============================================================================
// Syscall Dispatcher
// ============================================================================

fn linux_errno_result(errno: i32) -> SysResult {
    match errno {
        1 => Err(SysError::EPERM),
        22 => Err(SysError::EINVAL),
        _ => Err(SysError::ENOSYS),
    }
}

fn sys_personality(persona: usize) -> SysResult {
    match syscall_logic::linux_personality_errno(persona as u32) {
        Some(errno) => linux_errno_result(errno),
        None => Ok(0),
    }
}

/// Audited table stubs. Security entries fail closed. Harmless entries still
/// return 0. An uncertain entry would too, but none remain. An unclassified
/// number in this path is ENOSYS.
fn linux_audited_stub_result(syscall_num: u32) -> SysResult {
    match syscall_logic::linux_audited_stub(syscall_num) {
        Some(syscall_logic::LinuxAuditedStub::FailClosed(errno)) => linux_errno_result(errno),
        // personality(2) is dispatched with its argument. Reaching here means
        // the persona was not checked, so refuse it.
        Some(syscall_logic::LinuxAuditedStub::Personality) => Err(SysError::EINVAL),
        Some(syscall_logic::LinuxAuditedStub::Harmless)
        | Some(syscall_logic::LinuxAuditedStub::Uncertain) => Ok(0),
        None => Err(SysError::ENOSYS),
    }
}

/// Dispatch a Linux syscall
pub fn dispatch_linux_syscall(syscall_num: u32, args: [usize; 6]) -> SysResult {
    let result = match syscall_num {
        ARM64_SYS_SETXATTR | ARM64_SYS_LSETXATTR => {
            sys_xattr_path(args[0], args[1], args[2], args[3])
        }
        ARM64_SYS_FSETXATTR => sys_xattr_fd(args[0], args[1], args[2], args[3]),
        ARM64_SYS_GETXATTR | ARM64_SYS_LGETXATTR | ARM64_SYS_LISTXATTR | ARM64_SYS_LLISTXATTR => {
            sys_xattr_path(args[0], args[1], args[2], args[3])
        }
        ARM64_SYS_FGETXATTR | ARM64_SYS_FLISTXATTR => {
            sys_xattr_fd(args[0], args[1], args[2], args[3])
        }
        ARM64_SYS_REMOVEXATTR | ARM64_SYS_LREMOVEXATTR => sys_xattr_path(args[0], args[1], 0, 0),
        ARM64_SYS_FREMOVEXATTR => sys_xattr_fd(args[0], args[1], 0, 0),
        ARM64_SYS_GETCWD => sys_getcwd(args[0], args[1]),
        ARM64_SYS_EVENTFD2 => sys_eventfd2(args[0], args[1]),
        ARM64_SYS_EPOLL_CREATE1 => sys_epoll_create1(args[0]),
        ARM64_SYS_EPOLL_CTL => sys_epoll_ctl(args[0], args[1], args[2], args[3]),
        ARM64_SYS_EPOLL_PWAIT => {
            sys_epoll_pwait(args[0], args[1], args[2], args[3] as isize, args[4])
        }
        ARM64_SYS_EPOLL_PWAIT2 => sys_epoll_pwait2(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_INOTIFY_INIT1 => sys_inotify_init1(args[0]),
        ARM64_SYS_INOTIFY_ADD_WATCH => sys_inotify_add_watch(args[0], args[1], args[2]),
        ARM64_SYS_INOTIFY_RM_WATCH => sys_inotify_rm_watch(args[0], args[1]),
        ARM64_SYS_READ => sys_read(args[0], args[1], args[2]),
        ARM64_SYS_WRITE => sys_write(args[0], args[1], args[2]),
        ARM64_SYS_CLOSE => sys_close(args[0]),
        ARM64_SYS_OPENAT => sys_openat(args[0], args[1], args[2], args[3]),
        ARM64_SYS_MKNODAT => sys_mknodat(args[0], args[1], args[2], args[3]),
        ARM64_SYS_MKDIRAT => sys_mkdirat(args[0], args[1], args[2]),
        ARM64_SYS_UNLINKAT => sys_unlinkat(args[0], args[1], args[2]),
        ARM64_SYS_SYMLINKAT => sys_symlinkat(args[0], args[1], args[2]),
        ARM64_SYS_LINKAT => sys_linkat(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_RENAMEAT => sys_renameat(args[0], args[1], args[2], args[3]),
        ARM64_SYS_RENAMEAT2 => sys_renameat2(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_UMOUNT2 => sys_umount2(args[0], args[1]),
        ARM64_SYS_MOUNT => sys_mount(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_PIVOT_ROOT => sys_pivot_root(args[0], args[1]),
        ARM64_SYS_STATFS => sys_statfs(args[0], args[1]),
        ARM64_SYS_FSTATFS => sys_fstatfs(args[0], args[1]),
        ARM64_SYS_TRUNCATE => sys_truncate(args[0], args[1]),
        ARM64_SYS_FTRUNCATE => sys_ftruncate(args[0], args[1]),
        ARM64_SYS_FALLOCATE => sys_fallocate(args[0], args[1], args[2], args[3]),
        ARM64_SYS_FACCESSAT => sys_faccessat(args[0], args[1], args[2], 0),
        ARM64_SYS_FACCESSAT2 => sys_faccessat2(args[0], args[1], args[2], args[3]),
        ARM64_SYS_CHDIR => sys_chdir(args[0]),
        ARM64_SYS_FCHDIR => sys_fchdir(args[0]),
        ARM64_SYS_CHROOT => sys_chroot(args[0]),
        ARM64_SYS_FCHMOD => sys_fchmod(args[0], args[1]),
        ARM64_SYS_FCHMODAT => sys_fchmodat(args[0], args[1], args[2], args[3]),
        ARM64_SYS_FCHMODAT2 => sys_fchmodat2(args[0], args[1], args[2], args[3]),
        ARM64_SYS_FCHOWN => sys_fchown(args[0], args[1], args[2]),
        ARM64_SYS_FCHOWNAT => sys_fchownat(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_LSEEK => sys_lseek(args[0], args[1] as i64, args[2]),
        ARM64_SYS_READV => sys_readv(args[0], args[1], args[2]),
        ARM64_SYS_WRITEV => sys_writev(args[0], args[1], args[2]),
        ARM64_SYS_PREAD64 => sys_pread(args[0], args[1], args[2], args[3] as u64),
        ARM64_SYS_PWRITE64 => sys_pwrite(args[0], args[1], args[2], args[3] as u64),
        ARM64_SYS_PREADV | ARM64_SYS_PREADV2 => {
            sys_preadv(args[0], args[1], args[2], args[3] as u64)
        }
        ARM64_SYS_PWRITEV | ARM64_SYS_PWRITEV2 => {
            sys_pwritev(args[0], args[1], args[2], args[3] as u64)
        }
        ARM64_SYS_SENDFILE => sys_sendfile(args[0], args[1], args[2], args[3]),
        ARM64_SYS_PSELECT6 => sys_pselect6(args[0], args[1], args[2], args[3], args[4], args[5]),
        ARM64_SYS_PPOLL => sys_ppoll(args[0], args[1], args[2], args[3]),
        ARM64_SYS_SIGNALFD4 => sys_signalfd4(args[0], args[1], args[2], args[3]),
        ARM64_SYS_VMSPLICE => sys_vmsplice(args[0], args[1], args[2], args[3]),
        ARM64_SYS_SPLICE => sys_splice(args[0], args[1], args[2], args[3], args[4], args[5]),
        ARM64_SYS_TEE => sys_tee(args[0], args[1], args[2], args[3]),
        ARM64_SYS_READLINKAT => sys_readlinkat(args[0], args[1], args[2], args[3]),
        ARM64_SYS_NEWFSTATAT => sys_fstatat(args[0], args[1], args[2], args[3]),
        ARM64_SYS_FSTAT => sys_fstat(args[0], args[1]),
        ARM64_SYS_SYNC => sys_sync(),
        ARM64_SYS_FSYNC => sys_fsync(args[0]),
        ARM64_SYS_FDATASYNC => sys_fdatasync(args[0]),
        ARM64_SYS_SYNC_FILE_RANGE => sys_sync_file_range(args[0], args[1], args[2], args[3]),
        ARM64_SYS_TIMERFD_CREATE => sys_timerfd_create(args[0], args[1]),
        ARM64_SYS_TIMERFD_SETTIME => sys_timerfd_settime(args[0], args[1], args[2], args[3]),
        ARM64_SYS_TIMERFD_GETTIME => sys_timerfd_gettime(args[0], args[1]),
        ARM64_SYS_UTIMENSAT => sys_utimensat(args[0], args[1], args[2], args[3]),
        ARM64_SYS_EXIT => sys_exit(args[0] as i32),
        ARM64_SYS_EXIT_GROUP => sys_exit_group(args[0] as i32),
        ARM64_SYS_WAITID => sys_waitid(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_NANOSLEEP => sys_nanosleep_linux_with_rem(args[0], args[1]),
        ARM64_SYS_GETITIMER => sys_getitimer(args[0], args[1]),
        ARM64_SYS_SETITIMER => sys_setitimer(args[0], args[1], args[2]),
        ARM64_SYS_TIMER_CREATE => sys_linux_timer_create(args[0], args[1], args[2]),
        ARM64_SYS_TIMER_GETTIME => sys_linux_timer_gettime(args[0], args[1]),
        ARM64_SYS_TIMER_GETOVERRUN => sys_linux_timer_getoverrun(args[0]),
        ARM64_SYS_TIMER_SETTIME => sys_linux_timer_settime(args[0], args[1], args[2], args[3]),
        ARM64_SYS_TIMER_DELETE => sys_linux_timer_delete(args[0]),
        ARM64_SYS_CLOCK_SETTIME => sys_clock_settime(args[0], args[1]),
        ARM64_SYS_CLOCK_GETTIME => sys_clock_gettime(args[0], args[1]),
        ARM64_SYS_CLOCK_GETRES => sys_clock_getres(args[0], args[1]),
        ARM64_SYS_CLOCK_NANOSLEEP => sys_clock_nanosleep(args[0], args[1], args[2], args[3]),
        ARM64_SYS_SCHED_SETPARAM => sys_sched_setparam(args[0], args[1]),
        ARM64_SYS_SCHED_SETSCHEDULER => sys_sched_setscheduler(args[0], args[1], args[2]),
        ARM64_SYS_SCHED_GETSCHEDULER => sys_sched_getscheduler(args[0]),
        ARM64_SYS_SCHED_GETPARAM => sys_sched_getparam(args[0], args[1]),
        ARM64_SYS_SCHED_SETAFFINITY => sys_sched_setaffinity(args[0], args[1], args[2]),
        ARM64_SYS_SCHED_GETAFFINITY => sys_sched_getaffinity(args[0], args[1], args[2]),
        ARM64_SYS_SCHED_YIELD => sys_sched_yield(),
        ARM64_SYS_SCHED_GET_PRIORITY_MAX => sys_sched_get_priority_max(args[0]),
        ARM64_SYS_SCHED_GET_PRIORITY_MIN => sys_sched_get_priority_min(args[0]),
        ARM64_SYS_SCHED_RR_GET_INTERVAL => sys_sched_rr_get_interval(args[0], args[1]),
        ARM64_SYS_KILL => sys_kill(linux_pid_t_arg(args[0]), args[1]),
        ARM64_SYS_TKILL => sys_tkill(args[0], args[1]),
        ARM64_SYS_TGKILL => sys_tgkill(args[0], args[1], args[2]),
        ARM64_SYS_SIGALTSTACK => sys_sigaltstack(args[0], args[1]),
        ARM64_SYS_RT_SIGSUSPEND => sys_rt_sigsuspend(args[0], args[1]),
        ARM64_SYS_RT_SIGACTION => sys_rt_sigaction(args[0], args[1], args[2], args[3]),
        ARM64_SYS_RT_SIGPROCMASK => sys_rt_sigprocmask(args[0] as isize, args[1], args[2], args[3]),
        ARM64_SYS_RT_SIGPENDING => sys_rt_sigpending(args[0], args[1]),
        ARM64_SYS_RT_SIGTIMEDWAIT => sys_rt_sigtimedwait(args[0], args[1], args[2], args[3]),
        ARM64_SYS_RT_SIGQUEUEINFO => sys_rt_sigqueueinfo(args[0], args[1], args[2]),
        ARM64_SYS_RT_TGSIGQUEUEINFO => sys_rt_tgsigqueueinfo(args[0], args[1], args[2], args[3]),
        ARM64_SYS_RT_SIGRETURN => sys_rt_sigreturn(),
        ARM64_SYS_SETPRIORITY => sys_set_priority(args[1]),
        ARM64_SYS_GETPRIORITY => sys_get_priority(args[0], args[1]),
        ARM64_SYS_SETREGID => sys_setregid(args[0], args[1]),
        ARM64_SYS_SETGID => sys_setgid(args[0]),
        ARM64_SYS_SETREUID => sys_setreuid(args[0], args[1]),
        ARM64_SYS_SETUID => sys_setuid(args[0]),
        ARM64_SYS_SETRESUID => sys_setresuid(args[0], args[1], args[2]),
        ARM64_SYS_GETRESUID => sys_getresuid(args[0], args[1], args[2]),
        ARM64_SYS_SETRESGID => sys_setresgid(args[0], args[1], args[2]),
        ARM64_SYS_GETRESGID => sys_getresgid(args[0], args[1], args[2]),
        ARM64_SYS_SETFSUID => sys_setfsuid(args[0]),
        ARM64_SYS_SETFSGID => sys_setfsgid(args[0]),
        ARM64_SYS_SETPGID => sys_setpgid(args[0], args[1]),
        ARM64_SYS_GETPGID => sys_getpgid(args[0]),
        ARM64_SYS_GETSID => sys_getsid(args[0]),
        ARM64_SYS_SETSID => sys_setsid(),
        ARM64_SYS_GETGROUPS => sys_getgroups(args[0], args[1]),
        ARM64_SYS_SETGROUPS => sys_setgroups(args[0], args[1]),
        ARM64_SYS_SETHOSTNAME => sys_sethostname(args[0], args[1]),
        ARM64_SYS_SETDOMAINNAME => sys_setdomainname(args[0], args[1]),
        ARM64_SYS_GETRLIMIT => sys_getrlimit(args[0], args[1]),
        ARM64_SYS_SETRLIMIT => sys_setrlimit(args[0], args[1]),
        ARM64_SYS_GETPID => sys_getpid(),
        ARM64_SYS_GETPPID => sys_getppid(),
        ARM64_SYS_GETUID => sys_getuid(),
        ARM64_SYS_GETEUID => sys_geteuid(),
        ARM64_SYS_GETGID => sys_getgid(),
        ARM64_SYS_GETEGID => sys_getegid(),
        ARM64_SYS_GETTID => sys_gettid(),
        ARM64_SYS_SYSINFO => sys_sysinfo(args[0]),
        ARM64_SYS_MQ_OPEN => sys_mq_open(args[0], args[1], args[2], args[3]),
        ARM64_SYS_MQ_UNLINK => sys_mq_unlink(args[0]),
        ARM64_SYS_MQ_TIMEDSEND => sys_mq_timedsend(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_MQ_TIMEDRECEIVE => {
            sys_mq_timedreceive(args[0], args[1], args[2], args[3], args[4])
        }
        ARM64_SYS_MQ_NOTIFY => sys_mq_notify(args[0], args[1]),
        ARM64_SYS_MQ_GETSETATTR => sys_mq_getsetattr(args[0], args[1], args[2]),
        ARM64_SYS_MSGGET => sys_msgget(args[0], args[1]),
        ARM64_SYS_MSGCTL => sys_msgctl(args[0], args[1], args[2]),
        ARM64_SYS_MSGRCV => sys_msgrcv(args[0], args[1], args[2], args[3] as isize, args[4]),
        ARM64_SYS_MSGSND => sys_msgsnd(args[0], args[1], args[2], args[3]),
        ARM64_SYS_SEMGET => sys_semget(args[0], args[1], args[2]),
        ARM64_SYS_SEMCTL => sys_semctl(args[0], args[1], args[2], args[3]),
        ARM64_SYS_SEMOP | ARM64_SYS_SEMTIMEDOP => sys_semop(args[0], args[1], args[2]),
        ARM64_SYS_SHMGET => sys_shmget(args[0], args[1], args[2]),
        ARM64_SYS_SHMCTL => sys_shmctl(args[0], args[1], args[2]),
        ARM64_SYS_SHMAT => sys_shmat(args[0], args[1], args[2]),
        ARM64_SYS_SHMDT => sys_shmdt(args[0], args[1], args[2]),
        ARM64_SYS_SOCKET => sys_socket(args[0], args[1], args[2]),
        ARM64_SYS_SOCKETPAIR => sys_socketpair(args[0], args[1], args[2], args[3]),
        ARM64_SYS_BIND => sys_bind(args[0], args[1], args[2]),
        ARM64_SYS_LISTEN => sys_listen(args[0], args[1]),
        ARM64_SYS_ACCEPT | ARM64_SYS_ACCEPT4 => sys_accept(args[0], args[1], args[2]),
        ARM64_SYS_CONNECT => sys_connect(args[0], args[1], args[2]),
        ARM64_SYS_GETSOCKNAME => sys_getsockname(args[0], args[1], args[2]),
        ARM64_SYS_GETPEERNAME => sys_getpeername(args[0], args[1], args[2]),
        ARM64_SYS_SENDTO => sys_sendto(args[0], args[1], args[2], args[3], args[4], args[5]),
        ARM64_SYS_RECVFROM => sys_recvfrom(args[0], args[1], args[2], args[3], args[4], args[5]),
        ARM64_SYS_SETSOCKOPT => sys_setsockopt(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_GETSOCKOPT => sys_getsockopt(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_SHUTDOWN => sys_shutdown(args[0], args[1]),
        ARM64_SYS_SENDMSG => sys_sendmsg(args[0], args[1], args[2]),
        ARM64_SYS_RECVMSG => sys_recvmsg(args[0], args[1], args[2]),
        ARM64_SYS_RECVMMSG => sys_recvmmsg(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_READAHEAD => sys_readahead(args[0], args[1], args[2]),
        ARM64_SYS_GETTIMEOFDAY => sys_gettimeofday(args[0], args[1]),
        ARM64_SYS_BRK => sys_brk(args[0]),
        ARM64_SYS_MUNMAP => sys_munmap(args[0], args[1]),
        ARM64_SYS_MREMAP => sys_mremap(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_CLONE => sys_clone(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_CLONE3 => sys_clone3(args[0], args[1]),
        ARM64_SYS_EXECVE => sys_execve(args[0], args[1], args[2]),
        ARM64_SYS_MMAP => sys_mmap(args[0], args[1], args[2], args[3], args[4], args[5] as u64),
        ARM64_SYS_FADVISE64 => sys_fadvise64(args[0], args[1], args[2], args[3]),
        ARM64_SYS_MPROTECT => sys_mprotect(args[0], args[1], args[2]),
        ARM64_SYS_MSYNC => sys_msync(args[0], args[1], args[2]),
        ARM64_SYS_MLOCK | ARM64_SYS_MUNLOCK => sys_memory_noop(args[0], args[1]),
        ARM64_SYS_MLOCKALL => sys_mlockall(args[0]),
        ARM64_SYS_MUNLOCKALL => sys_munlockall(),
        ARM64_SYS_MINCORE => sys_mincore(args[0], args[1], args[2]),
        ARM64_SYS_MADVISE => sys_madvise(args[0], args[1], args[2]),
        ARM64_SYS_WAIT4 => sys_wait4(args[0] as i32, args[1], args[2] as u32),
        ARM64_SYS_PRLIMIT64 => sys_prlimit64(args[0], args[1], args[2], args[3]),
        ARM64_SYS_GETRANDOM => sys_getrandom(args[0], args[1], args[2] as u32),
        ARM64_SYS_MEMFD_CREATE => sys_memfd_create(args[0], args[1]),
        ARM64_SYS_MEMBARRIER => sys_membarrier(args[0], args[1], args[2]),
        ARM64_SYS_SECCOMP => sys_seccomp(args[0], args[1], args[2]),
        ARM64_SYS_CAPGET => sys_capget(args[0], args[1]),
        ARM64_SYS_CAPSET => sys_capset(args[0], args[1]),
        ARM64_SYS_SETNS => sys_setns(args[0], args[1]),
        ARM64_SYS_COPY_FILE_RANGE => {
            sys_copy_file_range(args[0], args[1], args[2], args[3], args[4], args[5])
        }
        ARM64_SYS_STATX => sys_statx(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_CLOSE_RANGE => sys_close_range(args[0], args[1], args[2]),
        ARM64_SYS_OPENAT2 => sys_openat(args[0], args[1], 0, 0),
        ARM64_SYS_UMASK => sys_umask(args[0]),
        ARM64_SYS_PIPE2 => sys_pipe2(args[0], args[1]),
        ARM64_SYS_DUP => sys_dup(args[0]),
        ARM64_SYS_DUP3 => sys_dup3(args[0], args[1], args[2]),
        ARM64_SYS_FCNTL => sys_fcntl(args[0], args[1], args[2]),
        ARM64_SYS_IOCTL => sys_ioctl(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_FLOCK => sys_flock(args[0], args[1]),
        ARM64_SYS_GETDENTS64 => sys_getdents64(args[0], args[1], args[2]),
        ARM64_SYS_UNSHARE => sys_unshare(args[0]),
        ARM64_SYS_FUTEX => sys_futex(
            args[0],
            args[1] as u32,
            args[2] as u32,
            args[3],
            args[4],
            args[5] as u32,
        ),
        ARM64_SYS_SET_TID_ADDRESS => sys_set_tid_address(args[0]),
        ARM64_SYS_SET_ROBUST_LIST => sys_set_robust_list(args[0], args[1]),
        ARM64_SYS_GET_ROBUST_LIST => sys_get_robust_list(args[0] as isize, args[1], args[2]),
        ARM64_SYS_TIMES => sys_times(args[0]),
        ARM64_SYS_GETRUSAGE => sys_getrusage(args[0], args[1]),
        ARM64_SYS_UNAME => sys_uname(args[0]),
        ARM64_SYS_PRCTL => sys_prctl(args[0], args[1], args[2], args[3], args[4]),
        ARM64_SYS_GETCPU => sys_getcpu(args[0], args[1], args[2]),
        num if num == LinuxSyscall::Fork as u32 => sys_fork(),
        num if num == LinuxSyscall::Vfork as u32 => sys_vfork(),
        ARM64_SYS_SETTIMEOFDAY => sys_settimeofday(args[0], args[1]),
        ARM64_SYS_ADJTIMEX => sys_adjtimex(args[0]),
        ARM64_SYS_CLOCK_ADJTIME => sys_clock_adjtime(args[0], args[1]),
        ARM64_SYS_SYNCFS => sys_syncfs(args[0]),
        ARM64_SYS_SENDMMSG => sys_sendmmsg(args[0], args[1], args[2], args[3]),
        ARM64_SYS_SCHED_GETATTR => sys_sched_getattr(args[0], args[1], args[2], args[3]),
        num if syscall_logic::linux_audited_stub(num)
            == Some(syscall_logic::LinuxAuditedStub::Personality) =>
        {
            sys_personality(args[0])
        }
        num if syscall_logic::linux_audited_stub(num).is_some() => linux_audited_stub_result(num),
        num if syscall_logic::linux_syscall_interface_known(num) => {
            warn!("Unimplemented Linux syscall interface: {}", syscall_num);
            Err(SysError::ENOSYS)
        }
        _ => {
            warn!("Unimplemented Linux syscall: {}", syscall_num);
            Err(SysError::ENOSYS)
        }
    };
    result
}

/// Dispatch a Zircon syscall
pub fn dispatch_zircon_syscall(syscall_num: u32, args: [usize; 8]) -> ZxResult<usize> {
    match syscall_num {
        num if num == ZirconSyscall::ClockGet as u32
            || num == ZirconSyscall::ClockGetNew as u32 =>
        {
            sys_clock_get(args[0] as u32, args[1]).map(|_| 0)
        }
        num if num == ZirconSyscall::ClockGetMonotonic as u32 => {
            sys_clock_get_monotonic().map(|value| value as usize)
        }
        num if num == ZirconSyscall::Nanosleep as u32 => sys_nanosleep(args[0] as u64).map(|_| 0),
        num if num == ZirconSyscall::ClockAdjust as u32 => {
            sys_clock_adjust(args[0] as u32, args[1] as u32, args[2] as u64).map(|_| 0)
        }
        num if num == ZirconSyscall::SystemGetEvent as u32 => {
            let mut out = 0u32;
            sys_system_get_event(args[0] as u32, args[1] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::HandleClose as u32 => {
            sys_handle_close(args[0] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::HandleCloseMany as u32 => {
            sys_handle_close_many(args[0], args[1]).map(|_| 0)
        }
        num if num == ZirconSyscall::HandleDuplicate as u32 => {
            let mut out = 0u32;
            sys_handle_duplicate(args[0] as u32, args[1] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::HandleReplace as u32 => {
            let mut out = 0u32;
            sys_handle_replace(args[0] as u32, args[1] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::ObjectGetInfo as u32 => {
            let mut actual = 0usize;
            sys_object_get_info(
                args[0] as u32,
                args[1] as u32,
                args[2],
                args[3],
                &mut actual,
            )
            .map(|_| actual)
        }
        num if num == ZirconSyscall::ObjectGetProperty as u32 => {
            sys_object_get_property(args[0] as u32, args[1] as u32, args[2], args[3]).map(|_| 0)
        }
        num if num == ZirconSyscall::ObjectSetProperty as u32 => {
            sys_object_set_property(args[0] as u32, args[1] as u32, args[2], args[3]).map(|_| 0)
        }
        num if num == ZirconSyscall::ObjectSignal as u32 => {
            sys_object_signal(args[0] as u32, args[1] as u32, args[2] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::ObjectSignalPeer as u32 => {
            sys_object_signal_peer(args[0] as u32, args[1] as u32, args[2] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::ObjectWaitOne as u32 => {
            let mut pending = 0u32;
            sys_object_wait_one(args[0] as u32, args[1] as u32, args[2] as u64, &mut pending)
                .map(|_| pending as usize)
        }
        num if num == ZirconSyscall::ObjectWaitMany as u32 => {
            sys_object_wait_many(args[0], args[1], args[2] as u64).map(|_| 0)
        }
        num if num == ZirconSyscall::ObjectWaitAsync as u32 => sys_object_wait_async(
            args[0] as u32,
            args[1] as u32,
            args[2] as u64,
            args[3] as u32,
            args[4] as u32,
        )
        .map(|_| 0),
        num if num == ZirconSyscall::ObjectGetChild as u32 => {
            let mut out = 0u32;
            sys_object_get_child(args[0] as u32, args[1] as u64, args[2] as u32, &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::ObjectSetProfile as u32 => {
            sys_object_set_profile(args[0] as u32, args[1] as u32, args[2] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::ThreadCreate as u32 => {
            let mut out = 0u32;
            sys_thread_create(args[0] as u32, args[1], args[2], 0, 0, &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::ThreadStart as u32 => {
            sys_thread_start(args[0] as u32, args[1], args[2], args[3], args[4]).map(|_| 0)
        }
        num if num == ZirconSyscall::ThreadReadState as u32 => {
            sys_thread_read_state(args[0] as u32, args[1] as u32, args[2], args[3]).map(|_| 0)
        }
        num if num == ZirconSyscall::ThreadWriteState as u32 => {
            sys_thread_write_state(args[0] as u32, args[1] as u32, args[2], args[3]).map(|_| 0)
        }
        num if num == ZirconSyscall::TaskKill as u32 => sys_task_kill(args[0] as u32).map(|_| 0),
        num if num == ZirconSyscall::ThreadExit as u32 => sys_thread_exit().map(|_| 0),
        num if num == ZirconSyscall::ProcessStart as u32 => sys_process_start(
            args[0] as u32,
            args[1] as u32,
            args[2],
            args[3],
            args[4],
            args[5],
        )
        .map(|_| 0),
        num if num == ZirconSyscall::ProcessReadMemory as u32 => {
            sys_process_read_memory(args[0] as u32, args[1], args[2], args[3])
        }
        num if num == ZirconSyscall::ProcessWriteMemory as u32 => {
            sys_process_write_memory(args[0] as u32, args[1], args[2], args[3])
        }
        num if num == ZirconSyscall::JobCreate as u32 => {
            let mut out = 0u32;
            sys_job_create(args[0] as u32, args[1] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::JobSetPolicy as u32 => sys_job_set_policy(
            args[0] as u32,
            args[1] as u32,
            args[2] as u32,
            args[3],
            args[4],
        )
        .map(|_| 0),
        num if num == ZirconSyscall::JobSetCritical as u32 => {
            sys_job_set_critical(args[0] as u32, args[1] as u32, args[2] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::TaskBindExceptionPort as u32 => sys_task_bind_exception_port(
            args[0] as u32,
            args[1] as u32,
            args[2] as u64,
            args[3] as u32,
        )
        .map(|_| 0),
        num if num == ZirconSyscall::TaskSuspend as u32
            || num == ZirconSyscall::TaskSuspendToken as u32 =>
        {
            let mut out = 0u32;
            sys_task_suspend_token(args[0] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::TaskResumeFromException as u32 => {
            sys_task_resume_from_exception(args[0] as u32, args[1] as u32, args[2] as u32)
                .map(|_| 0)
        }
        num if num == ZirconSyscall::TaskCreateExceptionChannel as u32 => {
            let mut out = 0u32;
            sys_create_exception_channel(args[0] as u32, args[1] as u32, &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::ExceptionGetThread as u32 => {
            let mut out = 0u32;
            sys_exception_get_thread(args[0] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::ExceptionGetProcess as u32 => {
            let mut out = 0u32;
            sys_exception_get_process(args[0] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::VmoCreate as u32 => {
            let mut out = 0u32;
            sys_vmo_create(args[0] as u64, args[1] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::VmoRead as u32 => {
            if args[2] == 0 {
                sys_vmo_read(args[0] as u32, &mut [], args[3] as u64)
            } else {
                let mut buf = Vec::new();
                buf.try_reserve_exact(args[2])
                    .map_err(|_| ZxError::ErrNoMemory)?;
                buf.resize(args[2], 0);
                let read = sys_vmo_read(args[0] as u32, &mut buf, args[3] as u64)?;
                zx_write_bytes(args[1], &buf[..read])?;
                Ok(read)
            }
        }
        num if num == ZirconSyscall::VmoWrite as u32 => {
            if args[2] == 0 {
                sys_vmo_write(args[0] as u32, &[], args[3] as u64)
            } else {
                let buf = zx_read_bytes(args[1], args[2])?;
                sys_vmo_write(args[0] as u32, &buf, args[3] as u64)
            }
        }
        num if num == ZirconSyscall::VmoGetSize as u32 => {
            let mut size = 0usize;
            sys_vmo_get_size(args[0] as u32, &mut size).map(|_| size)
        }
        num if num == ZirconSyscall::VmoSetSize as u32 => {
            sys_vmo_set_size(args[0] as u32, args[1]).map(|_| 0)
        }
        num if num == ZirconSyscall::VmoOpRange as u32 => {
            sys_vmo_op_range(args[0] as u32, args[1] as u32, args[2], args[3])
        }
        num if num == ZirconSyscall::VmoCreateChild as u32 => {
            let mut out = 0u32;
            sys_vmo_create_child(args[0] as u32, args[1] as u32, args[2], args[3], &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::VmoSetCachePolicy as u32 => {
            sys_vmo_set_cache_policy(args[0] as u32, args[1] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::VmoReplaceAsExecutable as u32 => {
            let mut out = 0u32;
            sys_vmo_replace_as_executable(args[0] as u32, args[1] as u32, &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::VmoCreateContiguous as u32 => {
            let mut out = 0u32;
            sys_vmo_create_contiguous(args[0] as u32, args[1], args[2] as u32, &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::VmoCreatePhysical as u32 => {
            let mut out = 0u32;
            sys_vmo_create_physical(args[0] as u32, args[1] as u64, args[2], &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::VmarMap as u32 => {
            let mut addr = 0usize;
            sys_vmar_map(
                args[0] as u32,
                args[1] as u32,
                args[2],
                args[3] as u32,
                args[4],
                args[5],
                &mut addr,
            )
            .map(|_| addr)
        }
        num if num == ZirconSyscall::VmarUnmap as u32 => {
            sys_vmar_unmap(args[0] as u32, args[1], args[2]).map(|_| 0)
        }
        num if num == ZirconSyscall::VmarAllocate as u32 => {
            let mut child = 0u32;
            let mut addr = 0usize;
            sys_vmar_allocate(
                args[0] as u32,
                args[1] as u32,
                args[2] as u64,
                args[3] as u64,
                &mut child,
                &mut addr,
            )
            .map(|_| child as usize)
        }
        num if num == ZirconSyscall::VmarProtect as u32 => sys_vmar_protect(
            args[0] as u32,
            args[1] as u32,
            args[2] as u64,
            args[3] as u64,
        )
        .map(|_| 0),
        num if num == ZirconSyscall::VmarDestroy as u32 => {
            sys_vmar_destroy(args[0] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::VmarUnmapHandleCloseThreadExit as u32 => {
            sys_vmar_unmap_handle_close_thread_exit(args[0] as u32, args[1], args[2]).map(|_| 0)
        }
        num if num == ZirconSyscall::ProcessCreate as u32 => {
            let mut proc_h = 0u32;
            let mut vmar_h = 0u32;
            sys_process_create(
                args[0] as u32,
                args[1],
                args[2],
                args[3] as u32,
                &mut proc_h,
                &mut vmar_h,
            )
            .map(|_| proc_h as usize)
        }
        num if num == ZirconSyscall::ProcessExit as u32 => {
            sys_process_exit(args[0] as u32, args[1] as i32).map(|_| 0)
        }
        num if num == ZirconSyscall::ChannelCreate as u32 => {
            let mut h0 = 0u32;
            let mut h1 = 0u32;
            sys_channel_create(args[0] as u32, &mut h0, &mut h1)
                .map(|_| ((h0 as usize) << 32) | h1 as usize)
        }
        num if num == ZirconSyscall::ChannelRead as u32 => {
            let mut actual_bytes = 0usize;
            let mut actual_handles = 0usize;
            sys_channel_read(
                args[0] as u32,
                args[1] as u32,
                args[2],
                args[3],
                args[4],
                args[5],
                &mut actual_bytes,
                &mut actual_handles,
            )
            .map(|_| actual_bytes)
        }
        num if num == ZirconSyscall::ChannelReadEtc as u32 => {
            let mut actual_bytes = 0usize;
            let mut actual_handles = 0usize;
            sys_channel_read(
                args[0] as u32,
                args[1] as u32,
                args[2],
                args[3],
                args[4],
                args[5],
                &mut actual_bytes,
                &mut actual_handles,
            )
            .map(|_| actual_bytes)
        }
        num if num == ZirconSyscall::ChannelWrite as u32 => sys_channel_write(
            args[0] as u32,
            args[1] as u32,
            args[2],
            args[3],
            args[4],
            args[5],
        )
        .map(|_| 0),
        num if num == ZirconSyscall::ChannelWriteEtc as u32 => sys_channel_write(
            args[0] as u32,
            args[1] as u32,
            args[2],
            args[3],
            args[4],
            args[5],
        )
        .map(|_| 0),
        num if num == ZirconSyscall::ChannelCallNoretry as u32 => {
            let mut actual_bytes = 0usize;
            let mut actual_handles = 0usize;
            sys_channel_call_noretry(
                args[0] as u32,
                args[1] as u32,
                args[2],
                args[3],
                args[4],
                args[5],
                args[6],
                args[7],
                &mut actual_bytes,
                &mut actual_handles,
            )
            .map(|_| actual_bytes)
        }
        num if num == ZirconSyscall::ChannelCallFinish as u32 => {
            sys_channel_call_finish(args[0] as u64, args[1], args[2], args[3]).map(|_| 0)
        }
        num if num == ZirconSyscall::SocketCreate as u32 => {
            let mut h0 = 0u32;
            let mut h1 = 0u32;
            sys_socket_create(args[0] as u32, &mut h0, &mut h1)
                .map(|_| ((h0 as usize) << 32) | h1 as usize)
        }
        num if num == ZirconSyscall::SocketWrite as u32 => {
            let mut actual = 0usize;
            sys_socket_write(
                args[0] as u32,
                args[1] as u32,
                args[2],
                args[3],
                &mut actual,
            )
            .map(|_| actual)
        }
        num if num == ZirconSyscall::SocketRead as u32 => {
            let mut actual = 0usize;
            sys_socket_read(
                args[0] as u32,
                args[1] as u32,
                args[2],
                args[3],
                &mut actual,
            )
            .map(|_| actual)
        }
        num if num == ZirconSyscall::SocketShare as u32 => {
            sys_socket_share(args[0] as u32, args[1] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::SocketAccept as u32 => {
            let mut out = 0u32;
            sys_socket_accept(args[0] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::SocketShutdown as u32 => {
            sys_socket_shutdown(args[0] as u32, args[1] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::EventCreate as u32 => {
            let mut out = 0u32;
            sys_event_create(args[0] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::EventpairCreate as u32 => {
            let mut h0 = 0u32;
            let mut h1 = 0u32;
            sys_eventpair_create(args[0] as u32, &mut h0, &mut h1)
                .map(|_| ((h0 as usize) << 32) | h1 as usize)
        }
        num if num == ZirconSyscall::FifoCreate as u32 => {
            let mut h0 = 0u32;
            let mut h1 = 0u32;
            sys_fifo_create(args[0], args[1], args[2] as u32, &mut h0, &mut h1)
                .map(|_| ((h0 as usize) << 32) | h1 as usize)
        }
        num if num == ZirconSyscall::FifoRead as u32 => {
            let mut actual = 0usize;
            sys_fifo_read(args[0] as u32, args[1], args[2], args[3], &mut actual).map(|_| actual)
        }
        num if num == ZirconSyscall::FifoWrite as u32 => {
            let mut actual = 0usize;
            sys_fifo_write(args[0] as u32, args[1], args[2], args[3], &mut actual).map(|_| actual)
        }
        num if num == ZirconSyscall::PortCreate as u32 => {
            let mut out = 0u32;
            sys_port_create(args[0] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::PortQueue as u32 => {
            sys_port_queue(args[0] as u32, args[1]).map(|_| 0)
        }
        num if num == ZirconSyscall::PortWait as u32 => {
            sys_port_wait(args[0] as u32, args[1] as u64, args[2]).map(|_| 0)
        }
        num if num == ZirconSyscall::PortCancel as u32 => {
            sys_port_cancel(args[0] as u32, args[1] as u32, args[2] as u64)
                .map(|removed| removed as usize)
        }
        num if num == ZirconSyscall::TimerCreate as u32 => {
            let mut out = 0u32;
            sys_timer_create(args[0] as u32, args[1] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::TimerSet as u32 => {
            sys_timer_set(args[0] as u32, args[1] as u64, args[2] as i64).map(|_| 0)
        }
        num if num == ZirconSyscall::TimerCancel as u32 => {
            sys_timer_cancel(args[0] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::FutexWait as u32 => {
            sys_futex_wait(args[0], args[1] as i32, args[2] as u32, args[3] as u64).map(|_| 0)
        }
        num if num == ZirconSyscall::FutexWake as u32 => {
            sys_futex_wake(args[0], args[1] as u32).map(|count| count as usize)
        }
        num if num == ZirconSyscall::FutexWakeSingleOwner as u32 => {
            sys_futex_wake_single_owner(args[0]).map(|count| count as usize)
        }
        num if num == ZirconSyscall::FutexRequeue as u32
            || num == ZirconSyscall::FutexRequeueSingleOwner as u32 =>
        {
            sys_futex_requeue(
                args[0],
                args[1] as u32,
                args[2] as i32,
                args[3],
                args[4] as u32,
                args[5] as u32,
            )
            .map(|(woken, requeued)| ((woken as usize) << 32) | requeued as usize)
        }
        num if num == ZirconSyscall::FutexGetOwner as u32 => {
            sys_futex_get_owner(args[0]).map(|owner| owner as usize)
        }
        num if num == ZirconSyscall::CprngDrawOnce as u32 => {
            sys_cprng_draw_once(args[0], args[1]).map(|_| 0)
        }
        num if num == ZirconSyscall::CprngAddEntropy as u32 => {
            sys_cprng_add_entropy(args[0], args[1]).map(|_| 0)
        }
        num if num == ZirconSyscall::ProfileCreate as u32 => {
            let mut out = 0u32;
            sys_profile_create(args[0] as u32, args[1] as u32, args[2], &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::KtraceRead as u32 => {
            let mut actual = 0usize;
            sys_ktrace_read(args[0] as u32, args[1], args[2], &mut actual).map(|_| actual)
        }
        num if num == ZirconSyscall::KtraceControl as u32 => {
            sys_ktrace_control(args[0] as u32, args[1] as u32, args[2] as u32, args[3]).map(|_| 0)
        }
        num if num == ZirconSyscall::KtraceWrite as u32 => sys_ktrace_write(
            args[0] as u32,
            args[1] as u32,
            args[2] as u64,
            args[3] as u64,
        )
        .map(|_| 0),
        num if num == ZirconSyscall::MtraceControl as u32 => sys_mtrace_control(
            args[0] as u32,
            args[1] as u32,
            args[2] as u32,
            args[3] as u32,
            args[4],
        )
        .map(|_| 0),
        num if num == ZirconSyscall::DebugRead as u32 => sys_debug_read(args[0], args[1]),
        num if num == ZirconSyscall::ClockCreate as u32 => {
            let mut out = 0u32;
            sys_clock_create(args[0] as u32, args[1], &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::ClockRead as u32 => {
            sys_clock_read(args[0] as u32, args[1]).map(|_| 0)
        }
        num if num == ZirconSyscall::ClockUpdate as u32 => {
            sys_clock_update(args[0] as u32, args[1] as u64, args[2]).map(|_| 0)
        }
        num if num == ZirconSyscall::DebugWrite as u32 => {
            sys_debug_write(args[0], args[1]).map(|_| 0)
        }
        num if num == ZirconSyscall::DebugSendCommand as u32 => {
            sys_debug_send_command(args[0], args[1]).map(|_| 0)
        }
        num if num == ZirconSyscall::DebuglogCreate as u32 => {
            let mut out = 0u32;
            sys_debuglog_create(args[0] as u32, args[1] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::DebuglogWrite as u32 => {
            sys_debuglog_write(args[0] as u32, args[1] as u32, args[2], args[3]).map(|_| 0)
        }
        num if num == ZirconSyscall::DebuglogRead as u32 => {
            sys_debuglog_read(args[0] as u32, args[1] as u32, args[2], args[3])
        }
        num if num == ZirconSyscall::ResourceCreate as u32 => {
            let mut out = 0u32;
            sys_resource_create(
                args[0] as u32,
                args[1] as u32,
                args[2] as u64,
                args[3],
                args[4],
                args[5],
                &mut out,
            )
            .map(|_| out as usize)
        }
        num if num == ZirconSyscall::StreamCreate as u32 => {
            let mut out = 0u32;
            sys_stream_create(args[0] as u32, args[1] as u32, args[2], &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::StreamSeek as u32 => {
            let mut seek = 0usize;
            sys_stream_seek(args[0] as u32, args[1] as u32, args[2] as i64, &mut seek).map(|_| seek)
        }
        num if num == ZirconSyscall::StreamWritev as u32 => {
            sys_stream_writev(args[0] as u32, args[1] as u32, args[2], args[3], args[4]).map(|_| 0)
        }
        num if num == ZirconSyscall::StreamWritevAt as u32 => sys_stream_writev_at(
            args[0] as u32,
            args[1] as u32,
            args[2],
            args[3],
            args[4],
            args[5],
        )
        .map(|_| 0),
        num if num == ZirconSyscall::StreamReadv as u32 => {
            sys_stream_readv(args[0] as u32, args[1] as u32, args[2], args[3], args[4]).map(|_| 0)
        }
        num if num == ZirconSyscall::StreamReadvAt as u32 => sys_stream_readv_at(
            args[0] as u32,
            args[1] as u32,
            args[2],
            args[3],
            args[4],
            args[5],
        )
        .map(|_| 0),
        num if num == ZirconSyscall::FutexWakeHandleCloseThreadExit as u32 => {
            let _ = sys_futex_wake(args[0], args[1] as u32);
            let _ = sys_handle_close(args[3] as u32);
            sys_thread_exit().map(|_| 0)
        }
        num if num == ZirconSyscall::IommuCreate as u32 => {
            let mut out = 0u32;
            sys_iommu_create(args[0] as u32, args[1] as u32, args[2], args[3], &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::BtiCreate as u32 => {
            let mut out = 0u32;
            sys_bti_create(args[0] as u32, args[1] as u32, args[2] as u64, &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::BtiPin as u32 => {
            let mut out = 0u32;
            sys_bti_pin(
                args[0] as u32,
                args[1] as u32,
                args[2] as u32,
                args[3],
                args[4],
                args[5],
                args[6],
                &mut out,
            )
            .map(|_| out as usize)
        }
        num if num == ZirconSyscall::BtiReleaseQuarantine as u32
            || num == ZirconSyscall::BtiReleaseQuarantineCompat as u32 =>
        {
            sys_bti_release_quarantine(args[0] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::PmtUnpin as u32 => sys_pmt_unpin(args[0] as u32).map(|_| 0),
        num if num == ZirconSyscall::FramebufferGetInfo as u32 => {
            sys_framebuffer_get_info(args[0]).map(|_| 0)
        }
        num if num == ZirconSyscall::FramebufferSetRange as u32 => {
            sys_framebuffer_set_range(args[0] as u32, args[1], args[2] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::InterruptCreate as u32 => {
            let mut out = 0u32;
            sys_interrupt_create(args[0] as u32, args[1], args[2] as u32, &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::InterruptBind as u32 => sys_interrupt_bind(
            args[0] as u32,
            args[1] as u32,
            args[2] as u64,
            args[3] as u32,
        )
        .map(|_| 0),
        num if num == ZirconSyscall::InterruptBindVcpu as u32 => {
            sys_interrupt_bind_vcpu(args[0] as u32, args[1] as u32, args[2] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::InterruptWait as u32 => {
            sys_interrupt_wait(args[0] as u32, args[1]).map(|_| 0)
        }
        num if num == ZirconSyscall::InterruptDestroy as u32
            || num == ZirconSyscall::InterruptDestroyCompat as u32 =>
        {
            sys_interrupt_destroy(args[0] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::InterruptAck as u32
            || num == ZirconSyscall::InterruptAckCompat as u32 =>
        {
            sys_interrupt_ack(args[0] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::InterruptTrigger as u32
            || num == ZirconSyscall::InterruptTriggerCompat as u32 =>
        {
            sys_interrupt_trigger(args[0] as u32, args[1] as u32, args[2] as i64).map(|_| 0)
        }
        num if num == ZirconSyscall::IoportsRequest as u32
            || num == ZirconSyscall::IoportsRequestCompat as u32 =>
        {
            Ok(0)
        }
        num if num == ZirconSyscall::PciGetNthDevice as u32 => {
            let mut out = 0u32;
            sys_pci_get_nth_device(args[0] as u32, args[1] as u32, args[2], &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::PciEnableBusMaster as u32 => {
            sys_pci_enable_bus_master(args[0] as u32, args[1] != 0).map(|_| 0)
        }
        num if num == ZirconSyscall::PciResetDevice as u32 => {
            sys_pci_reset_device(args[0] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::PciConfigRead as u32 => {
            sys_pci_config_read(args[0] as u32, args[1], args[2], args[3]).map(|_| 0)
        }
        num if num == ZirconSyscall::PciConfigWrite as u32 => {
            sys_pci_config_write(args[0] as u32, args[1], args[2], args[3] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::PciCfgPioRw as u32 => sys_pci_cfg_pio_rw(
            args[0] as u32,
            args[1] as u8,
            args[2] as u8,
            args[3] as u8,
            args[4] as u8,
            args[5],
            args[6],
            args[7] != 0,
        )
        .map(|_| 0),
        num if num == ZirconSyscall::PciGetBar as u32 => {
            let mut out = 0u32;
            sys_pci_get_bar(args[0] as u32, args[1] as u32, args[2], &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::PciMapInterrupt as u32 => {
            let mut out = 0u32;
            sys_pci_map_interrupt(args[0] as u32, args[1] as i32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::PciQueryIrqMode as u32 => {
            sys_pci_query_irq_mode(args[0] as u32, args[1] as u32, args[2]).map(|_| 0)
        }
        num if num == ZirconSyscall::PciSetIrqMode as u32 => {
            sys_pci_set_irq_mode(args[0] as u32, args[1] as u32, args[2] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::PciInit as u32 => {
            sys_pci_init(args[0] as u32, args[1], args[2] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::PciAddSubtractIoRange as u32 => sys_pci_add_subtract_io_range(
            args[0] as u32,
            args[1] != 0,
            args[2] as u64,
            args[3] as u64,
            args[4] != 0,
        )
        .map(|_| 0),
        num if num == ZirconSyscall::PcFirmwareTables as u32
            || num == ZirconSyscall::PcFirmwareTablesCompat as u32 =>
        {
            sys_pc_firmware_tables(args[0] as u32, args[1], args[2]).map(|_| 0)
        }
        num if num == ZirconSyscall::SmcCall as u32 => {
            sys_smc_call(args[0] as u32, args[1], args[2]).map(|_| 0)
        }
        num if num == ZirconSyscall::GuestCreate as u32 => {
            let mut guest = 0u32;
            let mut vmar = 0u32;
            sys_guest_create(args[0] as u32, args[1] as u32, &mut guest, &mut vmar)
                .map(|_| ((guest as usize) << 32) | vmar as usize)
        }
        num if num == ZirconSyscall::GuestSetTrap as u32 => sys_guest_set_trap(
            args[0] as u32,
            args[1] as u32,
            args[2] as u64,
            args[3] as u64,
            args[4] as u32,
            args[5] as u64,
        )
        .map(|_| 0),
        num if num == ZirconSyscall::VcpuCreate as u32 => {
            let mut out = 0u32;
            sys_vcpu_create(args[0] as u32, args[1] as u32, args[2] as u64, &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::VcpuResume as u32 => {
            sys_vcpu_resume(args[0] as u32, args[1]).map(|_| 0)
        }
        num if num == ZirconSyscall::VcpuInterrupt as u32 => {
            sys_vcpu_interrupt(args[0] as u32, args[1] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::VcpuReadState as u32 => {
            sys_vcpu_read_state(args[0] as u32, args[1] as u32, args[2], args[3]).map(|_| 0)
        }
        num if num == ZirconSyscall::VcpuWriteState as u32 => {
            sys_vcpu_write_state(args[0] as u32, args[1] as u32, args[2], args[3]).map(|_| 0)
        }
        num if num == ZirconSyscall::SystemMexec as u32 => {
            sys_system_mexec(args[0] as u32, args[1] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::SystemMexecPayloadGet as u32 => {
            sys_system_mexec_payload_get(args[0], args[1]).map(|_| 0)
        }
        num if num == ZirconSyscall::SystemPowerctl as u32 => {
            sys_system_powerctl(args[0] as u32, args[1] as u32, args[2]).map(|_| 0)
        }
        num if num == ZirconSyscall::PagerCreate as u32 => {
            let mut out = 0u32;
            sys_pager_create(args[0] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::PagerCreateVmo as u32 => {
            let mut out = 0u32;
            sys_pager_create_vmo(
                args[0] as u32,
                args[1] as u32,
                args[2] as u32,
                args[3] as u64,
                args[4],
                &mut out,
            )
            .map(|_| out as usize)
        }
        num if num == ZirconSyscall::PagerDetachVmo as u32 => {
            sys_pager_detach_vmo(args[0] as u32, args[1] as u32).map(|_| 0)
        }
        num if num == ZirconSyscall::PagerSupplyPages as u32 => sys_pager_supply_pages(
            args[0] as u32,
            args[1] as u32,
            args[2],
            args[3],
            args[4] as u32,
            args[5],
        )
        .map(|_| 0),
        num if num == ZirconSyscall::SyscallTest0 as u32
            || num == ZirconSyscall::SyscallTest1 as u32
            || num == ZirconSyscall::SyscallTest2 as u32
            || num == ZirconSyscall::SyscallTest3 as u32
            || num == ZirconSyscall::SyscallTest4 as u32
            || num == ZirconSyscall::SyscallTest5 as u32
            || num == ZirconSyscall::SyscallTest6 as u32
            || num == ZirconSyscall::SyscallTest7 as u32
            || num == ZirconSyscall::SyscallTest8 as u32
            || num == ZirconSyscall::SyscallTestWrapper as u32 =>
        {
            Ok(0)
        }
        num if num == ZirconSyscall::Count as u32 => Ok(0),
        184..=186 | 193..=196 => Ok(0),
        num if num == ZirconSyscall::SystemGetEventCompat as u32 => {
            let mut out = 0u32;
            sys_system_get_event(args[0] as u32, args[1] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::TaskCreateExceptionChannelCompat as u32 => {
            let mut out = 0u32;
            sys_create_exception_channel(args[0] as u32, args[1] as u32, &mut out)
                .map(|_| out as usize)
        }
        num if num == ZirconSyscall::ExceptionGetThreadCompat as u32 => {
            let mut out = 0u32;
            sys_exception_get_thread(args[0] as u32, &mut out).map(|_| out as usize)
        }
        num if num == ZirconSyscall::ExceptionGetProcessCompat as u32 => {
            let mut out = 0u32;
            sys_exception_get_process(args[0] as u32, &mut out).map(|_| out as usize)
        }
        num if syscall_logic::zircon_syscall_interface_known(num) => {
            warn!("Unsupported Zircon syscall interface: {}", syscall_num);
            Err(ZxError::ErrNotSupported)
        }
        _ => {
            warn!("Unimplemented Zircon syscall: {}", syscall_num);
            Err(ZxError::ErrNotSupported)
        }
    }
}

// ============================================================================
// Initialization
// ============================================================================

/// Initialize syscall subsystem
pub fn init() {
    info!("Initializing syscall interface layer...");
    info!("  - Linux syscall interface: ready");
    info!("  - Zircon syscall interface: ready");
    info!("  - Handle management: ready");
    info!("  - VMO/VMAR support: ready");
}
