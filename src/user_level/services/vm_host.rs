//! Host-side QEMU launcher client for modeled VMs.
//!
//! SMROS cannot directly create host GUI windows from inside the guest. This
//! client asks a small host daemon on the QEMU user-network gateway to spawn a
//! real nested QEMU process for a configured Linux kernel.

#![allow(dead_code)]

use alloc::string::{String, ToString};
use core::sync::atomic::{AtomicU64, Ordering};

use crate::kernel_objects::hypervisor::{VmHostConfig, VmRecord};
use crate::user_level::net::{self, NetError, NetworkSocketAddr};

pub const DEFAULT_LAUNCHER_PORT: u16 = 7070;
const MAX_REQUEST_BYTES: usize = 2048;
const MAX_RESPONSE_BYTES: usize = 768;
const RESPONSE_READ_ATTEMPTS: usize = 8;
/// Per-iteration `ut`/`it` and other short host jobs.
const HERMES_TEST_WAIT_NANOS: u64 = 6 * 60 * 1_000_000_000;
/// `skt`, `st`, and the POSIX host stages can each take much longer than a host unit test.
const HERMES_TEST_LONG_WAIT_NANOS: u64 = 2 * 60 * 60 * 1_000_000_000;
/// After guest reset, virtio-net and QEMU slirp need a bounded wait before the
/// launcher handshake succeeds.
const HERMES_HOST_READY_WAIT_NANOS: u64 = 30 * 1_000_000_000;
/// Resume after PSCI reset waits longer: the NIC, slirp, and host launcher can
/// take more than one connect attempt to accept TCP again.
const HERMES_HOST_RESUME_WAIT_NANOS: u64 = 60 * 1_000_000_000;
const HERMES_TEST_CONNECT_ATTEMPTS: usize = 3;
const HERMES_TEST_JOB_ATTEMPTS: usize = 3;
const HERMES_TEST_POLL_NANOS: u64 = 250_000_000;
/// Status polls and short launcher RPCs must fail fast. A 30s connect wait
/// on every poll freezes ARM64 TCG while `make ut` is already running.
const HERMES_TEST_TRANSACT_WAIT_NANOS: u64 = 3 * 1_000_000_000;
/// Nested Linux boot can take tens of seconds; keep the wait-boot TCP session
/// open until the launcher sees the initramfs banner or times out.
const HERMES_VM_BOOT_WAIT_NANOS: u64 = 60 * 1_000_000_000;
static HOST_GUEST_SESSION: AtomicU64 = AtomicU64::new(0);
static HOST_EXPECT_REBOOT: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VmHostError {
    NoHostConfig,
    HostUnavailable,
    InvalidConfig,
    RequestTooLarge,
    Connect(NetError),
    Write(NetError),
    Read(NetError),
    ResponseInvalid,
    LaunchDenied,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VmHostLaunch {
    pub qemu_pid: u32,
    pub log_path: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HermesHostTestJob {
    Ut,
    It,
    El0,
    Skt,
    St,
    PosixTool,
    PosixFetch,
    PosixAudit,
    PosixBuild,
    PosixStage,
    Launcher,
    Verus,
    CbmcFutex,
    SignalWakeModel,
    FutexStress,
}

impl HermesHostTestJob {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ut => "ut",
            Self::It => "it",
            Self::El0 => "el0",
            Self::Skt => "skt",
            Self::St => "st",
            Self::PosixTool => "posix-tool-test",
            Self::PosixFetch => "posix-fetch",
            Self::PosixAudit => "posix-audit",
            Self::PosixBuild => "posix-build",
            Self::PosixStage => "posix-stage",
            Self::Launcher => "launcher-test",
            Self::Verus => "verus",
            Self::CbmcFutex => "cbmc-futex",
            Self::SignalWakeModel => "signal-wake-model",
            Self::FutexStress => "futex-stress",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "ut" => Self::Ut,
            "it" => Self::It,
            "el0" => Self::El0,
            "skt" => Self::Skt,
            "st" => Self::St,
            "posix-tool-test" => Self::PosixTool,
            "posix-fetch" => Self::PosixFetch,
            "posix-audit" => Self::PosixAudit,
            "posix-build" => Self::PosixBuild,
            "posix-stage" => Self::PosixStage,
            "launcher-test" => Self::Launcher,
            "verus" => Self::Verus,
            "cbmc-futex" => Self::CbmcFutex,
            "signal-wake-model" => Self::SignalWakeModel,
            "futex-stress" => Self::FutexStress,
            _ => return None,
        })
    }

    pub fn wait_nanos(self) -> u64 {
        match self {
            Self::Ut | Self::It | Self::PosixTool | Self::Launcher => HERMES_TEST_WAIT_NANOS,
            _ => HERMES_TEST_LONG_WAIT_NANOS,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HermesHostTestResult {
    pub job: HermesHostTestJob,
    pub passed: bool,
    /// Toolchain or runner missing. Distinct from a failing test.
    pub unavailable: bool,
    pub summary: String,
}

/// One launcher round trip. Used by every `hermes test-all` round.
pub fn ping_launcher() -> bool {
    let budget = 1_000_000_000u64;
    let deadline = crate::kernel_lowlevel::timer::get_nanoseconds().saturating_add(budget);
    let ping = b"SMROS_VM_PING 1\nname=hermes-round\nend\n";
    let Ok(mut socket) = connect_launcher_wait(DEFAULT_LAUNCHER_PORT, budget) else {
        return false;
    };
    if socket.write(ping).is_err() {
        let _ = socket.abort();
        return false;
    }
    let mut response = [0u8; MAX_RESPONSE_BYTES];
    let Ok(bytes) = read_response_until(&mut socket, &mut response, deadline) else {
        let _ = socket.abort();
        return false;
    };
    let _ = socket.abort();
    core::str::from_utf8(&response[..bytes])
        .ok()
        .is_some_and(|text| text.starts_with("OK "))
}

pub fn wait_for_host_transport() -> Result<(), VmHostError> {
    let deadline = crate::kernel_lowlevel::timer::get_nanoseconds()
        .saturating_add(HERMES_HOST_RESUME_WAIT_NANOS);
    let mut last_err = VmHostError::HostUnavailable;
    const PING: &[u8] = b"SMROS_VM_PING 1\nname=__smros_resume__\nend\n";
    loop {
        let now = crate::kernel_lowlevel::timer::get_nanoseconds();
        if now >= deadline {
            return Err(last_err);
        }
        match connect_launcher_wait(DEFAULT_LAUNCHER_PORT, deadline - now) {
            Ok(mut socket) => {
                if let Err(err) = socket.write(PING) {
                    let _ = socket.abort();
                    last_err = VmHostError::Write(err);
                } else {
                    let mut response = [0u8; MAX_RESPONSE_BYTES];
                    match read_response_until(&mut socket, &mut response, deadline) {
                        Ok(bytes) => {
                            let _ = socket.abort();
                            match core::str::from_utf8(&response[..bytes]) {
                                Ok(text) if text.starts_with("OK ") => {
                                    remember_guest_session(parse_guest_session(text));
                                    remember_expect_reboot(parse_expect_reboot(text));
                                    return Ok(());
                                }
                                Ok(_) => last_err = VmHostError::HostUnavailable,
                                Err(_) => last_err = VmHostError::ResponseInvalid,
                            }
                        }
                        Err(err) => {
                            let _ = socket.abort();
                            last_err = err;
                        }
                    }
                }
            }
            Err(err) => last_err = err,
        }
        crate::kernel_objects::scheduler::yield_now();
    }
}

pub fn cached_guest_session() -> u64 {
    HOST_GUEST_SESSION.load(Ordering::SeqCst)
}

pub fn current_guest_session() -> Result<u64, VmHostError> {
    let cached = cached_guest_session();
    if cached != 0 {
        return Ok(cached);
    }
    wait_for_host_transport()?;
    let cached = cached_guest_session();
    if cached == 0 {
        return Err(VmHostError::HostUnavailable);
    }
    Ok(cached)
}

pub fn cached_expect_reboot() -> bool {
    HOST_EXPECT_REBOOT.load(Ordering::SeqCst)
}

pub fn query_guest_resume() -> Result<(u64, bool), VmHostError> {
    const REQUEST: &[u8] = b"SMROS_VM_RESUME_QUERY 1\nend\n";
    let response = transact_launcher(REQUEST)?;
    let text = core::str::from_utf8(&response).map_err(|_| VmHostError::ResponseInvalid)?;
    let trimmed = text.trim_end_matches('\0');
    if !trimmed.starts_with("OK ") {
        return Err(VmHostError::HostUnavailable);
    }
    let session = parse_guest_session(trimmed);
    let expect_reboot = parse_expect_reboot(trimmed);
    remember_guest_session(session);
    remember_expect_reboot(expect_reboot);
    Ok((session, expect_reboot))
}

pub fn mark_host_expect_reboot() -> Result<(), VmHostError> {
    const REQUEST: &[u8] = b"SMROS_VM_EXPECT_REBOOT 1\nend\n";
    let response = transact_launcher(REQUEST)?;
    let text = core::str::from_utf8(&response).map_err(|_| VmHostError::ResponseInvalid)?;
    let trimmed = text.trim_end_matches('\0');
    if !trimmed.starts_with("OK ") || !trimmed.contains("expect_reboot=1") {
        return Err(VmHostError::HostUnavailable);
    }
    remember_guest_session(parse_guest_session(trimmed));
    remember_expect_reboot(true);
    Ok(())
}

fn remember_guest_session(session: u64) {
    if session != 0 {
        HOST_GUEST_SESSION.store(session, Ordering::SeqCst);
    }
}

fn remember_expect_reboot(expect_reboot: bool) {
    HOST_EXPECT_REBOOT.store(expect_reboot, Ordering::SeqCst);
}

fn parse_flag_u64(text: &str, prefix: &str) -> u64 {
    for part in text.split_whitespace() {
        let Some(value) = part.strip_prefix(prefix) else {
            continue;
        };
        if value.is_empty() {
            return 0;
        }
        let mut number = 0u64;
        for byte in value.bytes() {
            if !byte.is_ascii_digit() {
                return 0;
            }
            match number
                .checked_mul(10)
                .and_then(|n| n.checked_add((byte - b'0') as u64))
            {
                Some(next) => number = next,
                None => return 0,
            }
        }
        return number;
    }
    0
}

fn parse_guest_session(text: &str) -> u64 {
    parse_flag_u64(text, "guest_session=")
}

fn parse_expect_reboot(text: &str) -> bool {
    parse_flag_u64(text, "expect_reboot=") == 1
}

pub fn run_hermes_test(job: HermesHostTestJob) -> Result<HermesHostTestResult, VmHostError> {
    let mut last_ok: Option<HermesHostTestResult> = None;
    let mut last_err = VmHostError::HostUnavailable;
    for attempt in 0..HERMES_TEST_JOB_ATTEMPTS {
        match run_hermes_test_once(job) {
            Ok(result) if result.passed => return Ok(result),
            Ok(result) => last_ok = Some(result),
            Err(err) if retryable_host_job(&err) => last_err = err,
            Err(err) => return Err(err),
        }
        if attempt + 1 < HERMES_TEST_JOB_ATTEMPTS {
            crate::kernel_objects::scheduler::yield_now();
        }
    }
    if let Some(result) = last_ok {
        Ok(result)
    } else {
        Err(last_err)
    }
}

fn run_hermes_test_once(job: HermesHostTestJob) -> Result<HermesHostTestResult, VmHostError> {
    let token = accept_hermes_test(job)?;
    let deadline =
        crate::kernel_lowlevel::timer::get_nanoseconds().saturating_add(job.wait_nanos());
    loop {
        match poll_hermes_test(job, token.as_str()) {
            Ok(Some(result)) => return Ok(result),
            Ok(None) => {
                if crate::kernel_lowlevel::timer::get_nanoseconds() >= deadline {
                    return Err(VmHostError::Read(NetError::Timeout));
                }
                wait_poll_interval(deadline);
            }
            Err(err) if retryable_host_job(&err) => {
                if crate::kernel_lowlevel::timer::get_nanoseconds() >= deadline {
                    return Err(err);
                }
                wait_poll_interval(deadline);
            }
            Err(err) => return Err(err),
        }
    }
}

fn accept_hermes_test(job: HermesHostTestJob) -> Result<String, VmHostError> {
    let request = build_hermes_test_request(job);
    let mut last_err = VmHostError::HostUnavailable;
    for attempt in 0..HERMES_TEST_CONNECT_ATTEMPTS {
        match transact_launcher(request.as_bytes()) {
            Ok(response) => return parse_hermes_test_accept(job, &response),
            Err(err) if retryable_host_connect(&err) => {
                last_err = err;
                if attempt + 1 < HERMES_TEST_CONNECT_ATTEMPTS {
                    crate::kernel_objects::scheduler::yield_now();
                }
            }
            Err(err) => return Err(err),
        }
    }
    Err(last_err)
}

fn poll_hermes_test(
    job: HermesHostTestJob,
    token: &str,
) -> Result<Option<HermesHostTestResult>, VmHostError> {
    let request = build_hermes_test_status_request(job, token)?;
    let response = transact_launcher(request.as_bytes())?;
    parse_hermes_test_status(job, &response)
}

fn transact_launcher(request: &[u8]) -> Result<[u8; MAX_RESPONSE_BYTES], VmHostError> {
    let mut socket = connect_launcher_wait(DEFAULT_LAUNCHER_PORT, HERMES_TEST_TRANSACT_WAIT_NANOS)?;
    if let Err(err) = socket.write(request) {
        let _ = socket.abort();
        return Err(VmHostError::Write(err));
    }
    let mut response = [0u8; MAX_RESPONSE_BYTES];
    let deadline = crate::kernel_lowlevel::timer::get_nanoseconds()
        .saturating_add(HERMES_TEST_TRANSACT_WAIT_NANOS);
    match read_response_until(&mut socket, &mut response, deadline) {
        Ok(bytes) => {
            let _ = socket.abort();
            let mut bounded = [0u8; MAX_RESPONSE_BYTES];
            bounded[..bytes].copy_from_slice(&response[..bytes]);
            Ok(bounded)
        }
        Err(err) => {
            let _ = socket.abort();
            Err(err)
        }
    }
}

fn wait_poll_interval(deadline_ns: u64) {
    let now = crate::kernel_lowlevel::timer::get_nanoseconds();
    let wait_until = now.saturating_add(HERMES_TEST_POLL_NANOS).min(deadline_ns);
    let mut polls = 0usize;
    while crate::kernel_lowlevel::timer::get_nanoseconds() < wait_until {
        if polls >= 32 {
            break;
        }
        polls = polls.saturating_add(1);
        crate::kernel_objects::scheduler::yield_now();
    }
}

fn retryable_host_connect(err: &VmHostError) -> bool {
    matches!(err, VmHostError::HostUnavailable | VmHostError::Connect(_))
}

fn retryable_host_job(err: &VmHostError) -> bool {
    matches!(
        err,
        VmHostError::HostUnavailable
            | VmHostError::Connect(_)
            | VmHostError::Write(_)
            | VmHostError::Read(_)
            | VmHostError::ResponseInvalid
    )
}

fn build_hermes_test_request(job: HermesHostTestJob) -> String {
    let mut request = String::from("SMROS_TEST_RUN 1\njob=");
    request.push_str(job.as_str());
    request.push_str("\nend\n");
    request
}

fn build_hermes_test_status_request(
    job: HermesHostTestJob,
    token: &str,
) -> Result<String, VmHostError> {
    if !wire_value_valid(token) {
        return Err(VmHostError::InvalidConfig);
    }
    let mut request = String::from("SMROS_TEST_STATUS 1\njob=");
    request.push_str(job.as_str());
    request.push_str("\ntoken=");
    request.push_str(token);
    request.push_str("\nend\n");
    Ok(request)
}

fn parse_hermes_test_accept(
    job: HermesHostTestJob,
    response: &[u8],
) -> Result<String, VmHostError> {
    let text = core::str::from_utf8(response).map_err(|_| VmHostError::ResponseInvalid)?;
    let text = text.trim_matches('\0');
    if !text.starts_with("OK ") || !text.contains("accepted=1") {
        return Err(VmHostError::ResponseInvalid);
    }
    let token = text
        .split_whitespace()
        .find_map(|field| field.strip_prefix("token="))
        .ok_or(VmHostError::ResponseInvalid)?;
    if token.is_empty() || !wire_value_valid(token) {
        return Err(VmHostError::ResponseInvalid);
    }
    let _ = job;
    Ok(token.to_string())
}

fn parse_hermes_test_status(
    job: HermesHostTestJob,
    response: &[u8],
) -> Result<Option<HermesHostTestResult>, VmHostError> {
    let text = core::str::from_utf8(response).map_err(|_| VmHostError::ResponseInvalid)?;
    let text = text.trim_matches('\0');
    if text.starts_with("OK ") && text.contains("running=1") {
        return Ok(None);
    }
    parse_hermes_test_response(job, text.as_bytes()).map(Some)
}

fn parse_hermes_test_response(
    job: HermesHostTestJob,
    response: &[u8],
) -> Result<HermesHostTestResult, VmHostError> {
    let text = core::str::from_utf8(response).map_err(|_| VmHostError::ResponseInvalid)?;
    let passed = text.starts_with("OK ") && text.contains("status=0");
    let unavailable = text.contains("status=unavailable");
    if !passed && !unavailable && !text.starts_with("ERR ") {
        return Err(VmHostError::ResponseInvalid);
    }
    let summary = text
        .split_whitespace()
        .find_map(|field| field.strip_prefix("summary="))
        .unwrap_or(if passed {
            "passed"
        } else if unavailable {
            "UNAVAILABLE"
        } else {
            "failed"
        });
    Ok(HermesHostTestResult {
        job,
        passed,
        unavailable,
        summary: summary.to_string(),
    })
}

pub fn wait_for_linux_boot(name: &str) -> Result<bool, VmHostError> {
    let request = build_wait_boot_request(name)?;
    let mut socket = connect_launcher(DEFAULT_LAUNCHER_PORT)?;
    if let Err(err) = socket.write(request.as_bytes()) {
        let _ = socket.abort();
        return Err(VmHostError::Write(err));
    }
    let mut response = [0u8; MAX_RESPONSE_BYTES];
    let deadline =
        crate::kernel_lowlevel::timer::get_nanoseconds().saturating_add(HERMES_VM_BOOT_WAIT_NANOS);
    match read_response_until(&mut socket, &mut response, deadline) {
        Ok(bytes) => {
            let _ = socket.abort();
            parse_wait_boot_response(&response[..bytes])
        }
        Err(err) => {
            let _ = socket.abort();
            Err(err)
        }
    }
}

pub fn launch(vm: &VmRecord) -> Result<VmHostLaunch, VmHostError> {
    let host = vm.host.as_ref().ok_or(VmHostError::NoHostConfig)?;
    let request = build_launch_request(vm, host)?;
    let mut socket = connect_launcher(host.launcher_port)?;
    if let Err(err) = socket.write(request.as_bytes()) {
        let _ = socket.abort();
        return Err(VmHostError::Write(err));
    }

    let mut response = [0u8; MAX_RESPONSE_BYTES];
    let bytes = match read_response(&mut socket, &mut response, RESPONSE_READ_ATTEMPTS) {
        Ok(bytes) => bytes,
        Err(err) => {
            let _ = socket.abort();
            return Err(err);
        }
    };
    let _ = socket.abort();
    parse_launch_response(&response[..bytes])
}

pub fn stop(vm: &VmRecord) -> Result<(), VmHostError> {
    let Some(host) = vm.host.as_ref() else {
        return Ok(());
    };
    if vm.host_qemu_pid == 0 {
        return Ok(());
    }
    let request = build_stop_request(vm, host)?;
    let mut socket = connect_launcher(host.launcher_port)?;
    if let Err(err) = socket.write(request.as_bytes()) {
        let _ = socket.abort();
        return Err(VmHostError::Write(err));
    }

    let mut response = [0u8; MAX_RESPONSE_BYTES];
    let bytes = match read_response(&mut socket, &mut response, RESPONSE_READ_ATTEMPTS) {
        Ok(bytes) => bytes,
        Err(err) => {
            let _ = socket.abort();
            return Err(err);
        }
    };
    let _ = socket.abort();
    parse_stop_response(&response[..bytes])
}

pub fn sync_trace(path: &str, trace: &[u8]) -> Result<(), VmHostError> {
    let request = build_trace_sync_request(path, trace.len())?;
    let mut socket = connect_launcher(DEFAULT_LAUNCHER_PORT)?;
    if let Err(err) = socket.write(request.as_bytes()) {
        let _ = socket.abort();
        return Err(VmHostError::Write(err));
    }

    let mut response = [0u8; MAX_RESPONSE_BYTES];
    let bytes = match read_response(&mut socket, &mut response, RESPONSE_READ_ATTEMPTS) {
        Ok(bytes) => bytes,
        Err(err) => {
            let _ = socket.abort();
            return Err(err);
        }
    };
    let _ = socket.abort();
    parse_stop_response(&response[..bytes])
}

fn connect_launcher(port: u16) -> Result<net::TcpSocket, VmHostError> {
    connect_launcher_wait(port, HERMES_HOST_READY_WAIT_NANOS)
}

fn connect_launcher_wait(port: u16, wait_nanos: u64) -> Result<net::TcpSocket, VmHostError> {
    let deadline = crate::kernel_lowlevel::timer::get_nanoseconds().saturating_add(wait_nanos);
    let _ = net::wait_until_ready(deadline);
    let mut polls = 0usize;
    loop {
        match net::tcp_connect(NetworkSocketAddr {
            ip: net::QEMU_USER_GATEWAY,
            port,
        }) {
            Ok(socket) => return Ok(socket),
            Err(err) => {
                if crate::kernel_lowlevel::timer::get_nanoseconds() >= deadline || polls >= 16 {
                    return Err(map_connect_error(err));
                }
                polls = polls.saturating_add(1);
                crate::kernel_objects::scheduler::yield_now();
            }
        }
    }
}

fn map_connect_error(err: NetError) -> VmHostError {
    match err {
        NetError::NotReady => VmHostError::HostUnavailable,
        other => VmHostError::Connect(other),
    }
}

fn read_response(
    socket: &mut net::TcpSocket,
    response: &mut [u8],
    attempts: usize,
) -> Result<usize, VmHostError> {
    let mut last_timeout = false;
    for _ in 0..attempts {
        match socket.read(response) {
            Ok(0) => return Err(VmHostError::ResponseInvalid),
            Ok(bytes) => return Ok(bytes),
            Err(NetError::Timeout) => {
                last_timeout = true;
            }
            Err(err) => return Err(VmHostError::Read(err)),
        }
    }
    if last_timeout {
        Err(VmHostError::Read(NetError::Timeout))
    } else {
        Err(VmHostError::ResponseInvalid)
    }
}

fn read_response_until(
    socket: &mut net::TcpSocket,
    response: &mut [u8],
    deadline_ns: u64,
) -> Result<usize, VmHostError> {
    let mut polls = 0usize;
    loop {
        match socket.read_short(response) {
            Ok(0) => return Err(VmHostError::ResponseInvalid),
            Ok(bytes) => return Ok(bytes),
            Err(NetError::Timeout) => {
                if crate::kernel_lowlevel::timer::get_nanoseconds() >= deadline_ns || polls >= 64 {
                    return Err(VmHostError::Read(NetError::Timeout));
                }
                polls = polls.saturating_add(1);
                crate::kernel_objects::scheduler::yield_now();
            }
            Err(err) => return Err(VmHostError::Read(err)),
        }
    }
}

fn build_launch_request(vm: &VmRecord, host: &VmHostConfig) -> Result<String, VmHostError> {
    let mut request = String::from("SMROS_VM_LAUNCH 1\n");
    push_kv(&mut request, "name", vm.name.as_str())?;
    push_kv(&mut request, "kernel", host.kernel_path.as_str())?;
    push_optional_kv(&mut request, "initrd", host.initrd_path.as_ref())?;
    push_optional_kv(&mut request, "dtb", host.dtb_path.as_ref())?;
    push_optional_kv(&mut request, "disk", host.disk_path.as_ref())?;
    push_kv(&mut request, "disk_format", host.disk_format.as_str())?;
    push_kv(&mut request, "append", host.append.as_str())?;
    push_kv(&mut request, "machine", host.qemu_machine.as_str())?;
    push_kv(&mut request, "cpu", host.qemu_cpu.as_str())?;
    push_kv(&mut request, "smp", u32_to_string(host.qemu_smp).as_str())?;
    push_kv(&mut request, "memory", host.qemu_memory.as_str())?;
    push_kv(&mut request, "display", host.qemu_display.as_str())?;
    push_kv(&mut request, "serial", host.qemu_serial.as_str())?;
    request.push_str("end\n");
    if request.len() > MAX_REQUEST_BYTES {
        return Err(VmHostError::RequestTooLarge);
    }
    Ok(request)
}

fn build_trace_sync_request(path: &str, trace_len: usize) -> Result<String, VmHostError> {
    let mut request = String::from("SMROS_TRACE_SYNC 1\n");
    push_kv(&mut request, "path", path)?;
    push_kv(&mut request, "bytes", usize_to_string(trace_len).as_str())?;
    request.push_str("end\n");
    if request.len() > MAX_REQUEST_BYTES {
        return Err(VmHostError::RequestTooLarge);
    }
    Ok(request)
}

fn build_wait_boot_request(name: &str) -> Result<String, VmHostError> {
    if !wire_value_valid(name) {
        return Err(VmHostError::InvalidConfig);
    }
    let mut request = String::from("SMROS_VM_WAIT_BOOT 1\n");
    push_kv(&mut request, "name", name)?;
    request.push_str("end\n");
    if request.len() > MAX_REQUEST_BYTES {
        return Err(VmHostError::RequestTooLarge);
    }
    Ok(request)
}

fn parse_wait_boot_response(response: &[u8]) -> Result<bool, VmHostError> {
    let text = core::str::from_utf8(response).map_err(|_| VmHostError::ResponseInvalid)?;
    if !text.starts_with("OK ") {
        return Err(VmHostError::LaunchDenied);
    }
    Ok(text.contains("boot=1"))
}

fn build_stop_request(vm: &VmRecord, host: &VmHostConfig) -> Result<String, VmHostError> {
    let mut request = String::from("SMROS_VM_STOP 1\n");
    push_kv(&mut request, "name", vm.name.as_str())?;
    push_kv(
        &mut request,
        "pid",
        u32_to_string(vm.host_qemu_pid).as_str(),
    )?;
    push_kv(
        &mut request,
        "port",
        u32_to_string(host.launcher_port as u32).as_str(),
    )?;
    request.push_str("end\n");
    if request.len() > MAX_REQUEST_BYTES {
        return Err(VmHostError::RequestTooLarge);
    }
    Ok(request)
}

fn push_optional_kv(
    request: &mut String,
    key: &str,
    value: Option<&String>,
) -> Result<(), VmHostError> {
    if let Some(value) = value {
        push_kv(request, key, value.as_str())?;
    }
    Ok(())
}

fn push_kv(request: &mut String, key: &str, value: &str) -> Result<(), VmHostError> {
    if !wire_value_valid(key) || !wire_value_valid(value) {
        return Err(VmHostError::InvalidConfig);
    }
    request.push_str(key);
    request.push('=');
    request.push_str(value);
    request.push('\n');
    Ok(())
}

fn wire_value_valid(value: &str) -> bool {
    if value.is_empty() || value.len() > 512 {
        return false;
    }
    for byte in value.bytes() {
        if byte == b'\n' || byte == b'\r' || byte == 0 {
            return false;
        }
    }
    true
}

fn parse_launch_response(response: &[u8]) -> Result<VmHostLaunch, VmHostError> {
    let text = core::str::from_utf8(response).map_err(|_| VmHostError::ResponseInvalid)?;
    if !text.starts_with("OK ") {
        return Err(VmHostError::LaunchDenied);
    }
    let pid = find_response_number(text, "pid=").ok_or(VmHostError::ResponseInvalid)?;
    if pid == 0 {
        return Err(VmHostError::ResponseInvalid);
    }
    let log_path = find_response_value(text, "log=")
        .map(String::from)
        .unwrap_or_else(String::new);
    Ok(VmHostLaunch {
        qemu_pid: pid,
        log_path,
    })
}

fn parse_stop_response(response: &[u8]) -> Result<(), VmHostError> {
    let text = core::str::from_utf8(response).map_err(|_| VmHostError::ResponseInvalid)?;
    if text.starts_with("OK") {
        Ok(())
    } else {
        Err(VmHostError::LaunchDenied)
    }
}

fn find_response_number(text: &str, key: &str) -> Option<u32> {
    let start = text.find(key)? + key.len();
    let bytes = text.as_bytes();
    let mut index = start;
    let mut value = 0u32;
    let mut saw_digit = false;
    while index < bytes.len() {
        let byte = bytes[index];
        if !byte.is_ascii_digit() {
            break;
        }
        value = value.checked_mul(10)?.checked_add((byte - b'0') as u32)?;
        saw_digit = true;
        index += 1;
    }
    if saw_digit {
        Some(value)
    } else {
        None
    }
}

fn find_response_value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let start = text.find(key)? + key.len();
    let bytes = text.as_bytes();
    let mut end = start;
    while end < bytes.len() && !bytes[end].is_ascii_whitespace() {
        end += 1;
    }
    if end > start {
        Some(&text[start..end])
    } else {
        None
    }
}

fn u32_to_string(value: u32) -> String {
    value.to_string()
}

fn usize_to_string(value: usize) -> String {
    value.to_string()
}
