#![no_std]
#![no_main]
#![feature(alloc_error_handler)]

extern crate alloc;

use core::alloc::Layout;
use core::cell::UnsafeCell;
use core::mem::{align_of, size_of};
use core::ptr::{addr_of, addr_of_mut};
use core::panic::PanicInfo;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

mod kernel_lowlevel;
mod kernel_objects;
mod main_logic;
mod syscall;
mod user_level;

use kernel_lowlevel::serial::Serial;
use kernel_lowlevel::smp::{
    boot_all_cpus, current_cpu_id, print_status as smp_print_status, MAX_CPUS,
};
use kernel_objects::scheduler::schedule_on_cpu;

/// PR-A1 probe: secondary CPU timer IRQs observed at `timer_interrupt_handler`.
/// Counts only; does not change scheduling.
static SECONDARY_TIMER_IRQS: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];
/// PR-A1 probe: times a secondary CPU reached `schedule_on_cpu` from that handler.
static SECONDARY_SCHEDULE_CALLS: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];

fn note_secondary_probe(counters: &[AtomicU64; MAX_CPUS], cpu_id: usize) {
    if cpu_id != 0 && cpu_id < MAX_CPUS {
        counters[cpu_id].fetch_add(1, Ordering::Relaxed);
    }
}

pub fn secondary_timer_irqs(cpu_id: usize) -> u64 {
    SECONDARY_TIMER_IRQS
        .get(cpu_id)
        .map(|counter| counter.load(Ordering::Relaxed))
        .unwrap_or(0)
}

pub fn secondary_schedule_calls(cpu_id: usize) -> u64 {
    SECONDARY_SCHEDULE_CALLS
        .get(cpu_id)
        .map(|counter| counter.load(Ordering::Relaxed))
        .unwrap_or(0)
}

/// A Sync wrapper around UnsafeCell that is safe to use as a static.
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

// Global allocator for no_std environment
struct KernelAllocator;

#[global_allocator]
static ALLOCATOR: KernelAllocator = KernelAllocator;

#[repr(C)]
struct FreeBlock {
    size: usize,
    next: *mut FreeBlock,
    prev: *mut FreeBlock,
}

#[repr(C)]
struct AllocationHeader {
    block_start: usize,
    block_size: usize,
}

struct KernelAllocatorState {
    initialized: bool,
    free_head: *mut FreeBlock,
    largest_free: *mut FreeBlock,
}

struct AllocIrqGuard {
    state: kernel_lowlevel::cpu::IrqState,
}

// 256 MiB kernel heap lives in the linker .heap (NOLOAD) section so rustc/LTO
// does not materialize a 256 MiB [0; N] constant while compiling smros(bin).
extern "C" {
    static mut __heap_start: u8;
    static __heap_end: u8;
}

unsafe fn kernel_heap_bounds() -> (usize, usize) {
    let start = addr_of_mut!(__heap_start) as usize;
    let linked_end = addr_of!(__heap_end) as usize;
    if linked_end.wrapping_sub(start) == main_logic::KERNEL_HEAP_SIZE {
        (start, linked_end)
    } else {
        (start, start.wrapping_add(main_logic::KERNEL_HEAP_SIZE))
    }
}
static ALLOC_STATE: SyncUnsafeCell<KernelAllocatorState> =
    SyncUnsafeCell::new(KernelAllocatorState {
        initialized: false,
        free_head: core::ptr::null_mut(),
        largest_free: core::ptr::null_mut(),
    });
static ALLOC_LOCK: AtomicBool = AtomicBool::new(false);
static ALLOC_CALLS: AtomicUsize = AtomicUsize::new(0);
static HEAP_ALLOCATED: AtomicUsize = AtomicUsize::new(0);
// perf-gate: heap high-water mark (bytes). Updated under ALLOC_LOCK, read-only
// elsewhere; used by `meminfo` so the memory gate can report peak heap use.
static HEAP_PEAK: AtomicUsize = AtomicUsize::new(0);
static ALLOC_SCAN_STEPS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_LOCK_CONTENTION_REPORTS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_SCAN_REPORTS: AtomicUsize = AtomicUsize::new(0);
static ALLOC_FREE_INSERT_REPORTS: AtomicUsize = AtomicUsize::new(0);
const LARGE_ALLOCATION_THRESHOLD: usize = 64 * 1024;

// AArch64 timer interrupts can be observed more than once for the same
// physical counter tick while an IRQ/context switch is in flight.  The
// scheduler and POSIX expiration paths are global, so admit each tick once.
static LAST_ACCEPTED_TIMER_TICK: AtomicU64 = AtomicU64::new(0);

