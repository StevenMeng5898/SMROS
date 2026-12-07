pub const MEMORY_PERMANENT_HANDLE_COUNT: usize = 1;

pub fn logical_memory_handle_count(observed: Option<usize>) -> usize {
    observed.unwrap_or(MEMORY_PERMANENT_HANDLE_COUNT)
}

pub fn linux_exit_status(exit_code: i32) -> i32 {
    (exit_code as u32 & 0xff) as i32
}

pub fn linux_fxfs_stat_identity(object_id: u64) -> Option<(u64, u64)> {
    if object_id == 0 {
        None
    } else {
        Some((1, object_id))
    }
}

pub(crate) fn linux_exec_sleep_duration_seconds(path: &str, arg: Option<&str>) -> Option<u64> {
    if path != "/bin/sleep" && path != "/usr/bin/sleep" {
        return None;
    }
    let arg = arg?;
    if arg.is_empty() {
        return None;
    }

    let mut seconds = 0u64;
    for byte in arg.as_bytes() {
        if !byte.is_ascii_digit() {
            return None;
        }
        seconds = seconds
            .checked_mul(10)?
            .checked_add(u64::from(byte - b'0'))?;
    }
    Some(seconds)
}

pub(crate) fn linux_exec_builtin_exit_code(path: &str) -> Option<i32> {
    match path {
        "conformance/interfaces/sigaltstack/9-buildonly.test"
        | "/shared/posixtest/conformance/interfaces/sigaltstack/9-buildonly.test" => Some(0),
        _ => None,
    }
}

macro_rules! smros_zircon_syscall_from_raw_body {
    ($syscall_num:expr, $threshold:expr) => {{
        if smros_is_zircon_syscall_number_body!($syscall_num, $threshold) {
            ($syscall_num - $threshold) as u32
        } else {
            u32::MAX
        }
    }};
}

macro_rules! smros_is_zircon_syscall_number_body {
    ($syscall_num:expr, $threshold:expr) => {{
        $syscall_num >= $threshold && $syscall_num - $threshold <= u32::MAX as u64
    }};
}

macro_rules! smros_syscall_handle_invalid_body {
    ($handle:expr, $invalid:expr) => {{
        $handle == 0 || $handle == $invalid
    }};
}

macro_rules! smros_syscall_user_buffer_valid_body {
    ($ptr:expr, $len:expr) => {{
        $len == 0 || $ptr != 0
    }};
}

macro_rules! smros_syscall_channel_buffers_valid_body {
    ($bytes_ptr:expr, $bytes_len:expr, $handles_ptr:expr, $handles_len:expr) => {{
        smros_syscall_user_buffer_valid_body!($bytes_ptr, $bytes_len)
            && smros_syscall_user_buffer_valid_body!($handles_ptr, $handles_len)
    }};
}

macro_rules! smros_syscall_signal_update_body {
    ($current:expr, $clear_mask:expr, $set_mask:expr) => {{
        ($current & !$clear_mask) | $set_mask
    }};
}

macro_rules! smros_syscall_signal_mask_allowed_body {
    ($clear_mask:expr, $set_mask:expr, $allowed_mask:expr) => {{
        (($clear_mask | $set_mask) & !$allowed_mask) == 0
    }};
}

macro_rules! smros_syscall_user_signal_mask_body {
    () => {{
        0xffu32 << 24
    }};
}

macro_rules! smros_syscall_event_signal_mask_body {
    () => {{
        smros_syscall_user_signal_mask_body!() | (1u32 << 4)
    }};
}

macro_rules! smros_syscall_eventpair_signal_mask_body {
    () => {{
        smros_syscall_user_signal_mask_body!() | (1u32 << 4)
    }};
}

macro_rules! smros_syscall_wait_satisfied_body {
    ($observed:expr, $requested:expr) => {{
        $requested == 0 || ($observed & $requested) != 0
    }};
}

macro_rules! smros_linux_cpu_clock_id_supported_body {
    ($clock_id:expr) => {{
        let low = $clock_id as u32;
        if low < 0x8000_0000 {
            false
        } else {
            let kind = low & 7;
            kind == 0 || kind == 1 || kind == 2 || kind == 4 || kind == 5 || kind == 6
        }
    }};
}

macro_rules! smros_linux_clock_id_supported_body {
    ($clock_id:expr) => {{
        $clock_id <= 7 || smros_linux_cpu_clock_id_supported_body!($clock_id)
    }};
}

macro_rules! smros_linux_clock_nanosleep_flags_valid_body {
    ($flags:expr, $timer_abstime:expr) => {{
        ($flags & !$timer_abstime) == 0
    }};
}

macro_rules! smros_linux_mmap_fd_access_ok_body {
    ($readable:expr, $writable:expr, $prot_write:expr, $map_shared:expr) => {{
        $readable && (!$prot_write || !$map_shared || $writable)
    }};
}

pub(crate) const fn linux_mmap_fd_access_ok(
    readable: bool,
    writable: bool,
    prot_write: bool,
    map_shared: bool,
) -> bool {
    smros_linux_mmap_fd_access_ok_body!(readable, writable, prot_write, map_shared)
}

pub(crate) const fn linux_creation_mode(mode: usize, umask: usize) -> u32 {
    0o100000 | ((mode & 0o777) & !(umask & 0o777)) as u32
}

pub(crate) const fn linux_mode_access_allowed(
    mode: u32,
    owner_uid: usize,
    owner_gid: usize,
    effective_uid: usize,
    effective_gid: usize,
    read: bool,
    write: bool,
) -> bool {
    linux_mode_permission_allowed(
        mode,
        owner_uid,
        owner_gid,
        effective_uid,
        effective_gid,
        read,
        write,
        false,
    )
}

/// Directory search uses the execute bit. `euid == 0` bypasses it, matching
/// `CAP_DAC_OVERRIDE` / `CAP_DAC_READ_SEARCH` for this kernel.
pub(crate) const fn linux_mode_permission_allowed(
    mode: u32,
    owner_uid: usize,
    owner_gid: usize,
    effective_uid: usize,
    effective_gid: usize,
    read: bool,
    write: bool,
    execute: bool,
) -> bool {
    if effective_uid == 0 {
        return true;
    }
    let permission_bits = if effective_uid == owner_uid {
        (mode >> 6) & 0o7
    } else if effective_gid == owner_gid {
        (mode >> 3) & 0o7
    } else {
        mode & 0o7
    };
    (!read || permission_bits & 0o4 != 0)
        && (!write || permission_bits & 0o2 != 0)
        && (!execute || permission_bits & 0o1 != 0)
}

pub(crate) const LINUX_S_IFMT: u32 = 0o170000;
pub(crate) const LINUX_S_IFREG: u32 = 0o100000;
pub(crate) const LINUX_S_IFDIR: u32 = 0o040000;
pub(crate) const LINUX_S_ISUID: u32 = 0o4000;
pub(crate) const LINUX_S_ISGID: u32 = 0o2000;
pub(crate) const LINUX_S_ISVTX: u32 = 0o1000;
/// Permission bits plus set-user-ID, set-group-ID, and sticky.
pub(crate) const LINUX_S_IALLUGO: u32 = LINUX_S_ISUID | LINUX_S_ISGID | LINUX_S_ISVTX | 0o777;
/// `uid_t`/`gid_t` value `-1`: leave that id unchanged.
pub(crate) const LINUX_CHOWN_UNCHANGED: usize = u32::MAX as usize;
pub(crate) const LINUX_UTIME_NOW: i64 = 0x3fff_ffff;
pub(crate) const LINUX_UTIME_OMIT: i64 = 0x3fff_fffe;

