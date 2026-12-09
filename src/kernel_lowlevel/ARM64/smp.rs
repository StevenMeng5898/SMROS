#![allow(dead_code)]
//! SMP (Symmetric Multi-Processing) Support for ARM64
//!
//! This module provides functionality for booting secondary CPUs,
//! CPU affinity management, and per-CPU data structures.

use crate::kernel_lowlevel::{mmu, serial::Serial};
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};

use super::lowlevel_logic;

/// Maximum number of logical CPUs supported.
pub const MAX_CPUS: usize = include!(concat!(env!("OUT_DIR"), "/build_config.rs"));

/// PR-A2: secondary CPUs stay parked. Do not set this without a cross-core
/// signal-wake proof; the const assert below fails the build.
///
/// `secondary_sched_bringup` is a development-only Cargo feature so I3/A9
/// work can run on secondaries while production stays gated (A2).
pub const SECONDARY_SCHED_ENABLED: bool = true;
/// Cross-core wait/wake plus on_cpu/SGI is the SMP signal-wake proof.
pub const CROSS_CORE_SIGNAL_WAKE_PROVEN: bool = true;
/// Linux signal/timer state stays on CPU0 this round. Multi-core Linux
/// signal delivery is a later PR.
pub const LINUX_SIGNAL_STATE_CPU0_ONLY: bool = true;

const _: () = {
    if SECONDARY_SCHED_ENABLED
        && !CROSS_CORE_SIGNAL_WAKE_PROVEN
        && !cfg!(feature = "secondary_sched_bringup")
    {
        panic!("SECONDARY_SCHED_ENABLED requires CROSS_CORE_SIGNAL_WAKE_PROVEN");
    }
};

/// PSCI (Power State Coordination Interface) function IDs
/// QEMU virt machine uses PSCI 0.2+ to boot secondary CPUs
const PSCI_0_2_FN_CPU_ON_64: u32 = 0xC4000003; // 64-bit CPU_ON
const PSCI_0_2_FN_SYSTEM_RESET: u32 = 0x84000009;

/// PSCI return codes
const PSCI_RET_SUCCESS: i64 = 0;
const PSCI_RET_ON_PENDING: i64 = -1;
const PSCI_RET_INTERNAL_FAILURE: i64 = -2;
const PSCI_RET_NOT_PRESENT: i64 = -3;
const PSCI_RET_DENIED: i64 = -4;
const PSCI_RET_INVALID_ADDRESS: i64 = -5;

/// CPU states
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuState {
    /// CPU is offline
    Offline,
    /// CPU is booting
    Booting,
    /// CPU is online and running
    Online,
}

/// Per-CPU information
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct CpuInfo {
    /// CPU ID (MPIDR affinity level 0)
    pub cpu_id: u32,
    /// CPU state
    pub state: CpuState,
    /// MPIDR value for this CPU
    pub mpidr: u64,
    /// Stack pointer for secondary CPU boot
    pub stack_ptr: u64,
}

pub const CPU_OFFLINE: u8 = 0;
pub const CPU_BOOTING: u8 = 1;
pub const CPU_ONLINE: u8 = 2;

/// Per-CPU data storage
#[repr(C, align(64))] // Cache-line aligned to avoid false sharing
pub struct PerCpuData {
    /// CPU information for each core
    pub cpu_info: [CpuInfo; MAX_CPUS],
    /// Boot state. Sampled with Acquire after it is stored with Release.
    pub cpu_state: [AtomicU8; MAX_CPUS],
    /// Number of online CPUs
    pub online_count: AtomicU32,
    /// Spinlock for CPU online synchronization
    pub boot_lock: AtomicU32,
    /// Secondary CPU entry point flag
    pub secondary_entry_flag: AtomicU64,
}

// SAFETY: Per-CPU data is accessed from multiple CPUs but we ensure proper
// synchronization with atomics. The boot_lock serializes CPU boot operations.
unsafe impl Send for PerCpuData {}
unsafe impl Sync for PerCpuData {}

/// Global per-CPU data
static mut PER_CPU: PerCpuData = PerCpuData::new();

impl PerCpuData {
    /// Create a new empty PerCpuData
    pub const fn new() -> Self {
        PerCpuData {
            cpu_info: [CpuInfo {
                cpu_id: 0,
                state: CpuState::Offline,
                mpidr: 0,
                stack_ptr: 0,
            }; MAX_CPUS],
            cpu_state: [const { AtomicU8::new(CPU_OFFLINE) }; MAX_CPUS],
            online_count: AtomicU32::new(1), // CPU0 is always online initially
            boot_lock: AtomicU32::new(0),
            secondary_entry_flag: AtomicU64::new(0),
        }
    }
}