#[cfg(target_arch = "riscv64")]
static DEFERRED_RISCV_TIMER_WORK: AtomicBool = AtomicBool::new(false);
#[cfg(target_arch = "riscv64")]
static RISCV_SCHEDULER_TICK_PENDING: AtomicBool = AtomicBool::new(false);

fn claim_timer_tick(now: u64) -> u64 {
    let mut last = LAST_ACCEPTED_TIMER_TICK.load(Ordering::Acquire);
    loop {
        if !kernel_lowlevel::lowlevel_logic::timer_tick_is_new(last, now) {
            return 0;
        }
        let elapsed = kernel_lowlevel::lowlevel_logic::timer_elapsed_ticks(last, now);
        if elapsed == 0 {
            return 0;
        }
        match LAST_ACCEPTED_TIMER_TICK.compare_exchange_weak(
            last,
            now,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return elapsed,
            Err(observed) => last = observed,
        }
    }
}

fn allocator_align_up(value: usize, align: usize) -> Option<usize> {
    if align == 0 || !align.is_power_of_two() {
        return None;
    }
    let mask = align - 1;
    value.checked_add(mask).map(|next| next & !mask)
}

fn allocator_lock() -> AllocIrqGuard {
    let state = kernel_lowlevel::cpu::mask_interrupts();
    let mut spins = 0usize;
    while ALLOC_LOCK
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        core::hint::spin_loop();
        spins = spins.saturating_add(1);
        if spins == 1_000_000
            && ALLOC_LOCK_CONTENTION_REPORTS.fetch_add(1, Ordering::Relaxed) < 4
        {
            crate::kobj_debug!("allocator", "lock-contention spins={}", spins);
        }
    }
    AllocIrqGuard { state }
}

impl Drop for AllocIrqGuard {
    fn drop(&mut self) {
        ALLOC_LOCK.store(false, Ordering::Release);
        kernel_lowlevel::cpu::restore_interrupts(self.state);
    }
}

unsafe fn init_kernel_allocator(state: &mut KernelAllocatorState) {
    let (heap_start, heap_end) = kernel_heap_bounds();
    let block_start = match allocator_align_up(heap_start, align_of::<FreeBlock>()) {
        Some(value) => value,
        None => {
            state.initialized = true;
            state.free_head = core::ptr::null_mut();
            state.largest_free = core::ptr::null_mut();
            return;
        }
    };
    if block_start + size_of::<FreeBlock>() > heap_end {
        state.initialized = true;
        state.free_head = core::ptr::null_mut();
        state.largest_free = core::ptr::null_mut();
        return;
    }
    let block = block_start as *mut FreeBlock;
    (*block).size = heap_end - block_start;
    (*block).next = core::ptr::null_mut();
    (*block).prev = core::ptr::null_mut();
    state.initialized = true;
    state.free_head = block;
    state.largest_free = block;
}

unsafe fn replace_free_block(
    state: &mut KernelAllocatorState,
    prev: *mut FreeBlock,
    old: *mut FreeBlock,
    replacement: *mut FreeBlock,
) {
    if prev.is_null() {
        state.free_head = replacement;
    } else {
        (*prev).next = replacement;
    }
    if !replacement.is_null() {
        (*replacement).prev = prev;
    }
    let _ = old;
}

unsafe fn rebuild_largest_free(state: &mut KernelAllocatorState) {
    let mut largest: *mut FreeBlock = core::ptr::null_mut();
    let mut current = state.free_head;
    while !current.is_null() {
        ALLOC_SCAN_STEPS.fetch_add(1, Ordering::Relaxed);
        if largest.is_null() || (*current).size > (*largest).size {
            largest = current;
        }
        current = (*current).next;
    }
    state.largest_free = largest;
}

