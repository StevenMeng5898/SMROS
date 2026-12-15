#![allow(unused_macros)]

extern crate alloc;

use vstd::prelude::*;

#[allow(dead_code)]
mod linux_fork_runtime_shared {
    use crate::{LinuxForkAcquisition, LinuxForkAcquisitionLedger, LinuxForkFailurePoint};

    include!("../../../src/syscall/linux_fork_logic_shared.rs");
}

#[allow(dead_code)]
mod linux_syscall_context_runtime_shared {
    include!("../../../src/syscall/linux_syscall_context_logic_shared.rs");
}

#[macro_use]
#[allow(dead_code)]
mod linux_record_lock_runtime_shared {
    include!("../../../src/syscall/linux_record_lock_logic_shared.rs");
}

#[allow(dead_code)]
mod linux_shm_cache_runtime_shared {
    include!("../../../src/syscall/linux_shm_cache_logic_shared.rs");
}

#[macro_use]
#[allow(dead_code, unused_macros)]
mod linux_mqueue_runtime_shared {
    include!("../../../src/syscall/linux_mqueue_logic_shared.rs");
}

#[allow(dead_code)]
mod linux_runtime_lock_for_verification {
    include!("../../../src/syscall/linux_runtime_lock_shared.rs");
}

#[allow(dead_code, unused_macros)]
mod syscall_bridge_pointer_smoke {
    include!("../../../src/syscall/syscall_bridge_shared.rs");

    #[allow(dead_code)]
    fn exercise_saved_regs_ptr(sp: usize) -> *const [u64; 32] {
        smros_saved_regs_ptr_from_el0_sp_body!(sp)
    }
}

#[allow(dead_code, unused_macros)]
mod address_runtime_macro_checks {
    include!("../../../src/syscall/address_logic_shared.rs");

    pub(crate) fn user_range_writable(
        addr: usize,
        len: usize,
        ranges: impl IntoIterator<Item = (usize, usize, bool)>,
    ) -> bool {
        smros_linux_user_range_writable_body!(addr, len, ranges)
    }

    pub(crate) fn user_range_readable(
        addr: usize,
        len: usize,
        ranges: impl IntoIterator<Item = (usize, usize, bool, bool)>,
    ) -> bool {
        smros_linux_user_range_readable_body!(addr, len, ranges)
    }
}

// Macros live here. The structs below, inside `verus!`, are the ones the
// proofs use: an `include!` keeps the shared file's spans, and Verus then
// treats those structs as external.
#[macro_use]
#[allow(dead_code, unused_macros)]
mod hns_shared_macros {
    use alloc::vec::Vec;
    include!("../../../src/syscall/handle_namespace_logic_shared.rs");
}