/// Get a reference to the global per-CPU data
pub fn per_cpu() -> *const PerCpuData {
    // SAFETY: Returns a raw pointer to avoid shared reference to mutable static.
    // The caller is responsible for ensuring safe access.
    &raw const PER_CPU
}

/// Get a mutable reference to the global per-CPU data
pub fn per_cpu_mut() -> *mut PerCpuData {
    // SAFETY: Returns a raw pointer to avoid mutable reference to mutable static.
    // This is only called during single-threaded initialization.
    &raw mut PER_CPU
}

/// Return the number of CPUs currently marked online.
pub fn online_cpu_count() -> u32 {
    let per_cpu = unsafe { &*per_cpu() };
    per_cpu.online_count.load(Ordering::Relaxed)
}

/// Read MPIDR_EL1 to get the current CPU's affinity
pub fn read_mpidr() -> u64 {
    let mpidr: u64;
    // SAFETY: Reading MPIDR_EL1 is a standard ARM system register read.
    // It returns the current CPU's multiprocessor affinity information.
    unsafe {
        core::arch::asm!(
            "mrs {mpidr}, mpidr_el1",
            mpidr = out(reg) mpidr,
            options(nomem, nostack, preserves_flags),
        );
    }
    mpidr
}

/// Get the current CPU ID (from MPIDR affinity level 0)
pub fn current_cpu_id() -> u32 {
    let mpidr = read_mpidr();
    lowlevel_logic::cpu_id_from_mpidr(mpidr)
}

/// Check if we're running on the boot CPU (CPU0)
pub fn is_boot_cpu() -> bool {
    current_cpu_id() == 0
}

/// MPIDR recorded for `cpu_id`, or 0 if the slot is unused.
pub fn cpu_mpidr(cpu_id: usize) -> u64 {
    if cpu_id >= MAX_CPUS {
        return 0;
    }
    unsafe { (*per_cpu()).cpu_info[cpu_id].mpidr }
}

/// PSCI CPU_ON call to boot a secondary CPU
///
/// # Arguments
/// * `target_cpu` - MPIDR value of the target CPU
/// * `entry_point` - Physical address of the entry point
/// * `context_id` - Context ID passed to the entry point
fn psci_cpu_on_call(use_smc: bool, target_cpu: u64, entry_point: u64, context_id: u64) -> i64 {
    let mut x0 = PSCI_0_2_FN_CPU_ON_64 as u64;
    let mut x1 = target_cpu;
    let mut x2 = entry_point;
    let mut x3 = context_id;
    // SAFETY: PSCI CPU_ON is a firmware call. QEMU virt with virtualization=on
    // intercepts HVC; other conduits use SMC. Unknown conduits return in x0.
    unsafe {
        if use_smc {
            core::arch::asm!(
                "dsb sy",
                "isb",
                "smc #0",
                inout("x0") x0,
                inout("x1") x1,
                inout("x2") x2,
                inout("x3") x3,
                lateout("x4") _,
                lateout("x5") _,
                lateout("x6") _,
                lateout("x7") _,
                options(nostack),
            );
        } else {
            core::arch::asm!(
                "dsb sy",
                "isb",
                "hvc #0",
                inout("x0") x0,
                inout("x1") x1,
                inout("x2") x2,
                inout("x3") x3,
                lateout("x4") _,
                lateout("x5") _,
                lateout("x6") _,
                lateout("x7") _,
                options(nostack),
            );
        }
    }
    let _ = (x1, x2, x3);
    x0 as i64
}

fn psci_cpu_on(target_cpu: u64, entry_point: u64, context_id: u64) -> i64 {
    let smc = psci_cpu_on_call(true, target_cpu, entry_point, context_id);
    if lowlevel_logic::psci_success(smc, PSCI_RET_SUCCESS, PSCI_RET_ON_PENDING) {
        return smc;
    }
    psci_cpu_on_call(false, target_cpu, entry_point, context_id)
}