unsafe fn alloc_from_known_block(
    state: &mut KernelAllocatorState,
    current: *mut FreeBlock,
    layout: Layout,
) -> *mut u8 {
    let request_size = layout.size().max(1);
    let request_align = layout.align().max(align_of::<FreeBlock>());
    let min_free = size_of::<FreeBlock>();
    let header_size = size_of::<AllocationHeader>();
    let block_start = current as usize;
    let block_size = (*current).size;
    let block_end = match block_start.checked_add(block_size) {
        Some(value) => value,
        None => return core::ptr::null_mut(),
    };
    let payload_addr = match allocator_align_up(block_start + header_size, request_align) {
        Some(value) => value,
        None => return core::ptr::null_mut(),
    };
    let header_addr = payload_addr - header_size;
    let alloc_end = match payload_addr.checked_add(request_size) {
        Some(value) => value,
        None => return core::ptr::null_mut(),
    };
    if alloc_end > block_end {
        return core::ptr::null_mut();
    }

    let prev = (*current).prev;
    let next = (*current).next;
    let prefix_size = header_addr - block_start;
    let has_prefix = prefix_size >= min_free;
    let alloc_start = if has_prefix { header_addr } else { block_start };
    let suffix_start = match allocator_align_up(alloc_end, align_of::<FreeBlock>()) {
        Some(value) => value,
        None => return core::ptr::null_mut(),
    };
    let suffix_size = block_end - suffix_start;
    let has_suffix = suffix_size >= min_free;
    let alloc_size = if has_suffix {
        suffix_start - alloc_start
    } else {
        block_end - alloc_start
    };
    let was_largest = current == state.largest_free;

    if has_prefix {
        (*current).size = prefix_size;
        if has_suffix {
            let suffix = suffix_start as *mut FreeBlock;
            (*suffix).size = suffix_size;
            (*suffix).prev = current;
            (*suffix).next = next;
            (*current).next = suffix;
            if !next.is_null() {
                (*next).prev = suffix;
            }
            if was_largest {
                state.largest_free = if (*suffix).size > (*current).size {
                    suffix
                } else {
                    current
                };
            }
        } else {
            (*current).next = next;
            if !next.is_null() {
                (*next).prev = current;
            }
            if was_largest {
                rebuild_largest_free(state);
            }
        }
    } else if has_suffix {
        let suffix = suffix_start as *mut FreeBlock;
        (*suffix).size = suffix_size;
        (*suffix).next = next;
        (*suffix).prev = prev;
        replace_free_block(state, prev, current, suffix);
        if !next.is_null() {
            (*next).prev = suffix;
        }
        if was_largest {
            state.largest_free = suffix;
        }
    } else {
        replace_free_block(state, prev, current, next);
        if was_largest {
            rebuild_largest_free(state);
        }
    }

    let header = header_addr as *mut AllocationHeader;
    (*header).block_start = alloc_start;
    (*header).block_size = alloc_size;
    payload_addr as *mut u8
}

unsafe fn alloc_from_free_list(state: &mut KernelAllocatorState, layout: Layout) -> *mut u8 {
    ALLOC_CALLS.fetch_add(1, Ordering::Relaxed);
    if !state.initialized {
        init_kernel_allocator(state);
    }

    if layout.size() >= LARGE_ALLOCATION_THRESHOLD && !state.largest_free.is_null() {
        let payload = alloc_from_known_block(state, state.largest_free, layout);
        if !payload.is_null() {
            return payload;
        }
    }

    let mut current = state.free_head;
    let mut scan_steps = 0usize;
    while !current.is_null() {
        ALLOC_SCAN_STEPS.fetch_add(1, Ordering::Relaxed);
        scan_steps = scan_steps.saturating_add(1);
        if scan_steps == 100_000
            && ALLOC_SCAN_REPORTS.fetch_add(1, Ordering::Relaxed) < 4
        {
            crate::kobj_debug!(
                "allocator",
                "free-list-scan-excessive steps={} layout={} align={}",
                scan_steps,
                layout.size(),
                layout.align()
            );
        }
        let payload = alloc_from_known_block(state, current, layout);
        if !payload.is_null() {
            return payload;
        }
        current = (*current).next;
    }
    core::ptr::null_mut()
}

