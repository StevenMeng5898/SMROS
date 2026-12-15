#![allow(dead_code)]

//! Preemptive scheduler
//!
//! This module implements round-robin, EDF, credit, and fair scheduling for SMROS.
//! It manages multiple threads and performs context switching on timer ticks.

use crate::kernel_lowlevel::thread::{
    self, SendPtr, ThreadControlBlock, ThreadId, ThreadStack, ThreadState, DEFAULT_STACK_SIZE,
    MAX_THREADS,
};
use crate::kernel_objects::object_logic;
#[cfg(target_arch = "aarch64")]
use crate::syscall::linux_syscall_context;
use core::cell::UnsafeCell;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
include!("scheduler_logic_shared.rs");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchedWake {
    Woke,
    TokenPosted,
    Refused,
}

impl SchedWake {
    pub const fn committed(self) -> bool {
        !matches!(self, Self::Refused)
    }
}

const fn remote_wake_sends_ipi() -> bool {
    true
}

/// A Sync wrapper around UnsafeCell that is safe to use as a static.
/// SAFETY: This is safe because the scheduler ensures only one thread accesses
/// the idle stack at a time (during init).
struct SyncUnsafeCell<T>(UnsafeCell<T>);
unsafe impl<T> Sync for SyncUnsafeCell<T> {}
impl<T> SyncUnsafeCell<T> {
    const fn new(value: T) -> Self {
        Self(UnsafeCell::new(value))
    }
    fn get(&self) -> *mut T {
        self.0.get()
    }
}

/// Maximum number of CPUs for thread binding.
pub const MAX_CPUS: usize = crate::kernel_lowlevel::smp::MAX_CPUS;
const DEFAULT_TIME_SLICE_TICKS: u32 = 10;
const DEFAULT_THREAD_PRIORITY: u8 = 16;
const DEFAULT_EDF_PERIOD_TICKS: u32 = 50;
const DEFAULT_CREDIT: i32 = 100;
const MAX_CREDIT_WEIGHT: u32 = (i32::MAX as u32) / (DEFAULT_CREDIT as u32);
pub const SCHED_TRACE_CAPACITY: usize = 128;
pub const SCHED_SAMPLE_MAX_WORKERS: usize = MAX_THREADS - 2;
const SCHED_SAMPLE_WORK_UNITS: u32 = 32;
const SCHED_SAMPLE_SPIN_UNITS: u32 = 256;
const SCHED_SAMPLE_TRACE_SNAPSHOT_ROUNDS: usize = 8;
static SAMPLE_DONE: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
const READY_BITMAP_WORDS: usize = (MAX_THREADS + 63) / 64;

/// PR-A3 model lock L (`verification/signal/signal_wake.c` `sched_lock`).
/// One global lock covers the ready bitmap and TCB state. `lock_global`
/// masks this CPU's IRQs before the CAS. `lock_cpu` stays an alias so
/// `block_thread` / `wake_thread` keep a CPU argument.
pub struct SchedLock {
    locked: AtomicBool,
    owner_cpu: AtomicUsize,
}

pub struct SchedGuard<'a> {
    lock: &'a SchedLock,
    irq: crate::kernel_lowlevel::cpu::IrqState,
}

impl SchedLock {
    pub const fn new() -> Self {
        Self {
            locked: AtomicBool::new(false),
            owner_cpu: AtomicUsize::new(usize::MAX),
        }
    }

    /// model: L
    pub fn lock_global(&self) -> SchedGuard<'_> {
        let irq = crate::kernel_lowlevel::cpu::mask_interrupts();
        crate::syscall::lock_order::note_acquire(crate::syscall::lock_order::LOCK_RANK_SCHED);
        loop {
            if self
                .locked
                .compare_exchange(
                    false,
                    true,
                    Ordering::Acquire,
                    Ordering::Relaxed,
                )
                .is_ok()
            {
                self.owner_cpu.store(
                    crate::kernel_lowlevel::smp::current_cpu_id() as usize,
                    Ordering::Release,
                );
                return SchedGuard { lock: self, irq };
            }
            core::hint::spin_loop();
        }
    }

    pub fn lock_cpu(&self, _cpu_id: usize) -> SchedGuard<'_> {
        self.lock_global()
    }
}

impl Drop for SchedGuard<'_> {
    fn drop(&mut self) {
        crate::syscall::lock_order::note_release(crate::syscall::lock_order::LOCK_RANK_SCHED);
        self.lock.owner_cpu.store(usize::MAX, Ordering::Release);
        self.lock.locked.store(false, Ordering::Release);
        crate::kernel_lowlevel::cpu::restore_interrupts(self.irq);
    }
}

static SCHED_LOCK: SchedLock = SchedLock::new();

fn debug_assert_sched_held() {
    #[cfg(feature = "sched_lock_assert")]
    {
        let owner = SCHED_LOCK.owner_cpu.load(Ordering::Acquire);
        let cpu = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
        if owner != cpu {
            panic!("SCHED_LOCK not held on this CPU");
        }
    }
}

/// Per-CPU idle continuation for secondary cores. Thread 0's TCB/stack is
/// owned by CPU0; a secondary that blocks must switch here instead.
static SECONDARY_IDLE_TCB: [SyncUnsafeCell<ThreadControlBlock>; MAX_CPUS] =
    [const { SyncUnsafeCell::new(ThreadControlBlock::new()) }; MAX_CPUS];

fn secondary_idle_tcb(cpu_id: usize) -> *mut ThreadControlBlock {
    let idx = if cpu_id < MAX_CPUS { cpu_id } else { 0 };
    SECONDARY_IDLE_TCB[idx].get()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockThreadResult {
    Blocked,
    Raced,
    Failed,
}

impl BlockThreadResult {
    pub const fn blocked(self) -> bool {
        matches!(self, Self::Blocked)
    }
}

static EL0_PLACE: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);
static EL0_PLACE_RR: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

/// 0 keeps new EL0 threads on CPU0. 1 spreads them round-robin.
/// Default is CPU0: signal state and MEMORY_SYSCALL_STATE reject other CPUs.
pub fn set_el0_place(mode: u8) {
    EL0_PLACE.store(mode, core::sync::atomic::Ordering::Relaxed);
}