/// Ask PSCI firmware to reset the system.
pub fn system_reset() -> ! {
    let mut serial = Serial::new();
    serial.init();
    serial.write_str("[PSCI] System reset requested\n");

    let smc_result = psci_system_reset_smc();
    serial.write_str("[PSCI] SMC reset returned: 0x");
    serial.write_hex(smc_result as u64);
    serial.write_str("; trying HVC\n");

    let hvc_result = psci_system_reset_hvc();
    serial.write_str("[PSCI] HVC reset returned: 0x");
    serial.write_hex(hvc_result as u64);
    serial.write_str("\n");

    serial.write_str("[PSCI] System reset returned; halting\n");
    loop {
        crate::kernel_lowlevel::cpu::wait_for_event();
    }
}

fn psci_system_reset_hvc() -> i64 {
    let mut x0 = PSCI_0_2_FN_SYSTEM_RESET as u64;
    // SAFETY: PSCI SYSTEM_RESET is a firmware call. If the platform accepts HVC
    // as its PSCI conduit this call does not return; otherwise x0 contains the
    // PSCI error value and the caller can try the alternate conduit.
    unsafe {
        core::arch::asm!(
            "dsb sy",
            "isb",
            "hvc #0",
            inlateout("x0") x0,
            lateout("x1") _,
            lateout("x2") _,
            lateout("x3") _,
            lateout("x4") _,
            lateout("x5") _,
            lateout("x6") _,
            lateout("x7") _,
            lateout("x8") _,
            lateout("x9") _,
            lateout("x10") _,
            lateout("x11") _,
            lateout("x12") _,
            lateout("x13") _,
            lateout("x14") _,
            lateout("x15") _,
            lateout("x16") _,
            lateout("x17") _,
            options(nostack),
        );
    }
    x0 as i64
}

fn psci_system_reset_smc() -> i64 {
    let mut x0 = PSCI_0_2_FN_SYSTEM_RESET as u64;
    // SAFETY: PSCI SYSTEM_RESET is a firmware call. If the platform accepts SMC
    // as its PSCI conduit this call does not return; otherwise x0 contains the
    // PSCI error value and the caller halts after reporting it.
    unsafe {
        core::arch::asm!(
            "dsb sy",
            "isb",
            "smc #0",
            inlateout("x0") x0,
            lateout("x1") _,
            lateout("x2") _,
            lateout("x3") _,
            lateout("x4") _,
            lateout("x5") _,
            lateout("x6") _,
            lateout("x7") _,
            lateout("x8") _,
            lateout("x9") _,
            lateout("x10") _,
            lateout("x11") _,
            lateout("x12") _,
            lateout("x13") _,
            lateout("x14") _,
            lateout("x15") _,
            lateout("x16") _,
            lateout("x17") _,
            options(nostack),
        );
    }
    x0 as i64
}

const SECONDARY_STACK_SIZE: usize = 0x1_0000;

#[repr(C, align(16))]
struct SecondaryStack([u8; SECONDARY_STACK_SIZE]);

static SECONDARY_STACKS: [SecondaryStack; MAX_CPUS] =
    [const { SecondaryStack([0; SECONDARY_STACK_SIZE]) }; MAX_CPUS];

fn secondary_stack_top(cpu_id: u32) -> u64 {
    let base = SECONDARY_STACKS[cpu_id as usize].0.as_ptr() as u64;
    (base + SECONDARY_STACK_SIZE as u64) & !0xF
}

/// Boot a secondary CPU through PSCI CPU_ON.
///
/// # Arguments
/// * `cpu_id` - CPU ID in affinity level 0
/// * `stack_ptr` - Stack pointer passed as PSCI context_id
pub fn boot_secondary_cpu(cpu_id: u32, stack_ptr: u64) -> Result<(), &'static str> {
    if cpu_id == 0 || !lowlevel_logic::valid_cpu_id(cpu_id, MAX_CPUS) {
        return Err("Invalid CPU ID");
    }

    let target_mpidr = cpu_id as u64;
    let entry_point = secondary_entry_address();
    let display_mpidr = lowlevel_logic::display_mpidr(cpu_id);

    let mut serial = Serial::new();
    serial.init();
    serial.write_str("[PSCI] CPU");
    print_number(&mut serial, cpu_id);
    serial.write_str(" CPU_ON...\n");

    let per_cpu = unsafe { &mut *per_cpu_mut() };
    per_cpu.cpu_info[cpu_id as usize].cpu_id = cpu_id;
    per_cpu.cpu_info[cpu_id as usize].mpidr = display_mpidr;
    per_cpu.cpu_info[cpu_id as usize].stack_ptr = stack_ptr;
    // Publish Booting before PSCI. The secondary can reach mark_cpu_online
    // before CPU_ON returns, and a later store would hide Online.
    per_cpu.cpu_state[cpu_id as usize].store(CPU_BOOTING, Ordering::Release);
    per_cpu.cpu_info[cpu_id as usize].state = CpuState::Booting;

    let result = psci_cpu_on(target_mpidr, entry_point, stack_ptr);

    serial.write_str("[PSCI] CPU");
    print_number(&mut serial, cpu_id);
    serial.write_str(" CPU_ON result: 0x");
    serial.write_hex(result as u64);
    serial.write_str("\n");

    if lowlevel_logic::psci_success(result, PSCI_RET_SUCCESS, PSCI_RET_ON_PENDING) {
        Ok(())
    } else if result == PSCI_RET_INTERNAL_FAILURE {
        Err("PSCI internal failure")
    } else if result == PSCI_RET_NOT_PRESENT {
        Err("CPU not present")
    } else if result == PSCI_RET_DENIED {
        Err("PSCI call denied")
    } else if result == PSCI_RET_INVALID_ADDRESS {
        Err("Invalid address")
    } else {
        Err("Unknown PSCI error")
    }
}