unsafe fn insert_free_block(
    state: &mut KernelAllocatorState,
    block_start: usize,
    block_size: usize,
) {
    if block_size < size_of::<FreeBlock>() {
        return;
    }

    let (heap_start, heap_end) = kernel_heap_bounds();
    let block_end = match block_start.checked_add(block_size) {
        Some(value) => value,
        None => return,
    };
    if block_start < heap_start || block_end > heap_end {
        return;
    }

    let mut prev = core::ptr::null_mut();
    let mut current = state.free_head;
    let mut scan_steps = 0usize;
    while !current.is_null() && (current as usize) < block_start {
        scan_steps = scan_steps.saturating_add(1);
        if scan_steps == 10_000
            && ALLOC_FREE_INSERT_REPORTS.fetch_add(1, Ordering::Relaxed) < 4
        {
            crate::kobj_debug!(
                "allocator",
                "free-list-insert-excessive steps={} block={:#x}",
                scan_steps,
                block_start
            );
        }
        prev = current;
        current = (*current).next;
    }

    if !prev.is_null() {
        let prev_end = (prev as usize).saturating_add((*prev).size);
        if prev_end > block_start {
            return;
        }
    }
    if !current.is_null() {
        if block_end > current as usize {
            return;
        }
    }

    let block = block_start as *mut FreeBlock;
    (*block).size = block_size;
    (*block).next = current;
    (*block).prev = prev;

    if prev.is_null() {
        state.free_head = block;
    } else {
        (*prev).next = block;
    }
    if !current.is_null() {
        (*current).prev = block;
    }

    if !current.is_null() && block_start + (*block).size == current as usize {
        (*block).size += (*current).size;
        (*block).next = (*current).next;
        if !(*block).next.is_null() {
            (*(*block).next).prev = block;
        }
    }

    if !prev.is_null() {
        let prev_end = prev as usize + (*prev).size;
        if prev_end == block_start {
            (*prev).size += (*block).size;
            (*prev).next = (*block).next;
            if !(*prev).next.is_null() {
                (*(*prev).next).prev = prev;
            }
        }
    }

    let result = if !prev.is_null() && prev as usize + (*prev).size >= block_end {
        prev
    } else {
        block
    };
    if state.largest_free.is_null() || (*result).size > (*state.largest_free).size {
        state.largest_free = result;
    }

}

// SAFETY: The heap buffer is exclusively managed behind a global spin lock.
// Freed allocations are returned to a coalescing free list stored inside the
// heap itself, so large temporary Vec buffers do not permanently consume heap.
pub(crate) fn kernel_heap_allocated() -> usize {
    HEAP_ALLOCATED.load(Ordering::Relaxed)
}

/// perf-gate: highest `kernel_heap_allocated()` value seen since boot.
pub(crate) fn kernel_heap_peak() -> usize {
    HEAP_PEAK.load(Ordering::Relaxed)
}

/// perf-gate: number of kernel heap allocation calls since boot.
pub(crate) fn kernel_alloc_calls() -> usize {
    ALLOC_CALLS.load(Ordering::Relaxed)
}

unsafe impl alloc::alloc::GlobalAlloc for KernelAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _guard = allocator_lock();
        let ptr = alloc_from_free_list(&mut *ALLOC_STATE.get(), layout);
        if !ptr.is_null() {
            let header = (ptr as usize - size_of::<AllocationHeader>()) as *const AllocationHeader;
            let block_size = (*header).block_size;
            let live = HEAP_ALLOCATED
                .fetch_add(block_size, Ordering::Relaxed)
                .saturating_add(block_size);
            HEAP_PEAK.fetch_max(live, Ordering::Relaxed);
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        if ptr.is_null() {
            return;
        }
        let _guard = allocator_lock();
        let header = (ptr as usize - size_of::<AllocationHeader>()) as *const AllocationHeader;
        let block_size = (*header).block_size;
        insert_free_block(
            &mut *ALLOC_STATE.get(),
            (*header).block_start,
            block_size,
        );
        let _ = HEAP_ALLOCATED.try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            Some(current.saturating_sub(block_size))
        });
    }
}

#[derive(Clone, Copy, Debug)]
pub struct KernelHeapStats {
    pub capacity: usize,
    pub free_bytes: usize,
    pub used_bytes: usize,
    pub largest_free: usize,
    pub free_blocks: usize,
}

/// Walk the kernel heap free list. `used_bytes` is capacity minus free-list
/// bytes, so a per-round increase is memory that was allocated and not returned.
pub fn kernel_heap_stats() -> KernelHeapStats {
    let _guard = allocator_lock();
    unsafe { kernel_heap_stats_locked(&*ALLOC_STATE.get()) }
}

unsafe fn kernel_heap_stats_locked(state: &KernelAllocatorState) -> KernelHeapStats {
    let mut free_bytes = 0usize;
    let mut largest_free = 0usize;
    let mut free_blocks = 0usize;
    let mut current = state.free_head;
    let mut guard = 0usize;
    while !current.is_null() && guard < 1_000_000 {
        guard = guard.saturating_add(1);
        let size = (*current).size;
        free_bytes = free_bytes.saturating_add(size);
        if size > largest_free {
            largest_free = size;
        }
        free_blocks = free_blocks.saturating_add(1);
        let next = (*current).next;
        if next == current {
            break;
        }
        current = next;
    }
    let capacity = main_logic::KERNEL_HEAP_SIZE;
    KernelHeapStats {
        capacity,
        free_bytes,
        used_bytes: capacity.saturating_sub(free_bytes),
        largest_free,
        free_blocks,
    }
}