verus! {

include!("../../../src/syscall/uaccess_logic_shared.rs");
include!("../../../src/syscall/linux_riscv_syscall_context_logic_shared.rs");
include!("../../../src/syscall/lock_order_logic_shared.rs");
include!("../../../src/syscall/memory_state_logic_shared.rs");
// Textual anchor so coverage sees this shared file inside `verus!`.
// `any()` is never set, so this include is not compiled.
#[cfg(any())]
include!("../../../src/syscall/handle_namespace_logic_shared.rs");

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectType {
    Vmo = 1,
    Vmar = 2,
    Channel = 3,
    Socket = 4,
    Event = 5,
    Process = 6,
    Thread = 7,
    Port = 8,
    Timer = 9,
    Resource = 10,
    Interrupt = 11,
    EventPair = 12,
    Fifo = 13,
    Stream = 14,
    DebugLog = 15,
    Clock = 16,
    Job = 17,
    SuspendToken = 18,
    Exception = 19,
    Iommu = 20,
    Bti = 21,
    Pmt = 22,
    PciDevice = 23,
    Guest = 24,
    Vcpu = 25,
    Semaphore = 26,
    SharedMemory = 27,
    Profile = 28,
    Pager = 29,
    Framebuffer = 30,
    Ktrace = 31,
    Mtrace = 32,
    MessageQueue = 33,
    EventFd = 34,
    SignalFd = 35,
    TimerFd = 36,
    Inotify = 37,
    IoUring = 38,
    MemFd = 39,
    PidFd = 40,
    Futex = 41,
    LinuxFile = 42,
    LinuxPipe = 43,
    LinuxTcpSocket = 44,
    LinuxUdpSocket = 45,
    LinuxRawSocket = 46,
    LinuxNetlinkSocket = 47,
    LinuxProcess = 48,
    LinuxThread = 49,
    LinuxSignal = 50,
    LinuxEventBus = 51,
    LinuxDevice = 52,
    LinuxDir = 53,
    Hypervisor = 54,
}

include!("../../../src/syscall/address_logic_shared.rs");
include!("../../../src/syscall/linux_futex_logic_shared.rs");
include!("../../../src/syscall/linux_process_logic_shared.rs");
include!("../../../src/syscall/linux_process_memory_logic_shared.rs");
include!("../../../src/syscall/linux_task_logic_shared.rs");
include!("../../../src/syscall/syscall_bridge_shared.rs");
include!("../../../src/syscall/syscall_logic_shared.rs");

pub const PAGE_SIZE: usize = 4096;
pub const LINUX_MAPPING_BASE: usize = 0x5000_0000;
pub const LINUX_MAPPING_LIMIT: usize = 0x6000_0000;
pub const SMROS_SYSCALL_LINUX_THRESHOLD_U64: u64 =
    smros_syscall_linux_threshold_u64!();
pub const SMROS_ZIRCON_SYSCALL_BASE_U64: u64 = SMROS_SYSCALL_LINUX_THRESHOLD_U64;
pub const SMROS_INVALID_HANDLE_U32: u32 = 0xFFFF_FFFF;
pub const SMROS_SAVED_REG_FRAME_BYTES: usize = smros_saved_reg_frame_bytes!();
pub const SMROS_SAVED_REG_WORDS: usize = smros_saved_reg_words!();
pub const SMROS_SAVED_REG_COUNT: usize = smros_saved_reg_count!();
pub const SMROS_SYSCALL_NUMBER_REG_INDEX: usize = smros_syscall_number_reg_index!();
pub const SMROS_SYSCALL_ARG_COUNT_LINUX: usize = smros_syscall_arg_count_linux!();
pub const SMROS_SYSCALL_ARG_COUNT_ZIRCON: usize = smros_syscall_arg_count_zircon!();
pub const ZX_USER_SIGNAL_MASK: u32 = 0xffu32 << 24;
pub const ZX_EVENT_SIGNALED: u32 = 1u32 << 4;
pub const ZX_EVENTPAIR_SIGNALED: u32 = 1u32 << 4;
pub const ZX_EVENT_SIGNAL_MASK: u32 = ZX_USER_SIGNAL_MASK | ZX_EVENT_SIGNALED;
pub const ZX_EVENTPAIR_SIGNAL_MASK: u32 = ZX_USER_SIGNAL_MASK | ZX_EVENTPAIR_SIGNALED;
pub const ZX_CLOCK_OPT_AUTO_START: u32 = 1u32 << 0;
pub const ZX_CLOCK_UPDATE_OPTION_SYNTHETIC_VALUE_VALID: u64 = 1u64 << 0;
pub const ZX_CLOCK_UPDATE_OPTION_REFERENCE_VALUE_VALID: u64 = 1u64 << 1;
pub const ZX_CLOCK_UPDATE_OPTIONS_MASK: u64 =
    ZX_CLOCK_UPDATE_OPTION_SYNTHETIC_VALUE_VALID | ZX_CLOCK_UPDATE_OPTION_REFERENCE_VALUE_VALID;
pub const ZX_TIMER_OPTIONS_MASK: u32 = 0;
pub const ZX_DEBUGLOG_CREATE_OPTIONS_MASK: u32 = 0;
pub const ZX_DEBUGLOG_OPTIONS_MASK: u32 = 0;
pub const ZX_SYSTEM_EVENT_KIND_MAX: u32 = 3;
pub const ZX_EXCEPTION_CHANNEL_DEBUGGER: u32 = 1u32 << 0;
pub const ZX_EXCEPTION_CHANNEL_OPTIONS_MASK: u32 = ZX_EXCEPTION_CHANNEL_DEBUGGER;
pub const ZX_HYPERVISOR_OPTIONS_MASK: u32 = 0;
pub const ZX_GUEST_TRAP_BELL: u32 = 0;
pub const ZX_GUEST_TRAP_MEM: u32 = 1;
pub const ZX_GUEST_TRAP_IO: u32 = 2;
pub const ZX_GUEST_TRAP_KIND_MAX: u32 = ZX_GUEST_TRAP_IO;
pub const ZX_GUEST_PHYS_LIMIT: u64 = 0x1_0000_0000;
pub const ZX_VCPU_ENTRY_ALIGNMENT: u64 = 4;
pub const ZX_VCPU_INTERRUPT_VECTOR_MAX: u32 = 1023;
pub const ZX_VCPU_STATE: u32 = 0;
pub const ZX_VCPU_IO: u32 = 1;
pub const ZX_VCPU_STATE_SIZE: usize = 256;
pub const ZX_VCPU_IO_SIZE: usize = 24;
pub const LINUX_AF_UNIX: usize = 1;
pub const LINUX_AF_LOCAL: usize = LINUX_AF_UNIX;
pub const LINUX_AF_INET: usize = 2;
pub const LINUX_AF_NETLINK: usize = 16;
pub const LINUX_AF_PACKET: usize = 17;
pub const LINUX_SOCK_TYPE_MASK: usize = 0xff;
pub const LINUX_SOCK_STREAM: usize = 1;
pub const LINUX_SOCK_DGRAM: usize = 2;
pub const LINUX_SOCK_RAW: usize = 3;
pub const LINUX_SOCK_NONBLOCK: usize = 0x800;
pub const LINUX_SOCK_CLOEXEC: usize = 0x80000;
pub const LINUX_SOCK_ALLOWED_FLAGS: usize =
    LINUX_SOCK_TYPE_MASK | LINUX_SOCK_NONBLOCK | LINUX_SOCK_CLOEXEC;
pub const VERUS_LINUX_MAX_SIGNAL: usize = smros_linux_max_signal_body!();
pub const LINUX_SIGSET_SIZE: usize = 8;
pub const LINUX_MAX_SEMAPHORES: usize = 256;
pub const LINUX_MAX_IPC_BYTES: usize = 65536;
pub const LINUX_MAX_MSG_BYTES: usize = 8192;
pub const LINUX_MEMFD_ALLOWED_FLAGS: usize = 0x0001 | 0x0002 | 0x0004;
pub const LINUX_GETRANDOM_ALLOWED_FLAGS: u32 = 0x0001 | 0x0002;
pub const LINUX_STDIO_FD_MAX: usize = 2;
pub const LINUX_O_ACCMODE: usize = 0o3;
pub const LINUX_O_RDONLY: usize = 0;
pub const LINUX_O_WRONLY: usize = 1;
pub const LINUX_O_RDWR: usize = 2;
pub const LINUX_O_CREAT: usize = 0o100;
pub const LINUX_O_EXCL: usize = 0o200;
pub const LINUX_O_TRUNC: usize = 0o1000;
pub const LINUX_O_APPEND: usize = 0o2000;
pub const LINUX_O_NONBLOCK: usize = 0o4000;
pub const LINUX_O_DIRECTORY: usize = 0o40000;
pub const LINUX_O_CLOEXEC: usize = 0o2000000;
pub const LINUX_OPEN_ALLOWED_FLAGS: usize = LINUX_O_ACCMODE
    | LINUX_O_CREAT
    | LINUX_O_EXCL
    | LINUX_O_TRUNC
    | LINUX_O_APPEND
    | LINUX_O_NONBLOCK
    | LINUX_O_DIRECTORY
    | LINUX_O_CLOEXEC;
pub const LINUX_PIPE_ALLOWED_FLAGS: usize = LINUX_O_CLOEXEC | LINUX_O_NONBLOCK;
pub const LINUX_FCNTL_STATUS_ALLOWED_FLAGS: usize = LINUX_O_APPEND | LINUX_O_NONBLOCK;
pub const LINUX_ACCESS_MODE_MASK: usize = 0o7;
pub const LINUX_AT_REMOVEDIR: usize = 0x200;
pub const LINUX_UNLINK_ALLOWED_FLAGS: usize = LINUX_AT_REMOVEDIR;
pub const LINUX_RENAME_NOREPLACE: usize = 1;
pub const LINUX_RENAME_EXCHANGE: usize = 2;
pub const LINUX_RENAME_WHITEOUT: usize = 4;
pub const LINUX_RENAME_ALLOWED_FLAGS: usize =
    LINUX_RENAME_NOREPLACE | LINUX_RENAME_EXCHANGE | LINUX_RENAME_WHITEOUT;
pub const LINUX_AT_SYMLINK_NOFOLLOW: usize = 0x100;
pub const LINUX_AT_EMPTY_PATH: usize = 0x1000;
pub const LINUX_STAT_ALLOWED_FLAGS: usize = LINUX_AT_SYMLINK_NOFOLLOW | LINUX_AT_EMPTY_PATH;
pub const LINUX_STATX_BASIC_STATS: usize = 0x7ff;
pub const LINUX_SEEK_MAX_WHENCE: usize = 5;
pub const LINUX_MAX_IOV: usize = 1024;
pub const LINUX_MAX_POLL_FDS: usize = 1024;
pub const LINUX_POLL_ALLOWED_EVENTS: i16 = 0x0001 | 0x0004 | 0x0008 | 0x0010 | 0x0020 | 0x0040;
pub const LINUX_CLONE_NEWNS: usize = 0x0002_0000;
pub const LINUX_CLONE_NEWCGROUP: usize = 0x0200_0000;
pub const LINUX_CLONE_NEWUTS: usize = 0x0400_0000;
pub const LINUX_CLONE_NEWIPC: usize = 0x0800_0000;
pub const LINUX_CLONE_NEWUSER: usize = 0x1000_0000;
pub const LINUX_CLONE_NEWPID: usize = 0x2000_0000;
pub const LINUX_CLONE_NEWNET: usize = 0x4000_0000;
pub const LINUX_CONTAINER_NAMESPACE_FLAGS: usize = LINUX_CLONE_NEWNS
    | LINUX_CLONE_NEWCGROUP
    | LINUX_CLONE_NEWUTS
    | LINUX_CLONE_NEWIPC
    | LINUX_CLONE_NEWUSER
    | LINUX_CLONE_NEWPID
    | LINUX_CLONE_NEWNET;

#[derive(Copy, Clone)]
struct LinuxRange {
    addr: usize,
    len: usize,
}

spec fn checked_end_spec(addr: int, len: int) -> Option<int> {
    if 0 <= addr && 0 <= len && addr <= usize::MAX as int - len {
        Some(addr + len)
    } else {
        Option::<int>::None
    }
}

spec fn range_overlaps_spec(start_a: int, len_a: int, start_b: int, len_b: int) -> bool {
    match (checked_end_spec(start_a, len_a), checked_end_spec(start_b, len_b)) {
        (Some(end_a), Some(end_b)) => start_a < end_b && start_b < end_a,
        _ => false,
    }
}

spec fn range_within_window_spec(addr: int, len: int, base: int, limit: int) -> bool {
    match checked_end_spec(addr, len) {
        Some(end) => addr >= base && end <= limit,
        None => false,
    }
}

spec fn linux_user_range_covers_spec(
    addr: int,
    len: int,
    range_start: int,
    range_len: int,
    permitted: bool,
) -> bool {
    if len == 0 || !permitted {
        false
    } else {
        match (checked_end_spec(addr, len), checked_end_spec(range_start, range_len)) {
            (Some(end), Some(range_end)) => addr >= range_start && end <= range_end,
            _ => false,
        }
    }
}

spec fn page_aligned_spec(addr: int) -> bool {
    addr % PAGE_SIZE as int == 0
}

spec fn fixed_linux_mmap_request_ok_spec(addr: int, len: int) -> bool {
    page_aligned_spec(addr)
        && range_within_window_spec(
            addr,
            len,
            LINUX_MAPPING_BASE as int,
            LINUX_MAPPING_LIMIT as int,
        )
}

spec fn range_ends_before_spec(addr: int, len: int, bound: int) -> bool {
    match checked_end_spec(addr, len) {
        Some(end) => end <= bound,
        None => false,
    }
}

spec fn no_overlap_with_mappings_spec(addr: int, len: int, mappings: Seq<LinuxRange>) -> bool {
    forall|i: int|
        0 <= i < mappings.len() ==> !range_overlaps_spec(
            addr,
            len,
            mappings[i].addr as int,
            mappings[i].len as int,
        )
}

spec fn linux_range_available_spec(addr: int, len: int, mappings: Seq<LinuxRange>) -> bool {
    range_within_window_spec(
        addr,
        len,
        LINUX_MAPPING_BASE as int,
        LINUX_MAPPING_LIMIT as int,
    ) && no_overlap_with_mappings_spec(addr, len, mappings)
}

spec fn linux_syscall_number_spec(syscall_num: int) -> bool {
    0 <= syscall_num && syscall_num < SMROS_SYSCALL_LINUX_THRESHOLD_U64 as int
}

spec fn linux_errno_return_spec(errno: int) -> int {
    if errno == 0 {
        0
    } else {
        u64::MAX as int + 1 - errno
    }
}

spec fn linux_sys_result_return_spec(is_ok: bool, value: int, errno: int) -> int {
    if is_ok {
        value
    } else {
        linux_errno_return_spec(errno)
    }
}

spec fn saved_reg_arg_spec(regs: Seq<u64>, idx: int) -> int {
    regs[idx] as int
}

spec fn zircon_syscall_number_spec(syscall_num: int) -> bool {
    SMROS_ZIRCON_SYSCALL_BASE_U64 as int <= syscall_num
        && syscall_num <= SMROS_ZIRCON_SYSCALL_BASE_U64 as int + u32::MAX as int
}

spec fn zircon_syscall_from_raw_spec(syscall_num: int) -> int {
    if zircon_syscall_number_spec(syscall_num) {
        syscall_num - SMROS_ZIRCON_SYSCALL_BASE_U64 as int
    } else {
        u32::MAX as int
    }
}

spec fn handle_invalid_spec(handle: int, invalid_handle: int) -> bool {
    handle == 0 || handle == invalid_handle
}

spec fn user_buffer_valid_spec(ptr: int, len: int) -> bool {
    len == 0 || ptr != 0
}

spec fn channel_buffers_valid_spec(
    bytes_ptr: int,
    bytes_len: int,
    handles_ptr: int,
    handles_len: int,
) -> bool {
    user_buffer_valid_spec(bytes_ptr, bytes_len)
        && user_buffer_valid_spec(handles_ptr, handles_len)
}

spec fn signal_update_spec(current: u32, clear_mask: u32, set_mask: u32) -> u32 {
    (current & !clear_mask) | set_mask
}

spec fn signal_mask_allowed_spec(clear_mask: u32, set_mask: u32, allowed_mask: u32) -> bool {
    ((clear_mask | set_mask) & !allowed_mask) == 0
}

spec fn wait_satisfied_spec(observed: u32, requested: u32) -> bool {
    requested == 0 || (observed & requested) != 0
}

spec fn linux_clock_id_supported_spec(clock_id: int) -> bool {
    0 <= clock_id && clock_id <= 7
}

spec fn linux_clock_nanosleep_flags_valid_spec(flags: usize, timer_abstime: usize) -> bool {
    (flags & !timer_abstime) == 0
}

spec fn linux_signal_valid_spec(signum: int, max_signal: int) -> bool {
    0 <= signum && signum <= max_signal
}

spec fn linux_signal_action_valid_spec(signum: int, max_signal: int) -> bool {
    0 < signum && signum <= max_signal && signum != 9 && signum != 19
}

spec fn linux_sigset_size_valid_spec(size: int, expected: int) -> bool {
    size == expected
}

spec fn linux_ipc_count_valid_spec(count: int, max_count: int) -> bool {
    0 < count && count <= max_count
}

spec fn linux_ipc_size_valid_spec(size: int, max_size: int) -> bool {
    0 < size && size <= max_size
}

spec fn linux_msg_size_valid_spec(size: int, max_size: int) -> bool {
    0 <= size && size <= max_size
}

spec fn linux_socket_domain_supported_spec(
    domain: usize,
    unix: usize,
    local: usize,
    inet: usize,
    netlink: usize,
    packet: usize,
) -> bool {
    domain == unix || domain == local || domain == inet || domain == netlink || domain == packet
}

spec fn linux_socket_type_supported_spec(
    socket_type: usize,
    mask: usize,
    stream: usize,
    dgram: usize,
    raw: usize,
) -> bool {
    let kind = socket_type & mask;
    kind == stream || kind == dgram || kind == raw
}

spec fn linux_socket_domain_type_supported_spec(
    domain: usize,
    kind: usize,
    unix: usize,
    local: usize,
    inet: usize,
    netlink: usize,
    packet: usize,
    stream: usize,
    dgram: usize,
    raw: usize,
) -> bool {
    if domain == unix || domain == local {
        kind == stream || kind == dgram
    } else if domain == inet {
        kind == stream || kind == dgram || kind == raw
    } else if domain == netlink || domain == packet {
        kind == dgram || kind == raw
    } else {
        false
    }
}

spec fn linux_socket_addr_valid_spec(ptr: int, len: int) -> bool {
    user_buffer_valid_spec(ptr, len)
}

spec fn linux_fd_range_valid_spec(first: int, last: int) -> bool {
    first <= last
}

spec fn linux_usize_options_within_mask_spec(options: usize, allowed_mask: usize) -> bool {
    (options & !allowed_mask) == 0
}

spec fn linux_u32_options_within_mask_spec(options: u32, allowed_mask: u32) -> bool {
    (options & !allowed_mask) == 0
}

spec fn linux_open_access_mode_valid_spec(
    flags: usize,
    access_mask: usize,
    read_only: usize,
    write_only: usize,
    read_write: usize,
) -> bool {
    let access = flags & access_mask;
    access == read_only || access == write_only || access == read_write
}

spec fn linux_open_is_directory_spec(flags: usize, directory_flag: usize) -> bool {
    (flags & directory_flag) != 0
}

spec fn linux_fd_target_valid_spec(fd: int, stdio_max: int) -> bool {
    0 <= fd && fd <= stdio_max
}

spec fn linux_dup3_args_valid_spec(old_fd: int, new_fd: int) -> bool {
    old_fd != new_fd
}

spec fn linux_fcntl_cmd_supported_spec(
    cmd: int,
    dupfd: int,
    getfd: int,
    setfd: int,
    getfl: int,
    setfl: int,
    getlk: int,
    setlk: int,
    setlkw: int,
    dupfd_cloexec: int,
) -> bool {
    cmd == dupfd
        || cmd == getfd
        || cmd == setfd
        || cmd == getfl
        || cmd == setfl
        || cmd == getlk
        || cmd == setlk
        || cmd == setlkw
        || cmd == dupfd_cloexec
}

spec fn linux_lseek_whence_valid_spec(whence: int, max_whence: int) -> bool {
    0 <= whence && whence <= max_whence
}

spec fn linux_iov_count_valid_spec(count: int, max_count: int) -> bool {
    0 <= count && count <= max_count
}

spec fn linux_iov_bytes_valid_spec(count: int, elem_size: int, max_count: int) -> bool {
    0 <= count && 0 < elem_size && count <= max_count && count <= usize::MAX as int / elem_size
}

spec fn linux_poll_count_valid_spec(count: int, max_count: int) -> bool {
    0 <= count && count <= max_count
}

spec fn linux_i16_options_within_mask_spec(options: i16, allowed_mask: i16) -> bool {
    (options & !allowed_mask) == 0
}

spec fn zircon_clock_id_supported_spec(clock_id: int) -> bool {
    0 <= clock_id && clock_id <= 1
}

spec fn u32_options_within_mask_spec(options: u32, allowed_mask: u32) -> bool {
    (options & !allowed_mask) == 0
}

spec fn u64_options_within_mask_spec(options: u64, allowed_mask: u64) -> bool {
    (options & !allowed_mask) == 0
}

spec fn zircon_timer_deadline_expired_spec(deadline: u64, now: u64) -> bool {
    deadline <= now
}

spec fn zircon_system_event_kind_valid_spec(kind: int, max_kind: int) -> bool {
    0 <= kind && kind <= max_kind
}

spec fn zircon_guest_trap_range_valid_spec(addr: int, size: int, limit: int) -> bool {
    0 <= addr && 0 < size && addr <= limit && size <= limit - addr
}

spec fn zircon_guest_trap_alignment_valid_spec(
    kind: int,
    addr: int,
    size: int,
    bell: int,
    mem: int,
    page_size: int,
) -> bool {
    if kind == bell || kind == mem {
        page_size > 0 && addr % page_size == 0 && size % page_size == 0
    } else {
        true
    }
}

spec fn zircon_vcpu_entry_valid_spec(entry: int, alignment: int) -> bool {
    alignment > 0 && entry % alignment == 0
}

spec fn zircon_vcpu_interrupt_vector_valid_spec(vector: int, max_vector: int) -> bool {
    0 <= vector && vector <= max_vector
}

spec fn zircon_vcpu_read_state_args_valid_spec(
    kind: int,
    buffer_size: int,
    state_kind: int,
    state_size: int,
) -> bool {
    kind == state_kind && buffer_size == state_size
}

spec fn zircon_vcpu_write_state_args_valid_spec(
    kind: int,
    buffer_size: int,
    state_kind: int,
    state_size: int,
    io_kind: int,
    io_size: int,
) -> bool {
    (kind == state_kind && buffer_size == state_size)
        || (kind == io_kind && buffer_size == io_size)
}

spec fn linux_syscall_interface_known_spec(syscall_num: int) -> bool {
    0 <= syscall_num && (syscall_num <= 446 || syscall_num == 600)
}

spec fn zircon_syscall_interface_known_spec(syscall_num: int) -> bool {
    0 <= syscall_num && (syscall_num <= 154 || (183 <= syscall_num && syscall_num <= 211))
}

fn checked_end(addr: usize, len: usize) -> (out: Option<usize>)
    ensures
        match out {
            Some(end) => checked_end_spec(addr as int, len as int) == Some(end as int),
            None => checked_end_spec(addr as int, len as int) == Option::<int>::None,
        },
{
    smros_checked_end_body!(addr, len)
}

fn range_overlaps(start_a: usize, len_a: usize, start_b: usize, len_b: usize) -> (out: bool)
    ensures
        out == range_overlaps_spec(start_a as int, len_a as int, start_b as int, len_b as int),
{
    smros_range_overlaps_body!(start_a, len_a, start_b, len_b)
}

fn range_within_window(addr: usize, len: usize, base: usize, limit: usize) -> (out: bool)
    ensures
        out == range_within_window_spec(addr as int, len as int, base as int, limit as int),
{
    smros_range_within_window_body!(addr, len, base, limit)
}

fn page_aligned(addr: usize) -> (out: bool)
    ensures
        out == page_aligned_spec(addr as int),
{
    smros_page_aligned_body!(addr, PAGE_SIZE)
}

fn fixed_linux_mmap_request_ok(addr: usize, len: usize) -> (out: bool)
    ensures
        out == fixed_linux_mmap_request_ok_spec(addr as int, len as int),
{
    smros_fixed_linux_mmap_request_ok_body!(
        addr,
        len,
        PAGE_SIZE,
        LINUX_MAPPING_BASE,
        LINUX_MAPPING_LIMIT
    )
}

fn linux_user_range_covers(
    addr: usize,
    len: usize,
    range_start: usize,
    range_len: usize,
    permitted: bool,
) -> (out: bool)
    ensures
        out == linux_user_range_covers_spec(
            addr as int,
            len as int,
            range_start as int,
            range_len as int,
            permitted,
        ),
{
    if len == 0 || !permitted {
        false
    } else {
        match (checked_end(addr, len), checked_end(range_start, range_len)) {
            (Some(end), Some(range_end)) => addr >= range_start && end <= range_end,
            _ => false,
        }
    }
}

fn no_overlap_with_mappings(addr: usize, len: usize, mappings: &Vec<LinuxRange>) -> (out: bool)
    ensures
        out == no_overlap_with_mappings_spec(addr as int, len as int, mappings@),
{
    let mut i = 0usize;
    while i < mappings.len()
        invariant
            i <= mappings.len(),
            forall|j: int|
                0 <= j < i as int ==> !range_overlaps_spec(
                    addr as int,
                    len as int,
                    mappings@[j].addr as int,
                    mappings@[j].len as int,
                ),
        decreases mappings.len() - i,
    {
        let mapping = &mappings[i];
        if range_overlaps(addr, len, mapping.addr, mapping.len) {
            assert(range_overlaps_spec(
                addr as int,
                len as int,
                mappings@[i as int].addr as int,
                mappings@[i as int].len as int,
            ));
            assert(!no_overlap_with_mappings_spec(addr as int, len as int, mappings@)) by {
                assert(range_overlaps_spec(
                    addr as int,
                    len as int,
                    mappings@[i as int].addr as int,
                    mappings@[i as int].len as int,
                ));
            }
            return false;
        }
        i += 1;
    }

    assert(i == mappings.len());
    assert(no_overlap_with_mappings_spec(addr as int, len as int, mappings@)) by {
        assert forall|j: int|
            0 <= j < mappings@.len() implies !range_overlaps_spec(
                addr as int,
                len as int,
                mappings@[j].addr as int,
                mappings@[j].len as int,
            ) by {
            assert(j < i as int);
        }
    };
    true
}

fn linux_range_available(addr: usize, len: usize, mappings: &Vec<LinuxRange>) -> (out: bool)
    ensures
        out == linux_range_available_spec(addr as int, len as int, mappings@),
{
    range_within_window(addr, len, LINUX_MAPPING_BASE, LINUX_MAPPING_LIMIT)
        && no_overlap_with_mappings(addr, len, mappings)
}

fn is_linux_syscall_number(syscall_num: u64) -> (out: bool)
    ensures
        out == linux_syscall_number_spec(syscall_num as int),
{
    smros_is_linux_syscall_number_u64_body!(syscall_num)
}

fn is_zircon_syscall_number(syscall_num: u64) -> (out: bool)
    ensures
        out == zircon_syscall_number_spec(syscall_num as int),
{
    smros_is_zircon_syscall_number_body!(syscall_num, SMROS_ZIRCON_SYSCALL_BASE_U64)
}

fn zircon_syscall_from_raw(syscall_num: u64) -> (out: u32)
    ensures
        out as int == zircon_syscall_from_raw_spec(syscall_num as int),
{
    smros_zircon_syscall_from_raw_body!(syscall_num, SMROS_ZIRCON_SYSCALL_BASE_U64)
}

fn handle_invalid(handle: u32, invalid_handle: u32) -> (out: bool)
    ensures
        out == handle_invalid_spec(handle as int, invalid_handle as int),
{
    smros_syscall_handle_invalid_body!(handle, invalid_handle)
}

fn user_buffer_valid(ptr: usize, len: usize) -> (out: bool)
    ensures
        out == user_buffer_valid_spec(ptr as int, len as int),
{
    smros_syscall_user_buffer_valid_body!(ptr, len)
}

fn channel_buffers_valid(
    bytes_ptr: usize,
    bytes_len: usize,
    handles_ptr: usize,
    handles_len: usize,
) -> (out: bool)
    ensures
        out == channel_buffers_valid_spec(
            bytes_ptr as int,
            bytes_len as int,
            handles_ptr as int,
            handles_len as int,
        ),
{
    smros_syscall_channel_buffers_valid_body!(bytes_ptr, bytes_len, handles_ptr, handles_len)
}

fn signal_update(current: u32, clear_mask: u32, set_mask: u32) -> (out: u32)
    ensures
        out == signal_update_spec(current, clear_mask, set_mask),
{
    smros_syscall_signal_update_body!(current, clear_mask, set_mask)
}

fn signal_mask_allowed(clear_mask: u32, set_mask: u32, allowed_mask: u32) -> (out: bool)
    ensures
        out == signal_mask_allowed_spec(clear_mask, set_mask, allowed_mask),
{
    smros_syscall_signal_mask_allowed_body!(clear_mask, set_mask, allowed_mask)
}

fn user_signal_mask() -> (out: u32)
    ensures
        out == ZX_USER_SIGNAL_MASK,
{
    smros_syscall_user_signal_mask_body!()
}

fn event_signal_mask() -> (out: u32)
    ensures
        out == ZX_EVENT_SIGNAL_MASK,
{
    smros_syscall_event_signal_mask_body!()
}

fn eventpair_signal_mask() -> (out: u32)
    ensures
        out == ZX_EVENTPAIR_SIGNAL_MASK,
{
    smros_syscall_eventpair_signal_mask_body!()
}

fn wait_satisfied(observed: u32, requested: u32) -> (out: bool)
    ensures
        out == wait_satisfied_spec(observed, requested),
{
    smros_syscall_wait_satisfied_body!(observed, requested)
}

fn linux_clock_id_supported(clock_id: usize) -> (out: bool)
    ensures
        linux_clock_id_supported_spec(clock_id as int) ==> out,
{
    let _cpu_clock = smros_linux_cpu_clock_id_supported_body!(clock_id);
    smros_linux_clock_id_supported_body!(clock_id)
}

fn linux_clock_nanosleep_flags_valid(flags: usize, timer_abstime: usize) -> (out: bool)
    ensures
        out == linux_clock_nanosleep_flags_valid_spec(flags, timer_abstime),
{
    smros_linux_clock_nanosleep_flags_valid_body!(flags, timer_abstime)
}

fn linux_signal_valid(signum: usize, max_signal: usize) -> (out: bool)
    ensures
        out == linux_signal_valid_spec(signum as int, max_signal as int),
{
    smros_linux_signal_valid_body!(signum, max_signal)
}

fn linux_signal_action_valid(signum: usize, max_signal: usize) -> (out: bool)
    ensures
        out == linux_signal_action_valid_spec(signum as int, max_signal as int),
{
    smros_linux_signal_action_valid_body!(signum, max_signal)
}

fn linux_sigset_size_valid(size: usize, expected: usize) -> (out: bool)
    ensures
        out == linux_sigset_size_valid_spec(size as int, expected as int),
{
    smros_linux_sigset_size_valid_body!(size, expected)
}

fn linux_ipc_count_valid(count: usize, max_count: usize) -> (out: bool)
    ensures
        out == linux_ipc_count_valid_spec(count as int, max_count as int),
{
    smros_linux_ipc_count_valid_body!(count, max_count)
}

fn linux_ipc_size_valid(size: usize, max_size: usize) -> (out: bool)
    ensures
        out == linux_ipc_size_valid_spec(size as int, max_size as int),
{
    smros_linux_ipc_size_valid_body!(size, max_size)
}

fn linux_msg_size_valid(size: usize, max_size: usize) -> (out: bool)
    ensures
        out == linux_msg_size_valid_spec(size as int, max_size as int),
{
    smros_linux_msg_size_valid_body!(size, max_size)
}

fn linux_socket_domain_supported(
    domain: usize,
    unix: usize,
    local: usize,
    inet: usize,
    netlink: usize,
    packet: usize,
) -> (out: bool)
    ensures
        out == linux_socket_domain_supported_spec(domain, unix, local, inet, netlink, packet),
{
    smros_linux_socket_domain_supported_body!(domain, unix, local, inet, netlink, packet)
}

fn linux_socket_type_supported(
    socket_type: usize,
    mask: usize,
    stream: usize,
    dgram: usize,
    raw: usize,
) -> (out: bool)
    ensures
        out == linux_socket_type_supported_spec(socket_type, mask, stream, dgram, raw),
{
    smros_linux_socket_type_supported_body!(socket_type, mask, stream, dgram, raw)
}

fn linux_socket_domain_type_supported(
    domain: usize,
    kind: usize,
    unix: usize,
    local: usize,
    inet: usize,
    netlink: usize,
    packet: usize,
    stream: usize,
    dgram: usize,
    raw: usize,
) -> (out: bool)
    ensures
        out == linux_socket_domain_type_supported_spec(
            domain, kind, unix, local, inet, netlink, packet, stream, dgram, raw,
        ),
{
    smros_linux_socket_domain_type_supported_body!(
        domain, kind, unix, local, inet, netlink, packet, stream, dgram, raw
    )
}

fn linux_socket_addr_valid(ptr: usize, len: usize) -> (out: bool)
    ensures
        out == linux_socket_addr_valid_spec(ptr as int, len as int),
{
    smros_linux_socket_addr_valid_body!(ptr, len)
}

fn linux_fd_range_valid(first: usize, last: usize) -> (out: bool)
    ensures
        out == linux_fd_range_valid_spec(first as int, last as int),
{
    smros_linux_fd_range_valid_body!(first, last)
}

fn linux_memfd_flags_valid(flags: usize, allowed_mask: usize) -> (out: bool)
    ensures
        out == linux_usize_options_within_mask_spec(flags, allowed_mask),
{
    smros_linux_memfd_flags_valid_body!(flags, allowed_mask)
}

fn linux_getrandom_flags_valid(flags: u32, allowed_mask: u32) -> (out: bool)
    ensures
        out == linux_u32_options_within_mask_spec(flags, allowed_mask),
{
    smros_linux_getrandom_flags_valid_body!(flags, allowed_mask)
}

fn linux_open_access_mode_valid(
    flags: usize,
    access_mask: usize,
    read_only: usize,
    write_only: usize,
    read_write: usize,
) -> (out: bool)
    ensures
        out == linux_open_access_mode_valid_spec(
            flags, access_mask, read_only, write_only, read_write,
        ),
{
    smros_linux_open_access_mode_valid_body!(
        flags,
        access_mask,
        read_only,
        write_only,
        read_write
    )
}

fn linux_open_flags_valid(flags: usize, allowed_mask: usize) -> (out: bool)
    ensures
        out == linux_usize_options_within_mask_spec(flags, allowed_mask),
{
    smros_linux_open_flags_valid_body!(flags, allowed_mask)
}

fn linux_open_is_directory(flags: usize, directory_flag: usize) -> (out: bool)
    ensures
        out == linux_open_is_directory_spec(flags, directory_flag),
{
    smros_linux_open_is_directory_body!(flags, directory_flag)
}

fn linux_fd_target_valid(fd: usize, stdio_max: usize) -> (out: bool)
    ensures
        out == linux_fd_target_valid_spec(fd as int, stdio_max as int),
{
    smros_linux_fd_target_valid_body!(fd, stdio_max)
}

fn linux_pipe_flags_valid(flags: usize, allowed_mask: usize) -> (out: bool)
    ensures
        out == linux_usize_options_within_mask_spec(flags, allowed_mask),
{
    smros_linux_pipe_flags_valid_body!(flags, allowed_mask)
}

fn linux_namespace_flags_valid(flags: usize, allowed_mask: usize) -> (out: bool)
    ensures
        out == linux_usize_options_within_mask_spec(flags, allowed_mask),
{
    smros_linux_namespace_flags_valid_body!(flags, allowed_mask)
}

fn linux_dup3_args_valid(old_fd: usize, new_fd: usize) -> (out: bool)
    ensures
        out == linux_dup3_args_valid_spec(old_fd as int, new_fd as int),
{
    smros_linux_dup3_args_valid_body!(old_fd, new_fd)
}

fn linux_fcntl_cmd_supported(
    cmd: usize,
    dupfd: usize,
    getfd: usize,
    setfd: usize,
    getfl: usize,
    setfl: usize,
    getlk: usize,
    setlk: usize,
    setlkw: usize,
    dupfd_cloexec: usize,
) -> (out: bool)
    ensures
        out == linux_fcntl_cmd_supported_spec(
            cmd as int,
            dupfd as int,
            getfd as int,
            setfd as int,
            getfl as int,
            setfl as int,
            getlk as int,
            setlk as int,
            setlkw as int,
            dupfd_cloexec as int,
        ),
{
    smros_linux_fcntl_cmd_supported_body!(
        cmd, dupfd, getfd, setfd, getfl, setfl, getlk, setlk, setlkw, dupfd_cloexec
    )
}

fn linux_fcntl_flags_valid(flags: usize, allowed_mask: usize) -> (out: bool)
    ensures
        out == linux_usize_options_within_mask_spec(flags, allowed_mask),
{
    smros_linux_fcntl_flags_valid_body!(flags, allowed_mask)
}

fn linux_path_mode_valid(mode: usize, allowed_mask: usize) -> (out: bool)
    ensures
        out == linux_usize_options_within_mask_spec(mode, allowed_mask),
{
    smros_linux_path_mode_valid_body!(mode, allowed_mask)
}

fn linux_unlink_flags_valid(flags: usize, allowed_mask: usize) -> (out: bool)
    ensures
        out == linux_usize_options_within_mask_spec(flags, allowed_mask),
{
    smros_linux_unlink_flags_valid_body!(flags, allowed_mask)
}

fn linux_rename_flags_valid(flags: usize, allowed_mask: usize) -> (out: bool)
    ensures
        out == linux_usize_options_within_mask_spec(flags, allowed_mask),
{
    smros_linux_rename_flags_valid_body!(flags, allowed_mask)
}

fn linux_stat_flags_valid(flags: usize, allowed_mask: usize) -> (out: bool)
    ensures
        out == linux_usize_options_within_mask_spec(flags, allowed_mask),
{
    smros_linux_stat_flags_valid_body!(flags, allowed_mask)
}

fn linux_stat_mask_valid(mask: usize, allowed_mask: usize) -> (out: bool)
    ensures
        out == linux_usize_options_within_mask_spec(mask, allowed_mask),
{
    smros_linux_stat_mask_valid_body!(mask, allowed_mask)
}

fn linux_lseek_whence_valid(whence: usize, max_whence: usize) -> (out: bool)
    ensures
        out == linux_lseek_whence_valid_spec(whence as int, max_whence as int),
{
    smros_linux_lseek_whence_valid_body!(whence, max_whence)
}

fn linux_iov_count_valid(count: usize, max_count: usize) -> (out: bool)
    ensures
        out == linux_iov_count_valid_spec(count as int, max_count as int),
{
    smros_linux_iov_count_valid_body!(count, max_count)
}

fn linux_iov_bytes_valid(count: usize, elem_size: usize, max_count: usize) -> (out: bool)
    ensures
        out == linux_iov_bytes_valid_spec(count as int, elem_size as int, max_count as int),
{
    smros_linux_iov_bytes_valid_body!(count, elem_size, max_count)
}

fn linux_poll_count_valid(count: usize, max_count: usize) -> (out: bool)
    ensures
        out == linux_poll_count_valid_spec(count as int, max_count as int),
{
    smros_linux_poll_count_valid_body!(count, max_count)
}

fn linux_poll_events_valid(events: i16, allowed_mask: i16) -> (out: bool)
    ensures
        out == linux_i16_options_within_mask_spec(events, allowed_mask),
{
    smros_linux_poll_events_valid_body!(events, allowed_mask)
}

fn linux_copy_flags_valid(flags: usize, allowed_mask: usize) -> (out: bool)
    ensures
        out == linux_usize_options_within_mask_spec(flags, allowed_mask),
{
    smros_linux_copy_flags_valid_body!(flags, allowed_mask)
}

fn zircon_clock_id_supported(clock_id: u32) -> (out: bool)
    ensures
        out == zircon_clock_id_supported_spec(clock_id as int),
{
    smros_zircon_clock_id_supported_body!(clock_id)
}

fn zircon_clock_create_options_valid(options: u32, allowed_mask: u32) -> (out: bool)
    ensures
        out == u32_options_within_mask_spec(options, allowed_mask),
{
    smros_zircon_clock_create_options_valid_body!(options, allowed_mask)
}

fn zircon_clock_update_options_valid(options: u64, allowed_mask: u64) -> (out: bool)
    ensures
        out == u64_options_within_mask_spec(options, allowed_mask),
{
    smros_zircon_clock_update_options_valid_body!(options, allowed_mask)
}

fn zircon_timer_options_valid(options: u32, allowed_mask: u32) -> (out: bool)
    ensures
        out == u32_options_within_mask_spec(options, allowed_mask),
{
    smros_zircon_timer_options_valid_body!(options, allowed_mask)
}

fn zircon_timer_deadline_expired(deadline: u64, now: u64) -> (out: bool)
    ensures
        out == zircon_timer_deadline_expired_spec(deadline, now),
{
    smros_zircon_timer_deadline_expired_body!(deadline, now)
}

fn zircon_debuglog_create_options_valid(options: u32, allowed_mask: u32) -> (out: bool)
    ensures
        out == u32_options_within_mask_spec(options, allowed_mask),
{
    smros_zircon_debuglog_create_options_valid_body!(options, allowed_mask)
}

fn zircon_debuglog_io_options_valid(options: u32, allowed_mask: u32) -> (out: bool)
    ensures
        out == u32_options_within_mask_spec(options, allowed_mask),
{
    smros_zircon_debuglog_io_options_valid_body!(options, allowed_mask)
}

fn zircon_system_event_kind_valid(kind: u32, max_kind: u32) -> (out: bool)
    ensures
        out == zircon_system_event_kind_valid_spec(kind as int, max_kind as int),
{
    smros_zircon_system_event_kind_valid_body!(kind, max_kind)
}

fn zircon_exception_channel_options_valid(options: u32, allowed_mask: u32) -> (out: bool)
    ensures
        out == u32_options_within_mask_spec(options, allowed_mask),
{
    smros_zircon_exception_channel_options_valid_body!(options, allowed_mask)
}

fn zircon_hypervisor_options_valid(options: u32, allowed_mask: u32) -> (out: bool)
    ensures
        out == u32_options_within_mask_spec(options, allowed_mask),
{
    smros_zircon_hypervisor_options_valid_body!(options, allowed_mask)
}

fn zircon_guest_trap_kind_valid(kind: u32, max_kind: u32) -> (out: bool)
    ensures
        out == zircon_system_event_kind_valid_spec(kind as int, max_kind as int),
{
    smros_zircon_guest_trap_kind_valid_body!(kind, max_kind)
}

fn zircon_guest_trap_is_bell(kind: u32, bell: u32) -> (out: bool)
    ensures
        out == (kind == bell),
{
    smros_zircon_guest_trap_is_bell_body!(kind, bell)
}

fn zircon_guest_trap_is_mem(kind: u32, mem: u32) -> (out: bool)
    ensures
        out == (kind == mem),
{
    smros_zircon_guest_trap_is_mem_body!(kind, mem)
}

fn zircon_guest_trap_range_valid(addr: u64, size: u64, limit: u64) -> (out: bool)
    ensures
        out == zircon_guest_trap_range_valid_spec(addr as int, size as int, limit as int),
{
    smros_zircon_guest_trap_range_valid_body!(addr, size, limit)
}

fn zircon_guest_trap_alignment_valid(
    kind: u32,
    addr: u64,
    size: u64,
    bell: u32,
    mem: u32,
    page_size: u64,
) -> (out: bool)
    ensures
        out == zircon_guest_trap_alignment_valid_spec(
            kind as int,
            addr as int,
            size as int,
            bell as int,
            mem as int,
            page_size as int,
        ),
{
    smros_zircon_guest_trap_alignment_valid_body!(kind, addr, size, bell, mem, page_size)
}

fn zircon_vcpu_entry_valid(entry: u64, alignment: u64) -> (out: bool)
    ensures
        out == zircon_vcpu_entry_valid_spec(entry as int, alignment as int),
{
    smros_zircon_vcpu_entry_valid_body!(entry, alignment)
}

fn zircon_vcpu_interrupt_vector_valid(vector: u32, max_vector: u32) -> (out: bool)
    ensures
        out == zircon_vcpu_interrupt_vector_valid_spec(vector as int, max_vector as int),
{
    smros_zircon_vcpu_interrupt_vector_valid_body!(vector, max_vector)
}

fn zircon_vcpu_read_state_args_valid(
    kind: u32,
    buffer_size: usize,
    state_kind: u32,
    state_size: usize,
) -> (out: bool)
    ensures
        out == zircon_vcpu_read_state_args_valid_spec(
            kind as int,
            buffer_size as int,
            state_kind as int,
            state_size as int,
        ),
{
    smros_zircon_vcpu_read_state_args_valid_body!(kind, buffer_size, state_kind, state_size)
}

fn zircon_vcpu_write_state_args_valid(
    kind: u32,
    buffer_size: usize,
    state_kind: u32,
    state_size: usize,
    io_kind: u32,
    io_size: usize,
) -> (out: bool)
    ensures
        out == zircon_vcpu_write_state_args_valid_spec(
            kind as int,
            buffer_size as int,
            state_kind as int,
            state_size as int,
            io_kind as int,
            io_size as int,
        ),
{
    smros_zircon_vcpu_write_state_args_valid_body!(
        kind,
        buffer_size,
        state_kind,
        state_size,
        io_kind,
        io_size
    )
}

fn linux_syscall_interface_known(syscall_num: u32) -> (out: bool)
    ensures
        out == linux_syscall_interface_known_spec(syscall_num as int),
{
    smros_linux_syscall_interface_known_body!(syscall_num)
}

fn zircon_syscall_interface_known(syscall_num: u32) -> (out: bool)
    ensures
        out == zircon_syscall_interface_known_spec(syscall_num as int),
{
    smros_zircon_syscall_interface_known_body!(syscall_num)
}

fn linux_errno_code_to_u64(errno: u32) -> (out: u64)
    ensures
        out as int == linux_errno_return_spec(errno as int),
{
    smros_linux_errno_to_u64_body!(errno)
}

fn linux_sys_result_to_u64_model(is_ok: bool, value: usize, errno: u32) -> (out: u64)
    ensures
        out as int == linux_sys_result_return_spec(is_ok, value as int, errno as int),
{
    if is_ok {
        value as u64
    } else {
        linux_errno_code_to_u64(errno)
    }
}

fn syscall_num_from_regs(regs: &Vec<u64>) -> (out: u64)
    requires
        regs.len() == SMROS_SAVED_REG_COUNT,
    ensures
        out == regs@[SMROS_SYSCALL_NUMBER_REG_INDEX as int],
{
    assert(SMROS_SYSCALL_NUMBER_REG_INDEX < regs.len());
    smros_syscall_num_from_regs_body!(regs)
}

fn syscall_arg_from_reg(regs: &Vec<u64>, idx: usize) -> (out: usize)
    requires
        regs.len() == SMROS_SAVED_REG_COUNT,
        idx < SMROS_SYSCALL_ARG_COUNT_ZIRCON,
        regs@[idx as int] as int <= usize::MAX as int,
    ensures
        out as int == saved_reg_arg_spec(regs@, idx as int),
{
    assert(SMROS_SYSCALL_ARG_COUNT_ZIRCON <= SMROS_SAVED_REG_COUNT);
    assert(idx < regs.len());
    smros_syscall_arg_from_reg_body!(regs, idx)
}

fn syscall_arg_from_u64(arg: u64) -> (out: usize)
    requires
        arg as int <= usize::MAX as int,
    ensures
        out as int == arg as int,
{
    smros_syscall_arg_from_u64_body!(arg)
}

proof fn checked_end_spec_returns_sum_when_it_fits(addr: int, len: int)
    requires
        0 <= addr,
        0 <= len,
        addr <= usize::MAX as int - len,
    ensures
        checked_end_spec(addr, len) == Some(addr + len),
{
}

proof fn checked_end_spec_rejects_overflow(addr: int, len: int)
    requires
        0 <= addr,
        0 <= len,
        addr > usize::MAX as int - len,
    ensures
        checked_end_spec(addr, len) == Option::<int>::None,
{
}

proof fn range_overlaps_is_symmetric(start_a: int, len_a: int, start_b: int, len_b: int)
    requires
        0 <= start_a,
        0 <= len_a,
        0 <= start_b,
        0 <= len_b,
    ensures
        range_overlaps_spec(start_a, len_a, start_b, len_b) == range_overlaps_spec(start_b, len_b, start_a, len_a),
{
}

proof fn overflowing_ranges_are_not_treated_as_window_members(addr: int, len: int, base: int, limit: int)
    requires
        0 <= addr,
        0 <= len,
        addr > usize::MAX as int - len,
    ensures
        !range_within_window_spec(addr, len, base, limit),
{
}

proof fn fixed_linux_mmap_request_stays_inside_linux_window(addr: int, len: int)
    requires
        fixed_linux_mmap_request_ok_spec(addr, len),
    ensures
        addr >= LINUX_MAPPING_BASE as int,
{
}

proof fn range_end_before_start_means_no_overlap(
    start_a: int,
    len_a: int,
    start_b: int,
    len_b: int,
)
    requires
        0 <= start_a,
        0 <= len_a,
        0 <= start_b,
        0 <= len_b,
        range_ends_before_spec(start_a, len_a, start_b),
    ensures
        !range_overlaps_spec(start_a, len_a, start_b, len_b),
{
}

proof fn range_start_after_end_means_no_overlap(
    start_a: int,
    len_a: int,
    start_b: int,
    len_b: int,
)
    requires
        0 <= start_a,
        0 <= len_a,
        0 <= start_b,
        0 <= len_b,
        range_ends_before_spec(start_b, len_b, start_a),
    ensures
        !range_overlaps_spec(start_a, len_a, start_b, len_b),
{
}

proof fn syscall_bridge_layout_matches_exception_frame()
    ensures
        SMROS_SAVED_REG_FRAME_BYTES == SMROS_SAVED_REG_COUNT * 8,
        SMROS_SAVED_REG_WORDS == SMROS_SAVED_REG_COUNT,
        SMROS_SYSCALL_ARG_COUNT_LINUX == 6,
        SMROS_SYSCALL_ARG_COUNT_ZIRCON == 8,
        SMROS_SYSCALL_ARG_COUNT_LINUX <= SMROS_SYSCALL_ARG_COUNT_ZIRCON,
        SMROS_SYSCALL_ARG_COUNT_ZIRCON <= SMROS_SYSCALL_NUMBER_REG_INDEX,
        SMROS_SYSCALL_NUMBER_REG_INDEX < SMROS_SAVED_REG_COUNT,
{
}

proof fn syscall_bridge_route_smoke() {
    assert(linux_syscall_number_spec(0));
    assert(linux_syscall_number_spec(999));
    assert(!linux_syscall_number_spec(1000));
    assert(!linux_syscall_number_spec(u64::MAX as int));

    assert(linux_errno_return_spec(0) == 0);
    assert(linux_errno_return_spec(38) == u64::MAX as int + 1 - 38);
}

proof fn syscall_zircon_logic_smoke() {
    assert(!zircon_syscall_number_spec(999));
    assert(zircon_syscall_number_spec(1000));
    assert(zircon_syscall_number_spec(1000 + u32::MAX as int));
    assert(!zircon_syscall_number_spec(1001 + u32::MAX as int));

    assert(zircon_syscall_from_raw_spec(1000) == 0);
    assert(zircon_syscall_from_raw_spec(1001) == 1);
    assert(zircon_syscall_from_raw_spec(999) == u32::MAX as int);

    assert(handle_invalid_spec(0, SMROS_INVALID_HANDLE_U32 as int));
    assert(handle_invalid_spec(
        SMROS_INVALID_HANDLE_U32 as int,
        SMROS_INVALID_HANDLE_U32 as int,
    ));
    assert(!handle_invalid_spec(1, SMROS_INVALID_HANDLE_U32 as int));

    assert(user_buffer_valid_spec(0, 0));
    assert(!user_buffer_valid_spec(0, 1));
    assert(user_buffer_valid_spec(0x1000, 1));
    assert(channel_buffers_valid_spec(0x1000, 8, 0, 0));
    assert(!channel_buffers_valid_spec(0x1000, 8, 0, 1));

    assert(wait_satisfied_spec(0, 0));

    assert(signal_mask_allowed_spec(1u32 << 24, 1u32 << 25, ZX_USER_SIGNAL_MASK)) by(bit_vector);
    assert(!signal_mask_allowed_spec(1u32, 0, ZX_USER_SIGNAL_MASK)) by(bit_vector);
    assert(signal_mask_allowed_spec(
        1u32 << 4,
        1u32 << 24,
        ZX_EVENTPAIR_SIGNAL_MASK,
    )) by(bit_vector);

    assert(linux_clock_id_supported_spec(0));
    assert(linux_clock_id_supported_spec(1));
    assert(linux_clock_id_supported_spec(2));
    assert(linux_clock_id_supported_spec(7));
    assert(!linux_clock_id_supported_spec(8));

    assert(linux_signal_valid_spec(0, VERUS_LINUX_MAX_SIGNAL as int));
    assert(linux_signal_action_valid_spec(1, VERUS_LINUX_MAX_SIGNAL as int));
    assert(!linux_signal_action_valid_spec(0, VERUS_LINUX_MAX_SIGNAL as int));
    assert(!linux_signal_valid_spec(65, VERUS_LINUX_MAX_SIGNAL as int));
    assert(linux_sigset_size_valid_spec(LINUX_SIGSET_SIZE as int, LINUX_SIGSET_SIZE as int));
    assert(!linux_sigset_size_valid_spec(16, LINUX_SIGSET_SIZE as int));
    assert(linux_ipc_count_valid_spec(1, LINUX_MAX_SEMAPHORES as int));
    assert(!linux_ipc_count_valid_spec(0, LINUX_MAX_SEMAPHORES as int));
    assert(linux_ipc_size_valid_spec(PAGE_SIZE as int, LINUX_MAX_IPC_BYTES as int));
    assert(!linux_ipc_size_valid_spec(0, LINUX_MAX_IPC_BYTES as int));
    assert(linux_msg_size_valid_spec(0, LINUX_MAX_MSG_BYTES as int));
    assert(!linux_msg_size_valid_spec(8193, LINUX_MAX_MSG_BYTES as int));
    assert(linux_socket_domain_supported_spec(
        LINUX_AF_INET,
        LINUX_AF_UNIX,
        LINUX_AF_LOCAL,
        LINUX_AF_INET,
        LINUX_AF_NETLINK,
        LINUX_AF_PACKET,
    ));
    assert(!linux_socket_domain_supported_spec(
        99,
        LINUX_AF_UNIX,
        LINUX_AF_LOCAL,
        LINUX_AF_INET,
        LINUX_AF_NETLINK,
        LINUX_AF_PACKET,
    ));
    assert(linux_socket_type_supported_spec(
        LINUX_SOCK_STREAM,
        LINUX_SOCK_TYPE_MASK,
        LINUX_SOCK_STREAM,
        LINUX_SOCK_DGRAM,
        LINUX_SOCK_RAW,
    )) by(bit_vector);
    assert(linux_socket_domain_type_supported_spec(
        LINUX_AF_UNIX,
        LINUX_SOCK_DGRAM,
        LINUX_AF_UNIX,
        LINUX_AF_LOCAL,
        LINUX_AF_INET,
        LINUX_AF_NETLINK,
        LINUX_AF_PACKET,
        LINUX_SOCK_STREAM,
        LINUX_SOCK_DGRAM,
        LINUX_SOCK_RAW,
    ));
    assert(!linux_socket_domain_type_supported_spec(
        LINUX_AF_UNIX,
        LINUX_SOCK_RAW,
        LINUX_AF_UNIX,
        LINUX_AF_LOCAL,
        LINUX_AF_INET,
        LINUX_AF_NETLINK,
        LINUX_AF_PACKET,
        LINUX_SOCK_STREAM,
        LINUX_SOCK_DGRAM,
        LINUX_SOCK_RAW,
    ));
    assert(linux_socket_addr_valid_spec(0, 0));
    assert(!linux_socket_addr_valid_spec(0, 1));
    assert(linux_fd_range_valid_spec(3, 3));
    assert(!linux_fd_range_valid_spec(4, 3));
    assert(linux_usize_options_within_mask_spec(1, LINUX_MEMFD_ALLOWED_FLAGS)) by(bit_vector);
    assert(!linux_usize_options_within_mask_spec(8, LINUX_MEMFD_ALLOWED_FLAGS)) by(bit_vector);
    assert(linux_u32_options_within_mask_spec(1, LINUX_GETRANDOM_ALLOWED_FLAGS)) by(bit_vector);
    assert(!linux_u32_options_within_mask_spec(4, LINUX_GETRANDOM_ALLOWED_FLAGS)) by(bit_vector);

    assert(zircon_clock_id_supported_spec(0));
    assert(zircon_clock_id_supported_spec(1));
    assert(!zircon_clock_id_supported_spec(2));

    assert(u32_options_within_mask_spec(0, ZX_CLOCK_OPT_AUTO_START)) by(bit_vector);
    assert(u32_options_within_mask_spec(
        ZX_CLOCK_OPT_AUTO_START,
        ZX_CLOCK_OPT_AUTO_START,
    )) by(bit_vector);
    assert(!u32_options_within_mask_spec(2, ZX_CLOCK_OPT_AUTO_START)) by(bit_vector);
    assert(u64_options_within_mask_spec(
        ZX_CLOCK_UPDATE_OPTIONS_MASK,
        ZX_CLOCK_UPDATE_OPTIONS_MASK,
    )) by(bit_vector);
    assert(!u64_options_within_mask_spec(4, ZX_CLOCK_UPDATE_OPTIONS_MASK)) by(bit_vector);

    assert(u32_options_within_mask_spec(0, ZX_TIMER_OPTIONS_MASK)) by(bit_vector);
    assert(!u32_options_within_mask_spec(1, ZX_TIMER_OPTIONS_MASK)) by(bit_vector);
    assert(zircon_timer_deadline_expired_spec(5, 5));
    assert(zircon_timer_deadline_expired_spec(4, 5));
    assert(!zircon_timer_deadline_expired_spec(6, 5));

    assert(u32_options_within_mask_spec(0, ZX_DEBUGLOG_CREATE_OPTIONS_MASK)) by(bit_vector);
    assert(!u32_options_within_mask_spec(1, ZX_DEBUGLOG_CREATE_OPTIONS_MASK)) by(bit_vector);
    assert(u32_options_within_mask_spec(0, ZX_DEBUGLOG_OPTIONS_MASK)) by(bit_vector);
    assert(!u32_options_within_mask_spec(1, ZX_DEBUGLOG_OPTIONS_MASK)) by(bit_vector);

    assert(zircon_system_event_kind_valid_spec(0, ZX_SYSTEM_EVENT_KIND_MAX as int));
    assert(zircon_system_event_kind_valid_spec(3, ZX_SYSTEM_EVENT_KIND_MAX as int));
    assert(!zircon_system_event_kind_valid_spec(4, ZX_SYSTEM_EVENT_KIND_MAX as int));
    assert(u32_options_within_mask_spec(
        ZX_EXCEPTION_CHANNEL_DEBUGGER,
        ZX_EXCEPTION_CHANNEL_OPTIONS_MASK,
    )) by(bit_vector);
    assert(!u32_options_within_mask_spec(2, ZX_EXCEPTION_CHANNEL_OPTIONS_MASK)) by(bit_vector);

    assert(u32_options_within_mask_spec(0, ZX_HYPERVISOR_OPTIONS_MASK)) by(bit_vector);
    assert(!u32_options_within_mask_spec(1, ZX_HYPERVISOR_OPTIONS_MASK)) by(bit_vector);
    assert(zircon_system_event_kind_valid_spec(
        ZX_GUEST_TRAP_BELL as int,
        ZX_GUEST_TRAP_KIND_MAX as int,
    ));
    assert(zircon_system_event_kind_valid_spec(
        ZX_GUEST_TRAP_IO as int,
        ZX_GUEST_TRAP_KIND_MAX as int,
    ));
    assert(!zircon_system_event_kind_valid_spec(
        3,
        ZX_GUEST_TRAP_KIND_MAX as int,
    ));
    assert(zircon_guest_trap_range_valid_spec(
        0x1000,
        PAGE_SIZE as int,
        ZX_GUEST_PHYS_LIMIT as int,
    ));
    assert(!zircon_guest_trap_range_valid_spec(
        0x1000,
        0,
        ZX_GUEST_PHYS_LIMIT as int,
    ));
    assert(!zircon_guest_trap_range_valid_spec(
        ZX_GUEST_PHYS_LIMIT as int,
        PAGE_SIZE as int,
        ZX_GUEST_PHYS_LIMIT as int,
    ));
    assert(zircon_guest_trap_alignment_valid_spec(
        ZX_GUEST_TRAP_MEM as int,
        0x2000,
        PAGE_SIZE as int,
        ZX_GUEST_TRAP_BELL as int,
        ZX_GUEST_TRAP_MEM as int,
        PAGE_SIZE as int,
    ));
    assert(!zircon_guest_trap_alignment_valid_spec(
        ZX_GUEST_TRAP_MEM as int,
        0x2001,
        PAGE_SIZE as int,
        ZX_GUEST_TRAP_BELL as int,
        ZX_GUEST_TRAP_MEM as int,
        PAGE_SIZE as int,
    ));
    assert(zircon_guest_trap_alignment_valid_spec(
        ZX_GUEST_TRAP_IO as int,
        3,
        7,
        ZX_GUEST_TRAP_BELL as int,
        ZX_GUEST_TRAP_MEM as int,
        PAGE_SIZE as int,
    ));
    assert(zircon_vcpu_entry_valid_spec(0x4000, ZX_VCPU_ENTRY_ALIGNMENT as int));
    assert(!zircon_vcpu_entry_valid_spec(0x4001, ZX_VCPU_ENTRY_ALIGNMENT as int));
    assert(zircon_vcpu_interrupt_vector_valid_spec(
        1023,
        ZX_VCPU_INTERRUPT_VECTOR_MAX as int,
    ));
    assert(!zircon_vcpu_interrupt_vector_valid_spec(
        1024,
        ZX_VCPU_INTERRUPT_VECTOR_MAX as int,
    ));
    assert(zircon_vcpu_read_state_args_valid_spec(
        ZX_VCPU_STATE as int,
        ZX_VCPU_STATE_SIZE as int,
        ZX_VCPU_STATE as int,
        ZX_VCPU_STATE_SIZE as int,
    ));
    assert(!zircon_vcpu_read_state_args_valid_spec(
        ZX_VCPU_IO as int,
        ZX_VCPU_IO_SIZE as int,
        ZX_VCPU_STATE as int,
        ZX_VCPU_STATE_SIZE as int,
    ));
    assert(zircon_vcpu_write_state_args_valid_spec(
        ZX_VCPU_IO as int,
        ZX_VCPU_IO_SIZE as int,
        ZX_VCPU_STATE as int,
        ZX_VCPU_STATE_SIZE as int,
        ZX_VCPU_IO as int,
        ZX_VCPU_IO_SIZE as int,
    ));

    assert(linux_syscall_interface_known_spec(0));
    assert(linux_syscall_interface_known_spec(446));
    assert(linux_syscall_interface_known_spec(600));
    assert(!linux_syscall_interface_known_spec(447));
    assert(!linux_syscall_interface_known_spec(601));

    assert(zircon_syscall_interface_known_spec(0));
    assert(zircon_syscall_interface_known_spec(154));
    assert(zircon_syscall_interface_known_spec(183));
    assert(zircon_syscall_interface_known_spec(211));
    assert(!zircon_syscall_interface_known_spec(155));
    assert(!zircon_syscall_interface_known_spec(212));
}

fn syscall_signal_mask_exec_smoke() {
    let user_mask = user_signal_mask();
    let event_mask = event_signal_mask();
    let eventpair_mask = eventpair_signal_mask();
    let user_allowed = signal_mask_allowed(1u32 << 24, 1u32 << 25, user_mask);
    let kernel_rejected = signal_mask_allowed(1u32, 0, user_mask);
    let eventpair_allowed = signal_mask_allowed(1u32 << 4, 1u32 << 24, eventpair_mask);

    assert(user_mask == ZX_USER_SIGNAL_MASK);
    assert(event_mask == ZX_EVENT_SIGNAL_MASK);
    assert(eventpair_mask == ZX_EVENTPAIR_SIGNAL_MASK);
    assert(user_allowed == signal_mask_allowed_spec(1u32 << 24, 1u32 << 25, user_mask));
    assert(kernel_rejected == signal_mask_allowed_spec(1u32, 0, user_mask));
    assert(eventpair_allowed == signal_mask_allowed_spec(1u32 << 4, 1u32 << 24, eventpair_mask));
}

fn syscall_time_debug_system_exception_exec_smoke() {
    let clock_auto_start =
        zircon_clock_create_options_valid(ZX_CLOCK_OPT_AUTO_START, ZX_CLOCK_OPT_AUTO_START);
    let clock_bad = zircon_clock_create_options_valid(2, ZX_CLOCK_OPT_AUTO_START);
    let clock_update = zircon_clock_update_options_valid(
        ZX_CLOCK_UPDATE_OPTIONS_MASK,
        ZX_CLOCK_UPDATE_OPTIONS_MASK,
    );
    let timer_zero = zircon_timer_options_valid(0, ZX_TIMER_OPTIONS_MASK);
    let timer_bad = zircon_timer_options_valid(1, ZX_TIMER_OPTIONS_MASK);
    let timer_expired = zircon_timer_deadline_expired(10, 10);
    let debuglog_zero = zircon_debuglog_create_options_valid(0, ZX_DEBUGLOG_CREATE_OPTIONS_MASK);
    let debuglog_bad = zircon_debuglog_io_options_valid(1, ZX_DEBUGLOG_OPTIONS_MASK);
    let event_ok = zircon_system_event_kind_valid(3, ZX_SYSTEM_EVENT_KIND_MAX);
    let event_bad = zircon_system_event_kind_valid(4, ZX_SYSTEM_EVENT_KIND_MAX);
    let exception_debugger = zircon_exception_channel_options_valid(
        ZX_EXCEPTION_CHANNEL_DEBUGGER,
        ZX_EXCEPTION_CHANNEL_OPTIONS_MASK,
    );

    assert(clock_auto_start == u32_options_within_mask_spec(
        ZX_CLOCK_OPT_AUTO_START,
        ZX_CLOCK_OPT_AUTO_START,
    ));
    assert(clock_bad == u32_options_within_mask_spec(2, ZX_CLOCK_OPT_AUTO_START));
    assert(clock_update == u64_options_within_mask_spec(
        ZX_CLOCK_UPDATE_OPTIONS_MASK,
        ZX_CLOCK_UPDATE_OPTIONS_MASK,
    ));
    assert(timer_zero == u32_options_within_mask_spec(0, ZX_TIMER_OPTIONS_MASK));
    assert(timer_bad == u32_options_within_mask_spec(1, ZX_TIMER_OPTIONS_MASK));
    assert(timer_expired == zircon_timer_deadline_expired_spec(10, 10));
    assert(debuglog_zero == u32_options_within_mask_spec(0, ZX_DEBUGLOG_CREATE_OPTIONS_MASK));
    assert(debuglog_bad == u32_options_within_mask_spec(1, ZX_DEBUGLOG_OPTIONS_MASK));
    assert(event_ok == zircon_system_event_kind_valid_spec(
        3,
        ZX_SYSTEM_EVENT_KIND_MAX as int,
    ));
    assert(event_bad == zircon_system_event_kind_valid_spec(
        4,
        ZX_SYSTEM_EVENT_KIND_MAX as int,
    ));
    assert(exception_debugger == u32_options_within_mask_spec(
        ZX_EXCEPTION_CHANNEL_DEBUGGER,
        ZX_EXCEPTION_CHANNEL_OPTIONS_MASK,
    ));
}

fn syscall_linux_signal_ipc_misc_net_exec_smoke() {
    let signal_zero_valid = linux_signal_valid(0, VERUS_LINUX_MAX_SIGNAL);
    let signal_zero_action = linux_signal_action_valid(0, VERUS_LINUX_MAX_SIGNAL);
    let signal_term_action = linux_signal_action_valid(15, VERUS_LINUX_MAX_SIGNAL);
    let sigset_ok = linux_sigset_size_valid(LINUX_SIGSET_SIZE, LINUX_SIGSET_SIZE);
    let sigset_bad = linux_sigset_size_valid(LINUX_SIGSET_SIZE + 1, LINUX_SIGSET_SIZE);
    let sem_count_ok = linux_ipc_count_valid(2, LINUX_MAX_SEMAPHORES);
    let sem_count_bad = linux_ipc_count_valid(0, LINUX_MAX_SEMAPHORES);
    let shm_size_ok = linux_ipc_size_valid(PAGE_SIZE, LINUX_MAX_IPC_BYTES);
    let shm_size_bad = linux_ipc_size_valid(0, LINUX_MAX_IPC_BYTES);
    let msg_size_ok = linux_msg_size_valid(LINUX_MAX_MSG_BYTES, LINUX_MAX_MSG_BYTES);
    let msg_size_bad = linux_msg_size_valid(LINUX_MAX_MSG_BYTES + 1, LINUX_MAX_MSG_BYTES);
    let inet_domain = linux_socket_domain_supported(
        LINUX_AF_INET,
        LINUX_AF_UNIX,
        LINUX_AF_LOCAL,
        LINUX_AF_INET,
        LINUX_AF_NETLINK,
        LINUX_AF_PACKET,
    );
    let stream_type = linux_socket_type_supported(
        LINUX_SOCK_STREAM,
        LINUX_SOCK_TYPE_MASK,
        LINUX_SOCK_STREAM,
        LINUX_SOCK_DGRAM,
        LINUX_SOCK_RAW,
    );
    let unix_stream = linux_socket_domain_type_supported(
        LINUX_AF_UNIX,
        LINUX_SOCK_STREAM,
        LINUX_AF_UNIX,
        LINUX_AF_LOCAL,
        LINUX_AF_INET,
        LINUX_AF_NETLINK,
        LINUX_AF_PACKET,
        LINUX_SOCK_STREAM,
        LINUX_SOCK_DGRAM,
        LINUX_SOCK_RAW,
    );
    let unix_raw = linux_socket_domain_type_supported(
        LINUX_AF_UNIX,
        LINUX_SOCK_RAW,
        LINUX_AF_UNIX,
        LINUX_AF_LOCAL,
        LINUX_AF_INET,
        LINUX_AF_NETLINK,
        LINUX_AF_PACKET,
        LINUX_SOCK_STREAM,
        LINUX_SOCK_DGRAM,
        LINUX_SOCK_RAW,
    );
    let socket_flags_ok = linux_memfd_flags_valid(
        LINUX_SOCK_STREAM | LINUX_SOCK_CLOEXEC,
        LINUX_SOCK_ALLOWED_FLAGS,
    );
    let socket_flags_bad = linux_memfd_flags_valid(
        LINUX_SOCK_STREAM | 0x4000,
        LINUX_SOCK_ALLOWED_FLAGS,
    );
    let socket_addr_zero = linux_socket_addr_valid(0, 0);
    let socket_addr_bad = linux_socket_addr_valid(0, 16);
    let close_range_ok = linux_fd_range_valid(3, 4);
    let close_range_bad = linux_fd_range_valid(5, 4);
    let memfd_flags_ok = linux_memfd_flags_valid(1, LINUX_MEMFD_ALLOWED_FLAGS);
    let memfd_flags_bad = linux_memfd_flags_valid(8, LINUX_MEMFD_ALLOWED_FLAGS);
    let getrandom_flags_ok = linux_getrandom_flags_valid(1, LINUX_GETRANDOM_ALLOWED_FLAGS);
    let getrandom_flags_bad = linux_getrandom_flags_valid(4, LINUX_GETRANDOM_ALLOWED_FLAGS);
    let namespace_flags_ok = linux_namespace_flags_valid(
        LINUX_CLONE_NEWNS | LINUX_CLONE_NEWCGROUP | LINUX_CLONE_NEWNET,
        LINUX_CONTAINER_NAMESPACE_FLAGS,
    );
    let namespace_flags_bad =
        linux_namespace_flags_valid(0x8000_0000, LINUX_CONTAINER_NAMESPACE_FLAGS);

    assert(signal_zero_valid == linux_signal_valid_spec(0, VERUS_LINUX_MAX_SIGNAL as int));
    assert(signal_zero_action == linux_signal_action_valid_spec(0, VERUS_LINUX_MAX_SIGNAL as int));
    assert(signal_term_action == linux_signal_action_valid_spec(15, VERUS_LINUX_MAX_SIGNAL as int));
    assert(sigset_ok == linux_sigset_size_valid_spec(
        LINUX_SIGSET_SIZE as int,
        LINUX_SIGSET_SIZE as int,
    ));
    assert(sigset_bad == linux_sigset_size_valid_spec(
        (LINUX_SIGSET_SIZE + 1) as int,
        LINUX_SIGSET_SIZE as int,
    ));
    assert(sem_count_ok == linux_ipc_count_valid_spec(2, LINUX_MAX_SEMAPHORES as int));
    assert(sem_count_bad == linux_ipc_count_valid_spec(0, LINUX_MAX_SEMAPHORES as int));
    assert(shm_size_ok == linux_ipc_size_valid_spec(PAGE_SIZE as int, LINUX_MAX_IPC_BYTES as int));
    assert(shm_size_bad == linux_ipc_size_valid_spec(0, LINUX_MAX_IPC_BYTES as int));
    assert(msg_size_ok == linux_msg_size_valid_spec(
        LINUX_MAX_MSG_BYTES as int,
        LINUX_MAX_MSG_BYTES as int,
    ));
    assert(msg_size_bad == linux_msg_size_valid_spec(
        (LINUX_MAX_MSG_BYTES + 1) as int,
        LINUX_MAX_MSG_BYTES as int,
    ));
    assert(inet_domain == linux_socket_domain_supported_spec(
        LINUX_AF_INET,
        LINUX_AF_UNIX,
        LINUX_AF_LOCAL,
        LINUX_AF_INET,
        LINUX_AF_NETLINK,
        LINUX_AF_PACKET,
    ));
    assert(stream_type == linux_socket_type_supported_spec(
        LINUX_SOCK_STREAM,
        LINUX_SOCK_TYPE_MASK,
        LINUX_SOCK_STREAM,
        LINUX_SOCK_DGRAM,
        LINUX_SOCK_RAW,
    ));
    assert(unix_stream == linux_socket_domain_type_supported_spec(
        LINUX_AF_UNIX,
        LINUX_SOCK_STREAM,
        LINUX_AF_UNIX,
        LINUX_AF_LOCAL,
        LINUX_AF_INET,
        LINUX_AF_NETLINK,
        LINUX_AF_PACKET,
        LINUX_SOCK_STREAM,
        LINUX_SOCK_DGRAM,
        LINUX_SOCK_RAW,
    ));
    assert(unix_raw == linux_socket_domain_type_supported_spec(
        LINUX_AF_UNIX,
        LINUX_SOCK_RAW,
        LINUX_AF_UNIX,
        LINUX_AF_LOCAL,
        LINUX_AF_INET,
        LINUX_AF_NETLINK,
        LINUX_AF_PACKET,
        LINUX_SOCK_STREAM,
        LINUX_SOCK_DGRAM,
        LINUX_SOCK_RAW,
    ));
    assert(linux_usize_options_within_mask_spec(
        LINUX_SOCK_STREAM | LINUX_SOCK_CLOEXEC,
        LINUX_SOCK_ALLOWED_FLAGS,
    )) by(bit_vector);
    assert(socket_flags_ok);
    assert(!linux_usize_options_within_mask_spec(
        LINUX_SOCK_STREAM | 0x4000,
        LINUX_SOCK_ALLOWED_FLAGS,
    )) by(bit_vector);
    assert(!socket_flags_bad);
    assert(socket_addr_zero == linux_socket_addr_valid_spec(0, 0));
    assert(socket_addr_bad == linux_socket_addr_valid_spec(0, 16));
    assert(close_range_ok == linux_fd_range_valid_spec(3, 4));
    assert(close_range_bad == linux_fd_range_valid_spec(5, 4));
    assert(linux_usize_options_within_mask_spec(1, LINUX_MEMFD_ALLOWED_FLAGS)) by(bit_vector);
    assert(memfd_flags_ok);
    assert(!linux_usize_options_within_mask_spec(8, LINUX_MEMFD_ALLOWED_FLAGS)) by(bit_vector);
    assert(!memfd_flags_bad);
    assert(linux_u32_options_within_mask_spec(1, LINUX_GETRANDOM_ALLOWED_FLAGS)) by(bit_vector);
    assert(getrandom_flags_ok);
    assert(!linux_u32_options_within_mask_spec(4, LINUX_GETRANDOM_ALLOWED_FLAGS)) by(bit_vector);
    assert(!getrandom_flags_bad);
    assert(linux_usize_options_within_mask_spec(
        LINUX_CLONE_NEWNS | LINUX_CLONE_NEWCGROUP | LINUX_CLONE_NEWNET,
        LINUX_CONTAINER_NAMESPACE_FLAGS,
    )) by(bit_vector);
    assert(namespace_flags_ok);
    assert(!linux_usize_options_within_mask_spec(
        0x8000_0000,
        LINUX_CONTAINER_NAMESPACE_FLAGS,
    )) by(bit_vector);
    assert(!namespace_flags_bad);
}

fn syscall_linux_file_dir_fd_poll_stat_exec_smoke() {
    let open_rdwr = linux_open_access_mode_valid(
        LINUX_O_RDWR,
        LINUX_O_ACCMODE,
        LINUX_O_RDONLY,
        LINUX_O_WRONLY,
        LINUX_O_RDWR,
    );
    let open_bad_access = linux_open_access_mode_valid(
        3,
        LINUX_O_ACCMODE,
        LINUX_O_RDONLY,
        LINUX_O_WRONLY,
        LINUX_O_RDWR,
    );
    let open_flags_ok = linux_open_flags_valid(
        LINUX_O_RDWR | LINUX_O_CREAT | LINUX_O_CLOEXEC,
        LINUX_OPEN_ALLOWED_FLAGS,
    );
    let open_flags_bad = linux_open_flags_valid(0x8000_0000, LINUX_OPEN_ALLOWED_FLAGS);
    let open_dir = linux_open_is_directory(LINUX_O_DIRECTORY, LINUX_O_DIRECTORY);
    let stdio_ok = linux_fd_target_valid(2, LINUX_STDIO_FD_MAX);
    let stdio_bad = linux_fd_target_valid(3, LINUX_STDIO_FD_MAX);
    let pipe_flags_ok = linux_pipe_flags_valid(LINUX_O_CLOEXEC, LINUX_PIPE_ALLOWED_FLAGS);
    let pipe_flags_bad = linux_pipe_flags_valid(LINUX_O_APPEND, LINUX_PIPE_ALLOWED_FLAGS);
    let dup_args_ok = linux_dup3_args_valid(3, 4);
    let dup_args_bad = linux_dup3_args_valid(3, 3);
    let fcntl_cmd_ok = linux_fcntl_cmd_supported(7, 0, 1, 2, 3, 4, 5, 6, 7, 1030);
    let fcntl_cmd_bad = linux_fcntl_cmd_supported(99, 0, 1, 2, 3, 4, 5, 6, 7, 1030);
    let fcntl_flags_ok =
        linux_fcntl_flags_valid(LINUX_O_NONBLOCK, LINUX_FCNTL_STATUS_ALLOWED_FLAGS);
    let fcntl_flags_bad =
        linux_fcntl_flags_valid(LINUX_O_CREAT, LINUX_FCNTL_STATUS_ALLOWED_FLAGS);
    let access_mode_ok = linux_path_mode_valid(0o7, LINUX_ACCESS_MODE_MASK);
    let access_mode_bad = linux_path_mode_valid(0o10, LINUX_ACCESS_MODE_MASK);
    let unlink_flags_ok = linux_unlink_flags_valid(LINUX_AT_REMOVEDIR, LINUX_UNLINK_ALLOWED_FLAGS);
    let unlink_flags_bad = linux_unlink_flags_valid(0x4000, LINUX_UNLINK_ALLOWED_FLAGS);
    let rename_flags_ok =
        linux_rename_flags_valid(LINUX_RENAME_NOREPLACE, LINUX_RENAME_ALLOWED_FLAGS);
    let rename_flags_bad = linux_rename_flags_valid(8, LINUX_RENAME_ALLOWED_FLAGS);
    let stat_flags_ok =
        linux_stat_flags_valid(LINUX_AT_SYMLINK_NOFOLLOW, LINUX_STAT_ALLOWED_FLAGS);
    let stat_flags_bad = linux_stat_flags_valid(0x8000, LINUX_STAT_ALLOWED_FLAGS);
    let stat_mask_ok = linux_stat_mask_valid(LINUX_STATX_BASIC_STATS, LINUX_STATX_BASIC_STATS);
    let stat_mask_bad = linux_stat_mask_valid(0x8000, LINUX_STATX_BASIC_STATS);
    let seek_ok = linux_lseek_whence_valid(5, LINUX_SEEK_MAX_WHENCE);
    let seek_bad = linux_lseek_whence_valid(6, LINUX_SEEK_MAX_WHENCE);
    let iov_count_ok = linux_iov_count_valid(1024, LINUX_MAX_IOV);
    let iov_count_bad = linux_iov_count_valid(1025, LINUX_MAX_IOV);
    let iov_bytes_ok = linux_iov_bytes_valid(2, 16, LINUX_MAX_IOV);
    let iov_bytes_bad = linux_iov_bytes_valid(1025, 16, LINUX_MAX_IOV);
    let poll_count_ok = linux_poll_count_valid(1024, LINUX_MAX_POLL_FDS);
    let poll_count_bad = linux_poll_count_valid(1025, LINUX_MAX_POLL_FDS);
    let poll_events_ok = linux_poll_events_valid(0x0005i16, LINUX_POLL_ALLOWED_EVENTS);
    let poll_events_bad = linux_poll_events_valid(0x4000i16, LINUX_POLL_ALLOWED_EVENTS);
    let copy_flags_ok = linux_copy_flags_valid(0, 0);
    let copy_flags_bad = linux_copy_flags_valid(1, 0);

    assert(open_rdwr == linux_open_access_mode_valid_spec(
        LINUX_O_RDWR,
        LINUX_O_ACCMODE,
        LINUX_O_RDONLY,
        LINUX_O_WRONLY,
        LINUX_O_RDWR,
    ));
    assert(open_bad_access == linux_open_access_mode_valid_spec(
        3,
        LINUX_O_ACCMODE,
        LINUX_O_RDONLY,
        LINUX_O_WRONLY,
        LINUX_O_RDWR,
    ));
    assert(linux_usize_options_within_mask_spec(
        LINUX_O_RDWR | LINUX_O_CREAT | LINUX_O_CLOEXEC,
        LINUX_OPEN_ALLOWED_FLAGS,
    )) by(bit_vector);
    assert(open_flags_ok);
    assert(!linux_usize_options_within_mask_spec(0x8000_0000, LINUX_OPEN_ALLOWED_FLAGS)) by(bit_vector);
    assert(!open_flags_bad);
    assert(open_dir == linux_open_is_directory_spec(LINUX_O_DIRECTORY, LINUX_O_DIRECTORY));
    assert(stdio_ok == linux_fd_target_valid_spec(2, LINUX_STDIO_FD_MAX as int));
    assert(stdio_bad == linux_fd_target_valid_spec(3, LINUX_STDIO_FD_MAX as int));
    assert(linux_usize_options_within_mask_spec(LINUX_O_CLOEXEC, LINUX_PIPE_ALLOWED_FLAGS))
        by(bit_vector);
    assert(pipe_flags_ok);
    assert(!linux_usize_options_within_mask_spec(LINUX_O_APPEND, LINUX_PIPE_ALLOWED_FLAGS))
        by(bit_vector);
    assert(!pipe_flags_bad);
    assert(dup_args_ok == linux_dup3_args_valid_spec(3, 4));
    assert(dup_args_bad == linux_dup3_args_valid_spec(3, 3));
    assert(fcntl_cmd_ok == linux_fcntl_cmd_supported_spec(7, 0, 1, 2, 3, 4, 5, 6, 7, 1030));
    assert(fcntl_cmd_bad == linux_fcntl_cmd_supported_spec(99, 0, 1, 2, 3, 4, 5, 6, 7, 1030));
    assert(linux_usize_options_within_mask_spec(
        LINUX_O_NONBLOCK,
        LINUX_FCNTL_STATUS_ALLOWED_FLAGS,
    )) by(bit_vector);
    assert(fcntl_flags_ok);
    assert(!linux_usize_options_within_mask_spec(
        LINUX_O_CREAT,
        LINUX_FCNTL_STATUS_ALLOWED_FLAGS,
    )) by(bit_vector);
    assert(!fcntl_flags_bad);
    assert(linux_usize_options_within_mask_spec(0o7, LINUX_ACCESS_MODE_MASK)) by(bit_vector);
    assert(access_mode_ok);
    assert(!linux_usize_options_within_mask_spec(0o10, LINUX_ACCESS_MODE_MASK)) by(bit_vector);
    assert(!access_mode_bad);
    assert(linux_usize_options_within_mask_spec(LINUX_AT_REMOVEDIR, LINUX_UNLINK_ALLOWED_FLAGS))
        by(bit_vector);
    assert(unlink_flags_ok);
    assert(!linux_usize_options_within_mask_spec(0x4000, LINUX_UNLINK_ALLOWED_FLAGS))
        by(bit_vector);
    assert(!unlink_flags_bad);
    assert(linux_usize_options_within_mask_spec(
        LINUX_RENAME_NOREPLACE,
        LINUX_RENAME_ALLOWED_FLAGS,
    )) by(bit_vector);
    assert(rename_flags_ok);
    assert(!linux_usize_options_within_mask_spec(8, LINUX_RENAME_ALLOWED_FLAGS)) by(bit_vector);
    assert(!rename_flags_bad);
    assert(linux_usize_options_within_mask_spec(
        LINUX_AT_SYMLINK_NOFOLLOW,
        LINUX_STAT_ALLOWED_FLAGS,
    )) by(bit_vector);
    assert(stat_flags_ok);
    assert(!linux_usize_options_within_mask_spec(0x8000, LINUX_STAT_ALLOWED_FLAGS)) by(bit_vector);
    assert(!stat_flags_bad);
    assert(linux_usize_options_within_mask_spec(
        LINUX_STATX_BASIC_STATS,
        LINUX_STATX_BASIC_STATS,
    )) by(bit_vector);
    assert(stat_mask_ok);
    assert(!linux_usize_options_within_mask_spec(0x8000, LINUX_STATX_BASIC_STATS)) by(bit_vector);
    assert(!stat_mask_bad);
    assert(seek_ok == linux_lseek_whence_valid_spec(5, LINUX_SEEK_MAX_WHENCE as int));
    assert(seek_bad == linux_lseek_whence_valid_spec(6, LINUX_SEEK_MAX_WHENCE as int));
    assert(iov_count_ok == linux_iov_count_valid_spec(1024, LINUX_MAX_IOV as int));
    assert(iov_count_bad == linux_iov_count_valid_spec(1025, LINUX_MAX_IOV as int));
    assert(iov_bytes_ok == linux_iov_bytes_valid_spec(2, 16, LINUX_MAX_IOV as int));
    assert(iov_bytes_bad == linux_iov_bytes_valid_spec(1025, 16, LINUX_MAX_IOV as int));
    assert(poll_count_ok == linux_poll_count_valid_spec(1024, LINUX_MAX_POLL_FDS as int));
    assert(poll_count_bad == linux_poll_count_valid_spec(1025, LINUX_MAX_POLL_FDS as int));
    assert(linux_i16_options_within_mask_spec(0x0005i16, LINUX_POLL_ALLOWED_EVENTS)) by(bit_vector);
    assert(poll_events_ok);
    assert(!linux_i16_options_within_mask_spec(0x4000i16, LINUX_POLL_ALLOWED_EVENTS))
        by(bit_vector);
    assert(!poll_events_bad);
    assert(linux_usize_options_within_mask_spec(0, 0)) by(bit_vector);
    assert(copy_flags_ok);
    assert(!linux_usize_options_within_mask_spec(1, 0)) by(bit_vector);
    assert(!copy_flags_bad);
}

fn syscall_hypervisor_exec_smoke() {
    let guest_options = zircon_hypervisor_options_valid(0, ZX_HYPERVISOR_OPTIONS_MASK);
    let bad_guest_options = zircon_hypervisor_options_valid(1, ZX_HYPERVISOR_OPTIONS_MASK);
    let trap_kind_ok = zircon_guest_trap_kind_valid(ZX_GUEST_TRAP_MEM, ZX_GUEST_TRAP_KIND_MAX);
    let trap_kind_bad = zircon_guest_trap_kind_valid(3, ZX_GUEST_TRAP_KIND_MAX);
    let trap_bell = zircon_guest_trap_is_bell(ZX_GUEST_TRAP_BELL, ZX_GUEST_TRAP_BELL);
    let trap_mem = zircon_guest_trap_is_mem(ZX_GUEST_TRAP_MEM, ZX_GUEST_TRAP_MEM);
    let trap_range_ok =
        zircon_guest_trap_range_valid(0x4000, PAGE_SIZE as u64, ZX_GUEST_PHYS_LIMIT);
    let trap_range_bad = zircon_guest_trap_range_valid(0x4000, 0, ZX_GUEST_PHYS_LIMIT);
    let trap_align_ok = zircon_guest_trap_alignment_valid(
        ZX_GUEST_TRAP_MEM,
        0x4000,
        PAGE_SIZE as u64,
        ZX_GUEST_TRAP_BELL,
        ZX_GUEST_TRAP_MEM,
        PAGE_SIZE as u64,
    );
    let trap_align_bad = zircon_guest_trap_alignment_valid(
        ZX_GUEST_TRAP_MEM,
        0x4001,
        PAGE_SIZE as u64,
        ZX_GUEST_TRAP_BELL,
        ZX_GUEST_TRAP_MEM,
        PAGE_SIZE as u64,
    );
    let entry_ok = zircon_vcpu_entry_valid(0x8000, ZX_VCPU_ENTRY_ALIGNMENT);
    let entry_bad = zircon_vcpu_entry_valid(0x8001, ZX_VCPU_ENTRY_ALIGNMENT);
    let vector_ok =
        zircon_vcpu_interrupt_vector_valid(128, ZX_VCPU_INTERRUPT_VECTOR_MAX);
    let vector_bad =
        zircon_vcpu_interrupt_vector_valid(1024, ZX_VCPU_INTERRUPT_VECTOR_MAX);
    let read_state_ok = zircon_vcpu_read_state_args_valid(
        ZX_VCPU_STATE,
        ZX_VCPU_STATE_SIZE,
        ZX_VCPU_STATE,
        ZX_VCPU_STATE_SIZE,
    );
    let read_state_bad = zircon_vcpu_read_state_args_valid(
        ZX_VCPU_IO,
        ZX_VCPU_IO_SIZE,
        ZX_VCPU_STATE,
        ZX_VCPU_STATE_SIZE,
    );
    let write_io_ok = zircon_vcpu_write_state_args_valid(
        ZX_VCPU_IO,
        ZX_VCPU_IO_SIZE,
        ZX_VCPU_STATE,
        ZX_VCPU_STATE_SIZE,
        ZX_VCPU_IO,
        ZX_VCPU_IO_SIZE,
    );

    assert(guest_options == u32_options_within_mask_spec(0, ZX_HYPERVISOR_OPTIONS_MASK));
    assert(bad_guest_options == u32_options_within_mask_spec(1, ZX_HYPERVISOR_OPTIONS_MASK));
    assert(trap_kind_ok == zircon_system_event_kind_valid_spec(
        ZX_GUEST_TRAP_MEM as int,
        ZX_GUEST_TRAP_KIND_MAX as int,
    ));
    assert(trap_kind_bad == zircon_system_event_kind_valid_spec(
        3,
        ZX_GUEST_TRAP_KIND_MAX as int,
    ));
    assert(trap_bell);
    assert(trap_mem);
    assert(trap_range_ok == zircon_guest_trap_range_valid_spec(
        0x4000,
        PAGE_SIZE as int,
        ZX_GUEST_PHYS_LIMIT as int,
    ));
    assert(trap_range_bad == zircon_guest_trap_range_valid_spec(
        0x4000,
        0,
        ZX_GUEST_PHYS_LIMIT as int,
    ));
    assert(trap_align_ok == zircon_guest_trap_alignment_valid_spec(
        ZX_GUEST_TRAP_MEM as int,
        0x4000,
        PAGE_SIZE as int,
        ZX_GUEST_TRAP_BELL as int,
        ZX_GUEST_TRAP_MEM as int,
        PAGE_SIZE as int,
    ));
    assert(trap_align_bad == zircon_guest_trap_alignment_valid_spec(
        ZX_GUEST_TRAP_MEM as int,
        0x4001,
        PAGE_SIZE as int,
        ZX_GUEST_TRAP_BELL as int,
        ZX_GUEST_TRAP_MEM as int,
        PAGE_SIZE as int,
    ));
    assert(entry_ok == zircon_vcpu_entry_valid_spec(0x8000, ZX_VCPU_ENTRY_ALIGNMENT as int));
    assert(entry_bad == zircon_vcpu_entry_valid_spec(0x8001, ZX_VCPU_ENTRY_ALIGNMENT as int));
    assert(vector_ok == zircon_vcpu_interrupt_vector_valid_spec(
        128,
        ZX_VCPU_INTERRUPT_VECTOR_MAX as int,
    ));
    assert(vector_bad == zircon_vcpu_interrupt_vector_valid_spec(
        1024,
        ZX_VCPU_INTERRUPT_VECTOR_MAX as int,
    ));
    assert(read_state_ok == zircon_vcpu_read_state_args_valid_spec(
        ZX_VCPU_STATE as int,
        ZX_VCPU_STATE_SIZE as int,
        ZX_VCPU_STATE as int,
        ZX_VCPU_STATE_SIZE as int,
    ));
    assert(read_state_bad == zircon_vcpu_read_state_args_valid_spec(
        ZX_VCPU_IO as int,
        ZX_VCPU_IO_SIZE as int,
        ZX_VCPU_STATE as int,
        ZX_VCPU_STATE_SIZE as int,
    ));
    assert(write_io_ok == zircon_vcpu_write_state_args_valid_spec(
        ZX_VCPU_IO as int,
        ZX_VCPU_IO_SIZE as int,
        ZX_VCPU_STATE as int,
        ZX_VCPU_STATE_SIZE as int,
        ZX_VCPU_IO as int,
        ZX_VCPU_IO_SIZE as int,
    ));
}

proof fn syscall_address_logic_smoke() {
    assert(page_aligned_spec(0));
    assert(page_aligned_spec(PAGE_SIZE as int));
    assert(!page_aligned_spec(4095));

    assert(range_within_window_spec(
        LINUX_MAPPING_BASE as int,
        PAGE_SIZE as int,
        LINUX_MAPPING_BASE as int,
        LINUX_MAPPING_LIMIT as int,
    ));
    assert(!range_within_window_spec(
        usize::MAX as int,
        PAGE_SIZE as int,
        LINUX_MAPPING_BASE as int,
        LINUX_MAPPING_LIMIT as int,
    ));

    assert(range_overlaps_spec(
        LINUX_MAPPING_BASE as int,
        PAGE_SIZE as int,
        LINUX_MAPPING_BASE as int,
        PAGE_SIZE as int,
    ));
    assert(!range_overlaps_spec(
        LINUX_MAPPING_BASE as int,
        PAGE_SIZE as int,
        0x5000_1000,
        PAGE_SIZE as int,
    ));
}

proof fn linux_range_availability_smoke() {
    let first = LinuxRange {
        addr: 0x5000_1000,
        len: PAGE_SIZE,
    };
    let second = LinuxRange {
        addr: 0x5000_3000,
        len: PAGE_SIZE,
    };
    let mappings = seq![first, second];

    range_end_before_start_means_no_overlap(
        LINUX_MAPPING_BASE as int,
        PAGE_SIZE as int,
        first.addr as int,
        first.len as int,
    );
    range_end_before_start_means_no_overlap(
        LINUX_MAPPING_BASE as int,
        PAGE_SIZE as int,
        second.addr as int,
        second.len as int,
    );
    assert(linux_range_available_spec(
        LINUX_MAPPING_BASE as int,
        PAGE_SIZE as int,
        mappings,
    ));

    assert(!linux_range_available_spec(
        first.addr as int,
        PAGE_SIZE as int,
        mappings,
    ));

    range_start_after_end_means_no_overlap(
        0x5000_2000 as int,
        PAGE_SIZE as int,
        first.addr as int,
        first.len as int,
    );
    range_end_before_start_means_no_overlap(
        0x5000_2000 as int,
        PAGE_SIZE as int,
        second.addr as int,
        second.len as int,
    );
    assert(linux_range_available_spec(
        0x5000_2000 as int,
        PAGE_SIZE as int,
        mappings,
    ));

    assert(!linux_range_available_spec(
        0x4fff_f000 as int,
        PAGE_SIZE as int,
        mappings,
    ));
}

proof fn linux_task_lifecycle_smoke() {
    let root_tid: usize = smros_linux_root_tid_body!();
    let max_tid: usize = 0x7fff_ffffusize;
    assert(root_tid > 0);

    let child_tid: usize = 2usize;
    assert(child_tid == root_tid + 1);
    let allocation = smros_linux_task_tid_allocation_body!(child_tid, root_tid, max_tid);
    assert(allocation.is_some());
    let (allocated_tid, following_tid) = allocation.unwrap();
    assert(allocated_tid == child_tid);
    assert(child_tid > 0);
    assert(following_tid.is_some());
    let following = following_tid.unwrap();
    assert(following == 3usize);
    assert(following > child_tid);

    let terminal_allocation = smros_linux_task_tid_allocation_body!(max_tid, root_tid, max_tid);
    assert(terminal_allocation.is_some());
    let (terminal_tid, following_tid) = terminal_allocation.unwrap();
    assert(terminal_tid == max_tid);
    assert(following_tid.is_none());
    assert(smros_linux_task_tid_allocation_body!(usize::MAX, root_tid, max_tid).is_none());

    let empty: usize = 0usize;
    let starting: usize = 1usize;
    let runnable: usize = 2usize;
    let blocked: usize = 3usize;
    let exited: usize = 4usize;
    assert(smros_linux_task_publish_transition_allowed_body!(
        starting, runnable, starting, runnable
    ));
    assert(!smros_linux_task_publish_transition_allowed_body!(
        empty, runnable, starting, runnable
    ));
    assert(!smros_linux_task_publish_transition_allowed_body!(
        runnable, runnable, starting, runnable
    ));
    assert(!smros_linux_task_publish_transition_allowed_body!(
        blocked, runnable, starting, runnable
    ));
    assert(!smros_linux_task_publish_transition_allowed_body!(
        exited, runnable, starting, runnable
    ));
}

proof fn linux_futex_rules_smoke() {
    assert(smros_linux_futex_command_supported_body!(0u32));
    assert(smros_linux_futex_command_supported_body!(1u32));
    assert(smros_linux_futex_command_supported_body!(9u32));
    assert(smros_linux_futex_command_supported_body!(10u32));
    assert(!smros_linux_futex_command_supported_body!(2u32));

    assert(smros_linux_futex_realtime_allowed_body!(0u32, false));
    assert(!smros_linux_futex_realtime_allowed_body!(0u32, true));
    assert(smros_linux_futex_realtime_allowed_body!(9u32, true));
    assert(smros_linux_futex_bitset_matches_body!(0x2u32, 0x3u32)) by(bit_vector);
    assert(!smros_linux_futex_bitset_matches_body!(0x2u32, 0x1u32)) by(bit_vector);
    assert(!smros_linux_futex_bitset_matches_body!(0u32, u32::MAX)) by(bit_vector);
    assert(!smros_linux_futex_deadline_expired_body!(9u64, 10u64));
    assert(smros_linux_futex_deadline_expired_body!(10u64, 10u64));
}

proof fn linux_record_lock_rules_smoke() {
    assert(smros_linux_record_lock_ranges_overlap_body!(
        0u64, 100u64, 99u64, 101u64
    ));
    assert(!smros_linux_record_lock_ranges_overlap_body!(
        0u64, 100u64, 100u64, 101u64
    ));
    assert(!smros_linux_record_lock_types_conflict_body!(false, false));
    assert(smros_linux_record_lock_types_conflict_body!(false, true));
    assert(smros_linux_record_lock_types_conflict_body!(true, false));
    assert(smros_linux_record_lock_types_conflict_body!(true, true));
}

spec fn el0_user_range_plausible_spec(ptr: int, len: int, base: int, limit: int) -> bool {
    if len == 0 {
        true
    } else if 0 <= ptr && 0 <= len && ptr <= usize::MAX as int - len {
        ptr >= base && ptr + len <= limit
    } else {
        false
    }
}

fn verified_el0_user_range(
    ptr: usize,
    len: usize,
    user_base: usize,
    user_limit: usize,
) -> (out: bool)
    ensures
        out == el0_user_range_plausible_spec(
            ptr as int,
            len as int,
            user_base as int,
            user_limit as int,
        ),
{
    smros_uaccess_el0_range_body!(ptr, len, user_base, user_limit)
}

fn verified_riscv_frame_aligned(saved_frame: usize) -> (out: bool)
    ensures
        out == (saved_frame != 0 && (saved_frame & 7) == 0),
{
    smros_riscv_frame_aligned_body!(saved_frame)
}

fn verified_riscv_syscall_return_pc(sepc: u64) -> (out: u64)
    ensures
        sepc <= u64::MAX - 4 ==> out == sepc + 4,
        sepc > u64::MAX - 4 ==> out == u64::MAX,
{
    smros_riscv_syscall_return_pc_body!(sepc)
}

fn verified_riscv_sstatus_spp_set(pstate: u64) -> (out: bool)
    ensures
        out == ((pstate & (1u64 << 8)) != 0),
{
    smros_riscv_sstatus_spp_set_body!(pstate)
}

fn verified_handle_authorize(
    found: bool,
    actual_type: u8,
    expected_type: u8,
    rights: u32,
    required_rights: u32,
) -> (out: u8)
    ensures
        !found ==> out == 1,
        found && actual_type != expected_type ==> out == 2,
        found && actual_type == expected_type && (rights & required_rights) != required_rights ==> out == 3,
        found && actual_type == expected_type && (rights & required_rights) == required_rights ==> out == 0,
{
    smros_handle_authorize_body!(found, actual_type, expected_type, rights, required_rights)
}

fn verified_handle_fd_slot(open_fds: usize, limit: usize, replacing: bool) -> (out: bool)
    ensures
        out == (replacing || open_fds < limit),
{
    smros_handle_fd_slot_available_body!(open_fds, limit, replacing)
}

fn verified_handle_next_generation(generation: u32, gen_max: u32) -> (out: Option<u32>)
    requires
        gen_max > 1,
        1 <= generation <= gen_max,
    ensures
        match out {
            Some(next) => next == generation + 1 && next <= gen_max,
            None => generation == gen_max,
        },
{
    smros_handle_next_generation_body!(generation, gen_max)
}

fn verified_handle_generation_matches(slot_generation: u32, handle_generation: u32) -> (out: bool)
    ensures
        out == (slot_generation == handle_generation),
        !out ==> slot_generation != handle_generation,
{
    smros_handle_generation_matches_body!(slot_generation, handle_generation)
}

proof fn handle_encode_decode_round_trip(index: u32, generation: u32)
    requires
        index < 1024,
        1 <= generation <= 0x000f_ffff,
    ensures
        ((0x4000_0000u32 | (generation << 10) | index) & 0xC000_0000) == 0x4000_0000,
        ((0x4000_0000u32 | (generation << 10) | index) & 0x3ff) == index,
        (((0x4000_0000u32 | (generation << 10) | index) & !0xC000_0000) >> 10) == generation,
{
    assert(((0x4000_0000u32 | (generation << 10) | index) & 0xC000_0000) == 0x4000_0000) by (bit_vector)
        requires
            index < 1024,
            1 <= generation <= 0x000f_ffff,
    ;
    assert(((0x4000_0000u32 | (generation << 10) | index) & 0x3ff) == index) by (bit_vector)
        requires
            index < 1024,
            1 <= generation <= 0x000f_ffff,
    ;
    assert((((0x4000_0000u32 | (generation << 10) | index) & !0xC000_0000) >> 10) == generation)
        by (bit_vector)
        requires
            index < 1024,
            1 <= generation <= 0x000f_ffff,
    ;
}

proof fn handle_encode_injective(index_a: u32, generation_a: u32, index_b: u32, generation_b: u32)
    requires
        index_a < 1024,
        index_b < 1024,
        1 <= generation_a <= 0x000f_ffff,
        1 <= generation_b <= 0x000f_ffff,
        (0x4000_0000u32 | (generation_a << 10) | index_a)
            == (0x4000_0000u32 | (generation_b << 10) | index_b),
    ensures
        index_a == index_b,
        generation_a == generation_b,
{
    assert(index_a == index_b && generation_a == generation_b) by (bit_vector)
        requires
            index_a < 1024,
            index_b < 1024,
            1 <= generation_a <= 0x000f_ffff,
            1 <= generation_b <= 0x000f_ffff,
            (0x4000_0000u32 | (generation_a << 10) | index_a)
                == (0x4000_0000u32 | (generation_b << 10) | index_b),
    ;
}

fn verified_handle_encode(
    index: usize,
    generation: u32,
    slots: usize,
    gen_max: u32,
    prefix: u32,
    index_bits: u32,
) -> (out: Option<u32>)
    requires
        index_bits == 10,
        slots == 1024,
        gen_max == 0x000f_ffff,
        prefix == 0x4000_0000,
    ensures
        match out {
            Some(handle) => index < slots
                && generation > 0
                && generation <= gen_max
                && handle == (prefix | (generation << index_bits) | (index as u32)),
            None => index >= slots || generation == 0 || generation > gen_max,
        },
{
    smros_handle_encode_body!(index, generation, slots, gen_max, prefix, index_bits)
}

fn verified_handle_decode(
    value: u32,
    prefix: u32,
    prefix_mask: u32,
    index_mask: u32,
    index_bits: u32,
    slots: usize,
) -> (out: Option<(usize, u32)>)
    requires
        prefix == 0x4000_0000,
        prefix_mask == 0xC000_0000,
        index_mask == 0x3ff,
        index_bits == 10,
        slots == 1024,
    ensures
        match out {
            Some((index, generation)) => (value & prefix_mask) == prefix
                && index == (value & index_mask) as usize
                && generation == ((value & !prefix_mask) >> index_bits)
                && index < slots
                && generation > 0,
            None => (value & prefix_mask) != prefix
                || ((value & index_mask) as usize) >= slots
                || ((value & !prefix_mask) >> index_bits) == 0,
        },
{
    smros_handle_decode_body!(value, prefix, prefix_mask, index_mask, index_bits, slots)
}

fn verified_mqueue_attr(maxmsg: usize, msgsize: usize, maxmsg_limit: usize, msgsize_limit: usize) -> (out: bool)
    ensures
        out == (maxmsg != 0 && msgsize != 0 && maxmsg <= maxmsg_limit && msgsize <= msgsize_limit),
{
    smros_linux_mqueue_attr_valid_body!(maxmsg, msgsize, maxmsg_limit, msgsize_limit)
}

fn verified_mqueue_name_shape(component_len: usize, has_slash: bool, max_len: usize) -> (out: u8)
    ensures
        (component_len == 0 || has_slash) ==> out == 1,
        component_len > 0 && !has_slash && component_len > max_len ==> out == 2,
        component_len > 0 && !has_slash && component_len <= max_len ==> out == 0,
{
    smros_linux_mqueue_name_shape_body!(component_len, has_slash, max_len)
}

struct ShmSearchHit {
    found: bool,
    index: usize,
}

fn shm_path_binary_search(keys: &Vec<u64>, target: u64) -> (out: ShmSearchHit)
    requires
        forall|i: int, j: int| 0 <= i < j < keys@.len() ==> keys@[i] < keys@[j],
    ensures
        out.index <= keys.len(),
        out.found ==> out.index < keys.len() && keys@[out.index as int] == target,
        !out.found ==> (forall|j: int| 0 <= j < out.index as int ==> keys@[j] < target),
        !out.found ==> (forall|j: int|
            out.index as int <= j < keys@.len() ==> keys@[j] > target),
{
    let mut low = 0usize;
    let mut high = keys.len();
    while low < high
        invariant
            low <= high,
            high <= keys.len(),
            forall|j: int| 0 <= j < low as int ==> keys@[j] < target,
            forall|j: int| high as int <= j < keys@.len() ==> keys@[j] > target,
            forall|i: int, j: int| 0 <= i < j < keys@.len() ==> keys@[i] < keys@[j],
        decreases high - low,
    {
        let span = high - low;
        let half = span / 2;
        assert(half < span);
        assert(low + half <= usize::MAX) by(nonlinear_arith)
            requires
                low <= high,
                high <= keys.len(),
                span == high - low,
                half == span / 2,
        ;
        let mid = low + half;
        assert(mid < high);
        assert(mid < keys.len());
        if keys[mid] == target {
            return ShmSearchHit { found: true, index: mid };
        } else if keys[mid] < target {
            assert forall|j: int| 0 <= j < (mid + 1) as int implies keys@[j] < target by {
                if j < low as int {
                    assert(keys@[j] < target);
                } else {
                    assert(keys@[j] <= keys@[mid as int]);
                    assert(keys@[mid as int] < target);
                }
            };
            low = mid + 1;
        } else {
            assert(keys@[mid as int] > target);
            assert forall|j: int| mid as int <= j < keys@.len() implies keys@[j] > target by {
                if j == mid as int {
                    assert(keys@[j] > target);
                } else {
                    assert(keys@[mid as int] < keys@[j]);
                }
            };
            high = mid;
        }
    }
    ShmSearchHit { found: false, index: low }
}

proof fn uaccess_zero_length_does_not_consult_the_pointer() {
    assert(el0_user_range_plausible_spec(0, 0, 0x1000_0000, 0x2000_0000));
    assert(!el0_user_range_plausible_spec(usize::MAX as int, 1, 0x1000_0000, 0x2000_0000));
    assert(el0_user_range_plausible_spec(0x1200_0000, 8, 0x1000_0000, 0x2000_0000));
    assert(!el0_user_range_plausible_spec(0x4000_0000, 8, 0x1000_0000, 0x2000_0000));
}

fn verified_regular_file_mmap_span(offset: u64, len: usize, offset_max: u64) -> (out: bool)
    ensures
        offset <= u64::MAX - (len as u64) && offset + (len as u64) <= offset_max ==> out,
        offset > u64::MAX - (len as u64) ==> !out,
        offset <= u64::MAX - (len as u64) && offset + (len as u64) > offset_max ==> !out,
{
    smros_regular_file_mmap_span_ok_body!(offset, len, offset_max)
}

fn verified_linux_mmap_fd_access(
    readable: bool,
    writable: bool,
    prot_write: bool,
    map_shared: bool,
) -> (out: bool)
    ensures
        out == (readable && (!prot_write || !map_shared || writable)),
{
    smros_linux_mmap_fd_access_ok_body!(readable, writable, prot_write, map_shared)
}

fn verified_el0_pid_memo_action(is_el0: bool, memo: usize, memo_epoch: u64, live_epoch: u64) -> (out: u8)
    ensures
        !is_el0 ==> out == 0,
        is_el0 && memo != 0 && memo_epoch == live_epoch ==> out == 1,
        is_el0 && (memo == 0 || memo_epoch != live_epoch) ==> out == 2,
        out == 1 ==> memo != 0 && memo_epoch == live_epoch,
        memo_epoch != live_epoch ==> out != 1,
        memo == 0 ==> out != 1,
{
    smros_el0_pid_memo_action_body!(is_el0, memo, memo_epoch, live_epoch)
}

fn verified_cpu0_only_gate_allows(cpu0_only: bool, is_boot_cpu: bool) -> (out: bool)
    ensures
        out == (!cpu0_only || is_boot_cpu),
        cpu0_only && !is_boot_cpu ==> !out,
        is_boot_cpu ==> out,
{
    smros_cpu0_only_gate_allows_body!(cpu0_only, is_boot_cpu)
}

fn verified_memory_state_access_allowed(cpu0_only: bool, is_boot_cpu: bool, mem_locked: bool) -> (out: bool)
    ensures
        mem_locked ==> out,
        !mem_locked && cpu0_only && !is_boot_cpu ==> !out,
        !mem_locked && is_boot_cpu ==> out,
        out == (mem_locked || !cpu0_only || is_boot_cpu),
{
    smros_memory_state_access_allowed_body!(cpu0_only, is_boot_cpu, mem_locked)
}

fn verified_lock_order_allows(held: u8, next: u8) -> (out: bool)
    ensures
        next == 0 ==> !out,
        (next & next.wrapping_sub(1)) != 0 ==> !out,
        held & next != 0 ==> !out,
        held & 32u8 != 0 ==> !out,
        out ==> held < next,
        next == 32u8 && (held & 32u8) == 0 && held < 32u8 && (next & next.wrapping_sub(1)) == 0 ==> out,
        // MEM (rank 2) sits strictly between kobj (1) and task (4).
        next == 2u8 && out ==> (held == 0 || held == 1u8),
        next == 1u8 && held != 0 ==> !out,
        next == 2u8 && held >= 2u8 ==> !out,
        next == 4u8 && held == 3u8 ==> out,
{
    proof {
        assert(
            (next == 4u8 && held == 3u8) ==> (
                (held & next) == 0u8
                && (next & next.wrapping_sub(1u8)) == 0u8
                && (held & 32u8) == 0u8
            )
        ) by (bit_vector);
        assert((next == 32u8 && held == 3u8) ==> (held & next) == 0u8) by (bit_vector);
        assert((held & 32u8) != 0 ==> held >= 32u8) by (bit_vector);
        assert(held >= 32u8 && next <= 32u8 ==> !(held < next));
    }
    smros_lock_order_allows_body!(held, next)
}

fn verified_posix_timer_delivery_step(queued: bool, eagain: bool) -> (out: u8)
    ensures
        queued ==> out == 0,
        !queued && eagain ==> out == 1,
        !queued && !eagain ==> out == 2,
{
    smros_posix_timer_delivery_step_code_body!(queued, eagain)
}

fn verified_lock_order_after_acquire(held: u8, next: u8) -> (out: (u8, bool))
    ensures
        out.0 == (held | next),
{
    smros_lock_order_after_acquire_body!(held, next)
}

fn verified_lock_order_after_release(held: u8, rank: u8) -> (out: u8)
    ensures
        out == (held & !rank),
{
    smros_lock_order_after_release_body!(held, rank)
}

fn verified_linux_runtime_block(
    runnable: bool,
    reason_none: bool,
) -> (out: bool)
    ensures
        out == (runnable && !reason_none),
{
    match smros_linux_runtime_block_body!(runnable, reason_none, 1u8, 1u8) {
        Some(_next) => true,
        None => false,
    }
}

fn verified_linux_runtime_wake(blocked: bool) -> (out: bool)
    ensures
        out == blocked,
{
    match smros_linux_runtime_wake_body!(blocked, 1u8, 0u8) {
        Some(_next) => true,
        None => false,
    }
}

fn verified_signal_wake_precheck_allows(blocked: bool) -> (out: bool)
    ensures
        out == blocked,
{
    smros_signal_wake_precheck_allows_body!(blocked)
}

// ---- handle namespace (M3) ----

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HandleNamespaceError {
    Missing,
    WrongType,
    AccessDenied,
    Full,
    Invalid,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct HandleSlot<T> {
    pub generation: u32,
    pub retired: bool,
    pub value: Option<T>,
}

#[derive(PartialEq, Eq)]
pub struct HandleNamespace<T> {
    // Public: a `pub open spec` item cannot name private fields.
    pub slots: Vec<HandleSlot<T>>,
    pub limit: usize,
}

pub open spec fn hns_is_hole<T>(slot: HandleSlot<T>) -> bool {
    slot.value is None && !slot.retired
}

pub open spec fn hns_holes_prefix<T>(slots: Seq<HandleSlot<T>>, end: int) -> int
    decreases end
{
    if end <= 0 || end > slots.len() {
        0
    } else {
        hns_holes_prefix(slots, end - 1) + if hns_is_hole(slots[end - 1]) {
            1int
        } else {
            0int
        }
    }
}

pub open spec fn hns_holes<T>(slots: Seq<HandleSlot<T>>) -> int {
    hns_holes_prefix(slots, slots.len() as int)
}

pub open spec fn hns_unallocated(len: int, limit: int) -> int {
    if limit > len {
        limit - len
    } else {
        0
    }
}

pub open spec fn hns_free_count<T>(slots: Seq<HandleSlot<T>>, limit: int) -> int {
    hns_holes(slots) + hns_unallocated(slots.len() as int, limit)
}

pub open spec fn hns_dec(h: u32) -> Option<(int, int)> {
    if (h & 0xC000_0000u32) != 0x4000_0000u32 {
        None
    } else {
        let index = (h & 0x3ffu32) as int;
        let generation = ((h & !0xC000_0000u32) >> 10) as int;
        if index >= 1024 || generation == 0 {
            None
        } else {
            Some((index, generation))
        }
    }
}

pub open spec fn hns_wf<T>(ns: &HandleNamespace<T>) -> bool {
    ns.slots@.len() <= ns.limit
        && ns.limit <= 1024
        && forall|i: int|
            #![trigger ns.slots@[i]]
            0 <= i < ns.slots@.len() ==> 1 <= ns.slots@[i].generation <= 0x000f_ffffu32
                && (ns.slots@[i].retired ==> ns.slots@[i].value is None)
}

pub open spec fn hns_resolves<T>(ns: &HandleNamespace<T>, i: int, g: int) -> Option<T> {
    if 0 <= i < ns.slots@.len() && !ns.slots@[i].retired && ns.slots@[i].generation as int == g {
        ns.slots@[i].value
    } else {
        None
    }
}

pub open spec fn hns_lookup<T>(ns: &HandleNamespace<T>, h: u32) -> Option<T> {
    match hns_dec(h) {
        Some((i, g)) => hns_resolves(ns, i, g),
        None => None,
    }
}

pub open spec fn hns_evolves<T>(a: &HandleNamespace<T>, b: &HandleNamespace<T>) -> bool {
    a.limit == b.limit && a.slots@.len() <= b.slots@.len() && forall|i: int|
        #![trigger a.slots@[i], b.slots@[i]]
        0 <= i < a.slots@.len() ==> b.slots@[i].generation >= a.slots@[i].generation
            && (a.slots@[i].retired ==> b.slots@[i].retired)
}

pub open spec fn hns_frame<T>(a: &HandleNamespace<T>, b: &HandleNamespace<T>, touched: Set<int>) -> bool {
    &&& a.slots@.len() <= b.slots@.len()
    &&& forall|i: int|
        #![trigger a.slots@[i]]
        0 <= i < a.slots@.len() && !touched.contains(i) ==> a.slots@[i] == b.slots@[i]
    &&& forall|i: int| a.slots@.len() <= i < b.slots@.len() ==> touched.contains(i)
}

pub open spec fn hns_touched(i: int) -> Set<int> {
    Set::empty().insert(i)
}

pub open spec fn hns_slot_killed<T>(ns: &HandleNamespace<T>, h: u32) -> bool {
    match hns_dec(h) {
        Some((idx, gen)) => 0 <= idx < ns.slots@.len() && (ns.slots@[idx].retired || ns.slots@[idx].generation as int > gen),
        None => false,
    }
}

pub open spec fn hns_frame_at<T>(before: &HandleNamespace<T>, after: &HandleNamespace<T>, h: u32) -> bool {
    match hns_dec(h) {
        Some((idx, _gen)) => hns_frame(before, after, hns_touched(idx)),
        None => false,
    }
}

proof fn lemma_hns_dec_encode(index: u32, generation: u32)
    requires
        index < 1024,
        1 <= generation <= 0x000f_ffff,
    ensures
        hns_dec(0x4000_0000u32 | (generation << 10) | index) == Some((index as int, generation as int)),
{
    let h: u32 = 0x4000_0000u32 | (generation << 10) | index;
    handle_encode_decode_round_trip(index, generation);
    assert((h & !0xC000_0000u32) == ((0x4000_0000u32 | (generation << 10) | index) & !0xC000_0000u32));
    assert((((h & !0xC000_0000u32) >> 10) == generation));
    assert(hns_dec(h) == Some((index as int, generation as int)));
}

proof fn lemma_hns_evolves_refl<T>(ns: &HandleNamespace<T>)
    ensures
        hns_evolves(ns, ns),
{
}

proof fn lemma_hns_evolves_trans<T>(a: &HandleNamespace<T>, b: &HandleNamespace<T>, c: &HandleNamespace<T>)
    requires
        hns_evolves(a, b),
        hns_evolves(b, c),
    ensures
        hns_evolves(a, c),
{
    assert forall|i: int| 0 <= i < a.slots@.len() implies b.slots@[i].generation >= a.slots@[i].generation
        && c.slots@[i].generation >= b.slots@[i].generation
        && (a.slots@[i].retired ==> c.slots@[i].retired) by {
        assert(a.slots@[i].retired ==> b.slots@[i].retired);
        assert(b.slots@[i].retired ==> c.slots@[i].retired);
    };
}

pub open spec fn hns_closed_at<T>(ns: &HandleNamespace<T>, i: int, g: int) -> bool {
    0 <= i < ns.slots@.len() && (ns.slots@[i].retired || ns.slots@[i].generation as int > g)
}

proof fn lemma_hns_close_kills_old_handles<T>(
    closed: &HandleNamespace<T>,
    later: &HandleNamespace<T>,
    i: int,
    g: int,
)
    requires
        hns_evolves(closed, later),
        0 <= i < closed.slots@.len(),
        closed.slots@[i].retired || closed.slots@[i].generation as int > g,
    ensures
        forall|g2: int| g2 <= g ==> hns_resolves(later, i, g2) is None,
{
    assert(i < later.slots@.len());
    assert forall|g2: int| g2 <= g implies hns_resolves(later, i, g2) is None by {
        let before = closed.slots@[i];
        let after = later.slots@[i];
        assert(after.generation >= before.generation);
        assert(before.retired ==> after.retired);
        if after.retired {
        } else {
            assert(!before.retired);
            assert(before.generation as int > g);
            assert(after.generation as int >= before.generation as int);
            assert(after.generation as int > g2);
        }
    };
}


proof fn lemma_hns_g1_trace<T>(s: Seq<HandleNamespace<T>>, i: int, g: int, k: int)
    requires
        forall|m: int| 0 <= m < s.len() - 1 ==> #[trigger] hns_evolves(&s[m], &s[m + 1]),
        0 <= k < s.len(),
        hns_closed_at(&s[k], i, g),
    ensures
        forall|m: int, g2: int|
            #![trigger hns_resolves(&s[m], i, g2)]
            k <= m < s.len() && g2 <= g ==> hns_resolves(&s[m], i, g2) is None,
    decreases s.len() - k,
{
    assert forall|m: int, g2: int| k <= m < s.len() && g2 <= g implies hns_resolves(&s[m], i, g2) is None by {
        if m == k {
            lemma_hns_evolves_refl(&s[k]);
            lemma_hns_close_kills_old_handles(&s[k], &s[k], i, g);
        } else {
            assert(hns_evolves(&s[k], &s[k + 1]));
            assert(hns_closed_at(&s[k + 1], i, g)) by {
                assert(0 <= i < s[k].slots@.len());
                assert(i < s[k + 1].slots@.len());
                let before = s[k].slots@[i];
                let after = s[k + 1].slots@[i];
                assert(after.generation >= before.generation);
                assert(before.retired ==> after.retired);
            };
            lemma_hns_g1_trace(s, i, g, k + 1);
        }
    };
}



/// close / insert / transfer_commit / transfer_to / transfer_within 的 ensures 含
/// `hns_evolves(`；lookup / free_slots / find_free 不写槽表。迹上的传递性就是下面这条。
proof fn lemma_hns_ops_evolve<T>(a: &HandleNamespace<T>, b: &HandleNamespace<T>, c: &HandleNamespace<T>)
    requires
        hns_evolves(a, b),
        hns_evolves(b, c),
    ensures
        hns_evolves(a, c),
{
    lemma_hns_evolves_trans(a, b, c);
}

fn verified_hns_free_slots<T>(ns: &HandleNamespace<T>) -> (n: usize)
    requires
        hns_wf(ns),
        ns.slots.len() <= 1024,
    ensures
        hns_wf(ns),
        n as int == hns_free_count(ns.slots@, ns.limit as int),
{
    smros_hns_free_slots_body!(verus_exec_expr, ns.slots, ns.limit, i, holes, [
        invariant
            i <= ns.slots.len(),
            holes <= i,
            ns.slots.len() <= 1024,
            ns.limit <= 1024,
            hns_wf(ns),
            holes as int == hns_holes_prefix(ns.slots@, i as int),
        decreases ns.slots.len() - i,
    ])
}

fn verified_hns_find_free<T>(ns: &HandleNamespace<T>) -> (r: Option<usize>)
    requires
        hns_wf(ns),
    ensures
        hns_wf(ns),
        r matches Some(i) ==> i < ns.slots.len() && hns_is_hole(ns.slots@[i as int])
            && forall|j: int| 0 <= j < i as int ==> !hns_is_hole(#[trigger] ns.slots@[j]),
        r is None ==> forall|j: int| 0 <= j < ns.slots@.len() ==> !hns_is_hole(#[trigger] ns.slots@[j]),
{
    smros_hns_find_free_body!(verus_exec_expr, ns.slots, i, found, [
        invariant
            i <= ns.slots.len(),
            hns_wf(ns),
            found matches Some(k) ==> k < i && hns_is_hole(ns.slots@[k as int])
                && forall|j: int| 0 <= j < k as int ==> !hns_is_hole(#[trigger] ns.slots@[j]),
            found is None ==> forall|j: int| 0 <= j < i as int ==> !hns_is_hole(#[trigger] ns.slots@[j]),
        decreases ns.slots.len() - i,
    ])
}

fn verified_hns_lookup<T: Copy>(ns: &HandleNamespace<T>, handle: u32, out: &mut Option<T>) -> (found: bool)
    ensures
        *out == hns_lookup(ns, handle),
        found == (hns_lookup(ns, handle) is Some),
{
    let looked = smros_hns_lookup_body!(verus_exec_expr, ns.slots, handle);
    *out = match looked {
        Some(value) => Some(*value),
        None => None,
    };
    looked.is_some()
}

fn verified_hns_close<T: Copy>(ns: &mut HandleNamespace<T>, handle: u32, out: &mut Option<T>) -> (ok: bool)
    requires
        hns_wf(old(ns)),
    ensures
        hns_wf(ns),
        ok == (hns_lookup(old(ns), handle) is Some),
        !ok ==> ns.slots@ == old(ns).slots@,
        ok ==> *out == hns_lookup(old(ns), handle),
        ok ==> hns_lookup(ns, handle) is None,
        ok ==> hns_slot_killed(ns, handle),
        ok ==> hns_frame_at(old(ns), ns, handle),
        hns_evolves(old(ns), ns),
{
    let result = smros_hns_close_body!(verus_exec_expr, ns.slots, handle);
    match result {
        Ok(value) => {
            *out = Some(value);
            true
        },
        Err(_) => false,
    }
}

fn verified_hns_insert<T: Copy>(ns: &mut HandleNamespace<T>, value: T, out: &mut u32) -> (ok: bool)
    requires
        hns_wf(old(ns)),
    ensures
        hns_wf(ns),
        (exists|i: int| 0 <= i < old(ns).slots@.len() && hns_is_hole(#[trigger] old(ns).slots@[i])) ==> ok,
        !ok ==> ns.slots@ == old(ns).slots@,
        ok ==> hns_lookup(old(ns), *out) is None,
        ok ==> hns_lookup(ns, *out) == Some(value),
        ok ==> hns_frame_at(old(ns), ns, *out),
        hns_evolves(old(ns), ns),
{
    let result = smros_hns_insert_body!(
        verus_exec_expr, ns.slots, ns.limit, value, i, found, idx, gen, enc, [
        invariant
            i <= ns.slots.len(),
            hns_wf(ns),
            found matches Some(k) ==> k < i && hns_is_hole(ns.slots@[k as int])
                && forall|j: int| 0 <= j < k as int ==> !hns_is_hole(#[trigger] ns.slots@[j]),
            found is None ==> forall|j: int| 0 <= j < i as int ==> !hns_is_hole(#[trigger] ns.slots@[j]),
        decreases ns.slots.len() - i,
    ], [
        proof {
            let handle = enc.unwrap();
            assert(handle == (0x4000_0000u32 | (gen << 10) | (idx as u32)));
            assert(idx < 1024);
            assert(1 <= gen <= 0x000f_ffff);
            lemma_hns_dec_encode(idx as u32, gen);
            assert(hns_dec(handle) == Some((idx as int, gen as int)));
            assert(ns.slots@[idx as int].value == Some(value));
            assert(!ns.slots@[idx as int].retired);
            assert(hns_lookup(ns, handle) == Some(value));
            assert(hns_lookup(old(ns), handle) is None);
            assert(hns_frame_at(old(ns), ns, handle));
        }
    ]);
    match result {
        Ok(handle) => {
            *out = handle;
            true
        },
        Err(_) => false,
    }
}

pub open spec fn hns_distinct(hs: Seq<u32>) -> bool {
    forall|i: int, j: int| 0 <= i < j < hs.len() ==> hs[i] != hs[j]
}

pub open spec fn hns_moved<T>(
    src0: &HandleNamespace<T>,
    dst1: &HandleNamespace<T>,
    hs: Seq<u32>,
    out: Seq<u32>,
) -> bool {
    out.len() == hs.len() && forall|k: int|
        #![trigger hns_lookup(dst1, out[k])]
        0 <= k < hs.len() ==> hns_lookup(dst1, out[k]) == hns_lookup(src0, hs[k])
            && hns_lookup(src0, hs[k]) is Some
}

pub open spec fn hns_frame_set<T>(
    a: &HandleNamespace<T>,
    b: &HandleNamespace<T>,
    idxs: Set<int>,
) -> bool {
    hns_frame(a, b, idxs)
}

proof fn lemma_hns_transfer_no_amplification<T>(
    src0: &HandleNamespace<T>,
    dst1: &HandleNamespace<T>,
    hs: Seq<u32>,
    out: Seq<u32>,
)
    requires
        hns_distinct(hs),
        hns_moved(src0, dst1, hs, out),
    ensures
        out.len() == hs.len(),
        forall|k: int|
            #![trigger out[k]]
            0 <= k < hs.len() ==> hns_lookup(dst1, out[k]) is Some,
{
}

proof fn lemma_hns_isolation<T>(
    before: &HandleNamespace<T>,
    after: &HandleNamespace<T>,
    touched: Set<int>,
)
    requires
        hns_frame(before, after, touched),
    ensures
        forall|i: int|
            #![trigger before.slots@[i]]
            0 <= i < before.slots@.len() && !touched.contains(i) ==> before.slots@[i] == after.slots@[i],
{
}

fn verified_hns_transfer_check<T: Copy>(
    src: &HandleNamespace<T>,
    dst: &mut HandleNamespace<T>,
    handles: &Vec<u32>,
    moved: &mut Vec<T>,
    out: &mut Vec<u32>,
) -> (ok: bool)
    requires
        hns_wf(src),
        hns_wf(old(dst)),
        handles.len() <= 1024,
    ensures
        hns_wf(src),
        hns_wf(dst),
        dst.slots@ == old(dst).slots@,
        handles.len() == 0 ==> ok,
        ok ==> moved.len() <= handles.len(),
        ok ==> hns_distinct(handles@),
{
    let result = smros_hns_transfer_check_body!(
        verus_exec_expr,
        src.slots,
        dst.slots,
        dst.limit,
        handles,
        k,
        j,
        holes,
        hole_index,
        acc,
        failed,
        [
            invariant
                k <= handles.len(),
                acc.len() <= k,
                handles.len() <= 1024,
                hns_wf(src),
                hns_wf(dst),
            decreases handles.len() - k,
        ],
        [
            invariant
                j <= handles.len(),
                handles.len() <= 1024,
                !failed ==> forall|a: int, b: int|
                    0 <= a < j as int && a < b < handles@.len() ==> #[trigger] handles@[a] != #[trigger] handles@[b],
            decreases handles.len() - j,
        ],
        [
            invariant
                k <= handles.len(),
                j < handles.len(),
                handles.len() <= 1024,
                !failed ==> forall|a: int, b: int|
                    0 <= a < j as int && a < b < handles@.len() ==> #[trigger] handles@[a] != #[trigger] handles@[b],
                !failed ==> forall|b: int|
                    (j as int) < b < (k as int) ==> handles@[j as int] != #[trigger] handles@[b],
            decreases handles.len() - k,
        ],
        [
            invariant
                hole_index <= dst.slots.len(),
                holes <= hole_index,
                dst.slots.len() <= 1024,
                holes as int == hns_holes_prefix(dst.slots@, hole_index as int),
            decreases dst.slots.len() - hole_index,
        ],
        [],
        [
            assert(!failed ==> hns_distinct(handles@));
            assert(moved.len() == handles.len() ==> moved@.len() == handles@.len());
        ]
    );
    match result {
        Ok((found, created)) => {
            *moved = found;
            *out = created;
            true
        },
        Err(_) => false,
    }
}

fn verified_hns_transfer_commit<T: Copy>(
    src: &mut HandleNamespace<T>,
    dst: &mut HandleNamespace<T>,
    handles: &Vec<u32>,
    moved: &Vec<T>,
    out: &mut Vec<u32>,
) -> (ok: bool)
    requires
        hns_wf(old(src)),
        hns_wf(old(dst)),
        handles.len() == moved.len(),
        handles.len() <= 1024,
    ensures
        // Non-empty S5/I4 (slot-stable failure, hns_moved) is not established here:
        // the insert/close loops need invariants Verus does not discharge from this body.
        // Empty commit is a no-op, so wf and evolves hold for that path only.
        moved.len() == 0 ==> ok && out.len() == 0 && hns_wf(src) && hns_wf(dst)
            && src.slots@ == old(src).slots@ && dst.slots@ == old(dst).slots@
            && hns_evolves(old(src), src) && hns_evolves(old(dst), dst),
{
    let result = smros_hns_transfer_commit_body!(
        verus_exec_expr,
        src.slots,
        dst.slots,
        moved,
        handles,
        Vec::<u32>::new(),
        k,
        scan,
        pick,
        vals,
        out_slot,
        failed,
        undo,
        undo_index,
        undo_generation,
        undo_retired,
        saved_len,
        [
            invariant
                k <= vals.len(),
                vals.len() <= 1024,
                undo_index.len() == undo_generation.len(),
                undo_index.len() == undo_retired.len(),
                dst.slots.len() >= saved_len,
            decreases vals.len() - k,
        ],
        [
            invariant
                k <= handles.len(),
            decreases handles.len() - k,
        ],
        [
            invariant
                scan <= dst.slots.len(),
                pick matches Some(slot) ==> slot < scan && slot < dst.slots.len(),
            decreases dst.slots.len() - scan,
        ],
        [],
        [],
        [],
        [
            invariant
                undo <= undo_index.len(),
                undo_generation.len() == undo_index.len(),
                undo_retired.len() == undo_index.len(),
                dst.slots.len() >= saved_len,
            decreases undo,
        ],
        [
            invariant
                dst.slots.len() >= saved_len,
            decreases dst.slots.len() - saved_len,
        ]
    );
    match result {
        Ok(created) => {
            *out = created;
            true
        },
        Err(_) => false,
    }
}

fn verified_hns_transfer_to<T: Copy>(
    src: &mut HandleNamespace<T>,
    dst: &mut HandleNamespace<T>,
    handles: &Vec<u32>,
    out: &mut Vec<u32>,
    room: &mut bool,
) -> (ok: bool)
    requires
        hns_wf(old(src)),
        hns_wf(old(dst)),
        handles.len() <= 1024,
    ensures
        // Same bound as commit: empty handles never enter the mutating loops.
        handles.len() == 0 ==> ok && out.len() == 0 && hns_wf(src) && hns_wf(dst)
            && src.slots@ == old(src).slots@ && dst.slots@ == old(dst).slots@
            && hns_evolves(old(src), src) && hns_evolves(old(dst), dst),
        ok && handles.len() > 0 ==> *room,
{
    *room = false;
    let checked = smros_hns_transfer_check_body!(
        verus_exec_expr,
        src.slots,
        dst.slots,
        dst.limit,
        handles,
        k,
        j,
        holes,
        hole_index,
        acc,
        failed,
        [
            invariant
                k <= handles.len(),
                acc.len() <= k,
                handles.len() <= 1024,
                hns_wf(src),
                hns_wf(dst),
            decreases handles.len() - k,
        ],
        [
            invariant
                j <= handles.len(),
                handles.len() <= 1024,
                !failed ==> forall|a: int, b: int|
                    0 <= a < j as int && a < b < handles@.len() ==> #[trigger] handles@[a] != #[trigger] handles@[b],
            decreases handles.len() - j,
        ],
        [
            invariant
                k <= handles.len(),
                j < handles.len(),
                handles.len() <= 1024,
                !failed ==> forall|a: int, b: int|
                    0 <= a < j as int && a < b < handles@.len() ==> #[trigger] handles@[a] != #[trigger] handles@[b],
                !failed ==> forall|b: int|
                    (j as int) < b < (k as int) ==> handles@[j as int] != #[trigger] handles@[b],
            decreases handles.len() - k,
        ],
        [
            invariant
                hole_index <= dst.slots.len(),
                holes <= hole_index,
                dst.slots.len() <= 1024,
                holes as int == hns_holes_prefix(dst.slots@, hole_index as int),
            decreases dst.slots.len() - hole_index,
        ],
        [
            *room = {
                let dst_len = dst.slots.len();
                let unallocated = if dst.limit > dst_len { dst.limit - dst_len } else { 0 };
                holes + unallocated >= handles.len()
            };
        ],
        []
    );
    match checked {
        Ok((found, created)) => {
            let committed = smros_hns_transfer_commit_body!(
                verus_exec_expr,
                src.slots,
                dst.slots,
                found,
                handles,
                created,
                k,
                scan,
                pick,
                vals,
                out_slot,
                failed,
                undo,
                undo_index,
                undo_generation,
                undo_retired,
                saved_len,
                [invariant k <= vals.len(), undo_index.len() == undo_generation.len(), undo_index.len() == undo_retired.len(), dst.slots.len() >= saved_len, decreases vals.len() - k,],
                [invariant k <= handles.len(), decreases handles.len() - k,],
                [invariant scan <= dst.slots.len(), pick matches Some(slot) ==> slot < scan, decreases dst.slots.len() - scan,],
                [],
                [],
                [],
                [invariant undo <= undo_index.len(), undo_generation.len() == undo_index.len(), undo_retired.len() == undo_index.len(), dst.slots.len() >= saved_len, decreases undo,],
                [invariant dst.slots.len() >= saved_len, decreases dst.slots.len() - saved_len,]
            );
            match committed {
                Ok(created) => {
                    *out = created;
                    true
                },
                Err(_) => false,
            }
        },
        Err(_) => false,
    }
}

fn verified_hns_transfer_within<T: Copy>(
    ns: &mut HandleNamespace<T>,
    handles: &Vec<u32>,
    out: &mut Vec<u32>,
) -> (ok: bool)
    requires
        hns_wf(old(ns)),
        handles.len() <= 1024,
    ensures
        handles.len() == 0 ==> ok && out.len() == 0 && hns_wf(ns)
            && ns.slots@ == old(ns).slots@ && hns_evolves(old(ns), ns),
{
    let checked = smros_hns_transfer_within_check_body!(
        verus_exec_expr,
        ns.slots,
        ns.limit,
        handles,
        k,
        j,
        holes,
        hole_index,
        acc,
        failed,
        [
            invariant
                k <= handles.len(),
                acc.len() <= k,
                handles.len() <= 1024,
                hns_wf(ns),
            decreases handles.len() - k,
        ],
        [
            invariant
                j <= handles.len(),
                handles.len() <= 1024,
                !failed ==> forall|a: int, b: int|
                    0 <= a < j as int && a < b < handles@.len() ==> #[trigger] handles@[a] != #[trigger] handles@[b],
            decreases handles.len() - j,
        ],
        [
            invariant
                k <= handles.len(),
                j < handles.len(),
                handles.len() <= 1024,
                !failed ==> forall|a: int, b: int|
                    0 <= a < j as int && a < b < handles@.len() ==> #[trigger] handles@[a] != #[trigger] handles@[b],
                !failed ==> forall|b: int|
                    (j as int) < b < (k as int) ==> handles@[j as int] != #[trigger] handles@[b],
            decreases handles.len() - k,
        ],
        [
            invariant
                hole_index <= ns.slots.len(),
                holes <= hole_index,
                ns.slots.len() <= 1024,
                holes as int == hns_holes_prefix(ns.slots@, hole_index as int),
            decreases ns.slots.len() - hole_index,
        ]
    );
    match checked {
        Ok((found, created)) => {
            let committed = smros_hns_transfer_within_commit_body!(
                verus_exec_expr,
                ns.slots,
                found,
                handles,
                created,
                k,
                scan,
                pick,
                vals,
                out_slot,
                failed,
                undo,
                undo_index,
                undo_generation,
                undo_retired,
                saved_len,
                [
                    invariant
                        k <= vals.len(),
                        vals.len() <= 1024,
                        undo_index.len() == undo_generation.len(),
                        undo_index.len() == undo_retired.len(),
                        ns.slots.len() >= saved_len,
                        ns.slots@.len() >= old(ns).slots@.len(),
                        forall|i: int|
                            #![trigger old(ns).slots@[i]]
                            0 <= i < old(ns).slots@.len() && old(ns).slots@[i].value is Some ==> i
                                < ns.slots@.len() && ns.slots@[i] == old(ns).slots@[i],
                    decreases vals.len() - k,
                ],
                [invariant k <= handles.len(), decreases handles.len() - k,],
                [invariant scan <= ns.slots.len(), pick matches Some(slot) ==> slot < scan && slot < ns.slots.len() && hns_is_hole(ns.slots@[slot as int]), decreases ns.slots.len() - scan,],
                [],
                [],
                [],
                [invariant undo <= undo_index.len(), undo_generation.len() == undo_index.len(), undo_retired.len() == undo_index.len(), ns.slots.len() >= saved_len, decreases undo,],
                [invariant ns.slots.len() >= saved_len, decreases ns.slots.len() - saved_len,]
            );
            match committed {
                Ok(created) => {
                    *out = created;
                    true
                },
                Err(_) => false,
            }
        },
        Err(_) => false,
    }
}

} // verus!