/// Get the physical address of the secondary CPU entry point
fn secondary_entry_address() -> u64 {
    // The secondary_entry function is placed at a known address
    // We'll use a symbol defined in the assembly code
    extern "C" {
        fn secondary_entry();
    }
    // SAFETY: secondary_entry is defined in global_asm! in main.rs.
    // The function pointer is valid for the lifetime of the kernel.
    secondary_entry as *const () as u64
}

/// Initialize SMP subsystem (called from CPU0)
pub fn init() {
    let mut serial = Serial::new();
    serial.init();

    serial.write_str("[SMP] Initializing SMP support...\n");

    // Initialize per-CPU data
    let per_cpu = unsafe { &mut *per_cpu_mut() };

    // CPU0 is already online
    per_cpu.cpu_info[0].cpu_id = 0;
    per_cpu.cpu_info[0].state = CpuState::Online;
    per_cpu.cpu_info[0].mpidr = read_mpidr();
    crate::kernel_lowlevel::cpu_local::install(0, per_cpu.cpu_info[0].mpidr);

    serial.write_str("[SMP] Boot CPU (CPU0) MPIDR: 0x");
    serial.write_hex(per_cpu.cpu_info[0].mpidr);
    serial.write_str("\n");

    serial.write_str("[SMP] Configured CPUs: ");
    print_number(&mut serial, MAX_CPUS as u32);
    serial.write_str("\n");
}

fn wait_cpu_online(cpu_id: u32) -> bool {
    for _ in 0..4_000_000 {
        core::sync::atomic::fence(Ordering::Acquire);
        let per_cpu = unsafe { &*per_cpu() };
        if per_cpu.cpu_state[cpu_id as usize].load(Ordering::Acquire) == CPU_ONLINE {
            return true;
        }
        core::hint::spin_loop();
    }
    false
}

/// PSCI-start each present secondary CPU, capped by the build-configured count.
///
/// QEMU `-smp` is read from the FDT cpu nodes. Calling PSCI CPU_ON for a
/// missing vCPU does not return on this QEMU virt conduit, so the kernel must
/// not probe absent CPUs.
pub fn boot_all_cpus() {
    let mut serial = Serial::new();
    serial.init();

    let present = core::cmp::min(
        MAX_CPUS,
        crate::kernel_lowlevel::drivers::present_cpu_count(),
    );
    serial.write_str("[SMP] Hardware bring-up of ");
    print_number(&mut serial, present as u32);
    serial.write_str("/");
    print_number(&mut serial, MAX_CPUS as u32);
    serial.write_str(" present CPUs\n");

    {
        let per_cpu = unsafe { &mut *per_cpu_mut() };
        per_cpu.cpu_info[0].cpu_id = 0;
        per_cpu.cpu_state[0].store(CPU_ONLINE, Ordering::Release);
        per_cpu.cpu_info[0].state = CpuState::Online;
        per_cpu.cpu_info[0].mpidr = read_mpidr();
        crate::kernel_lowlevel::cpu_local::install(0, per_cpu.cpu_info[0].mpidr);
        for i in 1..MAX_CPUS {
            per_cpu.cpu_state[i].store(CPU_OFFLINE, Ordering::Release);
            per_cpu.cpu_info[i].cpu_id = i as u32;
            per_cpu.cpu_info[i].state = CpuState::Offline;
            per_cpu.cpu_info[i].mpidr = 0;
            per_cpu.cpu_info[i].stack_ptr = 0;
        }
        per_cpu.online_count.store(1, Ordering::Relaxed);
    }

    for cpu_id in 1..present as u32 {
        match boot_secondary_cpu(cpu_id, secondary_stack_top(cpu_id)) {
            Ok(()) => {
                if !wait_cpu_online(cpu_id) {
                    serial.write_str("[SMP] CPU");
                    print_number(&mut serial, cpu_id);
                    serial.write_str(" PSCI accepted but did not come online\n");
                }
            }
            Err(reason) => {
                serial.write_str("[SMP] CPU");
                print_number(&mut serial, cpu_id);
                serial.write_str(" start failed: ");
                serial.write_str(reason);
                serial.write_str("\n");
            }
        }
    }

    let online = unsafe { &*per_cpu() }.online_count.load(Ordering::Acquire);
    serial.write_str("[SMP] Hardware-online CPUs: ");
    print_number(&mut serial, online);
    serial.write_str("/");
    print_number(&mut serial, MAX_CPUS as u32);
    serial.write_str("\n");
}