/// Kernel version
const KERNEL_VERSION: &str = "1.2.0";

/// Kernel banner
const KERNEL_BANNER: &str = r#"
**************************************************

  SMROS-A Distributed AI-Native Operating System

**************************************************
  v"#;

/// Main kernel entry point
#[no_mangle]
pub extern "C" fn kernel_main(fdt_base: usize) -> ! {
    let _ = kernel_lowlevel::drivers::init_from_fdt(fdt_base);

    // Initialize serial console
    let mut serial = Serial::new();
    serial.init();

    // Print kernel banner
    serial.write_str(KERNEL_BANNER);
    serial.write_str(KERNEL_VERSION);
    serial.write_str("\n\n");

    serial.write_str("[OK] Kernel initialized successfully!\n");
    serial.write_str("[OK] Serial console initialized\n");
    serial.write_str("[OK] ");
    serial.write_str(kernel_lowlevel::drivers::architecture_name());
    serial.write_str(" architecture detected\n");

    kernel_lowlevel::drivers::describe(&mut serial);

    // Print system information
    print_system_info(&mut serial);

    // Initialize interrupt controller
    serial.write_str("[OK] Initializing ");
    serial.write_str(kernel_lowlevel::interrupt::controller_name());
    serial.write_str("... ");
    kernel_lowlevel::interrupt::init();
    serial.write_str("done\n");

    // Initialize timer
    serial.write_str("[OK] Initializing ");
    serial.write_str(kernel_lowlevel::timer::driver_name());
    serial.write_str("... ");
    kernel_lowlevel::timer::init();
    serial.write_str("done\n");

    serial.write_str("[INFO] Timer frequency: ");
    let freq = kernel_lowlevel::timer::get_frequency();
    print_number(&mut serial, (freq / 1000000) as u32);
    serial.write_str(" MHz\n");

    // Initialize SMP support
    kernel_lowlevel::smp::init();

    // Initialize memory management
    serial.write_str("[OK] Initializing memory management... ");
    kernel_lowlevel::memory::init();
    serial.write_str("done\n");

    // Install kernel-owned capability profiles before any user process exists.
    serial.write_str("[OK] Installing kernel object rights config... ");
    crate::kernel_objects::init();
    serial.write_str("done\n");

    // Initialize syscall interface
    serial.write_str("[OK] Initializing syscall interface... ");
    crate::syscall::init();
    serial.write_str("done\n");

    // Initialize MMU
    serial.write_str("[OK] Initializing MMU... ");
    kernel_lowlevel::mmu::init().expect("initialize MMU before continuing boot");
    serial.write_str("done\n");

    // Initialize syscall handler
    serial.write_str("[OK] Initializing syscall handler... ");
    crate::syscall::init();
    serial.write_str("done\n");

    // Initialize channel subsystem
    serial.write_str("[OK] Initializing channel subsystem... ");
    crate::kernel_objects::channel::init();
    serial.write_str("done\n");

    // Initialize user-level process management
    serial.write_str("[OK] Initializing user-level process management... ");
    crate::user_level::init();
    serial.write_str("done\n");

    // Initialize scheduler
    serial.write_str("[OK] Initializing preemptive RR scheduler... ");
    crate::kernel_objects::scheduler::scheduler().init();
    serial.write_str("done\n");

    serial.write_str("[OK] Deferring bootstrap component EL0 launchers until requested\n");

    // Enable timer interrupts
    serial.write_str("[OK] Enabling timer interrupts (100Hz tick)... ");
    kernel_lowlevel::interrupt::enable_timer_interrupt();
    serial.write_str("done\n");

    // Unmask interrupts
    serial.write_str("[OK] Unmasking CPU interrupts... ");
    kernel_lowlevel::cpu::unmask_timer_interrupts();
    serial.write_str("done\n");

    // Boot all secondary CPUs
    serial.write_str("\n--- SMP Multi-Core Initialization ---\n");
    boot_all_cpus();
    smp_print_status();

    serial.write_str(
        "\n[INFO] Fast boot complete. Starting shell; run testsc for syscall validation.\n",
    );
    crate::user_level::user_shell::start_user_shell();
    serial.write_str("[KERNEL] Starting scheduler - jumping to shell thread...\n\n");
    crate::kernel_lowlevel::kernel_budget::enable_user_budget();
    crate::kernel_objects::scheduler::start_first_thread();
}