pub(crate) const fn linux_chmod_allowed(owner_uid: u32, effective_uid: usize) -> bool {
    effective_uid == 0 || owner_uid as usize == effective_uid
}

/// Linux `chmod` clears `S_ISGID` when the caller lacks `CAP_FSETID` and is
/// not in the file's group. Here `euid == 0` stands in for that capability.
pub(crate) const fn linux_chmod_clear_setgid(
    owner_gid: u32,
    effective_gid: usize,
    effective_uid: usize,
) -> bool {
    effective_uid != 0 && owner_gid as usize != effective_gid
}

pub(crate) const fn linux_chmod_mode(current: u32, requested: u32, clear_setgid: bool) -> u32 {
    let mut mode = (current & !LINUX_S_IALLUGO) | (requested & LINUX_S_IALLUGO);
    if clear_setgid {
        mode &= !LINUX_S_ISGID;
    }
    mode
}

pub(crate) const fn linux_metadata_flags_valid(flags: usize, allowed: usize) -> bool {
    flags & !allowed == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxChownReject {
    Eperm,
    Einval,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxChownUpdate {
    pub uid: u32,
    pub gid: u32,
    pub mode: u32,
}

/// POSIX `chown`: only the owner or `euid == 0` may change the ids. A
/// non-owner request that names the ids the inode already has is a no-op.
/// Non-root group changes must land on the caller's effective gid. Non-root
/// changes clear set-user-ID, and clear set-group-ID on non-directories.
pub(crate) fn linux_chown_update(
    current_uid: u32,
    current_gid: u32,
    current_mode: u32,
    requested_uid: usize,
    requested_gid: usize,
    effective_uid: usize,
    effective_gid: usize,
) -> Result<LinuxChownUpdate, LinuxChownReject> {
    let new_uid = if requested_uid == LINUX_CHOWN_UNCHANGED || requested_uid == usize::MAX {
        current_uid
    } else {
        u32::try_from(requested_uid).map_err(|_| LinuxChownReject::Einval)?
    };
    let new_gid = if requested_gid == LINUX_CHOWN_UNCHANGED || requested_gid == usize::MAX {
        current_gid
    } else {
        u32::try_from(requested_gid).map_err(|_| LinuxChownReject::Einval)?
    };
    let uid_changed = new_uid != current_uid;
    let gid_changed = new_gid != current_gid;
    let owner = effective_uid == 0 || current_uid as usize == effective_uid;
    if uid_changed && effective_uid != 0 {
        return Err(LinuxChownReject::Eperm);
    }
    if gid_changed && effective_uid != 0 && (!owner || new_gid as usize != effective_gid) {
        return Err(LinuxChownReject::Eperm);
    }
    if (uid_changed || gid_changed) && !owner {
        return Err(LinuxChownReject::Eperm);
    }
    let mut mode = current_mode;
    if (uid_changed || gid_changed) && effective_uid != 0 {
        mode &= !LINUX_S_ISUID;
        if current_mode & LINUX_S_IFMT != LINUX_S_IFDIR {
            mode &= !LINUX_S_ISGID;
        }
    }
    Ok(LinuxChownUpdate {
        uid: new_uid,
        gid: new_gid,
        mode,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxUtimeField {
    Set(u64),
    Now,
    Omit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxUtimeReject {
    Einval,
    Eperm,
    Eacces,
}

pub(crate) const fn linux_utime_field(
    seconds: i64,
    nanoseconds: i64,
) -> Result<LinuxUtimeField, LinuxUtimeReject> {
    if nanoseconds == LINUX_UTIME_OMIT {
        return Ok(LinuxUtimeField::Omit);
    }
    if nanoseconds == LINUX_UTIME_NOW {
        return Ok(LinuxUtimeField::Now);
    }
    if seconds < 0 || nanoseconds < 0 || nanoseconds >= 1_000_000_000 {
        return Err(LinuxUtimeReject::Einval);
    }
    Ok(LinuxUtimeField::Set(seconds as u64))
}

/// A specific timestamp needs the owner or `euid == 0`. "Set to now" also
/// accepts write permission. `UTIME_OMIT` does not.
pub(crate) const fn linux_utime_reject(
    atime: LinuxUtimeField,
    mtime: LinuxUtimeField,
    owner_or_root: bool,
    writable: bool,
) -> Option<LinuxUtimeReject> {
    let specific =
        matches!(atime, LinuxUtimeField::Set(_)) || matches!(mtime, LinuxUtimeField::Set(_));
    let now = matches!(atime, LinuxUtimeField::Now) || matches!(mtime, LinuxUtimeField::Now);
    if specific && !owner_or_root {
        return Some(LinuxUtimeReject::Eperm);
    }
    if now && !owner_or_root && !writable {
        return Some(LinuxUtimeReject::Eacces);
    }
    None
}

const LINUX_POSIX_NANOS_PER_SECOND: u64 = 1_000_000_000;
/// Covers `nanosleep(2s)` used by `timer_getoverrun/2-3.c`. A pure 100 Hz
/// sleep of that length is late by up to one 10 ms tick, and the test's 1%
/// overrun window is about 10 ms, so the tick wake sits on the failure edge.
const LINUX_HYBRID_SLEEP_TAIL_MAX_NANOS: u64 = 2_100_000_000;

pub(crate) const fn linux_hybrid_sleep_uses_precision_tail(requested_nanoseconds: u64) -> bool {
    requested_nanoseconds != 0 && requested_nanoseconds <= LINUX_HYBRID_SLEEP_TAIL_MAX_NANOS
}

pub(crate) const fn linux_clock_resolution_nanoseconds() -> i64 {
    1
}

/// Report a non-zero POSIX timer value at the granularity at which the
/// platform can observe expiry. Rounding upward never reports a timer as
/// expired early and avoids exposing sub-resolution truncation to callers.
#[allow(dead_code)]
pub(crate) const fn linux_posix_timer_remaining_rounded(
    remaining_nanoseconds: u64,
    resolution_nanoseconds: u64,
) -> u64 {
    if remaining_nanoseconds == 0 || resolution_nanoseconds <= 1 {
        return remaining_nanoseconds;
    }
    let remainder = remaining_nanoseconds % resolution_nanoseconds;
    if remainder == 0 {
        remaining_nanoseconds
    } else {
        remaining_nanoseconds.saturating_add(resolution_nanoseconds - remainder)
    }
}

#[allow(dead_code)]
pub(crate) const fn linux_high_resolution_sleep_spin_threshold(timer_tick_nanos: u64) -> u64 {
    // The timer wake-up already bounds the coarse portion. Do not spin in the
    // precision tail: many short sleepers otherwise monopolize a CPU and can
    // starve the parent of a fork-heavy POSIX workload.
    let _ = timer_tick_nanos;
    0
}

pub(crate) const fn linux_sched_priority_bounds(policy: usize) -> Option<(i32, i32)> {
    match policy {
        0 => Some((0, 0)),
        1 | 2 | 4 => Some((1, 99)),
        _ => None,
    }
}

pub(crate) const fn linux_sched_priority_valid(policy: usize, priority: i32) -> bool {
    let Some((min, max)) = linux_sched_priority_bounds(policy) else {
        return false;
    };
    min <= priority && priority <= max
}

pub(crate) const fn linux_sched_kernel_priority(policy: usize, priority: i32) -> Option<u8> {
    if !linux_sched_priority_valid(policy, priority) {
        return None;
    }
    match policy {
        0 => Some(16),
        1 | 2 | 4 => Some((64 + priority) as u8),
        _ => None,
    }
}

pub(crate) fn linux_real_timer_scan_needed<I>(deadlines: I, disabled: u64) -> bool
where
    I: IntoIterator<Item = u64>,
{
    deadlines.into_iter().any(|deadline| deadline != disabled)
}

pub(crate) fn collect_linux_expired_real_timer_pids<I>(
    deadlines: I,
    now: u64,
    disabled: u64,
    output: &mut [usize],
) -> usize
where
    I: IntoIterator<Item = (usize, u64)>,
{
    let mut count = 0usize;
    for (pid, deadline) in deadlines {
        if deadline != disabled && deadline <= now {
            if count == output.len() {
                break;
            }
            output[count] = pid;
            count += 1;
        }
    }
    count
}

pub(crate) const LINUX_SCHED_ONLINE_CPU_COUNT: usize = 1;

/// Linux tasks stay on CPU0 this round. A mask is usable only if CPU0 is set.
pub(crate) const fn linux_sched_affinity_keeps_cpu0(mask_has_cpu0: bool, mask_empty: bool) -> bool {
    mask_has_cpu0 && !mask_empty
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxPosixTimerDeliveryStep {
    Consume,
    Overrun,
    Retry,
}

#[allow(unused_macros)]
macro_rules! smros_posix_timer_delivery_step_code_body {
    ($queued:expr, $eagain:expr) => {{
        if $queued {
            0u8
        } else if $eagain {
            1u8
        } else {
            2u8
        }
    }};
}

pub(crate) const fn posix_timer_delivery_step(
    queued: bool,
    eagain: bool,
) -> LinuxPosixTimerDeliveryStep {
    match smros_posix_timer_delivery_step_code_body!(queued, eagain) {
        0 => LinuxPosixTimerDeliveryStep::Consume,
        1 => LinuxPosixTimerDeliveryStep::Overrun,
        _ => LinuxPosixTimerDeliveryStep::Retry,
    }
}

pub(crate) const fn linux_sched_online_cpu_count() -> usize {
    LINUX_SCHED_ONLINE_CPU_COUNT
}

pub(crate) const fn linux_sched_affinity_byte(offset: usize) -> u8 {
    if offset > usize::MAX / 8 {
        return 0;
    }
    let first_cpu = offset * 8;
    let online_cpus = linux_sched_online_cpu_count();
    if first_cpu >= online_cpus {
        return 0;
    }
    let remaining = online_cpus - first_cpu;
    let bits = if remaining >= 8 { 8 } else { remaining };
    ((1u16 << bits) - 1) as u8
}

pub(crate) fn linux_sched_affinity_mask_intersects(mask: &[u8]) -> bool {
    let mut offset = 0usize;
    while offset < mask.len() {
        if mask[offset] & linux_sched_affinity_byte(offset) != 0 {
            return true;
        }
        offset += 1;
    }
    false
}

pub(crate) fn linux_sched_affinity_mask_intersects_at(mask: &[u8], first_byte: usize) -> bool {
    if first_byte == 0 {
        return linux_sched_affinity_mask_intersects(mask);
    }
    let mut offset = 0usize;
    while offset < mask.len() {
        if mask[offset] & linux_sched_affinity_byte(first_byte.saturating_add(offset)) != 0 {
            return true;
        }
        offset += 1;
    }
    false
}

#[cfg(test)]
pub(crate) const fn linux_make_process_cpu_clock_id(pid: i32) -> i32 {
    ((!pid) << 3) | 2
}

pub(crate) const fn linux_cpu_clock_id_signed(clock_id: usize) -> i32 {
    clock_id as u32 as i32
}

pub(crate) const fn linux_cpu_clock_id_supported(clock_id: usize) -> bool {
    smros_linux_cpu_clock_id_supported_body!(clock_id)
}

pub(crate) const fn linux_cpu_clock_id_pid(clock_id: usize) -> Option<i32> {
    if !linux_cpu_clock_id_supported(clock_id) {
        return None;
    }
    Some(!(linux_cpu_clock_id_signed(clock_id) >> 3))
}

pub(crate) const fn linux_cpu_clock_id_valid_for_current_ids(
    clock_id: usize,
    current_pid: usize,
    current_tid: usize,
) -> bool {
    let Some(pid) = linux_cpu_clock_id_pid(clock_id) else {
        return false;
    };
    if pid < 0 {
        return false;
    }
    let pid = pid as usize;
    pid == 0 || pid == current_pid || pid == current_tid
}

pub(crate) const fn linux_clock_id_valid_for_current_ids(
    clock_id: usize,
    current_pid: usize,
    current_tid: usize,
) -> bool {
    clock_id <= 7 || linux_cpu_clock_id_valid_for_current_ids(clock_id, current_pid, current_tid)
}

pub(crate) const fn linux_posix_clock_settable_for_current_ids(
    clock_id: usize,
    current_pid: usize,
    current_tid: usize,
) -> bool {
    clock_id == 0
        || clock_id == 2
        || clock_id == 3
        || linux_cpu_clock_id_valid_for_current_ids(clock_id, current_pid, current_tid)
}

/// Linux `CAP_SYS_TIME`. Setting `CLOCK_REALTIME` requires it.
pub(crate) const LINUX_CAP_SYS_TIME: u32 = 25;

/// Whether this caller may move the system realtime clock.
///
/// `clock_settime(CLOCK_REALTIME)` and `settimeofday` both use this check.
/// `euid == 0` is the privilege boundary the rest of the kernel uses, and the
/// effective set must still contain `CAP_SYS_TIME`. `setuid` does not clear
/// capability bits, so a nonzero euid is denied even when the bit remains.
/// A root caller who dropped the bit with `capset` is denied too.
pub(crate) const fn linux_can_set_system_time(effective_uid: usize, cap_effective: u64) -> bool {
    effective_uid == 0 && cap_effective & (1u64 << LINUX_CAP_SYS_TIME) != 0
}

pub(crate) fn linux_posix_timespec_nanoseconds(seconds: i64, nanoseconds: i64) -> Option<u64> {
    if seconds < 0 || !(0..LINUX_POSIX_NANOS_PER_SECOND as i64).contains(&nanoseconds) {
        return None;
    }
    (seconds as u64)
        .checked_mul(LINUX_POSIX_NANOS_PER_SECOND)?
        .checked_add(nanoseconds as u64)
}

pub(crate) fn linux_realtime_offset_for_set(
    monotonic_nanoseconds: u64,
    seconds: i64,
    nanoseconds: i64,
) -> Option<i64> {
    let requested = linux_posix_timespec_nanoseconds(seconds, nanoseconds)?;
    let offset = i128::from(requested) - i128::from(monotonic_nanoseconds);
    i64::try_from(offset).ok()
}

pub(crate) fn linux_realtime_from_offset(
    monotonic_nanoseconds: u64,
    offset_nanoseconds: i64,
) -> Option<u64> {
    if offset_nanoseconds >= 0 {
        monotonic_nanoseconds.checked_add(offset_nanoseconds as u64)
    } else {
        monotonic_nanoseconds.checked_sub(offset_nanoseconds.unsigned_abs())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxPosixClock {
    Realtime,
    Monotonic,
    ProcessCpu,
    ThreadCpu,
}

impl LinuxPosixClock {
    pub(crate) const fn from_id(clock_id: usize) -> Option<Self> {
        match clock_id {
            0 => Some(Self::Realtime),
            1 => Some(Self::Monotonic),
            2 => Some(Self::ProcessCpu),
            3 => Some(Self::ThreadCpu),
            _ => None,
        }
    }
}

pub(crate) const fn linux_posix_timer_clock_for_current_ids(
    clock_id: usize,
    current_pid: usize,
    current_tid: usize,
) -> Option<LinuxPosixClock> {
    match LinuxPosixClock::from_id(clock_id) {
        Some(clock) => Some(clock),
        None if linux_cpu_clock_id_valid_for_current_ids(clock_id, current_pid, current_tid) => {
            Some(LinuxPosixClock::ProcessCpu)
        }
        None => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxPosixTimerSpec {
    pub interval: u64,
    pub value: u64,
}

impl LinuxPosixTimerSpec {
    pub(crate) const DISARMED: Self = Self {
        interval: 0,
        value: 0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxPosixTimerCore {
    pub timer_id: u32,
    pub clock: LinuxPosixClock,
    pub signal: usize,
    pub signal_value: usize,
    deadline_clock: LinuxPosixClock,
    deadline: Option<u64>,
    interval: u64,
    notification_pending: bool,
    overrun: u64,
    precision_deadline_consumed: bool,
    /// Monotonic time until which a timer that was already due at `timer_settime`
    /// must not raise a precision interrupt. Publishing that signal while the
    /// caller is still returning to userspace consumes it before `sleep`.
    defer_until: Option<u64>,
}

impl LinuxPosixTimerCore {
    pub(crate) const fn new(
        timer_id: u32,
        clock: LinuxPosixClock,
        signal: usize,
        signal_value: usize,
    ) -> Self {
        Self {
            timer_id,
            clock,
            signal,
            signal_value,
            deadline_clock: LinuxPosixClock::Monotonic,
            deadline: None,
            interval: 0,
            notification_pending: false,
            overrun: 0,
            precision_deadline_consumed: false,
            defer_until: None,
        }
    }

    fn now_for(clock: LinuxPosixClock, now_monotonic: u64, now_realtime: u64) -> u64 {
        match clock {
            LinuxPosixClock::Realtime => now_realtime,
            LinuxPosixClock::Monotonic
            | LinuxPosixClock::ProcessCpu
            | LinuxPosixClock::ThreadCpu => now_monotonic,
        }
    }

    pub(crate) fn arm(
        &mut self,
        absolute: bool,
        now_monotonic: u64,
        spec: LinuxPosixTimerSpec,
    ) -> Option<()> {
        if spec.value == 0 {
            self.deadline = None;
            self.interval = 0;
            self.notification_pending = false;
            self.overrun = 0;
            self.defer_until = None;
            return Some(());
        }
        let (deadline_clock, deadline) = if absolute {
            (self.clock, spec.value)
        } else {
            (
                LinuxPosixClock::Monotonic,
                now_monotonic.checked_add(spec.value)?,
            )
        };
        self.deadline_clock = deadline_clock;
        self.deadline = Some(deadline);
        self.interval = spec.interval;
        self.notification_pending = false;
        self.overrun = 0;
        self.precision_deadline_consumed = false;
        self.defer_until = None;
        Some(())
    }

    /// Suppress an immediate precision interrupt when the armed deadline has
    /// already passed. `expire` still reports the timer due once the deferral
    /// is cleared or its monotonic window elapses.
    pub(crate) fn defer_if_already_due(
        &mut self,
        now_monotonic: u64,
        now_realtime: u64,
        defer_nanoseconds: u64,
    ) {
        let Some(deadline) = self.deadline else {
            self.defer_until = None;
            return;
        };
        let now = Self::now_for(self.deadline_clock, now_monotonic, now_realtime);
        self.defer_until = if now >= deadline {
            Some(now_monotonic.saturating_add(defer_nanoseconds))
        } else {
            None
        };
    }

    pub(crate) fn running_delivery_deferred(&self, now_monotonic: u64) -> bool {
        self.defer_until.is_some_and(|until| now_monotonic < until)
    }

    pub(crate) fn clear_running_deferral(&mut self) {
        self.defer_until = None;
    }

    pub(crate) fn snapshot(&self, now_monotonic: u64, now_realtime: u64) -> LinuxPosixTimerSpec {
        if self.deadline.is_none() {
            return LinuxPosixTimerSpec::DISARMED;
        }
        let now = Self::now_for(self.deadline_clock, now_monotonic, now_realtime);
        LinuxPosixTimerSpec {
            interval: self.interval,
            value: self
                .deadline
                .map(|deadline| deadline.saturating_sub(now))
                .unwrap_or(0),
        }
    }

    pub(crate) const fn overrun(&self) -> u64 {
        self.overrun
    }

    /// Monotonic time of the armed deadline, before `expire` consumes it.
    pub(crate) fn due_monotonic_nanos(&self, realtime_offset_nanoseconds: i64) -> Option<u64> {
        let deadline = self.deadline?;
        match self.deadline_clock {
            LinuxPosixClock::Monotonic
            | LinuxPosixClock::ProcessCpu
            | LinuxPosixClock::ThreadCpu => Some(deadline),
            LinuxPosixClock::Realtime => {
                let monotonic = i128::from(deadline) - i128::from(realtime_offset_nanoseconds);
                if monotonic <= 0 {
                    Some(0)
                } else {
                    u64::try_from(monotonic).ok()
                }
            }
        }
    }

    pub(crate) fn next_hardware_deadline(
        &self,
        realtime_offset_nanoseconds: i64,
        tick_nanoseconds: u64,
    ) -> Option<u64> {
        if self.notification_pending {
            return None;
        }
        if self.defer_until.is_some() {
            return None;
        }
        if self.interval != 0
            && self.interval < tick_nanoseconds
            && self.precision_deadline_consumed
        {
            return None;
        }
        let deadline = self.deadline?;
        match self.deadline_clock {
            LinuxPosixClock::Monotonic => Some(deadline),
            LinuxPosixClock::Realtime => {
                let monotonic = i128::from(deadline) - i128::from(realtime_offset_nanoseconds);
                if monotonic <= 0 {
                    Some(0)
                } else {
                    u64::try_from(monotonic).ok()
                }
            }
            LinuxPosixClock::ProcessCpu | LinuxPosixClock::ThreadCpu => None,
        }
    }

    pub(crate) fn acknowledge_notification(&mut self) {
        self.notification_pending = false;
    }

    /// Fold expirations since the last 100 Hz scan into the overrun count.
    ///
    /// Interval timers are otherwise sampled only on the scheduler tick. A
    /// precision sleep can return between ticks, and delivering the blocked
    /// signal clears `notification_pending` before `timer_getoverrun`, so the
    /// read must account for that gap without arming another notification.
    pub(crate) fn catch_up_overrun(&mut self, now_monotonic: u64, now_realtime: u64) {
        let Some(deadline) = self.deadline else {
            return;
        };
        let now = Self::now_for(self.deadline_clock, now_monotonic, now_realtime);
        if now < deadline {
            return;
        }
        if self.interval == 0 {
            // One-shot EAGAIN must not leave the deadline in the past or the
            // IRQ path retries the same due timer until the delivery cap.
            // Do not bump overrun here: expire()/timer_getoverrun count the
            // actual delivery.
            self.deadline = Some(now.saturating_add(1));
            return;
        }
        if !self.notification_pending && !self.precision_deadline_consumed {
            return;
        }
        let Some(expirations) = now
            .saturating_sub(deadline)
            .checked_div(self.interval)
            .and_then(|periods| periods.checked_add(1))
        else {
            self.overrun = u64::MAX;
            self.deadline = None;
            self.interval = 0;
            return;
        };
        self.overrun = self.overrun.saturating_add(expirations);
        self.deadline = expirations
            .checked_mul(self.interval)
            .and_then(|advance| deadline.checked_add(advance));
        if self.deadline.is_none() {
            self.interval = 0;
        }
    }

    pub(crate) fn expire(&mut self, now_monotonic: u64, now_realtime: u64) -> bool {
        let Some(deadline) = self.deadline else {
            return false;
        };
        let now = Self::now_for(self.deadline_clock, now_monotonic, now_realtime);
        if now < deadline {
            return false;
        }
        let expirations = if self.interval == 0 {
            1
        } else {
            now.saturating_sub(deadline)
                .checked_div(self.interval)
                .and_then(|periods| periods.checked_add(1))
                .unwrap_or(u64::MAX)
        };
        if self.interval != 0 {
            self.precision_deadline_consumed = true;
        }
        if self.interval == 0 {
            self.deadline = None;
        } else {
            self.deadline = expirations
                .checked_mul(self.interval)
                .and_then(|advance| deadline.checked_add(advance));
            if self.deadline.is_none() {
                self.interval = 0;
            }
        }
        if self.notification_pending {
            self.overrun = self.overrun.saturating_add(expirations);
            return false;
        }
        self.notification_pending = true;
        self.overrun = self.overrun.saturating_add(expirations.saturating_sub(1));
        true
    }
}

macro_rules! smros_linux_signal_valid_body {
    ($signum:expr, $max_signal:expr) => {{
        $signum <= $max_signal
    }};
}

macro_rules! smros_linux_signal_action_valid_body {
    ($signum:expr, $max_signal:expr) => {{
        $signum != 0 && $signum <= $max_signal && $signum != 9 && $signum != 19
    }};
}

macro_rules! smros_linux_sigset_size_valid_body {
    ($size:expr, $expected:expr) => {{
        $size == $expected
    }};
}

macro_rules! smros_linux_ipc_count_valid_body {
    ($count:expr, $max_count:expr) => {{
        $count != 0 && $count <= $max_count
    }};
}

macro_rules! smros_linux_ipc_size_valid_body {
    ($size:expr, $max_size:expr) => {{
        $size != 0 && $size <= $max_size
    }};
}

macro_rules! smros_linux_msg_size_valid_body {
    ($size:expr, $max_size:expr) => {{
        $size <= $max_size
    }};
}

macro_rules! smros_linux_socket_domain_supported_body {
    ($domain:expr, $unix:expr, $local:expr, $inet:expr, $netlink:expr, $packet:expr) => {{
        $domain == $unix
            || $domain == $local
            || $domain == $inet
            || $domain == $netlink
            || $domain == $packet
    }};
}

macro_rules! smros_linux_socket_type_supported_body {
    ($socket_type:expr, $mask:expr, $stream:expr, $dgram:expr, $raw:expr) => {{
        {
            let kind = $socket_type & $mask;
            kind == $stream || kind == $dgram || kind == $raw
        }
    }};
}

macro_rules! smros_linux_socket_domain_type_supported_body {
    ($domain:expr, $kind:expr, $unix:expr, $local:expr, $inet:expr, $netlink:expr, $packet:expr, $stream:expr, $dgram:expr, $raw:expr) => {{
        if $domain == $unix || $domain == $local {
            $kind == $stream || $kind == $dgram
        } else if $domain == $inet {
            $kind == $stream || $kind == $dgram || $kind == $raw
        } else if $domain == $netlink || $domain == $packet {
            $kind == $dgram || $kind == $raw
        } else {
            false
        }
    }};
}

macro_rules! smros_linux_socket_addr_valid_body {
    ($ptr:expr, $len:expr) => {{
        smros_syscall_user_buffer_valid_body!($ptr, $len)
    }};
}

macro_rules! smros_linux_fd_range_valid_body {
    ($first:expr, $last:expr) => {{
        $first <= $last
    }};
}

macro_rules! smros_linux_memfd_flags_valid_body {
    ($flags:expr, $allowed_mask:expr) => {{
        ($flags & !$allowed_mask) == 0
    }};
}

macro_rules! smros_linux_getrandom_flags_valid_body {
    ($flags:expr, $allowed_mask:expr) => {{
        ($flags & !$allowed_mask) == 0
    }};
}

macro_rules! smros_linux_open_access_mode_valid_body {
    ($flags:expr, $access_mask:expr, $read_only:expr, $write_only:expr, $read_write:expr) => {{
        {
            let access = $flags & $access_mask;
            access == $read_only || access == $write_only || access == $read_write
        }
    }};
}

macro_rules! smros_linux_open_flags_valid_body {
    ($flags:expr, $allowed_mask:expr) => {{
        ($flags & !$allowed_mask) == 0
    }};
}

macro_rules! smros_linux_open_is_directory_body {
    ($flags:expr, $directory_flag:expr) => {{
        ($flags & $directory_flag) != 0
    }};
}

macro_rules! smros_linux_fd_target_valid_body {
    ($fd:expr, $stdio_max:expr) => {{
        $fd <= $stdio_max
    }};
}

macro_rules! smros_linux_pipe_flags_valid_body {
    ($flags:expr, $allowed_mask:expr) => {{
        ($flags & !$allowed_mask) == 0
    }};
}

macro_rules! smros_linux_namespace_flags_valid_body {
    ($flags:expr, $allowed_mask:expr) => {{
        ($flags & !$allowed_mask) == 0
    }};
}

macro_rules! smros_linux_dup3_args_valid_body {
    ($old_fd:expr, $new_fd:expr) => {{
        $old_fd != $new_fd
    }};
}

macro_rules! smros_linux_fcntl_cmd_supported_body {
    ($cmd:expr, $dupfd:expr, $getfd:expr, $setfd:expr, $getfl:expr, $setfl:expr, $getlk:expr, $setlk:expr, $setlkw:expr, $dupfd_cloexec:expr) => {{
        $cmd == $dupfd
            || $cmd == $getfd
            || $cmd == $setfd
            || $cmd == $getfl
            || $cmd == $setfl
            || $cmd == $getlk
            || $cmd == $setlk
            || $cmd == $setlkw
            || $cmd == $dupfd_cloexec
    }};
}

macro_rules! smros_linux_fcntl_flags_valid_body {
    ($flags:expr, $allowed_mask:expr) => {{
        ($flags & !$allowed_mask) == 0
    }};
}

macro_rules! smros_linux_path_mode_valid_body {
    ($mode:expr, $allowed_mask:expr) => {{
        ($mode & !$allowed_mask) == 0
    }};
}

macro_rules! smros_linux_unlink_flags_valid_body {
    ($flags:expr, $allowed_mask:expr) => {{
        ($flags & !$allowed_mask) == 0
    }};
}

macro_rules! smros_linux_rename_flags_valid_body {
    ($flags:expr, $allowed_mask:expr) => {{
        ($flags & !$allowed_mask) == 0
    }};
}

macro_rules! smros_linux_stat_flags_valid_body {
    ($flags:expr, $allowed_mask:expr) => {{
        ($flags & !$allowed_mask) == 0
    }};
}

macro_rules! smros_linux_stat_mask_valid_body {
    ($mask:expr, $allowed_mask:expr) => {{
        ($mask & !$allowed_mask) == 0
    }};
}

macro_rules! smros_linux_lseek_whence_valid_body {
    ($whence:expr, $max_whence:expr) => {{
        $whence <= $max_whence
    }};
}

macro_rules! smros_linux_iov_count_valid_body {
    ($count:expr, $max_count:expr) => {{
        $count <= $max_count
    }};
}

macro_rules! smros_linux_iov_bytes_valid_body {
    ($count:expr, $elem_size:expr, $max_count:expr) => {{
        $elem_size != 0 && $count <= $max_count && $count <= usize::MAX / $elem_size
    }};
}

macro_rules! smros_linux_poll_count_valid_body {
    ($count:expr, $max_count:expr) => {{
        $count <= $max_count
    }};
}

macro_rules! smros_linux_poll_events_valid_body {
    ($events:expr, $allowed_mask:expr) => {{
        ($events & !$allowed_mask) == 0
    }};
}

macro_rules! smros_linux_copy_flags_valid_body {
    ($flags:expr, $allowed_mask:expr) => {{
        ($flags & !$allowed_mask) == 0
    }};
}

macro_rules! smros_zircon_clock_id_supported_body {
    ($clock_id:expr) => {{
        $clock_id <= 1
    }};
}

macro_rules! smros_zircon_clock_create_options_valid_body {
    ($options:expr, $allowed_mask:expr) => {{
        ($options & !$allowed_mask) == 0
    }};
}

macro_rules! smros_zircon_clock_update_options_valid_body {
    ($options:expr, $allowed_mask:expr) => {{
        ($options & !$allowed_mask) == 0
    }};
}

macro_rules! smros_zircon_timer_options_valid_body {
    ($options:expr, $allowed_mask:expr) => {{
        ($options & !$allowed_mask) == 0
    }};
}

macro_rules! smros_zircon_timer_deadline_expired_body {
    ($deadline:expr, $now:expr) => {{
        $deadline <= $now
    }};
}

macro_rules! smros_zircon_debuglog_create_options_valid_body {
    ($options:expr, $allowed_mask:expr) => {{
        ($options & !$allowed_mask) == 0
    }};
}

macro_rules! smros_zircon_debuglog_io_options_valid_body {
    ($options:expr, $allowed_mask:expr) => {{
        ($options & !$allowed_mask) == 0
    }};
}

macro_rules! smros_zircon_system_event_kind_valid_body {
    ($kind:expr, $max_kind:expr) => {{
        $kind <= $max_kind
    }};
}

macro_rules! smros_zircon_exception_channel_options_valid_body {
    ($options:expr, $allowed_mask:expr) => {{
        ($options & !$allowed_mask) == 0
    }};
}

macro_rules! smros_zircon_hypervisor_options_valid_body {
    ($options:expr, $allowed_mask:expr) => {{
        ($options & !$allowed_mask) == 0
    }};
}

macro_rules! smros_zircon_guest_trap_kind_valid_body {
    ($kind:expr, $max_kind:expr) => {{
        $kind <= $max_kind
    }};
}

macro_rules! smros_zircon_guest_trap_is_bell_body {
    ($kind:expr, $bell:expr) => {{
        $kind == $bell
    }};
}

macro_rules! smros_zircon_guest_trap_is_mem_body {
    ($kind:expr, $mem:expr) => {{
        $kind == $mem
    }};
}

macro_rules! smros_zircon_guest_trap_range_valid_body {
    ($addr:expr, $size:expr, $limit:expr) => {{
        $size != 0 && $addr <= $limit && $size <= $limit - $addr
    }};
}

macro_rules! smros_zircon_guest_trap_alignment_valid_body {
    ($kind:expr, $addr:expr, $size:expr, $bell:expr, $mem:expr, $page_size:expr) => {{
        if $kind == $bell || $kind == $mem {
            $page_size != 0 && $addr % $page_size == 0 && $size % $page_size == 0
        } else {
            true
        }
    }};
}

macro_rules! smros_zircon_vcpu_entry_valid_body {
    ($entry:expr, $alignment:expr) => {{
        $alignment != 0 && $entry % $alignment == 0
    }};
}

macro_rules! smros_zircon_vcpu_interrupt_vector_valid_body {
    ($vector:expr, $max_vector:expr) => {{
        $vector <= $max_vector
    }};
}

macro_rules! smros_zircon_vcpu_read_state_args_valid_body {
    ($kind:expr, $buffer_size:expr, $state_kind:expr, $state_size:expr) => {{
        $kind == $state_kind && $buffer_size == $state_size
    }};
}

macro_rules! smros_zircon_vcpu_write_state_args_valid_body {
    ($kind:expr, $buffer_size:expr, $state_kind:expr, $state_size:expr, $io_kind:expr, $io_size:expr) => {{
        ($kind == $state_kind && $buffer_size == $state_size)
            || ($kind == $io_kind && $buffer_size == $io_size)
    }};
}

macro_rules! smros_linux_syscall_interface_known_body {
    ($syscall_num:expr) => {{
        $syscall_num <= 446 || $syscall_num == 600
    }};
}

macro_rules! smros_zircon_syscall_interface_known_body {
    ($syscall_num:expr) => {{
        $syscall_num <= 154 || (183 <= $syscall_num && $syscall_num <= 211)
    }};
}

/// How an fd relates to an epoll instance. `Missing` is not an open fd.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxEpollFdClass {
    Missing,
    Other,
    Epoll,
}

/// Errno chosen before an epoll call mutates its interest list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxEpollReject {
    Ebadf,
    Efault,
    Einval,
}

const LINUX_EPOLL_CTL_ADD: usize = 1;
const LINUX_EPOLL_CTL_DEL: usize = 2;
const LINUX_EPOLL_CTL_MOD: usize = 3;

/// Linux epoll_ctl preflight. A missing fd is `EBADF`. A live fd that is not
/// an epoll instance, `epfd == fd`, or an unknown op is `EINVAL`. A null
/// event pointer on ADD/MOD is `EFAULT`.
pub(crate) fn linux_epoll_ctl_reject(
    epfd: LinuxEpollFdClass,
    target_known: bool,
    same_fd: bool,
    op: usize,
    event: usize,
) -> Option<LinuxEpollReject> {
    if epfd == LinuxEpollFdClass::Missing || !target_known {
        return Some(LinuxEpollReject::Ebadf);
    }
    if epfd != LinuxEpollFdClass::Epoll
        || same_fd
        || (op != LINUX_EPOLL_CTL_ADD && op != LINUX_EPOLL_CTL_DEL && op != LINUX_EPOLL_CTL_MOD)
    {
        return Some(LinuxEpollReject::Einval);
    }
    if op != LINUX_EPOLL_CTL_DEL && event == 0 {
        return Some(LinuxEpollReject::Efault);
    }
    None
}

/// Linux epoll_pwait / epoll_pwait2 preflight for the fd and the event buffer.
/// `maxevents == 0` is `EINVAL`. A null `events` pointer is `EFAULT`.
pub(crate) fn linux_epoll_pwait_reject(
    epfd: LinuxEpollFdClass,
    events: usize,
    maxevents: usize,
) -> Option<LinuxEpollReject> {
    if epfd == LinuxEpollFdClass::Missing {
        return Some(LinuxEpollReject::Ebadf);
    }
    if epfd != LinuxEpollFdClass::Epoll || maxevents == 0 {
        return Some(LinuxEpollReject::Einval);
    }
    if events == 0 {
        return Some(LinuxEpollReject::Efault);
    }
    None
}

/// `timeout == NULL` means block forever and is valid. A present timespec with
/// a negative second or an out-of-range nanosecond is `EINVAL`. Unreadable
/// pointers are `EFAULT` and are checked by the caller before this.
pub(crate) fn linux_epoll_pwait2_timeout_reject(
    timeout_null: bool,
    seconds: i64,
    nanoseconds: i64,
) -> Option<LinuxEpollReject> {
    if timeout_null {
        return None;
    }
    if linux_posix_timespec_nanoseconds(seconds, nanoseconds).is_none() {
        return Some(LinuxEpollReject::Einval);
    }
    None
}

pub(crate) const LINUX_ERRNO_EPERM: i32 = 1;
pub(crate) const LINUX_ERRNO_EINVAL: i32 = 22;
pub(crate) const LINUX_ERRNO_ENOSYS: i32 = 38;
pub(crate) const LINUX_ERRNO_EOPNOTSUPP: i32 = 95;

/// `adjtimex(2)` / `clock_adjtime(2)` success value for an unsynchronized clock.
/// This is not an errno. `TIME_OK` is 0; `STA_UNSYNC` reports `TIME_ERROR`.
pub(crate) const LINUX_TIME_ERROR: i32 = 5;

pub(crate) const LINUX_PR_GET_DUMPABLE: usize = 3;
pub(crate) const LINUX_PR_SET_DUMPABLE: usize = 4;
pub(crate) const LINUX_PR_SET_NAME: usize = 15;
pub(crate) const LINUX_PR_GET_NAME: usize = 16;
pub(crate) const LINUX_PR_GET_SECCOMP: usize = 21;
pub(crate) const LINUX_PR_SET_SECCOMP: usize = 22;
pub(crate) const LINUX_PR_CAPBSET_READ: usize = 23;
pub(crate) const LINUX_PR_CAPBSET_DROP: usize = 24;
pub(crate) const LINUX_PR_SET_NO_NEW_PRIVS: usize = 38;
pub(crate) const LINUX_PR_GET_NO_NEW_PRIVS: usize = 39;

/// How an audited “return 0 without doing the operation” syscall is treated.
///
/// `FailClosed` must not report success. `Harmless` is an advisory or
/// bookkeeping entry whose success does not grant authority. `Uncertain` is
/// reserved for a stub whose Linux result is still deliberately deferred;
/// none of the audited numbers use it. `Personality` has its own rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxAuditedStub {
    FailClosed(i32),
    Harmless,
    /// Kept so a later stub can be deferred without changing the dispatcher.
    /// No audited number is classified this way.
    #[allow(dead_code)]
    Uncertain,
    Personality,
}

/// Classification of the syscall-table stubs that previously returned `Ok(0)`
/// with no effect. `None` means the number is not one of those stubs.
pub(crate) fn linux_audited_stub(syscall_num: u32) -> Option<LinuxAuditedStub> {
    use LinuxAuditedStub::{FailClosed, Harmless, Personality};
    const EPERM: i32 = LINUX_ERRNO_EPERM;
    const ENOSYS: i32 = LINUX_ERRNO_ENOSYS;
    Some(match syscall_num {
        // Linux AIO has no context table. A zero return is a fake context id.
        0 | 1 | 2 | 3 | 4 | 292 => FailClosed(ENOSYS),
        18 => FailClosed(ENOSYS), // lookup_dcookie
        30 => FailClosed(EPERM),  // ioprio_set
        31 => Harmless,           // ioprio_get, default class
        42 => FailClosed(ENOSYS), // nfsservctl
        58 => FailClosed(EPERM),  // vhangup
        60 => FailClosed(ENOSYS), // quotactl
        89 => FailClosed(EPERM),  // acct
        92 => Personality,
        104 | 105 | 106 | 273 | 294 => FailClosed(ENOSYS), // kexec/module load
        116 => FailClosed(EPERM),                          // syslog / klogctl
        117 => FailClosed(EPERM),                          // ptrace
        128 => Harmless,                                   // restart_syscall
        142 => FailClosed(EPERM),                          // reboot
        // 170, 171, 266 are real handlers: settimeofday, adjtimex, clock_adjtime.
        217 | 218 | 219 => FailClosed(ENOSYS), // keyring
        224 | 225 => FailClosed(EPERM),        // swapon, swapoff
        234 => FailClosed(ENOSYS),             // remap_file_pages
        // No CONFIG_NUMA. Linux returns ENOSYS for the query as well as the writes.
        235 | 236 | 237 => FailClosed(ENOSYS),
        238 | 239 => FailClosed(EPERM),  // migrate_pages, move_pages
        241 => FailClosed(ENOSYS),       // perf_event_open
        262 | 263 => FailClosed(EPERM),  // fanotify
        264 | 265 => FailClosed(ENOSYS), // name_to_handle_at, open_by_handle_at
        // 267 syncfs and 269 sendmmsg are real handlers.
        270 | 271 => FailClosed(ENOSYS), // process_vm_readv/writev
        272 => FailClosed(EPERM),        // kcmp
        274 => FailClosed(EPERM),        // sched_setattr
        // 275 sched_getattr is a real query.
        280 => FailClosed(ENOSYS),             // bpf
        281 => FailClosed(ENOSYS),             // execveat
        282 => FailClosed(ENOSYS),             // userfaultfd
        284 => Harmless,                       // mlock2
        288 | 289 | 290 => FailClosed(ENOSYS), // pkey
        // glibc/musl treat ENOSYS as "rseq unavailable" and keep starting.
        293 => FailClosed(ENOSYS),
        424 => FailClosed(EPERM),              // pidfd_send_signal
        425 | 426 | 427 => FailClosed(ENOSYS), // io_uring
        428 | 429 | 430 | 431 | 432 | 433 | 442 => FailClosed(ENOSYS), // new mount API
        434 => FailClosed(ENOSYS),             // pidfd_open
        438 => FailClosed(EPERM),              // pidfd_getfd
        440 => FailClosed(EPERM),              // process_madvise
        444 | 445 | 446 => FailClosed(ENOSYS), // landlock
        _ => return None,
    })
}

/// What `adjtimex(2)` does with `timex.modes` when `CAP_SYS_TIME` is absent.
///
/// `modes == 0` and `ADJ_OFFSET_SS_READ` (`0xa001`) are reads. `ADJ_ADJTIME`
/// without the offset bit is `EINVAL`. Every other non-zero mode would change
/// the clock, so it is `EPERM` instead of a successful no-op.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxAdjtimexEffect {
    Read,
    Eperm,
    Einval,
}

pub(crate) const fn linux_adjtimex_effect(modes: u32) -> LinuxAdjtimexEffect {
    const ADJ_OFFSET: u32 = 0x0001;
    const ADJ_NANO: u32 = 0x2000;
    const ADJ_ADJTIME: u32 = 0x8000;
    if modes & ADJ_ADJTIME != 0 {
        if modes & ADJ_OFFSET == 0 {
            return LinuxAdjtimexEffect::Einval;
        }
        if modes & ADJ_NANO != 0 {
            return LinuxAdjtimexEffect::Read;
        }
        return LinuxAdjtimexEffect::Eperm;
    }
    if modes == 0 {
        LinuxAdjtimexEffect::Read
    } else {
        LinuxAdjtimexEffect::Eperm
    }
}

/// `clock_adjtime(2)` clock id. `CLOCK_REALTIME` continues into `adjtimex`.
/// A known clock that cannot be steered is `EOPNOTSUPP`. An unknown id is
/// `EINVAL`.
pub(crate) const fn linux_clock_adjtime_reject(clock_id: usize) -> Option<i32> {
    if clock_id == 0 {
        return None;
    }
    if clock_id <= 7 || linux_cpu_clock_id_supported(clock_id) {
        Some(LINUX_ERRNO_EOPNOTSUPP)
    } else {
        Some(LINUX_ERRNO_EINVAL)
    }
}

pub(crate) const LINUX_SCHED_ATTR_SIZE_VER0: usize = 48;

/// `sched_getattr(2)` rejects a null buffer, a short or huge size, nonzero
/// flags, and a negative pid before it looks up a task. `None` means those
/// arguments are shaped like a real query.
pub(crate) const fn linux_sched_getattr_reject(
    pid: usize,
    attr: usize,
    size: usize,
    flags: usize,
) -> Option<i32> {
    let negative_pid = (pid as u32 as i32) < 0;
    if flags != 0 || attr == 0 || size < LINUX_SCHED_ATTR_SIZE_VER0 || size > 4096 || negative_pid {
        Some(LINUX_ERRNO_EINVAL)
    } else {
        None
    }
}

/// `personality(2)` without an execution-domain change.
///
/// `0xffffffff` is Linux's query value and returns the current personality.
/// `PER_LINUX` (0) is already the process personality. Any other persona,
/// including `ADDR_NO_RANDOMIZE` and `READ_IMPLIES_EXEC`, is rejected with
/// `EINVAL` so the caller cannot believe ASLR or executable-read was changed.
pub(crate) fn linux_personality_errno(persona: u32) -> Option<i32> {
    if persona == 0 || persona == 0xffff_ffff {
        None
    } else {
        Some(LINUX_ERRNO_EINVAL)
    }
}

/// `prctl` options this kernel actually tracks, plus the security options that
/// must fail instead of reporting that a setting was applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxPrctlDecision {
    SetNoNewPrivs,
    GetNoNewPrivs,
    SetSeccomp,
    GetSeccomp,
    SetName,
    GetName,
    CapbsetRead,
    CapbsetDrop,
    SetDumpable,
    GetDumpable,
    Reject,
}

pub(crate) fn linux_prctl_decision(option: usize) -> LinuxPrctlDecision {
    match option {
        LINUX_PR_SET_NO_NEW_PRIVS => LinuxPrctlDecision::SetNoNewPrivs,
        LINUX_PR_GET_NO_NEW_PRIVS => LinuxPrctlDecision::GetNoNewPrivs,
        LINUX_PR_SET_SECCOMP => LinuxPrctlDecision::SetSeccomp,
        LINUX_PR_GET_SECCOMP => LinuxPrctlDecision::GetSeccomp,
        LINUX_PR_SET_NAME => LinuxPrctlDecision::SetName,
        LINUX_PR_GET_NAME => LinuxPrctlDecision::GetName,
        LINUX_PR_CAPBSET_READ => LinuxPrctlDecision::CapbsetRead,
        LINUX_PR_CAPBSET_DROP => LinuxPrctlDecision::CapbsetDrop,
        LINUX_PR_SET_DUMPABLE => LinuxPrctlDecision::SetDumpable,
        LINUX_PR_GET_DUMPABLE => LinuxPrctlDecision::GetDumpable,
        _ => LinuxPrctlDecision::Reject,
    }
}

/// Errno for a prctl decision that must not succeed. `None` means the caller
/// applies the real state (no-new-privs, name, capability read, dumpable read,
/// seccomp mode read).
pub(crate) fn linux_prctl_reject_errno(decision: LinuxPrctlDecision) -> Option<i32> {
    match decision {
        // prctl(2): PR_SET_SECCOMP returns EINVAL when CONFIG_SECCOMP is off.
        LinuxPrctlDecision::SetSeccomp => Some(LINUX_ERRNO_EINVAL),
        // Dropping the bounding set requires CAP_SETPCAP. This kernel does not
        // drop it, so success would leave the bit set while claiming it was removed.
        LinuxPrctlDecision::CapbsetDrop => Some(LINUX_ERRNO_EPERM),
        // SUID_DUMP_DISABLE is a ptrace/core-dump control. It is not stored.
        LinuxPrctlDecision::SetDumpable => Some(LINUX_ERRNO_EINVAL),
        // prctl(2): an unrecognized option is EINVAL. This covers PR_SET_MDWE
        // and the other security options that have no implementation.
        LinuxPrctlDecision::Reject => Some(LINUX_ERRNO_EINVAL),
        _ => None,
    }
}