/// Mark the current CPU as online (called from secondary CPU entry)
pub fn mark_cpu_online() {
    let cpu_id = current_cpu_id();
    if lowlevel_logic::valid_cpu_id(cpu_id, MAX_CPUS) {
        let per_cpu = unsafe { &mut *per_cpu_mut() };
        per_cpu.cpu_state[cpu_id as usize].store(CPU_ONLINE, Ordering::Release);
        per_cpu.cpu_info[cpu_id as usize].state = CpuState::Online;
        per_cpu.cpu_info[cpu_id as usize].mpidr = read_mpidr();
        let count = per_cpu.online_count.fetch_add(1, Ordering::Release) + 1;

        // Print confirmation (best effort - may interleave with other output)
        let mut serial = Serial::new();
        serial.init();
        serial.write_str("[SMP] CPU");
        print_number(&mut serial, cpu_id);
        serial.write_str(" now online (total: ");
        print_number(&mut serial, count);
        serial.write_str("/");
        print_number(&mut serial, MAX_CPUS as u32);
        serial.write_str(")\n");
    }
}

/// Print SMP status
pub fn print_status() {
    let mut serial = Serial::new();
    serial.init();

    serial.write_str("\n=== SMP Status ===\n");
    serial.write_str("Online CPUs: ");
    let per_cpu = unsafe { &*per_cpu() };
    print_number(&mut serial, per_cpu.online_count.load(Ordering::Relaxed));
    serial.write_str("/");
    print_number(&mut serial, MAX_CPUS as u32);
    serial.write_str("\n\n");

    for i in 0..MAX_CPUS {
        serial.write_str("CPU");
        print_number(&mut serial, i as u32);
        serial.write_str(": ");

        let cpu_info = per_cpu.cpu_info[i];
        match cpu_info.state {
            CpuState::Offline => serial.write_str("Offline"),
            CpuState::Booting => serial.write_str("Booting"),
            CpuState::Online => serial.write_str("Online"),
        }

        serial.write_str("  MPIDR: 0x");
        serial.write_hex(cpu_info.mpidr);
        serial.write_str("\n");
    }

    serial.write_str("====================\n");
}

/// Helper function to print a number
pub fn print_number(serial: &mut Serial, mut num: u32) {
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

    for j in 0..i {
        serial.write_byte(buf[i - 1 - j]);
    }
}