/// Acknowledge the hardware timer interrupt and clear its pending state.
#[cfg(target_arch = "riscv64")]
fn acknowledge_timer_interrupt() -> u32 {
    // Acknowledge the interrupt first so the CPU interface has an active IRQ
    // to complete after the timer is serviced.
    let interrupt_id = kernel_lowlevel::interrupt::acknowledge_interrupt();

    // Clear the timer interrupt
    kernel_lowlevel::timer::clear_interrupt();
    interrupt_id
}

fn process_timer_work() -> bool {
    let now = kernel_lowlevel::timer::get_tick_count();
    // Poll before POSIX timer delivery. A catch-up loop must not delay the
    // per-test deadline, and the tick count comes from the hardware counter.
    if current_cpu_id() == 0 {
        crate::user_level::services::posix_test::poll_timeout(now);
    }
    let now_nanoseconds = kernel_lowlevel::timer::get_nanoseconds();
    // O2-S0: MEMORY_SYSCALL_STATE is unlocked. Only CPU0 may read it. Other
    // CPUs have nothing to do with the POSIX timer deadline.
    let next_posix_timer_deadline = if current_cpu_id() == 0 {
        crate::syscall::next_linux_posix_timer_deadline()
    } else {
        None
    };
    let posix_timer_deadline_due = next_posix_timer_deadline
        .is_some_and(|deadline| deadline <= now_nanoseconds);
    // Deliver an overdue POSIX timer before waking sleepers. A catch-up
    // interrupt can make a 0.5s SIGEV_THREAD timer and a later sleep due
    // together; the helper must run before that sleep returns. Expiry and
    // the deadline read are both CPU0-only.
    if posix_timer_deadline_due && current_cpu_id() == 0 {
        crate::syscall::deliver_linux_posix_timer_signals_from_irq();
    }
    // SBI timers are per-hart, so a precision sleeper may be woken by any
    // CPU's compare interrupt. The shared task table makes this idempotent.
    let precision_woke_task = crate::syscall::linux_task::on_precision_timer(now_nanoseconds);
    let next_sleep_deadline = crate::syscall::linux_task::next_precision_sleep_deadline();
    let next_posix_timer_deadline = if current_cpu_id() == 0 {
        crate::syscall::next_linux_posix_timer_deadline()
    } else {
        None
    };
    if let Some(deadline) = next_sleep_deadline
        .into_iter()
        .chain(next_posix_timer_deadline)
        .min()
    {
        kernel_lowlevel::timer::arm_at_nanoseconds(deadline);
    }
    if current_cpu_id() == 0 {
        let elapsed = claim_timer_tick(now);
        if elapsed != 0 {
            crate::kernel_objects::scheduler::note_hardware_tick_elapsed(elapsed);
            #[cfg(target_arch = "riscv64")]
            RISCV_SCHEDULER_TICK_PENDING.store(true, Ordering::Release);
            #[cfg(not(target_arch = "riscv64"))]
            {
                crate::kernel_objects::scheduler::scheduler().on_timer_tick();
            }
            if !posix_timer_deadline_due {
                crate::syscall::deliver_linux_posix_timer_signals_from_irq();
            }
            crate::syscall::expire_linux_real_timers_from_irq();
            #[cfg(not(target_arch = "riscv64"))]
            crate::syscall::linux_task::on_timer_tick(now);
            #[cfg(not(target_arch = "riscv64"))]
            {
                crate::syscall::linux_futex::on_timer_tick(now, now);
                crate::syscall::linux_mqueue::on_timer_tick(now);
            }
            crate::kernel_objects::scheduler::scheduler().record_trace_sample(
                current_cpu_id() as usize,
            );
            crate::user_level::services::posix_test::poll_timeout(now);
        }
    } else {
        crate::kernel_objects::scheduler::scheduler().on_local_timeslice();
    }

    precision_woke_task
}

/// Service the hardware timer and return whether it woke a precision sleeper.
///
/// RISC-V invokes this from a trap frame-aware wrapper so it can avoid
/// switching address spaces while returning from a supervisor-mode trap.
#[cfg(target_arch = "riscv64")]
fn timer_interrupt_handler_common() -> bool {
    let interrupt_id = acknowledge_timer_interrupt();
    let precision_woke_task = process_timer_work();

    // End of interrupt
    kernel_lowlevel::interrupt::end_of_interrupt(interrupt_id);
    precision_woke_task
}

