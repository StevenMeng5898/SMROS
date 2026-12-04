macro_rules! smros_linux_root_tid_body {
    () => {{
        1usize
    }};
}

macro_rules! smros_linux_max_signal_body {
    () => {{
        64usize
    }};
}

pub(crate) const LINUX_ROOT_TID: usize = smros_linux_root_tid_body!();
pub(crate) const LINUX_MAX_TID: usize = i32::MAX as usize;

pub(crate) const CLONE_VM: usize = 0x0000_0100;
pub(crate) const CLONE_FS: usize = 0x0000_0200;
pub(crate) const CLONE_FILES: usize = 0x0000_0400;
pub(crate) const CLONE_SIGHAND: usize = 0x0000_0800;
pub(crate) const CLONE_THREAD: usize = 0x0001_0000;
pub(crate) const CLONE_SYSVSEM: usize = 0x0004_0000;
pub(crate) const CLONE_SETTLS: usize = 0x0008_0000;
pub(crate) const CLONE_PARENT_SETTID: usize = 0x0010_0000;
pub(crate) const CLONE_CHILD_CLEARTID: usize = 0x0020_0000;
pub(crate) const CLONE_CHILD_SETTID: usize = 0x0100_0000;

const CLONE_EXIT_SIGNAL_MASK: usize = 0xff;
const CLONE_REQUIRED_THREAD_FLAGS: usize =
    CLONE_VM | CLONE_FS | CLONE_FILES | CLONE_SIGHAND | CLONE_THREAD | CLONE_SYSVSEM;