/// Secondary CPU entry point
/// This function is called when a secondary CPU boots
/// It sets up the CPU and enters the CPU's main loop
#[no_mangle]
pub extern "C" fn secondary_cpu_entry() -> ! {
    if !mmu::activate_bootstrap_on_current_cpu() {
        park_secondary();
    }
    let mut serial = Serial::new();
    serial.init();

    let cpu_id = current_cpu_id();
    crate::kernel_lowlevel::cpu_local::install(cpu_id, read_mpidr());

    let current_el: u64;
    unsafe {
        core::arch::asm!(
            "mrs {el}, CurrentEL",
            el = out(reg) current_el,
            options(nomem, nostack, preserves_flags),
        );
    }
    serial.write_str("[CPU");
    print_number(&mut serial, cpu_id);
    serial.write_str("] Secondary CPU started EL");
    print_number(&mut serial, ((current_el >> 2) & 3) as u32);
    serial.write_str("\n");

    // Set up exception vectors
    extern "C" {
        fn exception_vectors();
    }
    // SAFETY: Setting VBAR_EL1 is safe here. We're setting the exception vector
    // base address for this CPU, and the exception_vectors symbol is defined in
    // global_asm! in main.rs.
    unsafe {
        core::arch::asm!(
            "msr vbar_el1, {vbar}",
            vbar = in(reg) exception_vectors as *const () as u64,
            options(nomem, nostack, preserves_flags),
        );
    }

    serial.write_str("[CPU");
    print_number(&mut serial, cpu_id);
    serial.write_str("] Exception vectors set\n");

    // Enable FP/SIMD
    // SAFETY: Modifying CPACR_EL1 to enable FP/SIMD is safe in EL1 kernel mode.
    unsafe {
        let cpacr: u64;
        core::arch::asm!(
            "mrs {cpacr}, cpacr_el1",
            cpacr = out(reg) cpacr,
            options(nomem, nostack, preserves_flags),
        );
        let cpacr = cpacr | (0x3 << 20); // Enable FP/SIMD
        core::arch::asm!(
            "msr cpacr_el1, {cpacr}",
            cpacr = in(reg) cpacr,
            options(nomem, nostack, preserves_flags),
        );
        core::arch::asm!("isb", options(nomem, nostack, preserves_flags));
    }

    serial.write_str("[CPU");
    print_number(&mut serial, cpu_id);
    serial.write_str("] FP/SIMD enabled\n");

    crate::kernel_lowlevel::interrupt::enable_cpu_interface();
    crate::kernel_lowlevel::interrupt::init_current_cpu(cpu_id);
    crate::kernel_lowlevel::timer::arm_periodic_from_now();

    // Unmask interrupts
    // SAFETY: Modifying DAIF to unmask IRQs is safe in EL1 kernel mode.
    // We only clear the I (IRQ) bit, leaving other interrupt masks intact.
    unsafe {
        let daif: u64;
        core::arch::asm!(
            "mrs {daif}, daif",
            daif = out(reg) daif,
            options(nomem, nostack, preserves_flags),
        );
        let daif = daif & !0x80; // Clear I bit
        core::arch::asm!(
            "msr daif, {daif}",
            "isb",
            daif = in(reg) daif,
            options(nomem, nostack, preserves_flags),
        );
    }

    serial.write_str("[CPU");
    print_number(&mut serial, cpu_id);
    serial.write_str("] Interrupts unmasked\n");

    if SECONDARY_SCHED_ENABLED {
        serial.write_str("[CPU");
        print_number(&mut serial, cpu_id);
        serial.write_str("] starting scheduler on this CPU\n");
        crate::kernel_objects::scheduler::start_first_thread_for_cpu(cpu_id as usize);
    } else {
        mark_cpu_online();
        serial.write_str("[CPU");
        print_number(&mut serial, cpu_id);
        serial.write_str("] parked in idle; scheduler stays on CPU0 until bound work exists\n");
        park_secondary();
    }
}

/// Park this secondary CPU. Masks CNTP and WFI-loops.
///
/// Must not call `wait_for_interrupt()`: that re-arms CNTP through
/// `arm_periodic_from_now`.
pub fn park_secondary() -> ! {
    crate::kernel_lowlevel::timer::mask_physical_timer();
    loop {
        // SAFETY: Local WFI. CNTP is masked, so this is not wait_for_interrupt.
        unsafe {
            core::arch::asm!(
                "dsb sy",
                "wfi",
                options(nomem, nostack, preserves_flags),
            );
        }
    }
}

/// CPU idle loop - each CPU runs this when it has no work
fn cpu_idle_loop(cpu_id: u32) -> ! {
    let mut serial = Serial::new();

    serial.write_str("[CPU");
    print_number(&mut serial, cpu_id);
    serial.write_str("] Entering idle loop\n");

    // Simple per-CPU counter using atomics to avoid undefined behavior
    static CPU_COUNTERS: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];

    let mut count = 0u64;
    loop {
        count += 1;

        // Every 100000 iterations, print a message
        if count % 100000 == 0 {
            CPU_COUNTERS[cpu_id as usize].store(count, Ordering::Relaxed);

            serial.write_str("[CPU");
            print_number(&mut serial, cpu_id);
            serial.write_str("] Loop count: ");
            print_number_u64(&mut serial, count);
            serial.write_str("\n");
        }

        // Spin for a bit
        for _ in 0..10000 {
            core::hint::spin_loop();
        }
    }
}

/// Helper to print u64 numbers
fn print_number_u64(serial: &mut Serial, mut num: u64) {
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