#[cfg(target_arch = "riscv64")]
fn timer_interrupt_handler_kernel() {
    let interrupt_id = acknowledge_timer_interrupt();
    DEFERRED_RISCV_TIMER_WORK.store(true, Ordering::Release);
    kernel_lowlevel::interrupt::end_of_interrupt(interrupt_id);
}

#[cfg(target_arch = "riscv64")]
pub(crate) fn service_deferred_riscv_timer_work() -> bool {
    if !DEFERRED_RISCV_TIMER_WORK.swap(false, Ordering::AcqRel) {
        return false;
    }
    let precision_woke_task = process_timer_work();
    service_deferred_riscv_scheduler_tick();
    precision_woke_task
}

#[cfg(target_arch = "riscv64")]
pub(crate) fn service_deferred_riscv_scheduler_tick() {
    if !RISCV_SCHEDULER_TICK_PENDING.swap(false, Ordering::AcqRel) {
        return;
    }
    let scheduler = crate::kernel_objects::scheduler::scheduler();
    if scheduler
        .get_thread(scheduler.current())
        .is_none_or(|thread| thread.state != crate::kernel_lowlevel::thread::ThreadState::Running)
    {
        return;
    }
    let now = kernel_lowlevel::timer::get_tick_count();
    scheduler.on_timer_tick();
    crate::syscall::linux_task::on_timer_tick(now);
    crate::syscall::linux_futex::on_timer_tick(now, now);
    crate::syscall::linux_mqueue::on_timer_tick(now);
}

#[cfg(target_arch = "riscv64")]
#[no_mangle]
pub extern "C" fn reconcile_riscv_trap_owner_entry(saved_regs: usize) {
    if let Some(thread_id) = kernel_lowlevel::cpu::trap_stack_thread_id(saved_regs) {
        crate::kernel_objects::scheduler::scheduler().reconcile_current_thread(
            crate::kernel_lowlevel::thread::ThreadId(thread_id),
        );
    }
}

#[cfg(target_arch = "riscv64")]
pub(crate) fn reconcile_riscv_trap_owner(saved_regs: usize) {
    reconcile_riscv_trap_owner_entry(saved_regs);
}

/// IRQ entry: ACK, then SGI 0-15 goes to the resched handler, everything
/// else keeps the timer path. Returns 1 when the IRQ was a timer.
#[cfg(not(target_arch = "riscv64"))]
#[no_mangle]
extern "C" fn irq_interrupt_handler() -> u64 {
    let interrupt_id = kernel_lowlevel::interrupt::acknowledge_interrupt();
    if interrupt_id == 1023 {
        return 0;
    }
    if kernel_lowlevel::lowlevel_logic::gic_is_sgi(interrupt_id) {
        kernel_lowlevel::interrupt::handle_resched_sgi();
        kernel_lowlevel::interrupt::end_of_interrupt(interrupt_id);
        return 0;
    }
    service_timer_irq_acked(interrupt_id);
    1
}

/// Timer interrupt handler for architectures whose trap return can safely
/// perform the scheduler handoff from the common interrupt path.
#[cfg(not(target_arch = "riscv64"))]
#[no_mangle]
extern "C" fn timer_interrupt_handler() {
    let _ = irq_interrupt_handler();
}

#[cfg(not(target_arch = "riscv64"))]
fn service_timer_irq_acked(interrupt_id: u32) {
    let cpu_id = current_cpu_id() as usize;
    #[cfg(target_arch = "aarch64")]
    if !kernel_lowlevel::smp::SECONDARY_SCHED_ENABLED && cpu_id != 0 {
        note_secondary_probe(&SECONDARY_TIMER_IRQS, cpu_id);
        kernel_lowlevel::timer::mask_physical_timer();
        kernel_lowlevel::interrupt::end_of_interrupt(interrupt_id);
        return;
    }
    note_secondary_probe(&SECONDARY_TIMER_IRQS, cpu_id);
    kernel_lowlevel::timer::clear_interrupt();
    let precision_woke_task = process_timer_work();
    kernel_lowlevel::interrupt::end_of_interrupt(interrupt_id);
    if precision_woke_task && !crate::syscall::linux_task::kernel_dispatch_active() {
        note_secondary_probe(&SECONDARY_SCHEDULE_CALLS, cpu_id);
        crate::kernel_objects::scheduler::schedule_on_cpu(cpu_id);
    }
}