pub fn el0_place_cpu() -> usize {
    let online = (crate::kernel_lowlevel::smp::online_cpu_count() as usize).max(1);
    if EL0_PLACE.load(core::sync::atomic::Ordering::Relaxed) == 0 {
        return 0;
    }
    EL0_PLACE_RR.fetch_add(1, core::sync::atomic::Ordering::Relaxed) % online
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SchedulePolicy {
    RoundRobin,
    Edf,
    Credit,
    Fair,
}

impl SchedulePolicy {
    pub const fn as_str(self) -> &'static str {
        match self {
            SchedulePolicy::RoundRobin => "round-robin",
            SchedulePolicy::Edf => "edf",
            SchedulePolicy::Credit => "credit",
            SchedulePolicy::Fair => "fair",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        smros_sched_policy_from_match_flags_body!(
            value.eq_ignore_ascii_case("rr"),
            value.eq_ignore_ascii_case("round-robin"),
            value.eq_ignore_ascii_case("edf"),
            value.eq_ignore_ascii_case("credit"),
            value.eq_ignore_ascii_case("fair"),
            SchedulePolicy::RoundRobin,
            SchedulePolicy::Edf,
            SchedulePolicy::Credit,
            SchedulePolicy::Fair
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ThreadScheduleInfo {
    pub deadline_tick: u64,
    pub period_ticks: u32,
    pub credit: i32,
    pub credit_cap: i32,
    pub weight: u32,
    pub time_slice_ticks: u32,
    pub priority: u8,
    pub process_id: usize,
}

impl ThreadScheduleInfo {
    pub const fn empty() -> Self {
        Self {
            deadline_tick: u64::MAX,
            period_ticks: DEFAULT_EDF_PERIOD_TICKS,
            credit: 0,
            credit_cap: DEFAULT_CREDIT,
            weight: 1,
            time_slice_ticks: DEFAULT_TIME_SLICE_TICKS,
            priority: DEFAULT_THREAD_PRIORITY,
            process_id: 1,
        }
    }

    pub const fn idle() -> Self {
        Self {
            deadline_tick: u64::MAX,
            period_ticks: DEFAULT_EDF_PERIOD_TICKS,
            credit: 0,
            credit_cap: 0,
            weight: 0,
            time_slice_ticks: DEFAULT_TIME_SLICE_TICKS,
            priority: 0,
            process_id: 0,
        }
    }
}

#[derive(Clone, Copy)]
struct ScheduleTestTask {
    id: usize,
    ready: bool,
    deadline_tick: u64,
    credit: i32,
    total_ticks: u32,
    weight: u32,
    priority: u8,
    cpu_affinity: Option<usize>,
}

#[derive(Clone, Copy)]
struct SchedulerSampleTraceWorker {
    cpu_id: usize,
    thread_id: usize,
    total_ticks: u32,
    schedule_info: ThreadScheduleInfo,
}

impl SchedulerSampleTraceWorker {
    const fn empty() -> Self {
        Self {
            cpu_id: 0,
            thread_id: 0,
            total_ticks: 0,
            schedule_info: ThreadScheduleInfo::empty(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchedulerPolicyTestResult {
    pub round_robin: usize,
    pub edf: usize,
    pub credit: usize,
    pub fair: usize,
    pub cpu_filtered: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchedulerTraceEntry {
    pub tick: u64,
    pub cpu_id: usize,
    pub thread_id: usize,
    /// Physical MPIDR (or hart / APIC id) recorded with `cpu_id` so a trace
    /// can cross-check the scheduler CPU against the core that wrote it.
    pub mpidr: u64,
}

impl SchedulerTraceEntry {
    pub const fn empty() -> Self {
        Self {
            tick: 0,
            cpu_id: 0,
            thread_id: 0,
            mpidr: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SchedulerSampleResult {
    pub requested: usize,
    pub created: usize,
    pub failed: usize,
    pub online_cpus: usize,
}

/// Scheduler structure
pub struct Scheduler {
    /// Thread control blocks
    threads: [ThreadControlBlock; MAX_THREADS],

    /// Next thread to run (for round-robin)
    next_thread: usize,

    /// Number of active threads
    active_threads: usize,

    /// Highest thread slot ever allocated, plus one. Scheduling scans only
    /// this prefix; terminated slots remain reusable without making every
    /// context switch walk the full capacity array.
    thread_scan_limit: usize,

    /// Ready thread slots, allowing RoundRobin selection to skip blocked slots.
    ready_threads: [u64; READY_BITMAP_WORDS],

    /// Number of ready threads at each scheduler priority.
    ready_priority_counts: [u16; 256],

    /// Number of ready threads at each priority that can run on each CPU.
    ready_priority_counts_by_cpu: [[u16; 256]; MAX_CPUS],

    /// Threads created blocked but not yet published to the ready set.
    suspended_threads: [bool; MAX_THREADS],

    /// Scheduler tick count
    tick_count: u64,

    /// Time slice per thread (in ticks)
    time_slice_ticks: u32,

    /// Active scheduling policy
    policy: SchedulePolicy,

    /// Per-thread policy metadata
    schedule_info: [ThreadScheduleInfo; MAX_THREADS],

    /// Recent timer samples for shell-visible CPU time-slice tracing.
    trace_entries: [SchedulerTraceEntry; SCHED_TRACE_CAPACITY],

    /// Next trace entry slot.
    trace_next: usize,

    /// Number of valid trace entries.
    trace_len: usize,

    /// Static stack for idle thread
    idle_stack: SendPtr,

    /// Per-CPU slots whose stacks become reclaimable after a context switch.
    deferred_retirements: DeferredThreadRetirements<MAX_CPUS>,
}

// SAFETY: The scheduler is only accessed from one thread at a time.
// Cooperative scheduling and interrupt disabling during context switches
// ensure no concurrent mutable access occurs.
unsafe impl Send for Scheduler {}
// SAFETY: Sync is safe because all mutable state is either atomic or
// protected by the scheduler's cooperative scheduling model.
unsafe impl Sync for Scheduler {}

/// Global scheduler instance wrapped in UnsafeCell for interior mutability.
struct SchedulerCell(UnsafeCell<Scheduler>);

// SAFETY: SchedulerCell provides interior mutability for the global scheduler.
// Access is serialized by the scheduler's design - only one thread runs at a time
// and interrupts are disabled during context switches.
unsafe impl Sync for SchedulerCell {}

static SCHEDULER: SchedulerCell = SchedulerCell(UnsafeCell::new(Scheduler::new()));
/// Hardware ticks to apply on the next `on_timer_tick`. One IRQ can observe
/// many 10ms periods when the previous compare was late.
static ELAPSED_TIMER_TICKS: AtomicU64 = AtomicU64::new(1);

/// Get a mutable reference to the global scheduler.
// SAFETY: This is safe because we only access the scheduler from one thread at a time
// and we ensure no references are held across context switches.
/// Record how many hardware ticks `claim_timer_tick` observed for this IRQ.
pub fn note_hardware_tick_elapsed(elapsed: u64) {
    ELAPSED_TIMER_TICKS.store(elapsed.max(1), Ordering::Release);
}

pub fn scheduler() -> &'static mut Scheduler {
    unsafe { &mut *SCHEDULER.0.get() }
}

fn task_allowed_on_cpu(task: ScheduleTestTask, cpu_id: Option<usize>) -> bool {
    match cpu_id {
        Some(cpu) => smros_sched_task_allowed_on_cpu_body!(
            task.cpu_affinity.is_some(),
            task.cpu_affinity.unwrap_or(0),
            true,
            cpu
        ),
        None => true,
    }
}

fn pick_round_robin_from_tasks(
    tasks: &[ScheduleTestTask],
    start_id: usize,
    cpu_id: Option<usize>,
) -> Option<usize> {
    if tasks.is_empty() {
        return None;
    }
    let best_priority = highest_ready_priority_from_tasks(tasks, cpu_id);
    for offset in 0..tasks.len() {
        let wanted_id = start_id.saturating_add(offset);
        for task in tasks {
            if task.id == wanted_id
                && task.ready
                && task.priority == best_priority
                && task_allowed_on_cpu(*task, cpu_id)
            {
                return Some(task.id);
            }
        }
    }
    for task in tasks {
        if task.ready && task.priority == best_priority && task_allowed_on_cpu(*task, cpu_id) {
            return Some(task.id);
        }
    }
    None
}

fn highest_ready_priority_from_tasks(tasks: &[ScheduleTestTask], cpu_id: Option<usize>) -> u8 {
    let mut best_priority = 0u8;
    let mut found = false;
    for task in tasks {
        if task.ready
            && task_allowed_on_cpu(*task, cpu_id)
            && smros_sched_priority_better_body!(task.priority, found, best_priority)
        {
            best_priority = task.priority;
            found = true;
        }
    }
    best_priority
}

fn pick_edf_from_tasks(tasks: &[ScheduleTestTask], cpu_id: Option<usize>) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut best_deadline = u64::MAX;
    let best_priority = highest_ready_priority_from_tasks(tasks, cpu_id);
    for task in tasks {
        if task.ready
            && task_allowed_on_cpu(*task, cpu_id)
            && task.priority == best_priority
            && smros_sched_edf_better_body!(task.deadline_tick, best.is_some(), best_deadline)
        {
            best = Some(task.id);
            best_deadline = task.deadline_tick;
        }
    }
    best
}

fn pick_credit_from_tasks(tasks: &[ScheduleTestTask], cpu_id: Option<usize>) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut best_credit = i32::MIN;
    let best_priority = highest_ready_priority_from_tasks(tasks, cpu_id);
    for task in tasks {
        if task.ready
            && task_allowed_on_cpu(*task, cpu_id)
            && task.priority == best_priority
            && smros_sched_credit_better_body!(task.credit, best.is_some(), best_credit)
        {
            best = Some(task.id);
            best_credit = task.credit;
        }
    }
    best
}

fn pick_fair_from_tasks(tasks: &[ScheduleTestTask], cpu_id: Option<usize>) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut best_ticks = 0u32;
    let mut best_weight = 1u32;
    let best_priority = highest_ready_priority_from_tasks(tasks, cpu_id);
    for task in tasks {
        if task.ready
            && task_allowed_on_cpu(*task, cpu_id)
            && task.priority == best_priority
            && smros_sched_fair_better_body!(
                task.total_ticks,
                task.weight,
                best.is_some(),
                best_ticks,
                best_weight
            )
        {
            best = Some(task.id);
            best_ticks = task.total_ticks;
            best_weight = task.weight;
        }
    }
    best
}

extern "C" fn sched_sample_worker() -> ! {
    let slot = current_sample_slot();
    let mut serial = crate::kernel_lowlevel::serial::Serial::new();
    serial.write_str("[sched-sample] worker ");
    print_number(&mut serial, slot as u32);
    serial.write_str(" start\n");

    let mut burst = 0u32;
    while burst < SCHED_SAMPLE_WORK_UNITS {
        let mut spin = 0u32;
        while spin < SCHED_SAMPLE_SPIN_UNITS {
            core::hint::spin_loop();
            spin += 1;
        }
        poll_runnable();
        burst += 1;
    }

    serial.write_str("[sched-sample] worker ");
    print_number(&mut serial, slot as u32);
    serial.write_str(" done\n");
    SAMPLE_DONE.fetch_add(1, core::sync::atomic::Ordering::Release);
    scheduler().finish_current_without_stack_free();
    schedule();
    loop {
        thread::wait_for_interrupt();
    }
}

fn current_sample_slot() -> usize {
    let s = scheduler();
    let current = s.current().0;
    let mut slot = 0usize;
    for idx in 1..MAX_THREADS {
        if s.threads[idx].name == "sched_sample" && s.threads[idx].state != ThreadState::Empty {
            if idx == current {
                return slot;
            }
            slot += 1;
        }
    }
    0
}

fn priority_from_weight(weight: u32) -> u8 {
    if weight == 0 {
        1
    } else if weight > u8::MAX as u32 {
        u8::MAX
    } else {
        weight as u8
    }
}

fn sample_priority_from_weight(weight: u32) -> u8 {
    DEFAULT_THREAD_PRIORITY.saturating_add(priority_from_weight(weight))
}

fn contains_usize(values: &[usize], value: usize) -> bool {
    for item in values {
        if *item == value {
            return true;
        }
    }
    false
}

fn sort_usize_prefix(values: &mut [usize], len: usize) {
    let capped_len = core::cmp::min(len, values.len());
    let mut index = 1usize;
    while index < capped_len {
        let value = values[index];
        let mut insert = index;
        while insert > 0 && values[insert - 1] > value {
            values[insert] = values[insert - 1];
            insert -= 1;
        }
        values[insert] = value;
        index += 1;
    }
}

fn count_workers_on_cpu(workers: &[SchedulerSampleTraceWorker], cpu_id: usize) -> usize {
    let mut count = 0usize;
    for worker in workers {
        if worker.cpu_id == cpu_id {
            count += 1;
        }
    }
    count
}

fn sample_trace_worker_after(
    lhs: SchedulerSampleTraceWorker,
    rhs: SchedulerSampleTraceWorker,
) -> bool {
    if lhs.cpu_id != rhs.cpu_id {
        return lhs.cpu_id > rhs.cpu_id;
    }
    if lhs.schedule_info.priority != rhs.schedule_info.priority {
        return lhs.schedule_info.priority < rhs.schedule_info.priority;
    }
    lhs.thread_id > rhs.thread_id
}

fn sort_sample_trace_workers(workers: &mut [SchedulerSampleTraceWorker; MAX_THREADS], len: usize) {
    let capped_len = core::cmp::min(len, workers.len());
    let mut index = 1usize;
    while index < capped_len {
        let value = workers[index];
        let mut insert = index;
        while insert > 0 && sample_trace_worker_after(workers[insert - 1], value) {
            workers[insert] = workers[insert - 1];
            insert -= 1;
        }
        workers[insert] = value;
        index += 1;
    }
}

fn sample_trace_worker_slice_ticks(worker: SchedulerSampleTraceWorker) -> u64 {
    u64::from(core::cmp::max(worker.schedule_info.time_slice_ticks, 1))
}

fn highest_sample_trace_priority(
    workers: &[SchedulerSampleTraceWorker],
    cpu_id: usize,
    excluded: &[bool; MAX_THREADS],
) -> u8 {
    let mut best_priority = 0u8;
    let mut found = false;
    for (index, worker) in workers.iter().enumerate() {
        if !excluded[index]
            && worker.cpu_id == cpu_id
            && smros_sched_priority_better_body!(
                worker.schedule_info.priority,
                found,
                best_priority
            )
        {
            best_priority = worker.schedule_info.priority;
            found = true;
        }
    }
    best_priority
}

fn sample_trace_snapshot_rounds(worker_count: usize) -> usize {
    let worker_count = core::cmp::max(worker_count, 1);
    let rounds_that_fit = SCHED_TRACE_CAPACITY
        .saturating_div(worker_count)
        .saturating_sub(1);
    core::cmp::max(
        1,
        core::cmp::min(SCHED_SAMPLE_TRACE_SNAPSHOT_ROUNDS, rounds_that_fit),
    )
}

fn pick_sample_trace_worker(
    workers: &mut [SchedulerSampleTraceWorker],
    policy: SchedulePolicy,
    cpu_id: usize,
    rr_cursor_by_cpu: &mut [usize; MAX_CPUS],
    excluded: &[bool; MAX_THREADS],
) -> Option<usize> {
    let selected = match policy {
        SchedulePolicy::RoundRobin => {
            pick_sample_trace_round_robin(workers, cpu_id, rr_cursor_by_cpu, excluded)
        }
        SchedulePolicy::Edf => pick_sample_trace_edf(workers, cpu_id, excluded),
        SchedulePolicy::Credit => pick_sample_trace_credit(workers, cpu_id, excluded),
        SchedulePolicy::Fair => pick_sample_trace_fair(workers, cpu_id, excluded),
    };

    if let Some(index) = selected {
        let run_ticks = sample_trace_worker_slice_ticks(workers[index]);
        update_sample_trace_worker_after_pick(&mut workers[index], policy, run_ticks);
    }
    selected
}

fn pick_sample_trace_round_robin(
    workers: &[SchedulerSampleTraceWorker],
    cpu_id: usize,
    rr_cursor_by_cpu: &mut [usize; MAX_CPUS],
    excluded: &[bool; MAX_THREADS],
) -> Option<usize> {
    if workers.is_empty() {
        return None;
    }
    let cursor_slot = core::cmp::min(cpu_id, MAX_CPUS.saturating_sub(1));
    let start = rr_cursor_by_cpu[cursor_slot] % workers.len();
    let best_priority = highest_sample_trace_priority(workers, cpu_id, excluded);
    let mut offset = 0usize;
    while offset < workers.len() {
        let index = (start + offset) % workers.len();
        if !excluded[index]
            && workers[index].cpu_id == cpu_id
            && workers[index].schedule_info.priority == best_priority
        {
            rr_cursor_by_cpu[cursor_slot] = (index + 1) % workers.len();
            return Some(index);
        }
        offset += 1;
    }
    None
}

fn pick_sample_trace_edf(
    workers: &[SchedulerSampleTraceWorker],
    cpu_id: usize,
    excluded: &[bool; MAX_THREADS],
) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut best_deadline = u64::MAX;
    let best_priority = highest_sample_trace_priority(workers, cpu_id, excluded);
    let mut index = 0usize;
    while index < workers.len() {
        let worker = workers[index];
        if !excluded[index]
            && worker.cpu_id == cpu_id
            && worker.schedule_info.priority == best_priority
            && smros_sched_edf_better_body!(
                worker.schedule_info.deadline_tick,
                best.is_some(),
                best_deadline
            )
        {
            best = Some(index);
            best_deadline = worker.schedule_info.deadline_tick;
        }
        index += 1;
    }
    best
}

fn pick_sample_trace_credit(
    workers: &mut [SchedulerSampleTraceWorker],
    cpu_id: usize,
    excluded: &[bool; MAX_THREADS],
) -> Option<usize> {
    if !sample_trace_has_credit(workers, cpu_id) {
        refill_sample_trace_credits(workers, cpu_id);
    }

    let mut best: Option<usize> = None;
    let mut best_credit = i32::MIN;
    let best_priority = highest_sample_trace_priority(workers, cpu_id, excluded);
    let mut index = 0usize;
    while index < workers.len() {
        let worker = workers[index];
        if !excluded[index]
            && worker.cpu_id == cpu_id
            && worker.schedule_info.priority == best_priority
            && smros_sched_credit_better_body!(
                worker.schedule_info.credit,
                best.is_some(),
                best_credit
            )
        {
            best = Some(index);
            best_credit = worker.schedule_info.credit;
        }
        index += 1;
    }
    best
}

fn pick_sample_trace_fair(
    workers: &[SchedulerSampleTraceWorker],
    cpu_id: usize,
    excluded: &[bool; MAX_THREADS],
) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut best_ticks = 0u32;
    let mut best_weight = 1u32;
    let best_priority = highest_sample_trace_priority(workers, cpu_id, excluded);
    let mut index = 0usize;
    while index < workers.len() {
        let worker = workers[index];
        if !excluded[index]
            && worker.cpu_id == cpu_id
            && worker.schedule_info.priority == best_priority
            && smros_sched_fair_better_body!(
                worker.total_ticks,
                worker.schedule_info.weight,
                best.is_some(),
                best_ticks,
                best_weight
            )
        {
            best = Some(index);
            best_ticks = worker.total_ticks;
            best_weight = worker.schedule_info.weight;
        }
        index += 1;
    }
    best
}

fn sample_trace_has_credit(workers: &[SchedulerSampleTraceWorker], cpu_id: usize) -> bool {
    for worker in workers {
        if worker.cpu_id == cpu_id && worker.schedule_info.credit > 0 {
            return true;
        }
    }
    false
}

fn refill_sample_trace_credits(workers: &mut [SchedulerSampleTraceWorker], cpu_id: usize) {
    for worker in workers {
        if worker.cpu_id == cpu_id {
            worker.schedule_info.credit = smros_sched_refill_credit_body!(
                worker.schedule_info.credit_cap,
                worker.schedule_info.weight,
                DEFAULT_CREDIT,
                MAX_CREDIT_WEIGHT
            );
        }
    }
}

fn update_sample_trace_worker_after_pick(
    worker: &mut SchedulerSampleTraceWorker,
    policy: SchedulePolicy,
    run_ticks: u64,
) {
    let charged_ticks = if run_ticks > u32::MAX as u64 {
        u32::MAX
    } else {
        run_ticks as u32
    };
    worker.total_ticks = worker.total_ticks.saturating_add(charged_ticks);
    match policy {
        SchedulePolicy::Edf => {
            worker.schedule_info.deadline_tick = smros_sched_advance_deadline_body!(
                worker.schedule_info.deadline_tick,
                worker.schedule_info.deadline_tick,
                worker.schedule_info.period_ticks
            );
        }
        SchedulePolicy::Credit => {
            let mut ticks = charged_ticks;
            while ticks > 0 {
                worker.schedule_info.credit =
                    smros_sched_credit_after_tick_body!(worker.schedule_info.credit);
                ticks -= 1;
            }
        }
        SchedulePolicy::RoundRobin | SchedulePolicy::Fair => {}
    }
}

impl Scheduler {
    /// Create a new scheduler instance
    pub const fn new() -> Self {
        Scheduler {
            threads: [const { ThreadControlBlock::new() }; MAX_THREADS],
            next_thread: 0,
            active_threads: 0,
            thread_scan_limit: 1,
            ready_threads: [0; READY_BITMAP_WORDS],
            ready_priority_counts: [0; 256],
            ready_priority_counts_by_cpu: [[0; 256]; MAX_CPUS],
            suspended_threads: [false; MAX_THREADS],
            tick_count: 0,
            time_slice_ticks: DEFAULT_TIME_SLICE_TICKS,
            policy: SchedulePolicy::RoundRobin,
            schedule_info: [const { ThreadScheduleInfo::empty() }; MAX_THREADS],
            trace_entries: [SchedulerTraceEntry::empty(); SCHED_TRACE_CAPACITY],
            trace_next: 0,
            trace_len: 0,
            idle_stack: SendPtr(ptr::null_mut()),
            deferred_retirements: DeferredThreadRetirements::new(),
        }
    }

    /// Initialize the scheduler
    pub fn init(&mut self) {
        // Initialize all TCBs as empty
        for i in 0..MAX_THREADS {
            self.threads[i].id = ThreadId(i);
            self.threads[i].state = ThreadState::Empty;
            self.schedule_info[i] = ThreadScheduleInfo::empty();
        }

        // Allocate idle thread stack using a Sync wrapper around UnsafeCell
        static IDLE_STACK: SyncUnsafeCell<[u8; DEFAULT_STACK_SIZE]> =
            SyncUnsafeCell::new([0; DEFAULT_STACK_SIZE]);
        // SAFETY: We're single-threaded during init, so no aliasing mutable
        // references exist. The SyncUnsafeCell provides interior mutability safely.
        self.idle_stack = SendPtr(unsafe { (*IDLE_STACK.get()).as_mut_ptr() });

        // Create idle thread (thread 0)
        self.create_idle_thread();

        self.set_current(ThreadId::IDLE);
        self.next_thread = 1;
        self.active_threads = 1;
        self.thread_scan_limit = 1;
        self.ready_threads = [0; READY_BITMAP_WORDS];
        self.ready_priority_counts = [0; 256];
        for counts in &mut self.ready_priority_counts_by_cpu {
            for count in counts {
                *count = 0;
            }
        }
        self.suspended_threads = [false; MAX_THREADS];
        self.tick_count = 0;
        self.policy = SchedulePolicy::RoundRobin;
        self.trace_entries = [SchedulerTraceEntry::empty(); SCHED_TRACE_CAPACITY];
        self.trace_next = 0;
        self.trace_len = 0;
        self.deferred_retirements = DeferredThreadRetirements::new();
    }

    /// Create the idle thread
    fn create_idle_thread(&mut self) {
        let tcb = &mut self.threads[0];
        tcb.init_idle(idle_thread_entry, self.idle_stack.0, DEFAULT_STACK_SIZE);
        self.schedule_info[0] = ThreadScheduleInfo::idle();
    }

    /// Create a new thread
    pub fn create_thread(
        &mut self,
        entry: extern "C" fn() -> !,
        name: &'static str,
    ) -> Option<ThreadId> {
        self.create_thread_on_cpu(entry, name, None)
    }

    /// Create a new thread bound to a specific CPU
    pub fn create_thread_on_cpu(
        &mut self,
        entry: extern "C" fn() -> !,
        name: &'static str,
        cpu_affinity: Option<usize>,
    ) -> Option<ThreadId> {
        self.create_thread_with_state(entry, name, cpu_affinity, ThreadState::Ready)
    }

    /// Allocate a CPU-bound thread that remains blocked until explicitly published.
    pub fn create_suspended_thread_on_cpu(
        &mut self,
        entry: extern "C" fn() -> !,
        name: &'static str,
        cpu_affinity: usize,
    ) -> Option<ThreadId> {
        self.create_thread_with_state(entry, name, Some(cpu_affinity), ThreadState::Blocked)
    }

    /// Allocate an unpinned thread that remains blocked until explicitly published.
    pub fn create_suspended_thread(
        &mut self,
        entry: extern "C" fn() -> !,
        name: &'static str,
    ) -> Option<ThreadId> {
        self.create_thread_with_state(entry, name, None, ThreadState::Blocked)
    }

    fn create_thread_with_state(
        &mut self,
        entry: extern "C" fn() -> !,
        name: &'static str,
        cpu_affinity: Option<usize>,
        initial_state: ThreadState,
    ) -> Option<ThreadId> {
        let _guard = SCHED_LOCK.lock_global();
        self.create_thread_with_state_locked(entry, name, cpu_affinity, initial_state)
    }

    fn create_thread_with_state_locked(
        &mut self,
        entry: extern "C" fn() -> !,
        name: &'static str,
        cpu_affinity: Option<usize>,
        initial_state: ThreadState,
    ) -> Option<ThreadId> {
        debug_assert_sched_held();
        let current_cpu = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
        self.reap_deferred_thread_for_cpu(current_cpu);

        // Find an empty slot
        for i in 1..MAX_THREADS {
            if self.threads[i].state == ThreadState::Empty {
                if !crate::kernel_lowlevel::kernel_budget::try_reserve_thread(i, DEFAULT_STACK_SIZE)
                {
                    crate::kobj_debug!(
                        "scheduler",
                        "thread-stack-budget-denied active_threads={} slot={} stack_size={}",
                        self.active_threads,
                        i,
                        DEFAULT_STACK_SIZE
                    );
                    return None;
                }
                // Allocate stack
                let Some(stack) = ThreadStack::alloc(DEFAULT_STACK_SIZE) else {
                    crate::kernel_lowlevel::kernel_budget::discharge_thread(i);
                    crate::kobj_debug!(
                        "scheduler",
                        "thread-stack-alloc-failed active_threads={} slot={} stack_size={}",
                        self.active_threads,
                        i,
                        DEFAULT_STACK_SIZE
                    );
                    return None;
                };

                let tcb = &mut self.threads[i];
                tcb.init(
                    ThreadId(i),
                    entry,
                    name,
                    stack.as_ptr(),
                    DEFAULT_STACK_SIZE,
                    self.time_slice_ticks,
                    cpu_affinity,
                );
                tcb.state = initial_state;
                self.init_thread_schedule_info(i);
                self.suspended_threads[i] = initial_state == ThreadState::Blocked;
                self.set_ready_bit(i, initial_state == ThreadState::Ready);
                self.thread_scan_limit = self.thread_scan_limit.max(i + 1);

                // Leak the stack (it will be freed when thread terminates)
                core::mem::forget(stack);

                self.active_threads += 1;

                let id = ThreadId(i);
                self.kick_ready_thread(id);
                return Some(id);
            }
        }

        let mut empty = 0usize;
        let mut ready = 0usize;
        let mut blocked = 0usize;
        let mut terminated = 0usize;
        for thread in &self.threads[1..] {
            match thread.state {
                ThreadState::Empty => empty += 1,
                ThreadState::Ready => ready += 1,
                ThreadState::Blocked => blocked += 1,
                ThreadState::Terminated => terminated += 1,
                ThreadState::Running => {}
            }
        }
        crate::kobj_debug!(
            "scheduler",
            "thread-slot-exhausted active={} current={} empty={} ready={} blocked={} terminated={}",
            self.active_threads,
            self.current().0,
            empty,
            ready,
            blocked,
            terminated
        );
        None // No available slots
    }

    /// Make a newly suspended thread ready; this does not invoke the scheduler.
    pub fn publish_suspended_thread(&mut self, id: ThreadId) -> bool {
        let _guard = SCHED_LOCK.lock_global();
        if id.0 == ThreadId::IDLE.0 || id.0 >= MAX_THREADS {
            return false;
        }
        let Some(next_state) = smros_sched_publish_transition_body!(
            self.threads[id.0].state,
            self.suspended_threads[id.0],
            ThreadState::Blocked,
            ThreadState::Ready
        ) else {
            return false;
        };
        self.threads[id.0].state = next_state;
        self.threads[id.0].wake_pending = false;
        self.set_ready_bit(id.0, true);
        self.suspended_threads[id.0] = false;
        self.kick_ready_thread(id);
        true
    }

    /// Block a running or ready thread; the caller must schedule if blocking current.
    ///
    /// PR-A3 model W4 (`verification/signal/signal_wake.c` `waiter_block`): a
    /// `wake_pending` token means the sender already posted S3, so this returns
    /// `Raced` and does not sleep.
    pub fn block_thread(&mut self, id: ThreadId) -> BlockThreadResult {
        crate::syscall::lock_order::assert_not_held(
            crate::syscall::lock_order::LOCK_RANK_KOBJ,
            "block",
        );
        crate::syscall::lock_order::assert_not_held(
            crate::syscall::lock_order::LOCK_RANK_CAP,
            "block",
        );
        let cpu = self
            .threads
            .get(id.0)
            .and_then(|thread| thread.current_cpu)
            .unwrap_or(0);
        let _guard = SCHED_LOCK.lock_cpu(cpu);
        if id.0 == ThreadId::IDLE.0 || id.0 >= MAX_THREADS || self.suspended_threads[id.0] {
            return BlockThreadResult::Failed;
        }
        let runnable = matches!(
            self.threads[id.0].state,
            ThreadState::Running | ThreadState::Ready
        );
        // model: W1
        let (next_state, next_token, code) = sched_block_core(
            self.threads[id.0].state,
            self.threads[id.0].wake_pending,
            ThreadState::Blocked,
            runnable,
        );
        self.threads[id.0].state = next_state;
        self.threads[id.0].wake_pending = next_token;
        match code {
            2 => BlockThreadResult::Raced,
            1 => {
                self.set_ready_bit(id.0, false);
                self.threads[id.0].time_slice = 0;
                if id == self.current() {
                    let scan_limit = self.thread_scan_limit();
                    self.next_thread = if scan_limit <= 1 {
                        1
                    } else {
                        (id.0 + 1) % scan_limit
                    };
                }
                BlockThreadResult::Blocked
            }
            _ => BlockThreadResult::Failed,
        }
    }

    /// Make an ordinary blocked thread ready; this does not post a token.
    pub fn wake_thread(&mut self, id: ThreadId) -> bool {
        matches!(self.wake_step(id, false), SchedWake::Woke)
    }

    /// PR-A3 model S3. Post `wake_pending` when the waiter is still runnable.
    pub fn wake_or_post_token(&mut self, id: ThreadId) -> SchedWake {
        self.wake_step(id, true)
    }

    fn wake_step(&mut self, id: ThreadId, post_token: bool) -> SchedWake {
        crate::syscall::lock_order::assert_not_held(
            crate::syscall::lock_order::LOCK_RANK_KOBJ,
            "wake",
        );
        crate::syscall::lock_order::assert_not_held(
            crate::syscall::lock_order::LOCK_RANK_CAP,
            "wake",
        );
        let cpu = self
            .threads
            .get(id.0)
            .and_then(|thread| thread.current_cpu)
            .unwrap_or(0);
        let _guard = SCHED_LOCK.lock_cpu(cpu);
        if id.0 == ThreadId::IDLE.0 || id.0 >= MAX_THREADS || self.suspended_threads[id.0] {
            return SchedWake::Refused;
        }
        let blocked = self.threads[id.0].state == ThreadState::Blocked;
        let runnable = matches!(
            self.threads[id.0].state,
            ThreadState::Running | ThreadState::Ready
        );
        // model: S3
        let (next_state, next_token, code) = sched_wake_core(
            self.threads[id.0].state,
            self.threads[id.0].wake_pending,
            ThreadState::Ready,
            blocked,
            runnable,
            post_token,
        );
        self.threads[id.0].state = next_state;
        self.threads[id.0].wake_pending = next_token;
        match code {
            1 => {
                self.set_ready_bit(id.0, true);
                let target = self.threads[id.0].current_cpu.unwrap_or(cpu);
                let local = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
                if target != local && remote_wake_sends_ipi() {
                    crate::kernel_lowlevel::interrupt::send_resched_ipi(target as u32);
                }
                SchedWake::Woke
            }
            2 => SchedWake::TokenPosted,
            _ => SchedWake::Refused,
        }
    }

    pub fn clear_wake_pending(&mut self, id: ThreadId) {
        if id.0 == ThreadId::IDLE.0 || id.0 >= MAX_THREADS {
            return;
        }
        let cpu = self
            .threads
            .get(id.0)
            .and_then(|thread| thread.current_cpu)
            .unwrap_or(0);
        let _guard = SCHED_LOCK.lock_cpu(cpu);
        self.threads[id.0].wake_pending = false;
    }

    /// Terminate one live non-idle thread under the caller's scheduler serialization.
    pub fn terminate_thread(&mut self, id: ThreadId) -> bool {
        let _guard = SCHED_LOCK.lock_global();
        self.terminate_thread_locked(id)
    }

    pub fn terminate_threads_named(&mut self, name: &'static str) {
        let _guard = SCHED_LOCK.lock_global();
        for index in 1..MAX_THREADS {
            if self.threads[index].name == name
                && self.threads[index].state != ThreadState::Empty
            {
                let _ = self.terminate_thread_locked(ThreadId(index));
            }
        }
    }

    fn terminate_thread_locked(&mut self, id: ThreadId) -> bool {
        if id.0 == ThreadId::IDLE.0 || id.0 >= MAX_THREADS {
            return false;
        }
        let Some((defer_current, next_active_threads)) = smros_sched_terminate_transition_body!(
            id.0,
            self.current().0,
            self.threads[id.0].state,
            self.active_threads,
            ThreadState::Empty,
            ThreadState::Terminated
        ) else {
            return false;
        };
        let remote_live = self.threads[id.0]
            .on_cpu
            .load(core::sync::atomic::Ordering::Acquire)
            != 0
            && id.0 != self.current().0;

        #[cfg(target_arch = "aarch64")]
        linux_syscall_context::retire_owner(id.0);
        // The thread will not return through its syscall guard. Drop the
        // per-thread entry SPSR before this id can be reused.
        crate::syscall::uaccess::clear_owner(id.0);

        self.suspended_threads[id.0] = false;
        self.threads[id.0].wake_pending = false;
        self.set_ready_bit(id.0, false);
        self.active_threads = next_active_threads;
        if defer_current || remote_live {
            self.threads[id.0].state = ThreadState::Terminated;
            self.threads[id.0].time_slice = 0;
            if remote_live {
                if let Some(cpu) = self.threads[id.0].current_cpu {
                    request_cpu_resched(cpu);
                }
            }
            return true;
        }

        let stack = self.threads[id.0].stack.0;
        let stack_size = self.threads[id.0].stack_size;
        crate::kernel_lowlevel::kernel_budget::discharge_thread(id.0);
        self.threads[id.0] = ThreadControlBlock::new();
        self.threads[id.0].id = id;
        self.schedule_info[id.0] = ThreadScheduleInfo::empty();

        if !stack.is_null() {
            if let Ok(layout) = alloc::alloc::Layout::from_size_align(stack_size, 16) {
                // SAFETY: the non-current TCB is unreachable and its stack came
                // from ThreadStack::alloc with this layout.
                unsafe {
                    alloc::alloc::dealloc(stack, layout);
                }
            }
        }
        true
    }

    fn init_thread_schedule_info(&mut self, index: usize) {
        let phase = (index as u64).saturating_mul(5);
        let period = DEFAULT_EDF_PERIOD_TICKS;
        self.schedule_info[index] = ThreadScheduleInfo {
            deadline_tick: self
                .tick_count
                .saturating_add(period as u64)
                .saturating_add(phase),
            period_ticks: period,
            credit: DEFAULT_CREDIT,
            credit_cap: DEFAULT_CREDIT,
            weight: 1,
            time_slice_ticks: self.time_slice_ticks,
            priority: DEFAULT_THREAD_PRIORITY,
            process_id: 1,
        };
    }

    /// Get the active scheduling policy.
    pub fn policy(&self) -> SchedulePolicy {
        self.policy
    }

    /// Set the active scheduling policy.
    pub fn set_policy(&mut self, policy: SchedulePolicy) {
        self.policy = policy;
        if policy == SchedulePolicy::Credit {
            self.refill_credits();
        }
        crate::kobj_debug!("scheduler", "policy set to {}", policy.as_str());
    }

    /// Set EDF timing metadata for a thread.
    pub fn set_thread_deadline(
        &mut self,
        id: ThreadId,
        deadline_tick: u64,
        period_ticks: u32,
    ) -> bool {
        if id.0 == 0 || id.0 >= MAX_THREADS || period_ticks == 0 {
            return false;
        }
        self.schedule_info[id.0].deadline_tick = deadline_tick;
        self.schedule_info[id.0].period_ticks = period_ticks;
        true
    }

    /// Set credit scheduler metadata for a thread.
    pub fn set_thread_credit(&mut self, id: ThreadId, credit: i32, cap: i32, weight: u32) -> bool {
        if id.0 == 0 || id.0 >= MAX_THREADS || cap < 0 || credit < 0 || credit > cap || weight == 0
        {
            return false;
        }
        self.schedule_info[id.0].credit = credit;
        self.schedule_info[id.0].credit_cap = cap;
        self.schedule_info[id.0].weight = weight;
        true
    }

    pub fn set_thread_credit_value(&mut self, id: ThreadId, credit: i32) -> bool {
        if id.0 == 0 || id.0 >= MAX_THREADS || credit < 0 {
            return false;
        }
        if self.threads[id.0].state == ThreadState::Empty {
            return false;
        }
        self.schedule_info[id.0].credit = credit;
        self.schedule_info[id.0].credit_cap = credit;
        true
    }

    pub fn thread_schedule_info(&self, id: ThreadId) -> Option<ThreadScheduleInfo> {
        if id.0 < MAX_THREADS {
            Some(self.schedule_info[id.0])
        } else {
            None
        }
    }

    pub fn set_thread_priority(&mut self, id: ThreadId, priority: u8) -> bool {
        let _guard = SCHED_LOCK.lock_global();
        self.set_thread_priority_locked(id, priority)
    }

    fn set_thread_priority_locked(&mut self, id: ThreadId, priority: u8) -> bool {
        debug_assert_sched_held();
        if id.0 == 0 || id.0 >= MAX_THREADS || priority == 0 {
            return false;
        }
        if self.threads[id.0].state == ThreadState::Empty {
            return false;
        }
        let was_ready = self.ready_threads[id.0 / 64] & (1u64 << (id.0 % 64)) != 0;
        if was_ready {
            self.set_ready_bit(id.0, false);
        }
        self.schedule_info[id.0].priority = priority;
        if was_ready {
            self.set_ready_bit(id.0, true);
        }
        if self.threads[id.0].state == ThreadState::Running {
            self.threads[id.0].time_slice = 0;
        }
        true
    }

    pub fn set_thread_cpu_affinity(&mut self, id: ThreadId, cpu_id: Option<usize>) -> bool {
        let _guard = SCHED_LOCK.lock_global();
        if id.0 == 0 || id.0 >= MAX_THREADS {
            return false;
        }
        if self.threads[id.0].state == ThreadState::Empty {
            return false;
        }
        if let Some(cpu) = cpu_id {
            let online_cpus =
                core::cmp::max(crate::kernel_lowlevel::smp::online_cpu_count() as usize, 1);
            if cpu >= online_cpus || cpu >= MAX_CPUS {
                return false;
            }
        }

        let was_ready = self.ready_threads[id.0 / 64] & (1u64 << (id.0 % 64)) != 0;
        if was_ready {
            self.set_ready_bit(id.0, false);
        }
        self.threads[id.0].cpu_affinity = cpu_id;
        if was_ready {
            self.set_ready_bit(id.0, true);
        }
        let thread = &mut self.threads[id.0];
        if thread.state != ThreadState::Running {
            thread.current_cpu = cpu_id;
        } else if let Some(cpu) = cpu_id {
            if thread.current_cpu != Some(cpu) {
                thread.time_slice = 0;
            }
        }
        self.kick_ready_thread(id);
        true
    }

    pub fn bind_thread_process(&mut self, id: ThreadId, process_id: usize) -> bool {
        if id.0 >= MAX_THREADS || self.threads[id.0].state == ThreadState::Empty {
            return false;
        }
        self.schedule_info[id.0].process_id = process_id;
        true
    }

    pub fn live_thread_count_for_process(&self, process_id: usize) -> usize {
        let mut count = 0usize;
        for idx in 1..MAX_THREADS {
            let thread = &self.threads[idx];
            if thread.state != ThreadState::Empty
                && thread.state != ThreadState::Terminated
                && self.schedule_info[idx].process_id == process_id
            {
                count += 1;
            }
        }
        count
    }

    pub fn set_thread_time_slice(&mut self, id: ThreadId, ticks: u32) -> bool {
        if id.0 == 0 || id.0 >= MAX_THREADS || ticks == 0 {
            return false;
        }
        if self.threads[id.0].state == ThreadState::Empty {
            return false;
        }
        self.schedule_info[id.0].time_slice_ticks = ticks;
        if id == self.current() {
            if let Some(tcb) = self.get_thread_mut(id) {
                tcb.time_slice = core::cmp::min(tcb.time_slice, ticks);
                if tcb.time_slice == 0 {
                    tcb.time_slice = ticks;
                }
            }
        }
        true
    }

    pub fn thread_time_slice_ticks(&self, id: ThreadId) -> Option<u32> {
        if id.0 < MAX_THREADS && self.threads[id.0].state != ThreadState::Empty {
            Some(self.schedule_info[id.0].time_slice_ticks)
        } else {
            None
        }
    }

    pub fn sample_workers_live(&self) -> bool {
        self.threads.iter().any(|thread| {
            thread.name == "sched_sample"
                && thread.state != ThreadState::Empty
                && thread.state != ThreadState::Terminated
        })
    }

    pub fn start_sample_workers(&mut self, requested: usize) -> SchedulerSampleResult {
        SAMPLE_DONE.store(0, core::sync::atomic::Ordering::Release);
        let _guard = SCHED_LOCK.lock_global();
        let current_cpu = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
        self.reap_deferred_thread_for_cpu(current_cpu);
        self.clear_trace();
        let online_cpus =
            core::cmp::max(crate::kernel_lowlevel::smp::online_cpu_count() as usize, 1);
        let open_slots = self.available_thread_slots();
        let requested_workers = requested.clamp(1, SCHED_SAMPLE_MAX_WORKERS);
        let wanted = requested_workers.min(open_slots);
        let mut created = 0usize;

        for slot in 0..wanted {
            let cpu = slot % online_cpus;
            if let Some(id) = self.create_thread_with_state_locked(
                sched_sample_worker,
                "sched_sample",
                Some(cpu),
                ThreadState::Ready,
            ) {
                let weight = 1 + ((slot / online_cpus) as u32 % 4);
                let priority = sample_priority_from_weight(weight);
                let cap = DEFAULT_CREDIT.saturating_mul(weight as i32);
                let _ = self.set_thread_credit(id, cap, cap, weight);
                let _ = self.set_thread_priority_locked(id, priority);
                let deadline = self
                    .tick_count
                    .saturating_add(DEFAULT_EDF_PERIOD_TICKS as u64)
                    .saturating_sub(u64::from(priority))
                    .saturating_add(slot as u64);
                let _ = self.set_thread_deadline(id, deadline, DEFAULT_EDF_PERIOD_TICKS);
                self.push_trace_entry(cpu, id.0);
                created += 1;
            }
        }

        SchedulerSampleResult {
            requested: requested_workers,
            created,
            failed: requested_workers.saturating_sub(created),
            online_cpus,
        }
    }

    fn available_thread_slots(&self) -> usize {
        let mut slots = 0usize;
        for idx in 1..MAX_THREADS {
            if self.threads[idx].state == ThreadState::Empty {
                slots += 1;
            }
        }
        slots
    }

    fn defer_terminated_thread_before_switch(&mut self, cpu_id: usize, id: ThreadId) -> bool {
        if id.0 < MAX_THREADS && self.threads[id.0].state == ThreadState::Terminated {
            self.deferred_retirements.record_before_switch(cpu_id, id.0)
        } else {
            true
        }
    }

    fn reap_deferred_thread_for_cpu(&mut self, cpu_id: usize) {
        let _ = self
            .deferred_retirements
            .confirm_after_switch(cpu_id, self.current().0);
        let Some(idx) = self.deferred_retirements.take_reclaimable(cpu_id) else {
            return;
        };
        if idx >= MAX_THREADS {
            return;
        }
        if self.threads[idx]
            .on_cpu
            .load(core::sync::atomic::Ordering::Acquire)
            != 0
        {
            let _ = self.deferred_retirements.record_before_switch(cpu_id, idx);
            return;
        }
        // The retired thread has switched away. Free its user page tables
        // before reusing its kernel stack, and never from that stack.
        crate::syscall::linux_process_memory::reclaim_deferred_address_space(
            idx,
            self.current().0,
        );

        let thread = &self.threads[idx];
        let action = scheduler_retired_slot_reuse_action(
            thread.state == ThreadState::Terminated,
            idx,
            self.current().0,
            Some(idx),
            !thread.stack.0.is_null(),
            thread.stack_size != 0,
        );
        match action {
            SchedulerSlotReuse::Unavailable => return,
            SchedulerSlotReuse::ResetOnly => {}
            SchedulerSlotReuse::DeallocateAndReuse => {
                if let Ok(layout) = alloc::alloc::Layout::from_size_align(thread.stack_size, 16) {
                    // SAFETY: deferred stacks come from ThreadStack::alloc with this layout,
                    // and the originating CPU confirmed that it switched to another stack.
                    unsafe {
                        alloc::alloc::dealloc(thread.stack.0, layout);
                    }
                } else {
                    return;
                }
            }
        }

        crate::kernel_lowlevel::kernel_budget::discharge_thread(idx);
        self.threads[idx] = ThreadControlBlock::new();
        self.threads[idx].id = ThreadId(idx);
        self.schedule_info[idx] = ThreadScheduleInfo::empty();
        self.set_ready_bit(idx, false);
        self.suspended_threads[idx] = false;
    }

    fn clear_trace(&mut self) {
        self.trace_entries = [SchedulerTraceEntry::empty(); SCHED_TRACE_CAPACITY];
        self.trace_next = 0;
        self.trace_len = 0;
    }

    fn push_trace_entry(&mut self, cpu_id: usize, thread_id: usize) {
        self.push_trace_entry_at_tick(self.tick_count, cpu_id, thread_id);
    }

    fn push_trace_entry_at_tick(&mut self, tick: u64, cpu_id: usize, thread_id: usize) {
        if SCHED_TRACE_CAPACITY == 0 {
            return;
        }
        self.trace_entries[self.trace_next] = SchedulerTraceEntry {
            tick,
            cpu_id,
            thread_id,
            mpidr: if cpu_id == crate::kernel_lowlevel::smp::current_cpu_id() as usize {
                crate::kernel_lowlevel::cpu_local::mpidr()
            } else {
                crate::kernel_lowlevel::smp::cpu_mpidr(cpu_id)
            },
        };
        self.trace_next = (self.trace_next + 1) % SCHED_TRACE_CAPACITY;
        if self.trace_len < SCHED_TRACE_CAPACITY {
            self.trace_len += 1;
        }
    }

    pub fn record_sample_worker_snapshot(&mut self) -> usize {
        let mut workers = [SchedulerSampleTraceWorker::empty(); MAX_THREADS];
        let mut worker_count = 0usize;
        for idx in 1..MAX_THREADS {
            let worker = {
                let thread = &self.threads[idx];
                if thread.name == "sched_sample" && thread.state != ThreadState::Empty {
                    Some(SchedulerSampleTraceWorker {
                        cpu_id: thread.current_cpu.or(thread.cpu_affinity).unwrap_or(0),
                        thread_id: idx,
                        total_ticks: thread.total_ticks,
                        schedule_info: self.schedule_info[idx],
                    })
                } else {
                    None
                }
            };
            if let Some(worker) = worker {
                workers[worker_count] = worker;
                worker_count += 1;
            }
        }
        if worker_count == 0 {
            return 0;
        }
        sort_sample_trace_workers(&mut workers, worker_count);

        let mut cpu_rows = [usize::MAX; MAX_CPUS];
        let mut cpu_count = 0usize;
        for worker in workers[..worker_count].iter().copied() {
            if !contains_usize(&cpu_rows[..cpu_count], worker.cpu_id) && cpu_count < cpu_rows.len()
            {
                cpu_rows[cpu_count] = worker.cpu_id;
                cpu_count += 1;
            }
        }
        sort_usize_prefix(&mut cpu_rows, cpu_count);

        let mut preview_workers = workers;
        let mut preview_offsets = [0u64; MAX_CPUS];
        let mut preview_rr_cursor_by_cpu = [0usize; MAX_CPUS];
        let snapshot_rounds = sample_trace_snapshot_rounds(worker_count);
        for worker in preview_workers[..worker_count].iter().copied() {
            let cpu_slot = core::cmp::min(worker.cpu_id, MAX_CPUS.saturating_sub(1));
            preview_offsets[cpu_slot] =
                preview_offsets[cpu_slot].saturating_add(sample_trace_worker_slice_ticks(worker));
        }
        for _round in 0..snapshot_rounds {
            for cpu in cpu_rows[..cpu_count].iter().copied() {
                let cpu_slot = core::cmp::min(cpu, MAX_CPUS.saturating_sub(1));
                let workers_on_cpu = count_workers_on_cpu(&preview_workers[..worker_count], cpu);
                let mut picked_in_round = [false; MAX_THREADS];
                for _ in 0..workers_on_cpu {
                    if let Some(worker_index) = pick_sample_trace_worker(
                        &mut preview_workers[..worker_count],
                        self.policy,
                        cpu,
                        &mut preview_rr_cursor_by_cpu,
                        &picked_in_round,
                    ) {
                        picked_in_round[worker_index] = true;
                        let worker = preview_workers[worker_index];
                        preview_offsets[cpu_slot] = preview_offsets[cpu_slot]
                            .saturating_add(sample_trace_worker_slice_ticks(worker));
                    }
                }
            }
        }

        let mut total_ticks = 1u64;
        for offset in preview_offsets {
            total_ticks = core::cmp::max(total_ticks, offset);
        }
        let base_tick = self.tick_count.saturating_sub(total_ticks);
        self.clear_trace();

        let mut recorded = 0usize;
        let mut cpu_trace_offsets = [0u64; MAX_CPUS];
        for worker in workers[..worker_count].iter().copied() {
            let cpu_slot = core::cmp::min(worker.cpu_id, MAX_CPUS.saturating_sub(1));
            self.push_trace_entry_at_tick(
                base_tick.saturating_add(cpu_trace_offsets[cpu_slot]),
                worker.cpu_id,
                worker.thread_id,
            );
            cpu_trace_offsets[cpu_slot] =
                cpu_trace_offsets[cpu_slot].saturating_add(sample_trace_worker_slice_ticks(worker));
            recorded += 1;
        }

        let mut rr_cursor_by_cpu = [0usize; MAX_CPUS];
        for _round in 0..snapshot_rounds {
            for cpu in cpu_rows[..cpu_count].iter().copied() {
                let cpu_slot = core::cmp::min(cpu, MAX_CPUS.saturating_sub(1));
                let workers_on_cpu = count_workers_on_cpu(&workers[..worker_count], cpu);
                let mut picked_in_round = [false; MAX_THREADS];
                for _ in 0..workers_on_cpu {
                    if let Some(worker_index) = pick_sample_trace_worker(
                        &mut workers[..worker_count],
                        self.policy,
                        cpu,
                        &mut rr_cursor_by_cpu,
                        &picked_in_round,
                    ) {
                        picked_in_round[worker_index] = true;
                        let worker = workers[worker_index];
                        self.push_trace_entry_at_tick(
                            base_tick.saturating_add(cpu_trace_offsets[cpu_slot]),
                            cpu,
                            worker.thread_id,
                        );
                        cpu_trace_offsets[cpu_slot] = cpu_trace_offsets[cpu_slot]
                            .saturating_add(sample_trace_worker_slice_ticks(worker));
                        recorded += 1;
                    }
                }
            }
        }
        recorded
    }

    pub fn record_trace_sample(&mut self, cpu_id: usize) {
        if self.trace_len != 0 {
            let last_idx = if self.trace_next == 0 {
                SCHED_TRACE_CAPACITY - 1
            } else {
                self.trace_next - 1
            };
            let last = self.trace_entries[last_idx];
            let min_tick_delta = self
                .thread_time_slice_ticks(self.current_on(cpu_id))
                .unwrap_or(self.time_slice_ticks)
                .max(1) as u64;
            if last.cpu_id == cpu_id
                && last.thread_id == self.current_on(cpu_id).0
                && self.tick_count.saturating_sub(last.tick) < min_tick_delta
            {
                return;
            }
        }

        self.push_trace_entry(cpu_id, self.current_on(cpu_id).0);
    }

    pub fn record_trace_switch(&mut self, cpu_id: usize) {
        self.push_trace_entry(cpu_id, self.current_on(cpu_id).0);
    }

    pub fn trace_len(&self) -> usize {
        self.trace_len
    }

    pub fn trace_entry(&self, age_index: usize) -> Option<SchedulerTraceEntry> {
        if age_index >= self.trace_len || SCHED_TRACE_CAPACITY == 0 {
            return None;
        }
        let oldest = if self.trace_len == SCHED_TRACE_CAPACITY {
            self.trace_next
        } else {
            0
        };
        let idx = (oldest + age_index) % SCHED_TRACE_CAPACITY;
        Some(self.trace_entries[idx])
    }

    pub fn trace_entry_is_sample_worker(&self, entry: SchedulerTraceEntry) -> bool {
        if entry.thread_id >= MAX_THREADS {
            return false;
        }
        self.threads[entry.thread_id].name == "sched_sample"
    }

    pub fn trace_entry_is_task(&self, entry: SchedulerTraceEntry) -> bool {
        if entry.thread_id == ThreadId::IDLE.0 || entry.thread_id >= MAX_THREADS {
            return false;
        }
        let thread = &self.threads[entry.thread_id];
        thread.state != ThreadState::Empty && !thread.name.is_empty()
    }

    pub fn time_slice_ticks(&self) -> u32 {
        self.time_slice_ticks
    }

    pub fn active_threads(&self) -> usize {
        self.active_threads
    }

    /// Get the current thread ID for this physical CPU.
    pub fn current(&self) -> ThreadId {
        ThreadId(crate::kernel_lowlevel::cpu_local::current_thread_id())
    }

    /// `[base, end)` of the kernel stack recorded for `id`.
    ///
    /// Read-only. Idle is the static image stack; other threads are the
    /// heap block from `ThreadStack::alloc` stored on the TCB.
    pub(crate) fn kernel_stack_range(&self, id: usize) -> Option<(usize, usize)> {
        let thread = self.threads.get(id)?;
        let base = thread.stack.0 as usize;
        let size = thread.stack_size;
        if base == 0 || size == 0 {
            return None;
        }
        let end = base.checked_add(size)?;
        Some((base, end))
    }

    fn current_on(&self, cpu_id: usize) -> ThreadId {
        ThreadId(crate::kernel_lowlevel::cpu_local::current_thread_id_on(cpu_id))
    }

    pub fn thread_context_live(&self, id: usize) -> bool {
        if id >= MAX_THREADS {
            return true;
        }
        if self.threads[id]
            .on_cpu
            .load(core::sync::atomic::Ordering::Acquire)
            != 0
        {
            return true;
        }
        for cpu in 0..MAX_CPUS {
            if self.current_on(cpu).0 == id {
                return true;
            }
        }
        false
    }

    fn set_current(&mut self, id: ThreadId) {
        crate::kernel_lowlevel::cpu_local::set_current_thread_id(id.0);
    }

    fn set_current_on(&mut self, cpu_id: usize, id: ThreadId) {
        crate::kernel_lowlevel::cpu_local::set_current_thread_id_on(cpu_id, id.0);
    }

    fn kick_ready_thread(&self, id: ThreadId) {
        if id.0 >= MAX_THREADS {
            return;
        }
        let thread = &self.threads[id.0];
        if thread.state != ThreadState::Ready {
            return;
        }
        let local = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
        if let Some(cpu) = thread.cpu_affinity {
            if cpu != local {
                request_cpu_resched(cpu);
            }
            return;
        }
        // An unpinned thread must wake an idle CPU. Waiting for that CPU's
        // next timer tick leaves the wake on the waker's core.
        for cpu in 0..MAX_CPUS {
            if cpu != local && self.current_on(cpu).0 == ThreadId::IDLE.0 {
                request_cpu_resched(cpu);
                return;
            }
        }
    }

    /// Reconcile the current-thread marker with a trap frame that interrupted
    /// a running thread after a blocking syscall handoff.
    pub fn reconcile_current_thread(&mut self, id: ThreadId) -> bool {
        let _guard = SCHED_LOCK.lock_global();
        if id.0 == ThreadId::IDLE.0 || id.0 >= MAX_THREADS {
            return false;
        }
        if self.threads[id.0].state != ThreadState::Running {
            return false;
        }
        self.set_current(id);
        true
    }

    /// Get a reference to a thread's TCB
    pub fn get_thread(&self, id: ThreadId) -> Option<&ThreadControlBlock> {
        if id.0 < MAX_THREADS {
            Some(&self.threads[id.0])
        } else {
            None
        }
    }

    /// Get a mutable reference to a thread's TCB
    pub fn get_thread_mut(&mut self, id: ThreadId) -> Option<&mut ThreadControlBlock> {
        if id.0 < MAX_THREADS {
            Some(&mut self.threads[id.0])
        } else {
            None
        }
    }

    /// Schedule the next thread using the active policy.
    pub fn schedule_next(&mut self) -> Option<ThreadId> {
        self.schedule_next_filtered(None)
    }

    /// Schedule the next thread for a specific CPU using the active policy.
    pub fn schedule_next_for_cpu(&mut self, cpu_id: usize) -> Option<ThreadId> {
        self.schedule_next_filtered(Some(cpu_id))
    }

    fn schedule_next_filtered(&mut self, cpu_id: Option<usize>) -> Option<ThreadId> {
        self.rebuild_ready_index();
        if self.active_threads <= 1 {
            return Some(ThreadId::IDLE);
        }

        let selected = match self.policy {
            SchedulePolicy::RoundRobin => self.pick_round_robin(cpu_id),
            SchedulePolicy::Edf => self.pick_edf(cpu_id),
            SchedulePolicy::Credit => self.pick_credit(cpu_id),
            SchedulePolicy::Fair => self.pick_fair(cpu_id),
        };

        selected.map(ThreadId).or(Some(ThreadId::IDLE))
    }

    /// Rebuild the derived ready indexes from the authoritative thread states.
    ///
    /// Scheduler state can be changed by interrupt and syscall paths that do
    /// not share the normal ready-bit transition helper. Recomputing at the
    /// picker boundary prevents a stale bitmap or priority count from hiding
    /// a runnable thread indefinitely.
    fn rebuild_ready_index(&mut self) {
        debug_assert_sched_held();
        self.ready_threads = [0; READY_BITMAP_WORDS];
        self.ready_priority_counts = [0; 256];
        for counts in &mut self.ready_priority_counts_by_cpu {
            *counts = [0; 256];
        }

        let scan_limit = self.thread_scan_limit.min(MAX_THREADS);
        for index in 1..scan_limit {
            if self.threads[index].state == ThreadState::Ready {
                self.set_ready_bit(index, true);
            }
        }
    }

    #[inline]
    fn thread_scan_limit(&self) -> usize {
        self.thread_scan_limit.max(2).min(MAX_THREADS)
    }

    #[inline]
    fn set_ready_bit(&mut self, index: usize, ready: bool) {
        debug_assert_sched_held();
        if index == 0 || index >= MAX_THREADS {
            return;
        }
        let word = index / 64;
        let mask = 1u64 << (index % 64);
        let was_ready = self.ready_threads[word] & mask != 0;
        if was_ready == ready {
            return;
        }
        let priority = self.schedule_info[index].priority as usize;
        if ready {
            self.ready_threads[word] |= mask;
            self.ready_priority_counts[priority] =
                self.ready_priority_counts[priority].saturating_add(1);
        } else {
            self.ready_threads[word] &= !mask;
            self.ready_priority_counts[priority] =
                self.ready_priority_counts[priority].saturating_sub(1);
        }
        match self.threads[index].cpu_affinity {
            Some(cpu) if cpu < MAX_CPUS => {
                let count = &mut self.ready_priority_counts_by_cpu[cpu][priority];
                if ready {
                    *count = count.saturating_add(1);
                } else {
                    *count = count.saturating_sub(1);
                }
            }
            None => {
                for counts in &mut self.ready_priority_counts_by_cpu {
                    let count = &mut counts[priority];
                    if ready {
                        *count = count.saturating_add(1);
                    } else {
                        *count = count.saturating_sub(1);
                    }
                }
            }
            Some(_) => {}
        }
    }

    fn visit_ready_threads<F>(&self, start: usize, limit: usize, mut visitor: F) -> bool
    where
        F: FnMut(usize) -> bool,
    {
        let runnable_slots = limit.saturating_sub(1);
        if runnable_slots == 0 {
            return false;
        }
        let first = if start <= 1 || start >= limit {
            1
        } else {
            start
        };
        for offset in 0..runnable_slots {
            let index = 1 + ((first - 1 + offset) % runnable_slots);
            let word = index / 64;
            let mask = 1u64 << (index % 64);
            if self.ready_threads[word] & mask != 0 && visitor(index) {
                return true;
            }
        }
        false
    }

    fn thread_allowed_on_cpu(&self, idx: usize, cpu_id: Option<usize>) -> bool {
        match cpu_id {
            Some(cpu) => {
                let thread_cpu = self.threads[idx].cpu_affinity;
                smros_sched_task_allowed_on_cpu_body!(
                    thread_cpu.is_some(),
                    thread_cpu.unwrap_or(0),
                    true,
                    cpu
                )
            }
            None => true,
        }
    }

    fn candidate_can_run(&self, idx: usize, current: usize, cpu_id: Option<usize>) -> bool {
        smros_sched_pick_allowed_body!(
            object_logic::scheduler_can_run(
                idx,
                current,
                self.threads[idx].state == ThreadState::Ready
            ),
            self.threads[idx]
                .on_cpu
                .load(core::sync::atomic::Ordering::Acquire)
                != 0,
            self.thread_allowed_on_cpu(idx, cpu_id),
            idx == current
        )
    }

    fn highest_ready_priority(&self, cpu_id: Option<usize>) -> Option<u8> {
        let current = self.current().0;
        let current_ready = current < MAX_THREADS
            && self.ready_threads[current / 64] & (1u64 << (current % 64)) != 0;
        for priority in (0..256).rev() {
            let ready_count = match cpu_id {
                Some(cpu) if cpu < MAX_CPUS => self.ready_priority_counts_by_cpu[cpu][priority],
                Some(_) => 0,
                None => self.ready_priority_counts[priority],
            };
            if ready_count == 0 {
                continue;
            }
            if !current_ready {
                return Some(priority as u8);
            }
            let mut found = false;
            self.visit_ready_threads(1, self.thread_scan_limit(), |idx| {
                if self.schedule_info[idx].priority as usize == priority
                    && self.candidate_can_run(idx, current, cpu_id)
                {
                    found = true;
                    return true;
                }
                false
            });
            if found {
                return Some(priority as u8);
            }
        }
        None
    }

    fn ready_higher_priority_exists(&self, cpu_id: Option<usize>) -> bool {
        if self.current().0 == ThreadId::IDLE.0 {
            return false;
        }
        let Some(best_ready_priority) = self.highest_ready_priority(cpu_id) else {
            return false;
        };
        let current_priority = self.schedule_info[self.current().0].priority;
        smros_sched_priority_should_preempt_body!(current_priority, true, best_ready_priority)
    }

    fn pick_round_robin(&mut self, cpu_id: Option<usize>) -> Option<usize> {
        let start = self.next_thread;
        let current = self.current().0;
        let scan_limit = self.thread_scan_limit();
        let mut selected = None;
        let best_priority = self.highest_ready_priority(cpu_id)?;
        self.visit_ready_threads(start, scan_limit, |idx| {
            if self.schedule_info[idx].priority == best_priority
                && self.candidate_can_run(idx, current, cpu_id)
            {
                selected = Some(idx);
                return true;
            }
            false
        });
        let selected = selected?;
        self.next_thread = (selected + 1) % scan_limit;
        Some(selected)
    }

    fn pick_edf(&mut self, cpu_id: Option<usize>) -> Option<usize> {
        let start = self.next_thread;
        let mut attempts = 0;
        let current = self.current().0;
        let mut best: Option<usize> = None;
        let mut best_deadline = u64::MAX;
        let best_priority = self.highest_ready_priority(cpu_id)?;
        let scan_limit = self.thread_scan_limit();

        while attempts < scan_limit {
            let idx = object_logic::scheduler_candidate_index(start, attempts, scan_limit);
            if self.candidate_can_run(idx, current, cpu_id)
                && self.schedule_info[idx].priority == best_priority
            {
                let deadline = self.schedule_info[idx].deadline_tick;
                if smros_sched_edf_better_body!(deadline, best.is_some(), best_deadline) {
                    best = Some(idx);
                    best_deadline = deadline;
                }
            }
            attempts += 1;
        }

        if let Some(idx) = best {
            self.next_thread = (idx + 1) % scan_limit;
        }
        best
    }

    fn pick_credit(&mut self, cpu_id: Option<usize>) -> Option<usize> {
        let best_priority = self.highest_ready_priority(cpu_id)?;
        if !self.any_ready_credit(cpu_id, best_priority) {
            self.refill_credits();
        }

        let start = self.next_thread;
        let mut attempts = 0;
        let current = self.current().0;
        let mut best: Option<usize> = None;
        let mut best_credit = i32::MIN;
        let scan_limit = self.thread_scan_limit();

        while attempts < scan_limit {
            let idx = object_logic::scheduler_candidate_index(start, attempts, scan_limit);
            if self.candidate_can_run(idx, current, cpu_id)
                && self.schedule_info[idx].priority == best_priority
            {
                let credit = self.schedule_info[idx].credit;
                if smros_sched_credit_better_body!(credit, best.is_some(), best_credit) {
                    best = Some(idx);
                    best_credit = credit;
                }
            }
            attempts += 1;
        }

        if let Some(idx) = best {
            self.next_thread = (idx + 1) % scan_limit;
        }
        best
    }

    fn pick_fair(&mut self, cpu_id: Option<usize>) -> Option<usize> {
        let start = self.next_thread;
        let mut attempts = 0;
        let current = self.current().0;
        let mut best: Option<usize> = None;
        let mut best_ticks = 0u32;
        let mut best_weight = 1u32;
        let best_priority = self.highest_ready_priority(cpu_id)?;
        let scan_limit = self.thread_scan_limit();

        while attempts < scan_limit {
            let idx = object_logic::scheduler_candidate_index(start, attempts, scan_limit);
            if self.candidate_can_run(idx, current, cpu_id)
                && self.schedule_info[idx].priority == best_priority
            {
                let ticks = self.threads[idx].total_ticks;
                let weight = self.schedule_info[idx].weight;
                if smros_sched_fair_better_body!(
                    ticks,
                    weight,
                    best.is_some(),
                    best_ticks,
                    best_weight
                ) {
                    best = Some(idx);
                    best_ticks = ticks;
                    best_weight = weight;
                }
            }
            attempts += 1;
        }

        if let Some(idx) = best {
            self.next_thread = (idx + 1) % scan_limit;
        }
        best
    }

    fn any_ready_credit(&self, cpu_id: Option<usize>, priority: u8) -> bool {
        let current = self.current().0;
        for idx in 1..self.thread_scan_limit() {
            if self.candidate_can_run(idx, current, cpu_id)
                && self.schedule_info[idx].priority == priority
                && self.schedule_info[idx].credit > 0
            {
                return true;
            }
        }
        false
    }

    fn refill_credits(&mut self) {
        for idx in 1..self.thread_scan_limit() {
            if self.threads[idx].state == ThreadState::Ready
                || self.threads[idx].state == ThreadState::Running
            {
                let info = &mut self.schedule_info[idx];
                info.credit = smros_sched_refill_credit_body!(
                    info.credit_cap,
                    info.weight,
                    DEFAULT_CREDIT,
                    MAX_CREDIT_WEIGHT
                );
            }
        }
    }

    fn advance_deadline(&mut self, idx: usize) {
        if idx == 0 || idx >= MAX_THREADS {
            return;
        }
        let info = &mut self.schedule_info[idx];
        info.deadline_tick = smros_sched_advance_deadline_body!(
            info.deadline_tick,
            self.tick_count,
            info.period_ticks
        );
    }

    pub fn run_policy_self_test(&self) -> SchedulerPolicyTestResult {
        let tasks = [
            ScheduleTestTask {
                id: 1,
                ready: true,
                deadline_tick: 90,
                credit: 30,
                total_ticks: 18,
                weight: 1,
                priority: 1,
                cpu_affinity: None,
            },
            ScheduleTestTask {
                id: 2,
                ready: true,
                deadline_tick: 40,
                credit: 10,
                total_ticks: 20,
                weight: 5,
                priority: 2,
                cpu_affinity: Some(1),
            },
            ScheduleTestTask {
                id: 3,
                ready: true,
                deadline_tick: 70,
                credit: 80,
                total_ticks: 12,
                weight: 1,
                priority: 2,
                cpu_affinity: None,
            },
            ScheduleTestTask {
                id: 4,
                ready: false,
                deadline_tick: 10,
                credit: 200,
                total_ticks: 0,
                weight: 1,
                priority: 3,
                cpu_affinity: None,
            },
        ];

        SchedulerPolicyTestResult {
            round_robin: pick_round_robin_from_tasks(&tasks, 2, None).unwrap_or(0),
            edf: pick_edf_from_tasks(&tasks, None).unwrap_or(0),
            credit: pick_credit_from_tasks(&tasks, None).unwrap_or(0),
            fair: pick_fair_from_tasks(&tasks, None).unwrap_or(0),
            cpu_filtered: pick_edf_from_tasks(&tasks, Some(0)).unwrap_or(0),
        }
    }

    /// Handle timer tick (called from interrupt handler)
    pub fn on_timer_tick(&mut self) {
        let _guard = SCHED_LOCK.lock_global();
        let elapsed = ELAPSED_TIMER_TICKS.swap(1, Ordering::AcqRel).max(1);
        let current_cpu = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
        self.reap_deferred_thread_for_cpu(current_cpu);
        self.tick_count = self.tick_count.saturating_add(elapsed);

        // Decrement current thread's time slice by every missed period.
        let current = self.current();
        let policy = self.policy;
        let tick_count = self.tick_count;
        let mut advance_deadline = false;
        let mut force_preempt = false;
        if let Some(tcb) = self.get_thread_mut(current) {
            tcb.time_slice = smros_sched_time_slice_after_elapsed_body!(tcb.time_slice, elapsed);
            let add = elapsed.min(u32::MAX as u64) as u32;
            tcb.total_ticks = tcb.total_ticks.saturating_add(add);
            if current.0 != 0 && policy == SchedulePolicy::Edf && tcb.time_slice == 0 {
                force_preempt = true;
            }
        }

        if current.0 != 0 {
            match policy {
                SchedulePolicy::Edf => {
                    if force_preempt || tick_count >= self.schedule_info[current.0].deadline_tick {
                        if let Some(tcb) = self.get_thread_mut(current) {
                            tcb.time_slice = 0;
                        }
                        advance_deadline = true;
                    }
                }
                SchedulePolicy::Credit => {
                    let exhausted = {
                        let info = &mut self.schedule_info[current.0];
                        info.credit = smros_sched_credit_after_elapsed_body!(info.credit, elapsed);
                        info.credit <= 0
                    };
                    if exhausted {
                        if let Some(tcb) = self.get_thread_mut(current) {
                            tcb.time_slice = 0;
                        }
                    }
                }
                SchedulePolicy::RoundRobin => {}
                SchedulePolicy::Fair => {}
            }
        }

        if advance_deadline {
            self.advance_deadline(current.0);
        }
    }

    /// Charge this CPU's current thread only. Secondaries must not bump the
    /// global tick or run the CPU0 expiry scan.
    pub fn on_local_timeslice(&mut self) {
        let _guard = SCHED_LOCK.lock_global();
        let current = self.current();
        if current.0 == ThreadId::IDLE.0 {
            return;
        }
        if let Some(tcb) = self.get_thread_mut(current) {
            tcb.time_slice = smros_sched_time_slice_after_elapsed_body!(tcb.time_slice, 1u64);
            tcb.total_ticks = tcb.total_ticks.saturating_add(1);
        }
        match self.policy {
            SchedulePolicy::Edf => {
                if self.tick_count >= self.schedule_info[current.0].deadline_tick {
                    if let Some(tcb) = self.get_thread_mut(current) {
                        tcb.time_slice = 0;
                    }
                    self.advance_deadline(current.0);
                }
            }
            SchedulePolicy::Credit => {
                let info = &mut self.schedule_info[current.0];
                info.credit = smros_sched_credit_after_elapsed_body!(info.credit, 1u64);
                if info.credit <= 0 {
                    if let Some(tcb) = self.get_thread_mut(current) {
                        tcb.time_slice = 0;
                    }
                }
            }
            SchedulePolicy::RoundRobin | SchedulePolicy::Fair => {}
        }
    }

    /// Check if preemption is needed
    pub fn should_preempt(&self) -> bool {
        if let Some(tcb) = self.get_thread(self.current()) {
            if self.active_threads <= 1 {
                return false;
            }
            if self.ready_higher_priority_exists(tcb.current_cpu) {
                return true;
            }
            if tcb.time_slice == 0
                && self.schedule_info[self.current().0].priority
                    > self.highest_ready_priority(tcb.current_cpu).unwrap_or(0)
            {
                return false;
            }
            let info = self.schedule_info[self.current().0];
            smros_sched_should_preempt_body!(
                self.policy,
                SchedulePolicy::RoundRobin,
                SchedulePolicy::Edf,
                SchedulePolicy::Credit,
                SchedulePolicy::Fair,
                tcb.time_slice,
                self.active_threads,
                info.deadline_tick,
                self.tick_count,
                info.credit
            )
        } else {
            false
        }
    }

    /// Reset time slice for a thread
    pub fn reset_time_slice(&mut self, id: ThreadId) {
        let time_slice = self
            .thread_time_slice_ticks(id)
            .unwrap_or(self.time_slice_ticks);
        if let Some(tcb) = self.get_thread_mut(id) {
            tcb.time_slice = time_slice;
        }
    }

    fn charge_current_runtime(&mut self, units: u32) {
        if self.current().0 == ThreadId::IDLE.0 {
            return;
        }
        if let Some(tcb) = self.get_thread_mut(self.current()) {
            tcb.total_ticks = tcb.total_ticks.saturating_add(units);
        }
    }

    /// Block the current thread
    pub fn block_current(&mut self) {
        let _guard = SCHED_LOCK.lock_global();
        let current = self.current();
        if let Some(tcb) = self.get_thread_mut(current) {
            tcb.state = ThreadState::Blocked;
            tcb.time_slice = 0;
        }
        self.set_ready_bit(current.0, false);
    }

    /// Terminate the current thread
    pub fn terminate_current(&mut self) {
        let _guard = SCHED_LOCK.lock_global();
        let _ = self.terminate_thread_locked(self.current());
    }

    /// Mark the current thread terminated without freeing its stack.
    ///
    /// This is used by EL0 launcher return paths that are still executing on
    /// the launcher stack while selecting the next runnable thread.
    pub fn finish_current_without_stack_free(&mut self) {
        let _guard = SCHED_LOCK.lock_global();
        let _ = self.terminate_thread_locked(self.current());
    }

    /// Get tick count
    pub fn get_tick_count(&self) -> u64 {
        self.tick_count
    }

    /// Print scheduler status
    pub fn print_status(&self, serial: &mut crate::kernel_lowlevel::serial::Serial) {
        serial.write_str("\n=== Scheduler Status ===\n");
        serial.write_str("Active threads: ");
        print_number(serial, self.active_threads as u32);
        serial.write_str("\n");
        serial.write_str("Current thread: ");
        print_number(serial, self.current().0 as u32);
        serial.write_str("\n");
        serial.write_str("Tick count: ");
        print_number(serial, self.tick_count as u32);
        serial.write_str("\n");
        serial.write_str("Policy: ");
        serial.write_str(self.policy.as_str());
        serial.write_str("\n");
        serial.write_str("\nThread Table:\n");
        serial
            .write_str("ID  State      Name        CPU  TimeSlice  TotalTicks  Deadline  Credit\n");

        for i in 0..MAX_THREADS {
            let tcb = &self.threads[i];
            if tcb.state != ThreadState::Empty {
                tcb.print_info(serial);
                serial.write_str("    sched deadline=");
                print_number_u64(serial, self.schedule_info[i].deadline_tick);
                serial.write_str(" period=");
                print_number(serial, self.schedule_info[i].period_ticks);
                serial.write_str(" credit=");
                print_i32(serial, self.schedule_info[i].credit);
                serial.write_str("/");
                print_i32(serial, self.schedule_info[i].credit_cap);
                serial.write_str(" weight=");
                print_number(serial, self.schedule_info[i].weight);
                serial.write_str(" slice=");
                print_number(serial, self.schedule_info[i].time_slice_ticks);
                serial.write_str("\n");
            }
        }

        serial.write_str("=========================\n");
    }
}

/// Idle thread entry point
extern "C" fn idle_thread_entry() -> ! {
    loop {
        #[cfg(target_arch = "riscv64")]
        crate::service_deferred_riscv_timer_work();

        // Immediately try to schedule another thread
        // If shell (or other threads) are ready, switch to them
        // This prevents deadlocks and ensures cooperative scheduling
        schedule();

        // If we returned here, no other threads were ready.
        // A lost timer edge must not pin a timed-out POSIX test in its sleep:
        // the deadline is a hardware-counter tick, so check it before WFI.
        // Retire a blocked launch root here. The EL0 IRQ return can only abort
        // the thread it interrupted, and Hermes waits on the shell thread.
        crate::user_level::services::posix_test::enforce_timeout();
        if crate::syscall::linux_task::root_timeout_armed() {
            continue;
        }
        // Wait for interrupt (timer will trigger scheduler check)
        thread::wait_for_interrupt();
    }
}

/// Perform a context switch to the next thread
pub fn schedule() {
    crate::syscall::lock_order::assert_not_held(
        crate::syscall::lock_order::LOCK_RANK_KOBJ,
        "schedule",
    );
    crate::syscall::lock_order::assert_not_held(
        crate::syscall::lock_order::LOCK_RANK_CAP,
        "schedule",
    );
    schedule_on_cpu(current_logical_cpu());
}

/// Physical CPU id of the core executing this call.
fn current_logical_cpu() -> usize {
    let cpu = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
    core::cmp::min(cpu, MAX_CPUS.saturating_sub(1))
}

/// Start the first user thread (called from kernel_main)
/// This function never returns - it jumps to the first thread
pub fn start_first_thread() -> ! {
    let s = scheduler();
    let next = {
        let _guard = SCHED_LOCK.lock_global();
        let mut found_thread: Option<usize> = None;
        for i in 1..MAX_THREADS {
            if s.threads[i].state == ThreadState::Ready {
                found_thread = Some(i);
                break;
            }
        }
        found_thread.map(|i| {
            let next_id = ThreadId(i);
            let current_id = s.current();
            let current_tcb_ptr =
                s.get_thread_mut(current_id).unwrap() as *mut ThreadControlBlock;
            let next_tcb_ptr = s.get_thread_mut(next_id).unwrap() as *mut ThreadControlBlock;
            let next_time_slice = s
                .thread_time_slice_ticks(next_id)
                .unwrap_or(s.time_slice_ticks);
            unsafe {
                (*current_tcb_ptr).state = ThreadState::Ready;
                s.set_ready_bit(current_id.0, true);
                (*next_tcb_ptr).state = ThreadState::Running;
                s.set_ready_bit(next_id.0, false);
                (*next_tcb_ptr).time_slice = next_time_slice;
                (*next_tcb_ptr).current_cpu = Some(0);
                (*next_tcb_ptr)
                    .on_cpu
                    .store(1, core::sync::atomic::Ordering::Release);
            }
            s.set_current_on(0, next_id);
            s.record_trace_switch(0);
            next_tcb_ptr
        })
    };

    if let Some(next_tcb_ptr) = next {
        #[cfg(target_arch = "riscv64")]
        crate::kernel_lowlevel::cpu::set_trap_stack_for_thread(s.current().0);

        #[cfg(target_arch = "riscv64")]
        crate::syscall::linux_process::switch_riscv_process_address_space(s.current().0);

        unsafe {
            thread::start_context(next_tcb_ptr);
        }
    }

    // No ready thread found, just halt
    loop {
        thread::wait_for_interrupt();
    }
}

/// Helper function to print a number
fn print_number(serial: &mut crate::kernel_lowlevel::serial::Serial, mut num: u32) {
    if num == 0 {
        serial.write_byte(b'0');
        return;
    }

    let mut buf = [0u8; 10];
    let mut i = 0;

    while num > 0 && i < 10 {
        buf[i] = b'0' + (num % 10) as u8;
        num /= 10;
        i += 1;
    }

    // Print in reverse order
    for j in 0..i {
        serial.write_byte(buf[i - 1 - j]);
    }
}

fn print_number_u64(serial: &mut crate::kernel_lowlevel::serial::Serial, mut num: u64) {
    if num == 0 {
        serial.write_byte(b'0');
        return;
    }

    let mut buf = [0u8; 20];
    let mut i = 0;

    while num > 0 && i < 20 {
        buf[i] = b'0' + (num % 10) as u8;
        num /= 10;
        i += 1;
    }

    for j in 0..i {
        serial.write_byte(buf[i - 1 - j]);
    }
}

fn print_i32(serial: &mut crate::kernel_lowlevel::serial::Serial, value: i32) {
    if value < 0 {
        serial.write_byte(b'-');
        print_number(serial, value.saturating_abs() as u32);
    } else {
        print_number(serial, value as u32);
    }
}

fn yield_should_wfi(cpu_id: usize) -> bool {
    let s = scheduler();
    let _guard = SCHED_LOCK.lock_global();
    s.charge_current_runtime(1);
    let current = s.current();
    if current.0 != ThreadId::IDLE.0 {
        s.rebuild_ready_index();
        if s.highest_ready_priority(Some(cpu_id)).is_none() {
            if let Some(tcb) = s.get_thread_mut(current) {
                tcb.time_slice = 0;
            }
            return true;
        }
    }
    if let Some(tcb) = s.get_thread_mut(current) {
        tcb.time_slice = 0;
    }
    s.next_thread = current.0.saturating_add(1);
    false
}

pub fn sample_workers_done() -> u64 {
    SAMPLE_DONE.load(core::sync::atomic::Ordering::Acquire)
}

/// Switch away only when another thread is ready on this CPU. Never WFI.
pub fn poll_runnable() {
    crate::user_level::services::posix_test::enforce_timeout();
    if crate::kernel_objects::campaign_watch::exceeded(
        crate::kernel_lowlevel::timer::get_nanoseconds(),
    ) {
        crate::kernel_objects::campaign_watch::expire_and_reset();
    }
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    if !yield_should_wfi(current_logical_cpu()) {
        schedule();
    }
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
}

/// Wait for local ready work or a remote progress IPI.
///
/// Secondary idle already uses unmasked WFI because `wait_for_interrupt`
/// masks DAIF and QEMU TCG drops GICv3 SGIs. The shell waiter must do the
/// same, or a worker that finishes on another CPU never wakes CPU0.
pub fn wait_for_progress() {
    crate::user_level::services::posix_test::enforce_timeout();
    if crate::kernel_objects::campaign_watch::exceeded(
        crate::kernel_lowlevel::timer::get_nanoseconds(),
    ) {
        crate::kernel_objects::campaign_watch::expire_and_reset();
    }
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    if !yield_should_wfi(current_logical_cpu()) {
        schedule();
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        return;
    }
    #[cfg(target_arch = "aarch64")]
    {
        let wake_ns = crate::kernel_lowlevel::timer::get_nanoseconds().saturating_add(1_000_000);
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        crate::kernel_lowlevel::cpu::unmask_timer_interrupts();
        // Program the compare after DAIF.I is clear. TCG discards the edge
        // when it is raised while interrupts are masked.
        crate::kernel_lowlevel::timer::arm_at_nanoseconds(wake_ns);
        if crate::kernel_lowlevel::cpu_local::take_need_resched() {
            crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
            return;
        }
        unsafe {
            core::arch::asm!(
                "dsb sy",
                "isb",
                "wfi",
                options(nomem, nostack, preserves_flags),
            );
        }
        let _ = crate::kernel_lowlevel::cpu_local::take_need_resched();
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        crate::kernel_lowlevel::cpu::wait_for_interrupt();
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    }
}

/// Yield the current thread's time slice voluntarily
pub fn yield_now() {
    // Bound a POSIX test before this thread WFIs. The shell is not the launch
    // root, so the user-mode abort path will not see it.
    crate::user_level::services::posix_test::enforce_timeout();
    if crate::kernel_objects::campaign_watch::exceeded(
        crate::kernel_lowlevel::timer::get_nanoseconds(),
    ) {
        crate::kernel_objects::campaign_watch::expire_and_reset();
    }
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let cpu_id = current_logical_cpu();
    if yield_should_wfi(cpu_id) {
        // Keep this thread runnable, then WFI so ARM64 TCG can retire
        // virtio/timer work and advance CNTPCT. RISC-V SBI timers still
        // tick during a busy yield, which is why the hang is ARM64-only.
        let wake_ns =
            crate::kernel_lowlevel::timer::get_nanoseconds().saturating_add(1_000_000);
        if crate::kernel_objects::campaign_watch::exceeded(wake_ns) {
            crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
            crate::kernel_objects::campaign_watch::expire_and_reset();
        }
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        crate::kernel_lowlevel::timer::arm_at_nanoseconds(wake_ns);
        if crate::kernel_lowlevel::cpu::irq_state_enabled(interrupt_state) {
            crate::kernel_lowlevel::cpu::wait_for_interrupt();
        }
        return;
    }
    schedule();
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
}

/// Yield the current thread's time slice on a specific CPU
pub fn yield_now_on_cpu(cpu_id: usize) {
    if crate::kernel_objects::campaign_watch::exceeded(
        crate::kernel_lowlevel::timer::get_nanoseconds(),
    ) {
        crate::kernel_objects::campaign_watch::expire_and_reset();
    }
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let executing_cpu = current_logical_cpu();
    let online = core::cmp::max(crate::kernel_lowlevel::smp::online_cpu_count() as usize, 1);
    let cpu_id = cpu_id.min(online.saturating_sub(1)).min(MAX_CPUS.saturating_sub(1));
    if cpu_id != executing_cpu {
        let current = scheduler().current();
        let _ = scheduler().set_thread_cpu_affinity(current, Some(cpu_id));
        request_cpu_resched(cpu_id);
        schedule_on_cpu(executing_cpu);
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        return;
    }
    if yield_should_wfi(cpu_id) {
        let wake_ns =
            crate::kernel_lowlevel::timer::get_nanoseconds().saturating_add(1_000_000);
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        crate::kernel_lowlevel::timer::arm_at_nanoseconds(wake_ns);
        if crate::kernel_lowlevel::cpu::irq_state_enabled(interrupt_state) {
            crate::kernel_lowlevel::cpu::wait_for_interrupt();
        }
        return;
    }
    schedule_on_cpu(cpu_id);
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
}

fn request_cpu_resched(cpu_id: usize) {
    crate::kernel_lowlevel::cpu_local::set_need_resched_on(cpu_id);
    crate::kernel_lowlevel::interrupt::send_resched_ipi(cpu_id as u32);
}

fn kick_other_cpus() {
    let local = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
    let online = core::cmp::max(crate::kernel_lowlevel::smp::online_cpu_count() as usize, 1);
    for cpu in 0..online.min(MAX_CPUS) {
        if cpu != local {
            request_cpu_resched(cpu);
        }
    }
}

/// Perform a context switch to the next thread on a specific CPU
pub fn schedule_on_cpu(cpu_id: usize) {
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let executing_cpu = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
    if cpu_id != executing_cpu {
        request_cpu_resched(cpu_id);
        crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
        return;
    }
    let s = scheduler();
    enum Switch {
        Context(
            *mut ThreadControlBlock,
            *mut ThreadControlBlock,
            ThreadId,
            *mut u32,
        ),
        Start(*mut ThreadControlBlock, ThreadId),
    }
    let switch = {
        let _guard = SCHED_LOCK.lock_global();
        s.reap_deferred_thread_for_cpu(executing_cpu);
        s.schedule_next_for_cpu(cpu_id).and_then(|next_id| {
            let current_id = s.current_on(cpu_id);
            if next_id == current_id {
                let stay = if next_id.0 == ThreadId::IDLE.0 && cpu_id != 0 {
                    Some(secondary_idle_tcb(cpu_id))
                } else {
                    s.get_thread_mut(next_id)
                        .map(|tcb| tcb as *mut ThreadControlBlock)
                };
                if let Some(tcb_ptr) = stay {
                    unsafe {
                        (*tcb_ptr).state = ThreadState::Running;
                        (*tcb_ptr)
                            .on_cpu
                            .store(1, core::sync::atomic::Ordering::Release);
                    }
                    if next_id.0 != ThreadId::IDLE.0 {
                        s.set_ready_bit(next_id.0, false);
                    }
                }
                return None;
            }
            if current_id.0 < MAX_THREADS
                && current_id.0 != ThreadId::IDLE.0
                && !s.defer_terminated_thread_before_switch(executing_cpu, current_id)
            {
                return None;
            }
            let next_is_secondary_idle =
                next_id.0 == ThreadId::IDLE.0 && cpu_id != 0;
            let next_tcb_ptr = if next_is_secondary_idle {
                secondary_idle_tcb(cpu_id)
            } else {
                s.get_thread_mut(next_id).unwrap() as *mut ThreadControlBlock
            };
            if !next_is_secondary_idle {
                let next_time_slice = s
                    .thread_time_slice_ticks(next_id)
                    .unwrap_or(s.time_slice_ticks);
                unsafe {
                    (*next_tcb_ptr).state = ThreadState::Running;
                    s.set_ready_bit(next_id.0, false);
                    (*next_tcb_ptr).time_slice = next_time_slice;
                    (*next_tcb_ptr).current_cpu = Some(cpu_id);
                    (*next_tcb_ptr)
                        .on_cpu
                        .store(1, core::sync::atomic::Ordering::Release);
                }
            } else {
                unsafe {
                    (*next_tcb_ptr)
                        .on_cpu
                        .store(1, core::sync::atomic::Ordering::Release);
                }
            }
            let current_is_secondary_idle =
                current_id.0 == ThreadId::IDLE.0 && cpu_id != 0;
            let current_tcb_ptr = if current_is_secondary_idle {
                Some(secondary_idle_tcb(cpu_id))
            } else if current_id.0 < MAX_THREADS
                && (current_id.0 != ThreadId::IDLE.0 || cpu_id == 0)
            {
                let was_running = s
                    .get_thread(current_id)
                    .is_some_and(|tcb| tcb.state == ThreadState::Running);
                if was_running {
                    if let Some(tcb) = s.get_thread_mut(current_id) {
                        tcb.state = ThreadState::Ready;
                    }
                    s.set_ready_bit(current_id.0, true);
                }
                s.get_thread_mut(current_id)
                    .map(|tcb| tcb as *mut ThreadControlBlock)
            } else {
                None
            };
            s.set_current_on(cpu_id, next_id);
            s.record_trace_switch(cpu_id);
            Some(match current_tcb_ptr {
                Some(current) => Switch::Context(
                    current,
                    next_tcb_ptr,
                    next_id,
                    unsafe { core::ptr::addr_of_mut!((*current).on_cpu) }.cast(),
                ),
                None => Switch::Start(next_tcb_ptr, next_id),
            })
        })
    };

    match switch {
        Some(Switch::Context(current_tcb_ptr, next_tcb_ptr, next_id, prev_on_cpu)) => {
            let _ = next_id;
            #[cfg(target_arch = "riscv64")]
            crate::kernel_lowlevel::cpu::set_trap_stack_for_thread(next_id.0);
            #[cfg(target_arch = "riscv64")]
            crate::syscall::linux_process::switch_riscv_process_address_space(next_id.0);
            unsafe {
                thread::switch_context(current_tcb_ptr, next_tcb_ptr, prev_on_cpu);
            }
            let _guard = SCHED_LOCK.lock_global();
            s.reap_deferred_thread_for_cpu(executing_cpu);
        }
        Some(Switch::Start(next_tcb_ptr, next_id)) => {
            let _ = next_id;
            #[cfg(target_arch = "riscv64")]
            crate::kernel_lowlevel::cpu::set_trap_stack_for_thread(next_id.0);
            #[cfg(target_arch = "riscv64")]
            crate::syscall::linux_process::switch_riscv_process_address_space(next_id.0);
            unsafe {
                (*next_tcb_ptr)
                    .on_cpu
                    .store(1, core::sync::atomic::Ordering::Release);
                thread::start_context(next_tcb_ptr);
            }
        }
        None => {}
    }
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
}

/// Start the first user thread on a specific CPU (called from secondary CPU entry)
/// This function never returns - it jumps to the first thread for this CPU
pub fn start_first_thread_for_cpu(cpu_id: usize) -> ! {
    crate::kernel_lowlevel::smp::mark_cpu_online();
    {
        let s = scheduler();
        let _guard = SCHED_LOCK.lock_global();
        if s.current_on(cpu_id).0 == ThreadId::INVALID.0
            || s.current_on(cpu_id).0 == ThreadId::IDLE.0
        {
            s.set_current_on(cpu_id, ThreadId::IDLE);
        }
    }

    loop {
        // Unmasked WFI: `wait_for_interrupt` masks DAIF around WFI, which
        // drops GICv3 SGIs on QEMU TCG. Keep I clear so `ipi ping` is taken.
        // Do not `start_context` from the IRQ path; pick up Ready threads
        // here after the SGI returns.
        #[cfg(target_arch = "aarch64")]
        {
            crate::kernel_lowlevel::cpu::unmask_timer_interrupts();
            unsafe {
                core::arch::asm!(
                    "dsb sy",
                    "isb",
                    "wfi",
                    options(nomem, nostack, preserves_flags),
                );
            }
            schedule_on_cpu(cpu_id);
        }
        #[cfg(not(target_arch = "aarch64"))]
        thread::wait_for_interrupt();
    }
}

/// Sleep for a number of ticks
pub fn sleep_ticks(_ticks: u32) {
    {
        let s = scheduler();
        let _guard = SCHED_LOCK.lock_global();
        if let Some(tcb) = s.get_thread_mut(s.current()) {
            tcb.state = ThreadState::Blocked;
            s.set_ready_bit(s.current().0, false);
        }
    }
    schedule();
}