const CLONE_ALLOWED_THREAD_FLAGS: usize = CLONE_REQUIRED_THREAD_FLAGS
    | CLONE_SETTLS
    | CLONE_PARENT_SETTID
    | CLONE_CHILD_CLEARTID
    | CLONE_CHILD_SETTID;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxCloneValidationError {
    Flags,
    Stack,
    Tls,
    ParentTid,
    ChildTid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxCloneRequest {
    pub flags: usize,
    pub user_sp: usize,
    pub parent_tid: Option<usize>,
    pub tls: Option<usize>,
    pub child_tid: Option<usize>,
    pub clear_child_tid: bool,
}

impl LinuxCloneRequest {
    pub(crate) fn validate(
        flags: usize,
        user_sp: usize,
        parent_tid: usize,
        tls: usize,
        child_tid: usize,
    ) -> Result<Self, LinuxCloneValidationError> {
        if flags & CLONE_EXIT_SIGNAL_MASK != 0
            || flags & !CLONE_ALLOWED_THREAD_FLAGS != 0
            || flags & CLONE_REQUIRED_THREAD_FLAGS != CLONE_REQUIRED_THREAD_FLAGS
            || flags & CLONE_THREAD != 0 && (flags & CLONE_VM == 0 || flags & CLONE_SIGHAND == 0)
        {
            return Err(LinuxCloneValidationError::Flags);
        }
        if user_sp == 0 || user_sp & 0xf != 0 {
            return Err(LinuxCloneValidationError::Stack);
        }
        let tls = if flags & CLONE_SETTLS != 0 {
            if tls == 0 {
                return Err(LinuxCloneValidationError::Tls);
            }
            Some(tls)
        } else {
            None
        };
        let parent_tid = if flags & CLONE_PARENT_SETTID != 0 {
            if !valid_clone_tid_pointer(parent_tid) {
                return Err(LinuxCloneValidationError::ParentTid);
            }
            Some(parent_tid)
        } else {
            None
        };
        let needs_child_tid = flags & (CLONE_CHILD_SETTID | CLONE_CHILD_CLEARTID) != 0;
        let child_tid = if needs_child_tid {
            if !valid_clone_tid_pointer(child_tid) {
                return Err(LinuxCloneValidationError::ChildTid);
            }
            Some(child_tid)
        } else {
            None
        };

        Ok(Self {
            flags,
            user_sp,
            parent_tid,
            tls,
            child_tid,
            clear_child_tid: flags & CLONE_CHILD_CLEARTID != 0,
        })
    }
}

fn valid_clone_tid_pointer(pointer: usize) -> bool {
    pointer != 0 && pointer & 0x3 == 0 && pointer.checked_add(core::mem::size_of::<u32>()).is_some()
}

macro_rules! smros_linux_task_tid_allocation_body {
    ($next_tid:expr, $root_tid:expr, $max_tid:expr) => {{
        let next_tid = $next_tid;
        let root_tid = $root_tid;
        let max_tid = $max_tid;
        if next_tid <= root_tid || next_tid > max_tid {
            None
        } else {
            let following_tid = if next_tid < max_tid {
                Some(next_tid + 1)
            } else {
                None
            };
            Some((next_tid, following_tid))
        }
    }};
}

pub(crate) fn linux_task_tid_allocation(next_tid: usize) -> Option<(usize, Option<usize>)> {
    smros_linux_task_tid_allocation_body!(next_tid, LINUX_ROOT_TID, LINUX_MAX_TID)
}

pub(crate) fn linux_tid_to_user_value(tid: usize) -> Option<u32> {
    if !(LINUX_ROOT_TID..=LINUX_MAX_TID).contains(&tid) {
        return None;
    }
    <u32 as core::convert::TryFrom<usize>>::try_from(tid).ok()
}

macro_rules! smros_linux_task_publish_transition_allowed_body {
    ($from:expr, $to:expr, $starting:expr, $runnable:expr) => {{
        $from == $starting && $to == $runnable
    }};
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxTaskError {
    Capacity,
    DuplicateRoot,
    Exhausted,
    InvalidTransition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxTaskState {
    Empty,
    Starting,
    Runnable,
    Blocked,
    Exited,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxBlockReason {
    None,
    ChildWait,
    Futex,
    Mqueue,
    RecordLock,
    Sleep,
    SignalWait,
    SignalSuspend,
    Stopped,
}

/// Runtime Blocked/Runnable step. Independent of the TCB token machine.
/// `$is_runnable` / `$reason_none` are booleans so Verus never compares the
/// `LinuxTaskState` / `LinuxBlockReason` enums (those derives are external).
#[allow(unused_macros)]
macro_rules! smros_linux_runtime_block_body {
    ($is_runnable:expr, $reason_none:expr, $blocked:expr, $reason:expr) => {{
        if $reason_none || !$is_runnable {
            None
        } else {
            Some(($blocked, $reason))
        }
    }};
}

#[allow(unused_macros)]
macro_rules! smros_linux_runtime_wake_body {
    ($is_blocked:expr, $runnable:expr, $none:expr) => {{
        if $is_blocked {
            Some(($runnable, $none))
        } else {
            None
        }
    }};
}

pub(crate) fn linux_runtime_block_core<S: Copy, R: Copy>(
    is_runnable: bool,
    reason_none: bool,
    blocked: S,
    reason: R,
) -> Option<(S, R)> {
    smros_linux_runtime_block_body!(is_runnable, reason_none, blocked, reason)
}

pub(crate) fn linux_runtime_wake_core<S: Copy, R: Copy>(
    is_blocked: bool,
    runnable: S,
    none: R,
) -> Option<(S, R)> {
    smros_linux_runtime_wake_body!(is_blocked, runnable, none)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxSleepOutcome {
    Waiting,
    Completed,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxSleepRelative {
    pub started_at: u64,
    pub requested_nanoseconds: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxSleepWait {
    pub deadline: u64,
    pub outcome: LinuxSleepOutcome,
    pub relative: Option<LinuxSleepRelative>,
    pub absolute_realtime_nanoseconds: Option<u64>,
    pub precision_deadline_nanoseconds: Option<u64>,
}

impl LinuxSleepWait {
    pub(crate) const fn waiting(deadline: u64) -> Self {
        Self {
            deadline,
            outcome: LinuxSleepOutcome::Waiting,
            relative: None,
            absolute_realtime_nanoseconds: None,
            precision_deadline_nanoseconds: None,
        }
    }

    pub(crate) const fn relative_waiting(
        deadline: u64,
        started_at: u64,
        requested_nanoseconds: u64,
    ) -> Self {
        Self {
            deadline,
            outcome: LinuxSleepOutcome::Waiting,
            relative: Some(LinuxSleepRelative {
                started_at,
                requested_nanoseconds,
            }),
            absolute_realtime_nanoseconds: None,
            precision_deadline_nanoseconds: None,
        }
    }

    pub(crate) const fn absolute_realtime_waiting(
        deadline: u64,
        realtime_nanoseconds: u64,
    ) -> Self {
        Self {
            deadline,
            outcome: LinuxSleepOutcome::Waiting,
            relative: None,
            absolute_realtime_nanoseconds: Some(realtime_nanoseconds),
            precision_deadline_nanoseconds: None,
        }
    }

    /// Monotonic time at which this sleep is allowed to return.
    ///
    /// Tick sleeps are quantized by the scheduler period. Precision sleeps
    /// already store an absolute monotonic deadline.
    pub(crate) const fn wake_monotonic_nanos(self, tick_nanos: u64) -> u64 {
        if let Some(deadline) = self.precision_deadline_nanoseconds {
            deadline
        } else {
            self.deadline.saturating_mul(tick_nanos)
        }
    }
}

/// Threads that must run a SIGEV_THREAD notification before later sleeps return.
///
/// A catch-up interrupt can observe a 0.5s timer and a 1s `sleep` as both due.
/// Waking the sleeper in that same interrupt lets it exit, and the parent can
/// leave `waitpid` before glibc's helper has created the notification thread.
/// The gate keeps those later sleeps of the arming process blocked until the
/// helper and any thread it creates have finished, or until a bounded number
/// of scans have passed. Sleeps of every other process stay on their own
/// deadlines: one process cannot lower this threshold for the rest of the
/// system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TimerNotifyGate {
    active: bool,
    owner_tgid: usize,
    not_before_nanos: u64,
    threads: [usize; TIMER_NOTIFY_GATE_THREADS],
    len: usize,
    deferrals: u16,
    held_sleep: bool,
}

const TIMER_NOTIFY_GATE_THREADS: usize = 8;
/// One armed SIGEV_THREAD notification per process. A full table refuses a new
/// process instead of attaching it to somebody else's gate.
pub(crate) const TIMER_NOTIFY_GATE_SLOTS: usize = 32;
/// Safety valve if a notification callback blocks on the sleeper it is holding.
const TIMER_NOTIFY_GATE_DEFER_CAP: u16 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GatedSleepExpiry {
    pub identity: Option<(usize, usize, LinuxBlockReason)>,
    pub deferred_tgids: [usize; TIMER_NOTIFY_GATE_SLOTS],
    pub deferred_len: usize,
}

impl GatedSleepExpiry {
    const EMPTY: Self = Self {
        identity: None,
        deferred_tgids: [0; TIMER_NOTIFY_GATE_SLOTS],
        deferred_len: 0,
    };

    pub(crate) const fn deferred(self) -> bool {
        self.deferred_len != 0
    }

    fn note_tgid(&mut self, tgid: usize) {
        if self.deferred_len >= self.deferred_tgids.len()
            || self.deferred_tgids[..self.deferred_len].contains(&tgid)
        {
            return;
        }
        self.deferred_tgids[self.deferred_len] = tgid;
        self.deferred_len += 1;
    }
}

impl TimerNotifyGate {
    pub(crate) const EMPTY: Self = Self {
        active: false,
        owner_tgid: 0,
        not_before_nanos: 0,
        threads: [0; TIMER_NOTIFY_GATE_THREADS],
        len: 0,
        deferrals: 0,
        held_sleep: false,
    };

    pub(crate) const fn not_before_nanos(self) -> u64 {
        self.not_before_nanos
    }

    pub(crate) const fn held_sleep(self) -> bool {
        self.held_sleep
    }

    /// Arm this process's gate.
    ///
    /// A second arm from the same process only moves the threshold earlier.
    /// An arm from a different process is ignored so it cannot lower, or take
    /// over, a gate it does not own.
    pub(crate) fn arm(
        &mut self,
        owner_tgid: usize,
        scheduler_thread: usize,
        not_before_nanos: u64,
    ) {
        if scheduler_thread == 0 || owner_tgid == 0 {
            return;
        }
        if self.active && self.owner_tgid != owner_tgid {
            return;
        }
        if !self.active {
            *self = Self::EMPTY;
            self.active = true;
            self.owner_tgid = owner_tgid;
            self.not_before_nanos = not_before_nanos;
        } else if not_before_nanos < self.not_before_nanos {
            self.not_before_nanos = not_before_nanos;
        }
        let _ = self.insert(scheduler_thread);
    }

    pub(crate) fn note_spawn(&mut self, creator: usize, child: usize) {
        if self.contains(creator) {
            let _ = self.insert(child);
        }
    }

    /// The helper returning to `sigwait` has finished this notification.
    /// Futex and sleep blocks inside `pthread_create` must keep the gate.
    pub(crate) fn note_signal_wait(&mut self, scheduler_thread: usize) -> bool {
        self.remove_if_idle(scheduler_thread)
    }

    pub(crate) fn note_exit(&mut self, scheduler_thread: usize) -> bool {
        self.remove_if_idle(scheduler_thread)
    }

    /// Returns whether the safety cap opened the gate.
    pub(crate) fn note_deferred_scan(&mut self) -> bool {
        if !self.active {
            return false;
        }
        self.held_sleep = true;
        self.deferrals = self.deferrals.saturating_add(1);
        if self.deferrals >= TIMER_NOTIFY_GATE_DEFER_CAP {
            *self = Self::EMPTY;
            return true;
        }
        false
    }

    /// Defer only a sleep that belongs to the process that armed this gate.
    pub(crate) const fn blocks_sleep(self, sleeper_tgid: usize, sleep_wake_nanos: u64) -> bool {
        self.active && self.owner_tgid == sleeper_tgid && sleep_wake_nanos >= self.not_before_nanos
    }

    fn contains(&self, scheduler_thread: usize) -> bool {
        self.active && self.threads[..self.len].contains(&scheduler_thread)
    }

    fn insert(&mut self, scheduler_thread: usize) -> bool {
        if !self.active || scheduler_thread == 0 || self.contains(scheduler_thread) {
            return self.active && scheduler_thread != 0;
        }
        if self.len >= self.threads.len() {
            return false;
        }
        self.threads[self.len] = scheduler_thread;
        self.len += 1;
        true
    }

    /// True when this removal emptied a gate that had held a sleeper.
    fn remove_if_idle(&mut self, scheduler_thread: usize) -> bool {
        if !self.contains(scheduler_thread) {
            return false;
        }
        let Some(index) = self.threads[..self.len]
            .iter()
            .position(|thread| *thread == scheduler_thread)
        else {
            return false;
        };
        self.threads[index] = self.threads[self.len - 1];
        self.threads[self.len - 1] = 0;
        self.len -= 1;
        if self.len != 0 {
            return false;
        }
        let held = self.held_sleep;
        *self = Self::EMPTY;
        held
    }
}

/// Per-process SIGEV_THREAD gates.
///
/// Each armed process occupies one slot. Sleeps are compared only with the
/// slot owned by their thread group, so an attacker that keeps re-arming a
/// near deadline can delay only its own sleeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TimerNotifyGateSet {
    gates: [TimerNotifyGate; TIMER_NOTIFY_GATE_SLOTS],
}

impl TimerNotifyGateSet {
    pub(crate) const EMPTY: Self = Self {
        gates: [TimerNotifyGate::EMPTY; TIMER_NOTIFY_GATE_SLOTS],
    };

    pub(crate) fn arm(
        &mut self,
        owner_tgid: usize,
        scheduler_thread: usize,
        not_before_nanos: u64,
    ) {
        let Some(index) = self.index_for_arm(owner_tgid) else {
            return;
        };
        self.gates[index].arm(owner_tgid, scheduler_thread, not_before_nanos);
    }

    pub(crate) fn note_spawn(&mut self, creator: usize, child: usize) {
        for gate in &mut self.gates {
            gate.note_spawn(creator, child);
        }
    }

    pub(crate) fn note_signal_wait(&mut self, scheduler_thread: usize) -> bool {
        let mut held = false;
        for gate in &mut self.gates {
            if gate.note_signal_wait(scheduler_thread) {
                held = true;
            }
        }
        held
    }

    pub(crate) fn note_exit(&mut self, scheduler_thread: usize) -> bool {
        let mut held = false;
        for gate in &mut self.gates {
            if gate.note_exit(scheduler_thread) {
                held = true;
            }
        }
        held
    }

    /// Drop this process's gate even if a tracked thread id was already gone.
    /// Returns whether an armed gate was cleared.
    pub(crate) fn release_process(&mut self, tgid: usize) -> bool {
        let mut released = false;
        for gate in &mut self.gates {
            if gate.active && gate.owner_tgid == tgid {
                *gate = TimerNotifyGate::EMPTY;
                released = true;
            }
        }
        released
    }

    pub(crate) fn active_owners(self) -> [usize; TIMER_NOTIFY_GATE_SLOTS] {
        let mut owners = [0; TIMER_NOTIFY_GATE_SLOTS];
        for (index, gate) in self.gates.iter().enumerate() {
            if gate.active {
                owners[index] = gate.owner_tgid;
            }
        }
        owners
    }

    pub(crate) fn not_before_nanos(self, tgid: usize) -> Option<u64> {
        self.gates.iter().find_map(|gate| {
            (gate.active && gate.owner_tgid == tgid).then_some(gate.not_before_nanos())
        })
    }

    pub(crate) fn held_sleep(self, tgid: usize) -> bool {
        self.gates
            .iter()
            .any(|gate| gate.active && gate.owner_tgid == tgid && gate.held_sleep())
    }

    /// Returns whether any of these processes hit the deferral cap.
    pub(crate) fn note_deferred_scans(&mut self, tgids: &[usize]) -> bool {
        let mut opened = false;
        for tgid in tgids {
            let Some(index) = self.index_for_owner(*tgid) else {
                continue;
            };
            if self.gates[index].note_deferred_scan() {
                opened = true;
            }
        }
        opened
    }

    pub(crate) fn blocks_sleep(self, sleeper_tgid: usize, sleep_wake_nanos: u64) -> bool {
        self.gates
            .iter()
            .any(|gate| gate.blocks_sleep(sleeper_tgid, sleep_wake_nanos))
    }

    fn index_for_owner(&self, owner_tgid: usize) -> Option<usize> {
        self.gates
            .iter()
            .position(|gate| gate.active && gate.owner_tgid == owner_tgid)
    }

    fn index_for_arm(&self, owner_tgid: usize) -> Option<usize> {
        if owner_tgid == 0 {
            return None;
        }
        self.index_for_owner(owner_tgid)
            .or_else(|| self.gates.iter().position(|gate| !gate.active))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxTaskReservation {
    pub slot: usize,
    pub tid: usize,
    pub scheduler_thread: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxTaskSchedParam {
    pub policy: usize,
    pub priority: i32,
}

impl LinuxTaskSchedParam {
    pub(crate) const DEFAULT: Self = Self {
        policy: 0,
        priority: 0,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxTaskCore {
    pub tid: usize,
    pub tgid: usize,
    pub scheduler_thread: usize,
    pub state: LinuxTaskState,
    pub block_reason: LinuxBlockReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxChildExitDisposition {
    ScheduleWithoutEl0Return,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxChildExitTransition {
    pub task: LinuxTaskCore,
    pub slot: usize,
    pub clear_child_tid: usize,
    pub disposition: LinuxChildExitDisposition,
}

impl LinuxTaskCore {
    const EMPTY: Self = Self {
        tid: 0,
        tgid: 0,
        scheduler_thread: 0,
        state: LinuxTaskState::Empty,
        block_reason: LinuxBlockReason::None,
    };
}

pub(crate) const LINUX_MAX_SIGNAL: usize = smros_linux_max_signal_body!();
pub(crate) const LINUX_REALTIME_SIGNAL_MIN: usize = 32;
pub(crate) const LINUX_SIGNAL_INFO_BYTES: usize = 128;
// The internal signal snapshot is architecture-neutral, but the user-visible
// ucontext must fit on the POSIX minimum thread stack. RISC-V's Linux
// ucontext is substantially smaller than AArch64's 4.5 KiB register context;
// using the AArch64 size here causes two nested signals to cross the guard page
// of a 16 KiB pthread stack.
#[cfg(target_arch = "riscv64")]
pub(crate) const LINUX_SIGNAL_UCONTEXT_BYTES: usize = 512;
#[cfg(not(target_arch = "riscv64"))]
pub(crate) const LINUX_SIGNAL_UCONTEXT_BYTES: usize = 4560;
pub(crate) const LINUX_RT_QUEUE_LIMIT: usize = 64;
pub(crate) const LINUX_SIGNAL_FRAME_LIMIT: usize = 16;
pub(crate) const LINUX_SIGCONT_SIGNAL: usize = 18;
pub(crate) const LINUX_STOP_SIGNAL_FIRST: usize = 19;
pub(crate) const LINUX_STOP_SIGNAL_LAST: usize = 22;
pub(crate) const LINUX_SS_ONSTACK: u64 = 1;
pub(crate) const LINUX_SS_DISABLE: u64 = 2;

pub(crate) fn linux_signal_bit(signum: usize) -> u64 {
    if !(1..=LINUX_MAX_SIGNAL).contains(&signum) {
        return 0;
    }
    1u64 << (signum - 1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxSignalDisposition {
    Ignore,
    Stop,
    Continue,
    Terminate,
    Handled,
}

const LINUX_DEFAULT_SIGNAL_HANDLER: u64 = 0;
const LINUX_IGNORE_SIGNAL_HANDLER: u64 = 1;

pub(crate) fn linux_signal_disposition(handler: u64, signum: usize) -> LinuxSignalDisposition {
    match handler {
        LINUX_IGNORE_SIGNAL_HANDLER => LinuxSignalDisposition::Ignore,
        LINUX_DEFAULT_SIGNAL_HANDLER => match signum {
            17 | 23 | 28 => LinuxSignalDisposition::Ignore,
            LINUX_SIGCONT_SIGNAL => LinuxSignalDisposition::Continue,
            LINUX_STOP_SIGNAL_FIRST..=LINUX_STOP_SIGNAL_LAST => LinuxSignalDisposition::Stop,
            _ => LinuxSignalDisposition::Terminate,
        },
        _ => LinuxSignalDisposition::Handled,
    }
}

pub(crate) const fn linux_signal_interrupts_sleep(disposition: LinuxSignalDisposition) -> bool {
    matches!(
        disposition,
        LinuxSignalDisposition::Terminate | LinuxSignalDisposition::Handled
    )
}

/// `SIGKILL` and `SIGSTOP` cannot be caught. Every other signal can.
pub(crate) const fn linux_signal_is_catchable(signum: usize) -> bool {
    signum != 9 && signum != LINUX_STOP_SIGNAL_FIRST
}

/// A handler address that cannot run may terminate the process only when the
/// signal is catchable and its default action is termination. `SIG_DFL` is
/// not a user handler, so this must not turn `SIGSTOP` into a fatal signal
/// or let default `SIGCONT` die with `WTERMSIG`.
pub(crate) fn linux_nonexecutable_handler_terminates(signum: usize) -> bool {
    linux_signal_is_catchable(signum)
        && matches!(
            linux_signal_disposition(LINUX_DEFAULT_SIGNAL_HANDLER, signum),
            LinuxSignalDisposition::Terminate
        )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxPendingSignal {
    pub signum: usize,
    pub has_info: bool,
    pub info: [u8; LINUX_SIGNAL_INFO_BYTES],
    pub timer_pid: usize,
    pub timer_id: u32,
}

impl LinuxPendingSignal {
    pub(crate) const EMPTY: Self = Self {
        signum: 0,
        has_info: false,
        info: [0; LINUX_SIGNAL_INFO_BYTES],
        timer_pid: 0,
        timer_id: 0,
    };

    pub(crate) const fn standard(signum: usize) -> Self {
        Self {
            signum,
            ..Self::EMPTY
        }
    }

    pub(crate) const fn timer_identity(self) -> Option<(usize, u32)> {
        if self.timer_pid == 0 {
            None
        } else {
            Some((self.timer_pid, self.timer_id))
        }
    }

    pub(crate) fn synchronous_fault(signum: usize, code: i32, address: u64) -> Self {
        let mut record = Self::standard(signum);
        record.has_info = true;
        record.info[0..4].copy_from_slice(&(signum as i32).to_ne_bytes());
        record.info[4..8].copy_from_slice(&0i32.to_ne_bytes());
        record.info[8..12].copy_from_slice(&code.to_ne_bytes());
        record.info[16..24].copy_from_slice(&address.to_ne_bytes());
        record
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxPendingSignalSource {
    Task,
    Process,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxPendingSignalReservation {
    Standard(usize),
    Realtime(u64),
}

pub(crate) fn select_linux_pending_signal(
    task: Option<LinuxPendingSignal>,
    process: Option<LinuxPendingSignal>,
) -> Option<(LinuxPendingSignalSource, LinuxPendingSignal)> {
    match (task, process) {
        (Some(task), Some(process)) if task.signum <= process.signum => {
            Some((LinuxPendingSignalSource::Task, task))
        }
        (Some(_), Some(process)) => Some((LinuxPendingSignalSource::Process, process)),
        (Some(task), None) => Some((LinuxPendingSignalSource::Task, task)),
        (None, Some(process)) => Some((LinuxPendingSignalSource::Process, process)),
        (None, None) => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxPendingSignals {
    pub standard_pending: u64,
    pub standard_reserved: u64,
    pub standard_records: [LinuxPendingSignal; LINUX_REALTIME_SIGNAL_MIN],
    pub realtime_pending: [LinuxPendingSignal; LINUX_RT_QUEUE_LIMIT],
    pub realtime_sequences: [u64; LINUX_RT_QUEUE_LIMIT],
    pub realtime_len: usize,
    pub realtime_reservations: [u64; LINUX_RT_QUEUE_LIMIT],
    pub realtime_reserved: usize,
    pub next_realtime_sequence: u64,
}

impl LinuxPendingSignals {
    pub(crate) const fn new() -> Self {
        Self {
            standard_pending: 0,
            standard_reserved: 0,
            standard_records: [LinuxPendingSignal::EMPTY; LINUX_REALTIME_SIGNAL_MIN],
            realtime_pending: [LinuxPendingSignal::EMPTY; LINUX_RT_QUEUE_LIMIT],
            realtime_sequences: [0; LINUX_RT_QUEUE_LIMIT],
            realtime_len: 0,
            realtime_reservations: [0; LINUX_RT_QUEUE_LIMIT],
            realtime_reserved: 0,
            next_realtime_sequence: 1,
        }
    }

    pub(crate) fn reset_in_place(&mut self) {
        self.standard_pending = 0;
        self.standard_reserved = 0;
        for record in &mut self.standard_records {
            record.signum = 0;
            record.has_info = false;
            record.info.fill(0);
            record.timer_pid = 0;
            record.timer_id = 0;
        }
        for record in &mut self.realtime_pending {
            record.signum = 0;
            record.has_info = false;
            record.info.fill(0);
            record.timer_pid = 0;
            record.timer_id = 0;
        }
        self.realtime_sequences.fill(0);
        self.realtime_len = 0;
        self.realtime_reservations.fill(0);
        self.realtime_reserved = 0;
        self.next_realtime_sequence = 1;
    }

    fn allocate_realtime_sequence(&mut self) -> Result<u64, LinuxSignalRouteError> {
        let sequence = self.next_realtime_sequence;
        if sequence == 0 {
            return Err(LinuxSignalRouteError::QueueFull);
        }
        self.next_realtime_sequence = sequence.checked_add(1).unwrap_or(0);
        Ok(sequence)
    }

    fn reserve_realtime_sequence(&mut self, sequence: u64) -> Result<(), LinuxSignalRouteError> {
        if sequence == 0
            || self.realtime_reserved >= LINUX_RT_QUEUE_LIMIT
            || self.realtime_reservations[..self.realtime_reserved].contains(&sequence)
        {
            return Err(LinuxSignalRouteError::InvalidReservation);
        }
        self.realtime_reservations[self.realtime_reserved] = sequence;
        self.realtime_reserved += 1;
        Ok(())
    }

    fn release_realtime_sequence(&mut self, sequence: u64) -> bool {
        let Some(index) = self.realtime_reservations[..self.realtime_reserved]
            .iter()
            .position(|reserved| *reserved == sequence)
        else {
            return false;
        };
        for shifted in index..self.realtime_reserved - 1 {
            self.realtime_reservations[shifted] = self.realtime_reservations[shifted + 1];
        }
        self.realtime_reserved -= 1;
        self.realtime_reservations[self.realtime_reserved] = 0;
        true
    }

    fn insert_realtime_by_sequence(
        &mut self,
        sequence: u64,
        record: LinuxPendingSignal,
    ) -> Result<(), LinuxSignalRouteError> {
        if sequence == 0 || self.realtime_len >= LINUX_RT_QUEUE_LIMIT {
            return Err(LinuxSignalRouteError::QueueFull);
        }
        let index = self.realtime_sequences[..self.realtime_len]
            .iter()
            .position(|queued| *queued > sequence)
            .unwrap_or(self.realtime_len);
        for shifted in (index..self.realtime_len).rev() {
            self.realtime_pending[shifted + 1] = self.realtime_pending[shifted];
            self.realtime_sequences[shifted + 1] = self.realtime_sequences[shifted];
        }
        self.realtime_pending[index] = record;
        self.realtime_sequences[index] = sequence;
        self.realtime_len += 1;
        Ok(())
    }

    pub(crate) fn pending_mask(&self) -> u64 {
        let mut pending = self.standard_pending;
        for record in &self.realtime_pending[..self.realtime_len] {
            pending |= linux_signal_bit(record.signum);
        }
        pending
    }

    pub(crate) fn queue(
        &mut self,
        record: LinuxPendingSignal,
    ) -> Result<(), LinuxSignalRouteError> {
        if !(1..=LINUX_MAX_SIGNAL).contains(&record.signum) {
            return Err(LinuxSignalRouteError::InvalidSignal);
        }
        if record.signum < LINUX_REALTIME_SIGNAL_MIN {
            let bit = linux_signal_bit(record.signum);
            if self.standard_pending & bit == 0 {
                self.standard_pending |= bit;
                self.standard_records[record.signum] = record;
            }
            return Ok(());
        }
        if self.realtime_len + self.realtime_reserved >= LINUX_RT_QUEUE_LIMIT {
            return Err(LinuxSignalRouteError::QueueFull);
        }
        let sequence = self.allocate_realtime_sequence()?;
        self.realtime_pending[self.realtime_len] = record;
        self.realtime_sequences[self.realtime_len] = sequence;
        self.realtime_len += 1;
        Ok(())
    }

    pub(crate) fn peek_eligible(
        &self,
        mut eligible: impl FnMut(usize) -> bool,
    ) -> Option<LinuxPendingSignal> {
        let mut standard = self.standard_pending;
        while standard != 0 {
            let signum = standard.trailing_zeros() as usize + 1;
            if self.standard_reserved & linux_signal_bit(signum) == 0 && eligible(signum) {
                return Some(self.standard_records[signum]);
            }
            standard &= !linux_signal_bit(signum);
        }
        lowest_linux_pending_index(&self.realtime_pending[..self.realtime_len], |record| {
            eligible(record.signum)
        })
        .map(|index| self.realtime_pending[index])
    }

    #[cfg(not(target_os = "none"))]
    pub(crate) fn take_eligible(
        &mut self,
        mut eligible: impl FnMut(usize) -> bool,
    ) -> Option<LinuxPendingSignal> {
        let mut standard = self.standard_pending;
        while standard != 0 {
            let signum = standard.trailing_zeros() as usize + 1;
            if self.standard_reserved & linux_signal_bit(signum) == 0 && eligible(signum) {
                self.standard_pending &= !linux_signal_bit(signum);
                let record = self.standard_records[signum];
                self.standard_records[signum] = LinuxPendingSignal::EMPTY;
                return Some(record);
            }
            standard &= !linux_signal_bit(signum);
        }
        let index =
            lowest_linux_pending_index(&self.realtime_pending[..self.realtime_len], |record| {
                eligible(record.signum)
            })?;
        let record = self.realtime_pending[index];
        for shifted in index..self.realtime_len - 1 {
            self.realtime_pending[shifted] = self.realtime_pending[shifted + 1];
            self.realtime_sequences[shifted] = self.realtime_sequences[shifted + 1];
        }
        self.realtime_len -= 1;
        self.realtime_pending[self.realtime_len] = LinuxPendingSignal::EMPTY;
        self.realtime_sequences[self.realtime_len] = 0;
        Some(record)
    }

    pub(crate) fn take_eligible_reserved(
        &mut self,
        mut eligible: impl FnMut(usize) -> bool,
    ) -> Option<(LinuxPendingSignal, LinuxPendingSignalReservation)> {
        let mut standard = self.standard_pending;
        while standard != 0 {
            let signum = standard.trailing_zeros() as usize + 1;
            if self.standard_reserved & linux_signal_bit(signum) == 0 && eligible(signum) {
                self.standard_pending &= !linux_signal_bit(signum);
                self.standard_reserved |= linux_signal_bit(signum);
                let record = self.standard_records[signum];
                self.standard_records[signum] = LinuxPendingSignal::EMPTY;
                return Some((record, LinuxPendingSignalReservation::Standard(signum)));
            }
            standard &= !linux_signal_bit(signum);
        }
        let index =
            lowest_linux_pending_index(&self.realtime_pending[..self.realtime_len], |record| {
                eligible(record.signum)
            })?;
        let record = self.realtime_pending[index];
        let sequence = self.realtime_sequences[index];
        self.reserve_realtime_sequence(sequence).ok()?;
        for shifted in index..self.realtime_len - 1 {
            self.realtime_pending[shifted] = self.realtime_pending[shifted + 1];
            self.realtime_sequences[shifted] = self.realtime_sequences[shifted + 1];
        }
        self.realtime_len -= 1;
        self.realtime_pending[self.realtime_len] = LinuxPendingSignal::EMPTY;
        self.realtime_sequences[self.realtime_len] = 0;
        Some((record, LinuxPendingSignalReservation::Realtime(sequence)))
    }

    pub(crate) fn peek_matching(&self, wait_mask: u64) -> Option<LinuxPendingSignal> {
        self.peek_eligible(|signum| wait_mask & linux_signal_bit(signum) != 0)
    }

    #[cfg(not(target_os = "none"))]
    pub(crate) fn take_matching(&mut self, wait_mask: u64) -> Option<LinuxPendingSignal> {
        self.take_eligible(|signum| wait_mask & linux_signal_bit(signum) != 0)
    }

    pub(crate) fn reserve_direct(
        &mut self,
        record: LinuxPendingSignal,
    ) -> Result<Option<LinuxPendingSignalReservation>, LinuxSignalRouteError> {
        if !(1..=LINUX_MAX_SIGNAL).contains(&record.signum) {
            return Err(LinuxSignalRouteError::InvalidSignal);
        }
        if record.signum < LINUX_REALTIME_SIGNAL_MIN {
            let bit = linux_signal_bit(record.signum);
            if self.standard_reserved & bit != 0 {
                self.queue(record)?;
                return Ok(None);
            }
            self.standard_reserved |= bit;
            return Ok(Some(LinuxPendingSignalReservation::Standard(record.signum)));
        }
        if self.realtime_len + self.realtime_reserved >= LINUX_RT_QUEUE_LIMIT {
            return Err(LinuxSignalRouteError::QueueFull);
        }
        let sequence = self.allocate_realtime_sequence()?;
        self.reserve_realtime_sequence(sequence)?;
        Ok(Some(LinuxPendingSignalReservation::Realtime(sequence)))
    }

    pub(crate) fn take_matching_reserved(
        &mut self,
        wait_mask: u64,
    ) -> Option<(LinuxPendingSignal, LinuxPendingSignalReservation)> {
        self.take_eligible_reserved(|signum| wait_mask & linux_signal_bit(signum) != 0)
    }

    pub(crate) fn commit_reservation(
        &mut self,
        reservation: LinuxPendingSignalReservation,
    ) -> Result<(), LinuxSignalRouteError> {
        match reservation {
            LinuxPendingSignalReservation::Standard(signum) => {
                let bit = linux_signal_bit(signum);
                if !(1..LINUX_REALTIME_SIGNAL_MIN).contains(&signum)
                    || self.standard_reserved & bit == 0
                {
                    return Err(LinuxSignalRouteError::InvalidReservation);
                }
                self.standard_reserved &= !bit;
            }
            LinuxPendingSignalReservation::Realtime(sequence) => {
                if !self.release_realtime_sequence(sequence) {
                    return Err(LinuxSignalRouteError::InvalidReservation);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn rollback_reservation(
        &mut self,
        reservation: LinuxPendingSignalReservation,
        record: LinuxPendingSignal,
    ) -> Result<(), LinuxSignalRouteError> {
        match reservation {
            LinuxPendingSignalReservation::Standard(signum) if signum == record.signum => {
                self.commit_reservation(reservation)?;
                self.requeue_front(record)
            }
            LinuxPendingSignalReservation::Realtime(sequence)
                if record.signum >= LINUX_REALTIME_SIGNAL_MIN =>
            {
                self.commit_reservation(reservation)?;
                self.insert_realtime_by_sequence(sequence, record)
            }
            _ => Err(LinuxSignalRouteError::InvalidReservation),
        }
    }

    pub(crate) fn requeue_front(
        &mut self,
        record: LinuxPendingSignal,
    ) -> Result<(), LinuxSignalRouteError> {
        if !(1..=LINUX_MAX_SIGNAL).contains(&record.signum) {
            return Err(LinuxSignalRouteError::InvalidSignal);
        }
        if record.signum < LINUX_REALTIME_SIGNAL_MIN {
            self.standard_pending |= linux_signal_bit(record.signum);
            self.standard_records[record.signum] = record;
            return Ok(());
        }
        if self.realtime_len >= LINUX_RT_QUEUE_LIMIT {
            return Err(LinuxSignalRouteError::QueueFull);
        }
        let sequence = self.allocate_realtime_sequence()?;
        for index in (0..self.realtime_len).rev() {
            self.realtime_pending[index + 1] = self.realtime_pending[index];
            self.realtime_sequences[index + 1] = self.realtime_sequences[index];
        }
        self.realtime_pending[0] = record;
        self.realtime_sequences[0] = sequence;
        self.realtime_len += 1;
        Ok(())
    }

    pub(crate) fn discard(&mut self, signum: usize) {
        self.standard_pending &= !linux_signal_bit(signum);
        if signum < LINUX_REALTIME_SIGNAL_MIN {
            self.standard_records[signum] = LinuxPendingSignal::EMPTY;
        }
        let mut write = 0usize;
        for read in 0..self.realtime_len {
            let record = self.realtime_pending[read];
            if record.signum != signum {
                self.realtime_pending[write] = record;
                self.realtime_sequences[write] = self.realtime_sequences[read];
                write += 1;
            }
        }
        for index in write..self.realtime_len {
            self.realtime_pending[index] = LinuxPendingSignal::EMPTY;
            self.realtime_sequences[index] = 0;
        }
        self.realtime_len = write;
    }

    pub(crate) fn discard_stop_signals(&mut self) {
        for signum in LINUX_STOP_SIGNAL_FIRST..=LINUX_STOP_SIGNAL_LAST {
            self.discard(signum);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxSignalWaitOutcome {
    Waiting,
    Signal,
    TimedOut,
    Interrupted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxSignalWait {
    pub wait_mask: u64,
    pub deadline: Option<u64>,
    pub output_address: usize,
    pub previous_mask: Option<u64>,
    pub outcome: LinuxSignalWaitOutcome,
    pub signal: LinuxPendingSignal,
    pub signal_source: Option<LinuxPendingSignalSource>,
    pub signal_reservation: Option<LinuxPendingSignalReservation>,
}

impl LinuxSignalWait {
    pub(crate) const fn timed(
        wait_mask: u64,
        deadline: Option<u64>,
        output_address: usize,
    ) -> Self {
        Self {
            wait_mask,
            deadline,
            output_address,
            previous_mask: None,
            outcome: LinuxSignalWaitOutcome::Waiting,
            signal: LinuxPendingSignal::EMPTY,
            signal_source: None,
            signal_reservation: None,
        }
    }

    pub(crate) const fn suspend(wait_mask: u64, previous_mask: u64) -> Self {
        Self {
            wait_mask,
            deadline: None,
            output_address: 0,
            previous_mask: Some(previous_mask),
            outcome: LinuxSignalWaitOutcome::Waiting,
            signal: LinuxPendingSignal::EMPTY,
            signal_source: None,
            signal_reservation: None,
        }
    }

    pub(crate) fn accepts(&self, signum: usize) -> bool {
        self.outcome == LinuxSignalWaitOutcome::Waiting
            && self.wait_mask & linux_signal_bit(signum) != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxPrepareSignalWait {
    Pending {
        source: LinuxPendingSignalSource,
        record: LinuxPendingSignal,
    },
    Taken {
        source: LinuxPendingSignalSource,
        record: LinuxPendingSignal,
        reservation: LinuxPendingSignalReservation,
    },
    Installed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxProcessSignalRoute {
    CompletedWait {
        tid: usize,
        scheduler_thread: usize,
        reason: LinuxBlockReason,
    },
    Interrupt(LinuxTaskCore),
    Done,
}

pub(crate) fn linux_signal_timespec_to_ticks_ceil(
    now: u64,
    seconds: i64,
    nanoseconds: i64,
    tick_nanoseconds: u64,
) -> Option<u64> {
    if tick_nanoseconds == 0 {
        return None;
    }
    let total_nanoseconds = linux_sleep_timespec_nanoseconds(seconds, nanoseconds)?;
    let ticks = total_nanoseconds / tick_nanoseconds;
    let has_partial_tick = total_nanoseconds % tick_nanoseconds != 0;
    let ticks = ticks.checked_add(u64::from(has_partial_tick))?;
    let phase_guard = if total_nanoseconds == 0 { 0 } else { 1 };
    now.checked_add(ticks)?.checked_add(phase_guard)
}

pub(crate) fn linux_sleep_relative_deadline_ticks(
    now: u64,
    seconds: i64,
    nanoseconds: i64,
    tick_nanoseconds: u64,
) -> Option<u64> {
    linux_signal_timespec_to_ticks_ceil(now, seconds, nanoseconds, tick_nanoseconds)
}

pub(crate) fn linux_sleep_relative_deadline_ticks_precise(
    now: u64,
    requested_nanoseconds: u64,
    tick_nanoseconds: u64,
) -> Option<u64> {
    if tick_nanoseconds == 0 {
        return None;
    }
    let ticks = requested_nanoseconds / tick_nanoseconds;
    let ticks = ticks.checked_add(u64::from(requested_nanoseconds % tick_nanoseconds != 0))?;
    now.checked_add(ticks)
}

pub(crate) fn linux_sleep_absolute_deadline_ticks(
    seconds: i64,
    nanoseconds: i64,
    tick_nanoseconds: u64,
) -> Option<u64> {
    if tick_nanoseconds == 0 {
        return None;
    }
    let total_nanoseconds = linux_sleep_timespec_nanoseconds(seconds, nanoseconds)?;
    let ticks = total_nanoseconds / tick_nanoseconds;
    ticks.checked_add(u64::from(total_nanoseconds % tick_nanoseconds != 0))
}

pub(crate) fn linux_sleep_realtime_deadline_ticks(
    realtime_nanoseconds: u64,
    realtime_offset_nanoseconds: i64,
    tick_nanoseconds: u64,
) -> Option<u64> {
    if tick_nanoseconds == 0 {
        return None;
    }
    let monotonic_nanoseconds =
        i128::from(realtime_nanoseconds) - i128::from(realtime_offset_nanoseconds);
    let monotonic_nanoseconds = if monotonic_nanoseconds <= 0 {
        0
    } else {
        u64::try_from(monotonic_nanoseconds).ok()?
    };
    let ticks = monotonic_nanoseconds / tick_nanoseconds;
    ticks.checked_add(u64::from(monotonic_nanoseconds % tick_nanoseconds != 0))
}

pub(crate) fn linux_sleep_timespec_nanoseconds(seconds: i64, nanoseconds: i64) -> Option<u64> {
    if seconds < 0 || !(0..1_000_000_000).contains(&nanoseconds) {
        return None;
    }
    (seconds as u64)
        .checked_mul(1_000_000_000)?
        .checked_add(nanoseconds as u64)
}

pub(crate) fn linux_sleep_remaining_timespec(
    started_at: u64,
    requested_nanoseconds: u64,
    now: u64,
    tick_nanoseconds: u64,
) -> Option<(i64, i64)> {
    if tick_nanoseconds == 0 {
        return None;
    }
    let elapsed_ticks = now.saturating_sub(started_at);
    let elapsed_nanoseconds = u128::from(elapsed_ticks) * u128::from(tick_nanoseconds);
    let remaining_nanoseconds =
        u128::from(requested_nanoseconds).saturating_sub(elapsed_nanoseconds);
    let seconds = i64::try_from(remaining_nanoseconds / 1_000_000_000u128).ok()?;
    let nanoseconds = i64::try_from(remaining_nanoseconds % 1_000_000_000u128).ok()?;
    Some((seconds, nanoseconds))
}

#[cfg_attr(target_os = "none", allow(dead_code))]
pub(crate) fn linux_short_sleep_deadline_nanoseconds(
    now: u64,
    requested_nanoseconds: u64,
    max_short_sleep_nanoseconds: u64,
) -> Option<u64> {
    if requested_nanoseconds == 0 || requested_nanoseconds > max_short_sleep_nanoseconds {
        return None;
    }
    now.checked_add(requested_nanoseconds)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxRestartTimeout {
    #[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
    Unset,
    Infinite,
    Deadline {
        ticks: u64,
        realtime: bool,
        absolute_realtime_nanoseconds: Option<u64>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxRestartBlock {
    pub syscall_number: u64,
    pub arguments: [u64; 6],
    pub svc_address: u64,
    pub timeout: LinuxRestartTimeout,
}

pub(crate) fn lowest_linux_pending_index(
    pending: &[LinuxPendingSignal],
    mut eligible: impl FnMut(LinuxPendingSignal) -> bool,
) -> Option<usize> {
    let mut selected: Option<usize> = None;
    for (index, record) in pending.iter().copied().enumerate() {
        if !eligible(record) {
            continue;
        }
        if selected
            .map(|selected_index| record.signum < pending[selected_index].signum)
            .unwrap_or(true)
        {
            selected = Some(index);
        }
    }
    selected
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxSignalStack {
    pub sp: u64,
    pub flags: u32,
    pub _padding: u32,
    pub size: u64,
}

impl LinuxSignalStack {
    pub(crate) const DISABLED: Self = Self {
        sp: 0,
        flags: LINUX_SS_DISABLE as u32,
        _padding: 0,
        size: 0,
    };
}

#[cfg(not(target_arch = "riscv64"))]
#[allow(dead_code)]
pub(crate) const LINUX_AARCH64_UCONTEXT_BYTES: usize = 4560;
pub(crate) const LINUX_AARCH64_UCONTEXT_CORE_BYTES: usize = 464;

pub(crate) fn linux_aarch64_ucontext_core(
    fault_address: u64,
    regs: [u64; 32],
    sp: u64,
    pc: u64,
    pstate: u64,
    signal_mask: u64,
    signal_stack: LinuxSignalStack,
) -> [u8; LINUX_AARCH64_UCONTEXT_CORE_BYTES] {
    let mut core = [0; LINUX_AARCH64_UCONTEXT_CORE_BYTES];
    core[16..24].copy_from_slice(&signal_stack.sp.to_ne_bytes());
    core[24..28].copy_from_slice(&signal_stack.flags.to_ne_bytes());
    core[32..40].copy_from_slice(&signal_stack.size.to_ne_bytes());
    core[40..48].copy_from_slice(&signal_mask.to_ne_bytes());
    core[176..184].copy_from_slice(&fault_address.to_ne_bytes());
    for (index, value) in regs[..31].iter().enumerate() {
        let offset = 184 + index * 8;
        core[offset..offset + 8].copy_from_slice(&value.to_ne_bytes());
    }
    core[432..440].copy_from_slice(&sp.to_ne_bytes());
    core[440..448].copy_from_slice(&pc.to_ne_bytes());
    core[448..456].copy_from_slice(&pstate.to_ne_bytes());
    core
}

pub(crate) fn linux_aarch64_signal_user_frame(stack_top: u64) -> Option<(u64, u64, u64)> {
    let frame_bytes = (LINUX_SIGNAL_INFO_BYTES + LINUX_SIGNAL_UCONTEXT_BYTES) as u64;
    let frame_base = stack_top.checked_sub(frame_bytes)? & !0xf;
    Some((
        frame_base,
        frame_base,
        frame_base.checked_add(LINUX_SIGNAL_INFO_BYTES as u64)?,
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxSignalFrame {
    pub regs: [u64; 32],
    pub return_pc: u64,
    pub previous_mask: u64,
    pub user_sp: u64,
    pub previous_stack_flags: u64,
    pub restart: Option<LinuxRestartBlock>,
}

impl LinuxSignalFrame {
    const EMPTY: Self = Self {
        regs: [0; 32],
        return_pc: 0,
        previous_mask: 0,
        user_sp: 0,
        previous_stack_flags: LINUX_SS_DISABLE,
        restart: None,
    };
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxTaskSignalState {
    pub mask: u64,
    pub pending: LinuxPendingSignals,
    pub alt_stack: LinuxSignalStack,
    pub frames: [LinuxSignalFrame; LINUX_SIGNAL_FRAME_LIMIT],
    timer_notifications: [Option<(usize, u32)>; LINUX_SIGNAL_FRAME_LIMIT],
    pub frame_depth: usize,
    pub sigreturn_requested: bool,
    pub signal_wait: Option<LinuxSignalWait>,
    pub restart_block: Option<LinuxRestartBlock>,
    pub suspend_restore_mask: Option<u64>,
}

impl core::ops::Deref for LinuxTaskSignalState {
    type Target = LinuxPendingSignals;

    fn deref(&self) -> &Self::Target {
        &self.pending
    }
}

impl core::ops::DerefMut for LinuxTaskSignalState {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.pending
    }
}

impl LinuxTaskSignalState {
    pub(crate) const fn new() -> Self {
        Self {
            mask: 0,
            pending: LinuxPendingSignals::new(),
            alt_stack: LinuxSignalStack::DISABLED,
            frames: [LinuxSignalFrame::EMPTY; LINUX_SIGNAL_FRAME_LIMIT],
            timer_notifications: [None; LINUX_SIGNAL_FRAME_LIMIT],
            frame_depth: 0,
            sigreturn_requested: false,
            signal_wait: None,
            restart_block: None,
            suspend_restore_mask: None,
        }
    }

    pub(crate) fn reset_in_place(&mut self) {
        self.mask = 0;
        self.pending.reset_in_place();
        self.alt_stack.sp = 0;
        self.alt_stack.flags = LINUX_SS_DISABLE as u32;
        self.alt_stack._padding = 0;
        self.alt_stack.size = 0;
        for frame in &mut self.frames {
            frame.regs.fill(0);
            frame.return_pc = 0;
            frame.previous_mask = 0;
            frame.user_sp = 0;
            frame.previous_stack_flags = LINUX_SS_DISABLE;
            frame.restart = None;
        }
        self.timer_notifications.fill(None);
        self.frame_depth = 0;
        self.sigreturn_requested = false;
        self.signal_wait = None;
        self.restart_block = None;
        self.suspend_restore_mask = None;
    }

    #[cfg_attr(target_os = "none", allow(dead_code))]
    pub(crate) fn peek_unblocked(&self) -> Option<LinuxPendingSignal> {
        self.pending
            .peek_eligible(|signum| self.mask & linux_signal_bit(signum) == 0)
    }

    pub(crate) fn pending_mask(&self) -> u64 {
        self.pending.pending_mask()
    }

    pub(crate) fn queue(
        &mut self,
        record: LinuxPendingSignal,
    ) -> Result<(), LinuxSignalRouteError> {
        self.pending.queue(record)
    }

    #[cfg(not(target_os = "none"))]
    pub(crate) fn take_unblocked(&mut self) -> Option<LinuxPendingSignal> {
        self.pending
            .take_eligible(|signum| self.mask & linux_signal_bit(signum) == 0)
    }

    pub(crate) fn take_unblocked_reserved(
        &mut self,
    ) -> Option<(LinuxPendingSignal, LinuxPendingSignalReservation)> {
        self.pending
            .take_eligible_reserved(|signum| self.mask & linux_signal_bit(signum) == 0)
    }

    #[allow(dead_code)]
    pub(crate) fn matching_signum(&self, wait_mask: u64) -> Option<usize> {
        self.pending
            .peek_matching(wait_mask)
            .map(|record| record.signum)
    }

    pub(crate) fn peek_matching(&self, wait_mask: u64) -> Option<LinuxPendingSignal> {
        self.pending.peek_matching(wait_mask)
    }

    #[cfg(not(target_os = "none"))]
    pub(crate) fn take_matching(&mut self, wait_mask: u64) -> Option<LinuxPendingSignal> {
        self.pending.take_matching(wait_mask)
    }

    pub(crate) fn install_signal_wait(&mut self, wait: LinuxSignalWait) -> bool {
        if wait.outcome != LinuxSignalWaitOutcome::Waiting || self.signal_wait.is_some() {
            return false;
        }
        self.signal_wait = Some(wait);
        true
    }

    /// PR-A3 model W1 (`verification/signal/signal_wake.c` `waiter_prepare`).
    pub(crate) fn prepare_signal_wait_pending(
        &self,
        wait_mask: u64,
        process_pending: Option<LinuxPendingSignal>,
    ) -> Option<(LinuxPendingSignalSource, LinuxPendingSignal)> {
        select_linux_pending_signal(self.peek_matching(wait_mask), process_pending)
    }

    pub(crate) fn signal_wait_accepts(&self, signum: usize) -> bool {
        self.signal_wait
            .as_ref()
            .map(|wait| wait.accepts(signum))
            .unwrap_or(false)
    }

    pub(crate) fn complete_signal_wait(
        &mut self,
        record: LinuxPendingSignal,
        source: LinuxPendingSignalSource,
        reservation: LinuxPendingSignalReservation,
    ) -> bool {
        let Some(wait) = self.signal_wait.as_mut() else {
            return false;
        };
        if wait.previous_mask.is_some() || !wait.accepts(record.signum) {
            return false;
        }
        wait.signal = record;
        wait.signal_source = Some(source);
        wait.signal_reservation = Some(reservation);
        wait.outcome = LinuxSignalWaitOutcome::Signal;
        true
    }

    pub(crate) fn timed_wait_interrupted_by(&self, signum: usize) -> bool {
        self.signal_wait
            .as_ref()
            .map(|wait| {
                wait.previous_mask.is_none()
                    && wait.outcome == LinuxSignalWaitOutcome::Waiting
                    && !wait.accepts(signum)
                    && self.mask & linux_signal_bit(signum) == 0
            })
            .unwrap_or(false)
    }

    pub(crate) fn interrupt_timed_signal_wait(&mut self, signum: usize) -> bool {
        if !self.timed_wait_interrupted_by(signum) {
            return false;
        }
        let Some(wait) = self.signal_wait.as_mut() else {
            return false;
        };
        wait.outcome = LinuxSignalWaitOutcome::Interrupted;
        true
    }

    pub(crate) fn interrupt_signal_suspend(&mut self, signum: usize) -> bool {
        let Some(wait) = self.signal_wait.as_mut() else {
            return false;
        };
        if wait.previous_mask.is_none() || !wait.accepts(signum) {
            return false;
        }
        wait.outcome = LinuxSignalWaitOutcome::Interrupted;
        true
    }

    pub(crate) fn expire_signal_wait(&mut self, now: u64) -> bool {
        let Some(wait) = self.signal_wait.as_mut() else {
            return false;
        };
        if wait.previous_mask.is_some()
            || wait.outcome != LinuxSignalWaitOutcome::Waiting
            || !wait.deadline.is_some_and(|deadline| deadline <= now)
        {
            return false;
        }
        wait.outcome = LinuxSignalWaitOutcome::TimedOut;
        true
    }

    pub(crate) fn take_signal_wait_outcome(&mut self) -> Option<LinuxSignalWait> {
        if self
            .signal_wait
            .as_ref()
            .map(|wait| wait.outcome == LinuxSignalWaitOutcome::Waiting)
            .unwrap_or(true)
        {
            return None;
        }
        let wait = self.signal_wait.take()?;
        if wait.outcome == LinuxSignalWaitOutcome::Interrupted {
            self.suspend_restore_mask = wait.previous_mask;
        }
        Some(wait)
    }

    pub(crate) fn cancel_signal_wait(&mut self) -> bool {
        let Some(wait) = self.signal_wait.take() else {
            return false;
        };
        if let Some(previous_mask) = wait.previous_mask {
            self.mask = previous_mask;
        }
        true
    }

    pub(crate) fn take_suspend_restore_mask(&mut self) -> Option<u64> {
        self.suspend_restore_mask.take()
    }

    pub(crate) fn install_restart_block(&mut self, restart: LinuxRestartBlock) -> bool {
        if let Some(current) = self.restart_block {
            if current.syscall_number == restart.syscall_number
                && current.arguments == restart.arguments
                && current.svc_address == restart.svc_address
            {
                return true;
            }
        }
        self.restart_block = Some(restart);
        true
    }

    pub(crate) fn set_restart_timeout(&mut self, timeout: LinuxRestartTimeout) -> bool {
        let Some(restart) = self.restart_block.as_mut() else {
            return false;
        };
        restart.timeout = timeout;
        true
    }

    pub(crate) fn restart_timeout(&self) -> Option<LinuxRestartTimeout> {
        self.restart_block.map(|restart| restart.timeout)
    }

    pub(crate) fn clear_restart_block(&mut self) -> bool {
        self.restart_block.take().is_some()
    }

    pub(crate) fn take_restart_for_signal(
        &mut self,
        restart_action: bool,
    ) -> Option<LinuxRestartBlock> {
        let restart = self.restart_block.take();
        restart_action.then_some(restart).flatten()
    }

    pub(crate) fn requeue_front(
        &mut self,
        record: LinuxPendingSignal,
    ) -> Result<(), LinuxSignalRouteError> {
        self.pending.requeue_front(record)
    }

    pub(crate) fn discard(&mut self, signum: usize) {
        self.pending.discard(signum);
    }

    pub(crate) fn push_frame(&mut self, frame: LinuxSignalFrame) -> Option<usize> {
        if self.frame_depth >= LINUX_SIGNAL_FRAME_LIMIT {
            return None;
        }
        let depth = self.frame_depth;
        self.frames[depth] = frame;
        self.frame_depth += 1;
        Some(depth)
    }

    pub(crate) fn defer_timer_notification(
        &mut self,
        frame_depth: usize,
        timer_identity: Option<(usize, u32)>,
    ) -> bool {
        if frame_depth >= self.frame_depth || frame_depth >= self.timer_notifications.len() {
            return false;
        }
        self.timer_notifications[frame_depth] = timer_identity;
        true
    }

    pub(crate) fn request_sigreturn(&mut self) -> bool {
        if self.frame_depth == 0 {
            return false;
        }
        self.sigreturn_requested = true;
        true
    }

    #[cfg(not(target_os = "none"))]
    pub(crate) fn take_requested_frame(&mut self) -> Option<LinuxSignalFrame> {
        self.take_requested_frame_with_timer_notification()
            .map(|(frame, _)| frame)
    }

    pub(crate) fn take_requested_frame_with_timer_notification(
        &mut self,
    ) -> Option<(LinuxSignalFrame, Option<(usize, u32)>)> {
        if !self.sigreturn_requested {
            return None;
        }
        self.sigreturn_requested = false;
        if self.frame_depth == 0 {
            return None;
        }
        self.frame_depth -= 1;
        let frame = self.frames[self.frame_depth];
        self.frames[self.frame_depth] = LinuxSignalFrame::EMPTY;
        let timer_identity = self.timer_notifications[self.frame_depth].take();
        if let Some(restart) = frame.restart {
            self.install_restart_block(restart);
        }
        Some((frame, timer_identity))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxSignalRouteError {
    NoSuchTask,
    InvalidSignal,
    InvalidReservation,
    QueueFull,
}

pub(crate) struct LinuxTaskTable<const N: usize> {
    tasks: [LinuxTaskCore; N],
    signal_states: [LinuxTaskSignalState; N],
    sleep_waits: [Option<LinuxSleepWait>; N],
    sleep_expiry_cursor: usize,
    sched_params: [LinuxTaskSchedParam; N],
    clear_child_tids: [usize; N],
    next_tid: usize,
    exhausted: bool,
}

impl<const N: usize> LinuxTaskTable<N> {
    pub(crate) const fn new() -> Self {
        Self {
            tasks: [LinuxTaskCore::EMPTY; N],
            signal_states: [LinuxTaskSignalState::new(); N],
            sleep_waits: [None; N],
            sleep_expiry_cursor: 0,
            sched_params: [LinuxTaskSchedParam::DEFAULT; N],
            clear_child_tids: [0; N],
            next_tid: LINUX_ROOT_TID + 1,
            exhausted: false,
        }
    }

    pub(crate) fn register_root(
        &mut self,
        scheduler_thread: usize,
    ) -> Result<usize, LinuxTaskError> {
        if self
            .tasks
            .iter()
            .any(|task| task.state != LinuxTaskState::Empty && task.tid == LINUX_ROOT_TID)
        {
            return Err(LinuxTaskError::DuplicateRoot);
        }
        let Some(slot) = self
            .tasks
            .iter()
            .position(|task| task.state == LinuxTaskState::Empty)
        else {
            return Err(LinuxTaskError::Capacity);
        };
        self.tasks[slot] = LinuxTaskCore {
            tid: LINUX_ROOT_TID,
            tgid: LINUX_ROOT_TID,
            scheduler_thread,
            state: LinuxTaskState::Runnable,
            block_reason: LinuxBlockReason::None,
        };
        self.signal_states[slot].reset_in_place();
        self.sleep_waits[slot] = None;
        self.sched_params[slot] = LinuxTaskSchedParam::DEFAULT;
        self.clear_child_tids[slot] = 0;
        Ok(LINUX_ROOT_TID)
    }

    pub(crate) fn reserve_child(
        &mut self,
        tgid: usize,
        scheduler_thread: usize,
    ) -> Option<LinuxTaskReservation> {
        if self.exhausted {
            return None;
        }
        let slot = self
            .tasks
            .iter()
            .position(|task| task.state == LinuxTaskState::Empty)?;
        let Some((tid, following_tid)) = linux_task_tid_allocation(self.next_tid) else {
            self.exhausted = true;
            return None;
        };
        let reservation = LinuxTaskReservation {
            slot,
            tid,
            scheduler_thread,
        };
        if let Some(next_tid) = following_tid {
            self.next_tid = next_tid;
        } else {
            self.exhausted = true;
        }
        self.tasks[slot] = LinuxTaskCore {
            tid: reservation.tid,
            tgid,
            scheduler_thread,
            state: LinuxTaskState::Starting,
            block_reason: LinuxBlockReason::None,
        };
        self.signal_states[slot].reset_in_place();
        self.sleep_waits[slot] = None;
        self.sched_params[slot] = LinuxTaskSchedParam::DEFAULT;
        self.clear_child_tids[slot] = 0;
        Some(reservation)
    }

    pub(crate) fn inherit_signal_mask(
        &mut self,
        reservation: LinuxTaskReservation,
        parent_scheduler_thread: usize,
    ) -> bool {
        let Some(parent_slot) = self.tasks.iter().position(|task| {
            Self::is_live(*task) && task.scheduler_thread == parent_scheduler_thread
        }) else {
            return false;
        };
        let Some(child) = self.tasks.get(reservation.slot).copied() else {
            return false;
        };
        if child.state != LinuxTaskState::Starting
            || child.tid != reservation.tid
            || child.scheduler_thread != reservation.scheduler_thread
            || child.tgid != self.tasks[parent_slot].tgid
        {
            return false;
        }

        let parent_mask = self.signal_states[parent_slot].mask;
        self.signal_states[reservation.slot].reset_in_place();
        self.signal_states[reservation.slot].mask = parent_mask;
        true
    }

    pub(crate) fn inherit_sched_param(
        &mut self,
        reservation: LinuxTaskReservation,
        parent_scheduler_thread: usize,
    ) -> bool {
        let Some(parent_slot) = self.tasks.iter().position(|task| {
            Self::is_live(*task) && task.scheduler_thread == parent_scheduler_thread
        }) else {
            return false;
        };
        let Some(child) = self.tasks.get(reservation.slot).copied() else {
            return false;
        };
        if child.state != LinuxTaskState::Starting
            || child.tid != reservation.tid
            || child.scheduler_thread != reservation.scheduler_thread
            || child.tgid != self.tasks[parent_slot].tgid
        {
            return false;
        }

        self.sched_params[reservation.slot] = self.sched_params[parent_slot];
        true
    }

    pub(crate) fn publish(&mut self, reservation: LinuxTaskReservation) -> bool {
        let Some(task) = self.tasks.get_mut(reservation.slot) else {
            return false;
        };
        if !smros_linux_task_publish_transition_allowed_body!(
            task.state,
            LinuxTaskState::Runnable,
            LinuxTaskState::Starting,
            LinuxTaskState::Runnable
        ) || task.tid != reservation.tid
            || task.scheduler_thread != reservation.scheduler_thread
        {
            return false;
        }
        task.state = LinuxTaskState::Runnable;
        true
    }

    pub(crate) fn rollback(&mut self, reservation: LinuxTaskReservation) -> bool {
        let Some(task) = self.tasks.get_mut(reservation.slot) else {
            return false;
        };
        if !matches!(
            task.state,
            LinuxTaskState::Starting | LinuxTaskState::Runnable
        ) || task.tid != reservation.tid
            || task.scheduler_thread != reservation.scheduler_thread
        {
            return false;
        }
        *task = LinuxTaskCore::EMPTY;
        self.signal_states[reservation.slot].reset_in_place();
        self.sleep_waits[reservation.slot] = None;
        self.sched_params[reservation.slot] = LinuxTaskSchedParam::DEFAULT;
        self.clear_child_tids[reservation.slot] = 0;
        true
    }

    pub(crate) fn by_tid(&self, tid: usize) -> Option<LinuxTaskCore> {
        self.tasks
            .iter()
            .copied()
            .find(|task| Self::is_published(*task) && task.tid == tid)
    }

    pub(crate) fn by_scheduler(&self, scheduler_thread: usize) -> Option<LinuxTaskCore> {
        self.tasks
            .iter()
            .copied()
            .find(|task| Self::is_published(*task) && task.scheduler_thread == scheduler_thread)
    }

    /// Bind `pid` to `scheduler_thread` for kernel-thread Linux dispatch.
    ///
    /// posix/sectest reset can leave this scheduler slot empty or pointing at
    /// an EL0 root. Always attach the dispatch pid so `testsc` can reinstall
    /// its deferred brk mapping.
    pub(crate) fn bind_dispatch_identity(
        &mut self,
        pid: usize,
        scheduler_thread: usize,
    ) -> Result<usize, LinuxTaskError> {
        if pid == 0 || scheduler_thread == 0 {
            return Err(LinuxTaskError::InvalidTransition);
        }
        if let Some(slot) = self
            .tasks
            .iter()
            .position(|task| Self::is_published(*task) && task.scheduler_thread == scheduler_thread)
        {
            self.clear_stale_dispatch_tid(pid, slot);
            self.tasks[slot].tid = pid;
            self.tasks[slot].tgid = pid;
            self.tasks[slot].state = LinuxTaskState::Runnable;
            self.tasks[slot].block_reason = LinuxBlockReason::None;
            self.signal_states[slot].reset_in_place();
            self.sleep_waits[slot] = None;
            self.sched_params[slot] = LinuxTaskSchedParam::DEFAULT;
            self.clear_child_tids[slot] = 0;
            return Ok(pid);
        }
        self.clear_stale_dispatch_tid(pid, usize::MAX);
        let slot = self
            .tasks
            .iter()
            .position(|task| task.state == LinuxTaskState::Empty)
            .ok_or(LinuxTaskError::Capacity)?;
        self.tasks[slot] = LinuxTaskCore {
            tid: pid,
            tgid: pid,
            scheduler_thread,
            state: LinuxTaskState::Runnable,
            block_reason: LinuxBlockReason::None,
        };
        self.signal_states[slot].reset_in_place();
        self.sleep_waits[slot] = None;
        self.sched_params[slot] = LinuxTaskSchedParam::DEFAULT;
        self.clear_child_tids[slot] = 0;
        Ok(pid)
    }

    fn clear_stale_dispatch_tid(&mut self, pid: usize, keep_slot: usize) {
        let mut index = 0usize;
        while index < self.tasks.len() {
            if index != keep_slot
                && Self::is_published(self.tasks[index])
                && self.tasks[index].tid == pid
            {
                self.tasks[index] = LinuxTaskCore::EMPTY;
                self.signal_states[index].reset_in_place();
                self.sleep_waits[index] = None;
                self.sched_params[index] = LinuxTaskSchedParam::DEFAULT;
                self.clear_child_tids[index] = 0;
            }
            index += 1;
        }
    }

    pub(crate) fn sched_param(
        &self,
        tid: usize,
        scheduler_thread: usize,
    ) -> Option<LinuxTaskSchedParam> {
        let slot = self.task_slot(tid, scheduler_thread)?;
        self.sched_params.get(slot).copied()
    }

    pub(crate) fn set_sched_param(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
        param: LinuxTaskSchedParam,
    ) -> bool {
        let Some(slot) = self.task_slot_index(tid, scheduler_thread) else {
            return false;
        };
        if self.tasks[slot].state == LinuxTaskState::Empty {
            return false;
        }
        self.sched_params[slot] = param;
        true
    }

    pub(crate) fn child_waiters(&self, tgid: usize) -> alloc::vec::Vec<LinuxTaskCore> {
        let mut waiters = alloc::vec::Vec::new();
        for task in self.tasks.iter().copied() {
            if task.tgid == tgid
                && task.state == LinuxTaskState::Blocked
                && task.block_reason == LinuxBlockReason::ChildWait
            {
                waiters.push(task);
            }
        }
        waiters
    }

    #[cfg(not(target_os = "none"))]
    pub(crate) fn signal_state(
        &self,
        tid: usize,
        scheduler_thread: usize,
    ) -> Option<&LinuxTaskSignalState> {
        let slot = self.task_slot(tid, scheduler_thread)?;
        self.signal_states.get(slot)
    }

    #[allow(dead_code)]
    pub(crate) fn signal_state_mut(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
    ) -> Option<&mut LinuxTaskSignalState> {
        let slot = self.task_slot(tid, scheduler_thread)?;
        self.signal_states.get_mut(slot)
    }

    pub(crate) fn signal_state_by_scheduler_mut(
        &mut self,
        scheduler_thread: usize,
    ) -> Option<(usize, &mut LinuxTaskSignalState, LinuxTaskCore)> {
        let slot = self
            .tasks
            .iter()
            .position(|task| Self::is_live(*task) && task.scheduler_thread == scheduler_thread)?;
        Some((slot, &mut self.signal_states[slot], self.tasks[slot]))
    }

    pub(crate) fn route_signal(
        &mut self,
        tgid: Option<usize>,
        tid: usize,
        record: LinuxPendingSignal,
    ) -> Result<LinuxTaskCore, LinuxSignalRouteError> {
        let slot = self
            .tasks
            .iter()
            .position(|task| {
                Self::is_live(*task)
                    && task.tid == tid
                    && tgid.map(|expected| task.tgid == expected).unwrap_or(true)
            })
            .ok_or(LinuxSignalRouteError::NoSuchTask)?;
        let task = self.tasks[slot];
        if record.signum != 0 {
            self.signal_states[slot].queue(record)?;
        }
        Ok(task)
    }

    pub(crate) fn route_signal_and_complete_wait(
        &mut self,
        tgid: Option<usize>,
        tid: usize,
        record: LinuxPendingSignal,
    ) -> Result<(LinuxTaskCore, Option<LinuxBlockReason>), LinuxSignalRouteError> {
        let slot = self
            .tasks
            .iter()
            .position(|task| {
                Self::is_live(*task)
                    && task.tid == tid
                    && tgid.map(|expected| task.tgid == expected).unwrap_or(true)
            })
            .ok_or(LinuxSignalRouteError::NoSuchTask)?;
        let task = self.tasks[slot];
        if record.signum == 0 {
            return Ok((task, None));
        }
        let signal_state = &mut self.signal_states[slot];
        if signal_state.signal_wait_accepts(record.signum) {
            if signal_state
                .signal_wait
                .is_some_and(|wait| wait.previous_mask.is_none())
            {
                let Some(reservation) = signal_state.pending.reserve_direct(record)? else {
                    return Ok((task, None));
                };
                if signal_state.complete_signal_wait(
                    record,
                    LinuxPendingSignalSource::Task,
                    reservation,
                ) {
                    return Ok((task, Some(LinuxBlockReason::SignalWait)));
                }
                signal_state
                    .pending
                    .rollback_reservation(reservation, record)?;
            } else {
                signal_state.queue(record)?;
                if !signal_state.interrupt_signal_suspend(record.signum) {
                    return Ok((task, None));
                }
                return Ok((task, Some(LinuxBlockReason::SignalSuspend)));
            }
        }
        if signal_state.timed_wait_interrupted_by(record.signum) {
            signal_state.queue(record)?;
            if signal_state.interrupt_timed_signal_wait(record.signum) {
                return Ok((task, Some(LinuxBlockReason::SignalWait)));
            }
            return Ok((task, None));
        }
        signal_state.queue(record)?;
        Ok((task, None))
    }

    pub(crate) fn signal_wait_target_for(&self, tgid: usize, signum: usize) -> Option<LinuxTaskCore> {
        let matching =
            self.tasks
                .iter()
                .zip(self.signal_states.iter())
                .find_map(|(task, signal_state)| {
                    (Self::is_live(*task)
                        && task.tgid == tgid
                        && signal_state.signal_wait_accepts(signum))
                    .then_some(*task)
                });
        matching.or_else(|| {
            self.tasks
                .iter()
                .zip(self.signal_states.iter())
                .find_map(|(task, signal_state)| {
                    (Self::is_live(*task)
                        && task.tgid == tgid
                        && signal_state.timed_wait_interrupted_by(signum))
                    .then_some(*task)
                })
        })
    }

    pub(crate) fn accepting_signal_wait_target_for(
        &self,
        tgid: usize,
        signum: usize,
    ) -> Option<LinuxTaskCore> {
        self.tasks
            .iter()
            .zip(self.signal_states.iter())
            .find_map(|(task, signal_state)| {
                (Self::is_live(*task)
                    && task.tgid == tgid
                    && signal_state.signal_wait_accepts(signum)
                    && signal_state
                        .signal_wait
                        .is_some_and(|wait| wait.previous_mask.is_none()))
                .then_some(*task)
            })
    }

    pub(crate) fn handoff_process_pending_signal_for(
        &mut self,
        tgid: usize,
        pending: &mut LinuxPendingSignals,
    ) -> Result<Option<(LinuxTaskCore, LinuxBlockReason)>, LinuxSignalRouteError> {
        let Some(record) = pending.peek_eligible(|signum| {
            self.accepting_signal_wait_target_for(tgid, signum)
                .is_some()
        }) else {
            return Ok(None);
        };
        let Some(target) = self.accepting_signal_wait_target_for(tgid, record.signum) else {
            return Ok(None);
        };
        let Some((record, reservation)) =
            pending.take_matching_reserved(linux_signal_bit(record.signum))
        else {
            return Ok(None);
        };
        let Some(reason) = self.complete_process_signal_wait(
            target.tid,
            target.scheduler_thread,
            record,
            reservation,
        ) else {
            pending.rollback_reservation(reservation, record)?;
            return Ok(None);
        };
        Ok(Some((target, reason)))
    }

    /// model: S0
    pub(crate) fn route_process_signal(
        &mut self,
        tgid: usize,
        record: LinuxPendingSignal,
        pending: &mut LinuxPendingSignals,
        select_interrupt_target: impl FnOnce(&Self, usize, usize) -> Option<LinuxTaskCore>,
    ) -> Result<LinuxProcessSignalRoute, LinuxSignalRouteError> {
        if let Some(target) = self.signal_wait_target_for(tgid, record.signum) {
            let suspend = self
                .task_slot(target.tid, target.scheduler_thread)
                .and_then(|slot| self.signal_states[slot].signal_wait)
                .is_some_and(|wait| wait.previous_mask.is_some());
            if suspend {
                pending.queue(record)?;
            } else if let Some(reservation) = pending.reserve_direct(record)? {
                if let Some(reason) = self.complete_process_signal_wait(
                    target.tid,
                    target.scheduler_thread,
                    record,
                    reservation,
                ) {
                    return Ok(LinuxProcessSignalRoute::CompletedWait {
                        tid: target.tid,
                        scheduler_thread: target.scheduler_thread,
                        reason,
                    });
                }
                pending.rollback_reservation(reservation, record)?;
            }
            if let Some(reason) = self.interrupt_process_signal_wait(
                target.tid,
                target.scheduler_thread,
                record.signum,
            ) {
                return Ok(LinuxProcessSignalRoute::CompletedWait {
                    tid: target.tid,
                    scheduler_thread: target.scheduler_thread,
                    reason,
                });
            }
            return Ok(LinuxProcessSignalRoute::Done);
        }
        pending.queue(record)?;
        if let Some(target) = select_interrupt_target(self, tgid, record.signum) {
            return Ok(LinuxProcessSignalRoute::Interrupt(target));
        }
        Ok(LinuxProcessSignalRoute::Done)
    }

    #[cfg(not(target_os = "none"))]
    pub(crate) fn signal_wait_target(&self, signum: usize) -> Option<LinuxTaskCore> {
        self.signal_wait_target_for(LINUX_ROOT_TID, signum)
    }

    #[cfg(not(target_os = "none"))]
    pub(crate) fn handoff_process_pending_signal(
        &mut self,
        pending: &mut LinuxPendingSignals,
    ) -> Result<Option<(LinuxTaskCore, LinuxBlockReason)>, LinuxSignalRouteError> {
        self.handoff_process_pending_signal_for(LINUX_ROOT_TID, pending)
    }

    pub(crate) fn complete_process_signal_wait(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
        record: LinuxPendingSignal,
        reservation: LinuxPendingSignalReservation,
    ) -> Option<LinuxBlockReason> {
        let slot = self.task_slot(tid, scheduler_thread)?;
        let signal_state = &mut self.signal_states[slot];
        if signal_state.complete_signal_wait(
            record,
            LinuxPendingSignalSource::Process,
            reservation,
        ) {
            return Some(LinuxBlockReason::SignalWait);
        }
        None
    }

    pub(crate) fn interrupt_process_signal_wait(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
        signum: usize,
    ) -> Option<LinuxBlockReason> {
        let slot = self.task_slot(tid, scheduler_thread)?;
        let signal_state = &mut self.signal_states[slot];
        if signal_state.interrupt_timed_signal_wait(signum) {
            return Some(LinuxBlockReason::SignalWait);
        }
        if signal_state.interrupt_signal_suspend(signum) {
            return Some(LinuxBlockReason::SignalSuspend);
        }
        None
    }

    #[allow(dead_code)]
    pub(crate) fn expire_signal_waits(
        &mut self,
        now: u64,
    ) -> [Option<(usize, usize, LinuxBlockReason)>; N] {
        let mut expired = [None; N];
        let mut expired_len = 0usize;
        for (task, signal_state) in self.tasks.iter().zip(self.signal_states.iter_mut()) {
            if signal_state.expire_signal_wait(now) {
                expired[expired_len] = Some((
                    task.tid,
                    task.scheduler_thread,
                    LinuxBlockReason::SignalWait,
                ));
                expired_len += 1;
            }
        }
        expired
    }

    pub(crate) fn expire_one_signal_wait(
        &mut self,
        now: u64,
    ) -> Option<(usize, usize, LinuxBlockReason)> {
        for index in 0..N {
            let task = self.tasks[index];
            let signal_state = &mut self.signal_states[index];
            if signal_state.expire_signal_wait(now) {
                return Some((task.tid, task.scheduler_thread, LinuxBlockReason::SignalWait));
            }
        }
        None
    }

    pub(crate) fn install_sleep(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
        wait: LinuxSleepWait,
    ) -> bool {
        let Some(slot) = self.task_slot(tid, scheduler_thread) else {
            return false;
        };
        if wait.outcome != LinuxSleepOutcome::Waiting || self.sleep_waits[slot].is_some() {
            return false;
        }
        self.sleep_waits[slot] = Some(wait);
        true
    }

    pub(crate) fn take_sleep_outcome(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
    ) -> Option<LinuxSleepWait> {
        let slot = self.task_slot(tid, scheduler_thread)?;
        match self.sleep_waits[slot] {
            Some(wait) if wait.outcome != LinuxSleepOutcome::Waiting => {
                self.sleep_waits[slot].take()
            }
            Some(_) | None => None,
        }
    }

    pub(crate) fn cancel_sleep(&mut self, tid: usize, scheduler_thread: usize) -> bool {
        let Some(slot) = self.task_slot(tid, scheduler_thread) else {
            return false;
        };
        self.sleep_waits[slot].take().is_some()
    }

    pub(crate) fn interrupt_sleep(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
        signum: usize,
    ) -> bool {
        let Some(slot) = self.task_slot(tid, scheduler_thread) else {
            return false;
        };
        let task = self.tasks[slot];
        let bit = linux_signal_bit(signum);
        if task.state != LinuxTaskState::Blocked
            || task.block_reason != LinuxBlockReason::Sleep
            || bit == 0
            || self.signal_states[slot].mask & bit != 0
        {
            return false;
        }
        let Some(wait) = self.sleep_waits[slot].as_mut() else {
            return false;
        };
        if wait.outcome != LinuxSleepOutcome::Waiting {
            return false;
        }
        wait.outcome = LinuxSleepOutcome::Interrupted;
        true
    }

    #[allow(dead_code)]
    pub(crate) fn expire_sleeps(
        &mut self,
        now: u64,
    ) -> [Option<(usize, usize, LinuxBlockReason)>; N] {
        let mut expired = [None; N];
        let mut expired_len = 0usize;
        for index in 0..N {
            let task = self.tasks[index];
            let Some(wait) = self.sleep_waits[index].as_mut() else {
                continue;
            };
            if task.state == LinuxTaskState::Blocked
                && task.block_reason == LinuxBlockReason::Sleep
                && wait.outcome == LinuxSleepOutcome::Waiting
                && wait.precision_deadline_nanoseconds.is_none()
                && wait.deadline <= now
            {
                wait.outcome = LinuxSleepOutcome::Completed;
                expired[expired_len] = Some((task.tid, task.scheduler_thread, task.block_reason));
                expired_len += 1;
            }
        }
        expired
    }

    #[allow(dead_code)]
    pub(crate) fn expire_one_sleep(
        &mut self,
        now: u64,
    ) -> Option<(usize, usize, LinuxBlockReason)> {
        self.expire_one_sleep_gated(now, &TimerNotifyGateSet::EMPTY, 10_000_000)
            .identity
    }

    /// Expire one coarse sleep, skipping waits that process's notification gate still holds.
    ///
    /// `deferred_tgids` lists processes whose due sleeps were left blocked.
    /// Other processes are never entered in that list.
    pub(crate) fn expire_one_sleep_gated(
        &mut self,
        now: u64,
        gates: &TimerNotifyGateSet,
        tick_nanos: u64,
    ) -> GatedSleepExpiry {
        if N == 0 {
            return GatedSleepExpiry::EMPTY;
        }
        let start = self.sleep_expiry_cursor % N;
        let mut expiry = GatedSleepExpiry::EMPTY;
        for offset in 0..N {
            let index = (start + offset) % N;
            let task = self.tasks[index];
            let Some(wait) = self.sleep_waits[index].as_mut() else {
                continue;
            };
            if task.state == LinuxTaskState::Blocked
                && task.block_reason == LinuxBlockReason::Sleep
                && wait.outcome == LinuxSleepOutcome::Waiting
                && wait.precision_deadline_nanoseconds.is_none()
                && wait.deadline <= now
            {
                if gates.blocks_sleep(task.tgid, wait.wake_monotonic_nanos(tick_nanos)) {
                    expiry.note_tgid(task.tgid);
                    continue;
                }
                wait.outcome = LinuxSleepOutcome::Completed;
                self.sleep_expiry_cursor = (index + 1) % N;
                expiry.identity = Some((task.tid, task.scheduler_thread, task.block_reason));
                return expiry;
            }
        }
        expiry
    }

    #[allow(dead_code)]
    pub(crate) fn expire_precision_sleep(
        &mut self,
        now_nanoseconds: u64,
    ) -> Option<(usize, usize, LinuxBlockReason)> {
        self.expire_precision_sleep_gated(now_nanoseconds, &TimerNotifyGateSet::EMPTY)
            .identity
    }

    pub(crate) fn expire_precision_sleep_gated(
        &mut self,
        now_nanoseconds: u64,
        gates: &TimerNotifyGateSet,
    ) -> GatedSleepExpiry {
        if N == 0 {
            return GatedSleepExpiry::EMPTY;
        }
        let mut expiry = GatedSleepExpiry::EMPTY;
        for index in 0..N {
            let task = self.tasks[index];
            let Some(wait) = self.sleep_waits[index].as_mut() else {
                continue;
            };
            if task.state != LinuxTaskState::Blocked
                || task.block_reason != LinuxBlockReason::Sleep
                || wait.outcome != LinuxSleepOutcome::Waiting
                || !wait
                    .precision_deadline_nanoseconds
                    .is_some_and(|deadline| deadline <= now_nanoseconds)
            {
                continue;
            }
            let deadline = wait.precision_deadline_nanoseconds.unwrap_or(0);
            if gates.blocks_sleep(task.tgid, deadline) {
                expiry.note_tgid(task.tgid);
                continue;
            }
            wait.outcome = LinuxSleepOutcome::Completed;
            expiry.identity = Some((task.tid, task.scheduler_thread, task.block_reason));
            return expiry;
        }
        expiry
    }

    pub(crate) fn next_precision_sleep_deadline(&self) -> Option<u64> {
        self.tasks
            .iter()
            .zip(self.sleep_waits.iter())
            .filter_map(|(task, wait)| {
                if task.state != LinuxTaskState::Blocked
                    || task.block_reason != LinuxBlockReason::Sleep
                    || wait
                        .as_ref()
                        .is_none_or(|wait| wait.outcome != LinuxSleepOutcome::Waiting)
                {
                    return None;
                }
                wait.as_ref()?.precision_deadline_nanoseconds
            })
            .min()
    }

    pub(crate) fn retarget_realtime_sleep_deadlines(
        &mut self,
        realtime_offset_nanoseconds: i64,
        tick_nanoseconds: u64,
    ) {
        for wait in &mut self.sleep_waits {
            let Some(wait) = wait.as_mut() else {
                continue;
            };
            let Some(realtime_nanoseconds) = wait.absolute_realtime_nanoseconds else {
                continue;
            };
            if let Some(deadline) = linux_sleep_realtime_deadline_ticks(
                realtime_nanoseconds,
                realtime_offset_nanoseconds,
                tick_nanoseconds,
            ) {
                wait.deadline = deadline;
            }
        }
    }

    /// Complete due absolute-realtime sleeps the notification gate does not hold.
    ///
    /// A forward clock jump can make a timer and a later sleep due together.
    /// The gate keeps that later sleep blocked until the `SIGEV_THREAD`
    /// helper has run, matching the timer-tick path.
    pub(crate) fn complete_due_realtime_sleeps(
        &mut self,
        now: u64,
        gates: &TimerNotifyGateSet,
        tick_nanoseconds: u64,
    ) -> [Option<(usize, usize, LinuxBlockReason)>; N] {
        let mut expired = [None; N];
        let mut expired_len = 0usize;
        for index in 0..N {
            let task = self.tasks[index];
            let Some(wait) = self.sleep_waits[index].as_mut() else {
                continue;
            };
            if wait.absolute_realtime_nanoseconds.is_none() {
                continue;
            }
            if task.state == LinuxTaskState::Blocked
                && task.block_reason == LinuxBlockReason::Sleep
                && wait.outcome == LinuxSleepOutcome::Waiting
                && wait.deadline <= now
            {
                if gates.blocks_sleep(task.tgid, wait.wake_monotonic_nanos(tick_nanoseconds)) {
                    continue;
                }
                wait.outcome = LinuxSleepOutcome::Completed;
                expired[expired_len] = Some((task.tid, task.scheduler_thread, task.block_reason));
                expired_len += 1;
            }
        }
        expired
    }

    #[allow(dead_code)]
    pub(crate) fn refresh_realtime_sleep_deadlines(
        &mut self,
        now: u64,
        realtime_offset_nanoseconds: i64,
        tick_nanoseconds: u64,
    ) -> [Option<(usize, usize, LinuxBlockReason)>; N] {
        self.retarget_realtime_sleep_deadlines(realtime_offset_nanoseconds, tick_nanoseconds);
        self.complete_due_realtime_sleeps(now, &TimerNotifyGateSet::EMPTY, tick_nanoseconds)
    }

    #[cfg(not(target_os = "none"))]
    pub(crate) fn process_signal_target(&self, signum: usize) -> Option<LinuxTaskCore> {
        let bit = linux_signal_bit(signum);
        if bit == 0 {
            return None;
        }
        self.tasks
            .iter()
            .zip(self.signal_states.iter())
            .find_map(|(task, signal_state)| {
                (Self::is_live(*task) && signal_state.mask & bit == 0).then_some(*task)
            })
    }

    #[cfg(not(target_os = "none"))]
    pub(crate) fn discard_signal(&mut self, signum: usize) {
        for (task, signal_state) in self.tasks.iter().zip(self.signal_states.iter_mut()) {
            if Self::is_live(*task) {
                signal_state.discard(signum);
            }
        }
    }

    pub(crate) fn scheduler_thread_for_reset(&self, slot: usize) -> Option<usize> {
        self.tasks
            .get(slot)
            .and_then(|task| (task.state != LinuxTaskState::Empty).then_some(task.scheduler_thread))
    }

    /// PR-A3 model W1+W2+W3 (`verification/signal/signal_wake.c` `waiter_prepare`).
    /// Peek thread and process pending under this table lock; if none, install
    /// the wait and mark the Linux task blocked.
    pub(crate) fn prepare_signal_wait(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
        wait: LinuxSignalWait,
        replacement_mask: Option<u64>,
        process_pending: Option<LinuxPendingSignal>,
        process_pending_mut: Option<&mut LinuxPendingSignals>,
        reason: LinuxBlockReason,
    ) -> Option<LinuxPrepareSignalWait> {
        if reason != LinuxBlockReason::SignalWait && reason != LinuxBlockReason::SignalSuspend {
            return None;
        }
        let slot = self.task_slot(tid, scheduler_thread)?;
        if self.tasks[slot].state != LinuxTaskState::Runnable {
            return None;
        }
        let wait_mask = wait.wait_mask;
        let previous_mask = self.signal_states[slot].mask;
        if let Some(mask) = replacement_mask {
            self.signal_states[slot].mask = mask;
        }
        if let Some((source, record)) = self.signal_states[slot]
            .prepare_signal_wait_pending(wait_mask, process_pending)
        {
            if reason == LinuxBlockReason::SignalSuspend {
                // Match install + interrupt_signal_suspend + take_signal_wait_outcome:
                // the handler runs under the sigsuspend mask; sigreturn restores previous.
                self.signal_states[slot].suspend_restore_mask = wait.previous_mask;
                return Some(LinuxPrepareSignalWait::Pending { source, record });
            }
            if source == LinuxPendingSignalSource::Process {
                if let Some(pending) = process_pending_mut {
                    if let Some((record, reservation)) =
                        pending.take_matching_reserved(linux_signal_bit(record.signum))
                    {
                        self.signal_states[slot].mask = previous_mask;
                        return Some(LinuxPrepareSignalWait::Taken {
                            source,
                            record,
                            reservation,
                        });
                    }
                }
            }
            self.signal_states[slot].mask = previous_mask;
            return Some(LinuxPrepareSignalWait::Pending { source, record });
        }
        if !self.signal_states[slot].install_signal_wait(wait) {
            self.signal_states[slot].mask = previous_mask;
            return None;
        }
        if !self.block(tid, scheduler_thread, reason) {
            let _ = self.signal_states[slot].cancel_signal_wait();
            self.signal_states[slot].mask = previous_mask;
            return None;
        }
        Some(LinuxPrepareSignalWait::Installed)
    }

    pub(crate) fn abort_signal_wait(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
    ) -> Option<LinuxSignalWait> {
        let slot = self.task_slot(tid, scheduler_thread)?;
        let decided = self.signal_states[slot].take_signal_wait_outcome();
        if decided.is_none() {
            let _ = self.signal_states[slot].cancel_signal_wait();
        }
        let _ = self.wake(tid, scheduler_thread);
        decided
    }

    /// model: S2
    pub(crate) fn reblock_signal_wait(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
        reason: LinuxBlockReason,
    ) -> bool {
        let Some(slot) = self.task_slot(tid, scheduler_thread) else {
            return false;
        };
        let waiting = self.signal_states[slot]
            .signal_wait
            .is_some_and(|wait| wait.outcome == LinuxSignalWaitOutcome::Waiting);
        if !waiting {
            return false;
        }
        if self.tasks[slot].state == LinuxTaskState::Blocked {
            return true;
        }
        self.block(tid, scheduler_thread, reason)
    }

    pub(crate) fn commit_wake(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
        reason: LinuxBlockReason,
    ) -> bool {
        let Some(task) = self.by_tid(tid) else {
            return false;
        };
        if task.scheduler_thread != scheduler_thread
            || task.state != LinuxTaskState::Blocked
            || task.block_reason != reason
        {
            return false;
        }
        self.wake(tid, scheduler_thread)
    }

    pub(crate) fn block(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
        reason: LinuxBlockReason,
    ) -> bool {
        let Some(task) = self.task_for_transition(tid, scheduler_thread) else {
            return false;
        };
        match linux_runtime_block_core(
            task.state == LinuxTaskState::Runnable,
            reason == LinuxBlockReason::None,
            LinuxTaskState::Blocked,
            reason,
        ) {
            Some((state, next_reason)) => {
                task.state = state;
                task.block_reason = next_reason;
                true
            }
            None => false,
        }
    }

    pub(crate) fn wake(&mut self, tid: usize, scheduler_thread: usize) -> bool {
        let Some(task) = self.task_for_transition(tid, scheduler_thread) else {
            return false;
        };
        match linux_runtime_wake_core(
            task.state == LinuxTaskState::Blocked,
            LinuxTaskState::Runnable,
            LinuxBlockReason::None,
        ) {
            Some((state, next_reason)) => {
                task.state = state;
                task.block_reason = next_reason;
                true
            }
            None => false,
        }
    }

    pub(crate) fn set_clear_child_tid(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
        address: usize,
    ) -> bool {
        let Some(slot) = self.task_slot(tid, scheduler_thread) else {
            return false;
        };
        self.clear_child_tids[slot] = address;
        true
    }

    pub(crate) fn exit_with_clear_child_tid(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
    ) -> Option<usize> {
        let slot = self.task_slot(tid, scheduler_thread)?;
        let task = &mut self.tasks[slot];
        task.state = LinuxTaskState::Exited;
        task.block_reason = LinuxBlockReason::None;
        self.signal_states[slot].reset_in_place();
        self.sleep_waits[slot] = None;
        Some(core::mem::replace(&mut self.clear_child_tids[slot], 0))
    }

    #[cfg(not(target_os = "none"))]
    pub(crate) fn begin_child_exit_by_scheduler(
        &mut self,
        scheduler_thread: usize,
    ) -> Option<LinuxChildExitTransition> {
        let task = self.by_scheduler(scheduler_thread)?;
        let slot = self.task_slot_index(task.tid, scheduler_thread)?;
        let clear_child_tid = self.exit_with_clear_child_tid(task.tid, scheduler_thread)?;
        Some(LinuxChildExitTransition {
            task,
            slot,
            clear_child_tid,
            disposition: LinuxChildExitDisposition::ScheduleWithoutEl0Return,
        })
    }

    pub(crate) fn exit(&mut self, tid: usize, scheduler_thread: usize) -> bool {
        self.exit_with_clear_child_tid(tid, scheduler_thread)
            .is_some()
    }

    pub(crate) fn retire(&mut self, tid: usize, scheduler_thread: usize) -> bool {
        let Some(slot) = self.task_slot_index(tid, scheduler_thread) else {
            return false;
        };
        if self.tasks[slot].state != LinuxTaskState::Exited {
            return false;
        }
        self.tasks[slot] = LinuxTaskCore::EMPTY;
        self.signal_states[slot].reset_in_place();
        self.sleep_waits[slot] = None;
        self.sched_params[slot] = LinuxTaskSchedParam::DEFAULT;
        self.clear_child_tids[slot] = 0;
        true
    }

    pub(crate) fn reset(&mut self) {
        self.tasks.fill(LinuxTaskCore::EMPTY);
        for signal_state in &mut self.signal_states {
            signal_state.reset_in_place();
        }
        self.sleep_waits.fill(None);
        self.sleep_expiry_cursor = 0;
        self.sched_params.fill(LinuxTaskSchedParam::DEFAULT);
        self.clear_child_tids.fill(0);
    }

    fn is_published(task: LinuxTaskCore) -> bool {
        task.state != LinuxTaskState::Empty && task.state != LinuxTaskState::Starting
    }

    fn is_live(task: LinuxTaskCore) -> bool {
        task.state == LinuxTaskState::Runnable || task.state == LinuxTaskState::Blocked
    }

    fn task_slot(&self, tid: usize, scheduler_thread: usize) -> Option<usize> {
        self.tasks.iter().position(|task| {
            Self::is_live(*task) && task.tid == tid && task.scheduler_thread == scheduler_thread
        })
    }

    fn task_slot_index(&self, tid: usize, scheduler_thread: usize) -> Option<usize> {
        self.tasks
            .iter()
            .position(|task| task.tid == tid && task.scheduler_thread == scheduler_thread)
    }

    fn task_for_transition(
        &mut self,
        tid: usize,
        scheduler_thread: usize,
    ) -> Option<&mut LinuxTaskCore> {
        self.tasks.iter_mut().find(|task| {
            Self::is_published(**task)
                && task.tid == tid
                && task.scheduler_thread == scheduler_thread
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxWakeOutcome {
    NotBlocked,
    Woken,
    TokenPosted,
    Deferred,
}

impl LinuxWakeOutcome {
    pub(crate) const fn committed(self) -> bool {
        !matches!(self, Self::NotBlocked)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinuxSchedWakeKind {
    Woke,
    TokenPosted,
    Refused,
}

/// MUT_PRECHECK: a wake that arrives before the waiter is Blocked is dropped.
#[allow(unused_macros)]
macro_rules! smros_signal_wake_precheck_allows_body {
    ($blocked:expr) => {{
        $blocked
    }};
}

/// Map `commit_wake` plus one `wake_or_post_token` result.
/// `wake_signal_waiter` still posts a token when `commit` is false.
pub(crate) const fn signal_waiter_wake_outcome(
    commit: bool,
    sched: LinuxSchedWakeKind,
) -> LinuxWakeOutcome {
    match sched {
        LinuxSchedWakeKind::Woke => LinuxWakeOutcome::Woken,
        LinuxSchedWakeKind::TokenPosted => LinuxWakeOutcome::TokenPosted,
        LinuxSchedWakeKind::Refused => {
            if commit {
                LinuxWakeOutcome::Deferred
            } else {
                LinuxWakeOutcome::NotBlocked
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SignalWaitPoll<T> {
    Break(T),
    ReturnEintr { decided: Option<T> },
    Respin,
}

/// Decision after a signal-wait wake: take the outcome, EINTR on root timeout
/// (caller must still rollback/commit `decided`), or reblock and spin.
pub(crate) fn poll_signal_wait_after_wake<T>(
    outcome: Option<T>,
    root_timeout_armed: bool,
    abort_result: Option<T>,
) -> SignalWaitPoll<T> {
    match outcome {
        Some(wait) => SignalWaitPoll::Break(wait),
        None if root_timeout_armed => SignalWaitPoll::ReturnEintr {
            decided: abort_result,
        },
        None => SignalWaitPoll::Respin,
    }
}

/// Root-timeout EINTR must abort after a None take so a sender that completed
/// between take and abort cannot leak `signal_reservation`.
pub(crate) fn poll_root_timeout_signal_wait<T>(
    outcome: Option<T>,
    root_timeout_armed: bool,
    abort: impl FnOnce() -> Option<T>,
) -> SignalWaitPoll<T> {
    let abort_result = if outcome.is_none() && root_timeout_armed {
        abort()
    } else {
        None
    };
    poll_signal_wait_after_wake(outcome, root_timeout_armed, abort_result)
}

pub(crate) fn aborted_signal_wait_reservation(
    wait: LinuxSignalWait,
) -> Option<(
    LinuxPendingSignal,
    LinuxPendingSignalSource,
    LinuxPendingSignalReservation,
)> {
    match (wait.signal_source, wait.signal_reservation) {
        (Some(source), Some(reservation)) => Some((wait.signal, source, reservation)),
        _ => None,
    }
}