/// RISC-V timer entry point. A timer can interrupt either user mode or kernel
/// mode. A scheduler switch from kernel mode would change `satp` while the
/// interrupted kernel return address is still on the trap frame, so defer that
/// handoff until a safe user-mode trap boundary.
#[cfg(target_arch = "riscv64")]
#[no_mangle]
extern "C" fn riscv64_timer_interrupt_handler(saved_regs: usize) {
    const SSTATUS_SPP: u64 = 1 << 8;
    reconcile_riscv_trap_owner(saved_regs);
    if saved_regs != 0 {
        let pstate = unsafe { (saved_regs as *const u64).add(32).read() };
        if pstate & SSTATUS_SPP != 0 {
            timer_interrupt_handler_kernel();
            return;
        }
    }
    let precision_woke_task = timer_interrupt_handler_common();
    if saved_regs == 0 {
        return;
    }
    let signal_frame_changed = crate::syscall::deliver_linux_timer_signal_from_irq(saved_regs);
    if !signal_frame_changed {
        service_deferred_riscv_scheduler_tick();
    }
    if precision_woke_task && !signal_frame_changed {
        // A wakeup only makes a sleeper ready; use normal preemption rules.
        check_preemption();
    }
    // Realtime roots may intentionally retain the CPU during pthread startup
    // handoff. Normal SCHED_OTHER threads must remain preemptible even after
    // a signal rewrites the trap frame; otherwise a signal-heavy worker can
    // consume every tick and starve the thread that must stop the workload.
    if !crate::syscall::linux_task::current_root_scheduler_is_realtime() {
        if !signal_frame_changed {
            check_preemption();
        }
    }
    crate::syscall::abort_posix_test_timeout_from_user(saved_regs);
}

/// Check if preemption is needed
#[no_mangle]
extern "C" fn check_preemption() {
    if crate::syscall::linux_task::kernel_dispatch_active() {
        return;
    }
    let cpu_id = current_cpu_id();
    let s = crate::kernel_objects::scheduler::scheduler();

    if crate::kernel_lowlevel::cpu_local::take_need_resched() || s.should_preempt() {
        schedule_on_cpu(cpu_id as usize);
    }
}

/// Print a number to serial
fn print_number(serial: &mut Serial, mut num: u32) {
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

/// Print system information
fn print_system_info(serial: &mut Serial) {
    serial.write_str("\n--- System Information ---\n");
    kernel_lowlevel::cpu::print_system_info(serial);
    serial.write_str("--------------------------\n");
}

struct SerialFmt<'a>(&'a mut Serial);

impl core::fmt::Write for SerialFmt<'_> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.0.write_str(s);
        Ok(())
    }
}

fn write_usize(serial: &mut Serial, mut num: usize) {
    if num == 0 {
        serial.write_byte(b'0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut i = 0;
    while num > 0 && i < buf.len() {
        buf[i] = b'0' + (num % 10) as u8;
        num /= 10;
        i += 1;
    }
    while i > 0 {
        i -= 1;
        serial.write_byte(buf[i]);
    }
}

fn halt_forever() -> ! {
    loop {
        kernel_lowlevel::cpu::wait_for_interrupt();
    }
}

/// Early-boot allocations are infallible: there is no caller to return
/// ENOMEM to. After `enable_user_budget`, syscall paths reserve with
/// `try_reserve` or the heap watermark and must not reach this handler.
#[alloc_error_handler]
fn alloc_error_handler(layout: Layout) -> ! {
    let mut serial = Serial::new();
    serial.init();
    serial.write_str("\n!!! KERNEL PANIC !!!\n[OOM] memory allocation of ");
    write_usize(&mut serial, layout.size());
    serial.write_str(" bytes failed (align=");
    write_usize(&mut serial, layout.align());
    serial.write_str(")\n\n[ERROR] System halted\n");
    halt_forever()
}

/// Panic handler
#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    let mut serial = Serial::new();
    serial.init();

    serial.write_str("\n!!! KERNEL PANIC !!!\n");

    if let Some(location) = info.location() {
        serial.write_str("[PANIC] In file ");
        serial.write_str(location.file());
        serial.write_str(" at line ");
        write_usize(&mut serial, location.line() as usize);
        serial.write_str("\n");
    }

    serial.write_str("[PANIC] ");
    let _ = core::fmt::write(&mut SerialFmt(&mut serial), format_args!("{}\n", info.message()));

    serial.write_str("\n[ERROR] System halted\n");
    halt_forever()
}
