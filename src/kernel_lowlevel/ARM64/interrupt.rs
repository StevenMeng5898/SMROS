//! ARM GIC interrupt controller driver.
//!
//! QEMU `virt,gic-version=4` exposes the GICv3 architectural CPU interface to
//! the guest. The distributor/redistributor setup below is enough for the
//! physical timer PPI used by the current scheduler tick path. The GICv2 path is
//! kept for the existing Raspberry Pi fallback descriptor.

use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{AtomicU64, Ordering};

use super::{drivers, lowlevel_logic};
use crate::kernel_lowlevel::smp::MAX_CPUS;

const GICD_CTLR: usize = 0x000;
const GICD_IGROUPR: usize = 0x080;
const GICD_ISENABLER: usize = 0x100;
const GICD_IPRIORITYR: usize = 0x400;
const GICD_ITARGETSR: usize = 0x800;

const GICC_CTLR: usize = 0x000;
const GICC_PMR: usize = 0x004;
const GICC_BPR: usize = 0x008;
const GICC_IAR: usize = 0x00c;
const GICC_EOIR: usize = 0x010;
const GICD_SGIR: usize = 0xF00;

/// Software-generated interrupt used to poke a remote CPU's scheduler.
pub const SGI_RESCHED: u32 = 0;

static IPI_SEND: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];
static IPI_RECV: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];

const GICR_TYPER: usize = 0x008;
const GICR_WAKER: usize = 0x014;
const GICR_SGI_BASE: usize = 0x1_0000;
const GICR_IGROUPR0: usize = GICR_SGI_BASE + 0x080;
const GICR_ISENABLER0: usize = GICR_SGI_BASE + 0x100;
const GICR_IPRIORITYR: usize = GICR_SGI_BASE + 0x400;
const GICR_TYPER_LAST: u32 = 1 << 4;
const GICR_TYPER_VLPIS: u32 = 1 << 1;
const GICR_FRAME_V3: usize = 0x2_0000;
const GICR_FRAME_V4: usize = 0x4_0000;

const GICD_CTLR_ENABLE_G0: u32 = 1 << 0;
const GICD_CTLR_ENABLE_G1NS: u32 = 1 << 1;
const GICD_CTLR_ARE_NS: u32 = 1 << 4;
const GICC_CTLR_ENABLE: u32 = 1 << 0;
const GICR_WAKER_PROCESSOR_SLEEP: u32 = 1 << 1;
const GICR_WAKER_CHILDREN_ASLEEP: u32 = 1 << 2;

const ICC_CTLR_EL1_EOIMODE_DROP_DEACTIVATE: u64 = 0;
const ICC_IGRPEN1_EL1_ENABLE: u64 = 1;
const ICC_PMR_ALLOW_ALL: u64 = 0xff;

const PRIORITY_HIGH: u8 = 0x50;
const SPURIOUS_INTERRUPT_ID: u32 = 1023;

fn write_reg(base: usize, size: usize, offset: usize, value: u32) {
    let Some(addr) = checked_mmio_addr(base, size, offset) else {
        return;
    };
    // SAFETY: The address is checked against the platform-provided MMIO range.
    unsafe { write_volatile(addr as *mut u32, value) }
}

fn read_reg(base: usize, size: usize, offset: usize) -> u32 {
    let Some(addr) = checked_mmio_addr(base, size, offset) else {
        return 0;
    };
    // SAFETY: The address is checked against the platform-provided MMIO range.
    unsafe { read_volatile(addr as *const u32) }
}

fn checked_mmio_addr(base: usize, size: usize, offset: usize) -> Option<usize> {
    let addr = lowlevel_logic::mmio_addr(base, offset)?;
    if lowlevel_logic::dt_reg_contains(base, size, addr) {
        Some(addr)
    } else {
        None
    }
}

fn set_priority(base: usize, size: usize, priority_base: usize, irq: u32) {
    let priority_offset = lowlevel_logic::gic_reg_offset(priority_base, irq, 4);
    let mut priorities = read_reg(base, size, priority_offset);
    let byte_shift = lowlevel_logic::gic_byte_shift(irq);
    priorities = lowlevel_logic::gic_set_byte_field(priorities, byte_shift, PRIORITY_HIGH);
    write_reg(base, size, priority_offset, priorities);
}

const GICR_ICFGR0: usize = GICR_SGI_BASE + 0x0C00;

const GICD_ICFGR: usize = 0xC00;

fn configure_gicd_ppi_level(gicd_base: usize, gicd_size: usize, irq: u32) {
    let Some(clear_mask) = lowlevel_logic::gic_ppi_level_clear_mask(irq) else {
        return;
    };
    let offset = GICD_ICFGR + ((irq as usize / 16) * 4);
    let mut config = read_reg(gicd_base, gicd_size, offset);
    config &= !clear_mask;
    write_reg(gicd_base, gicd_size, offset, config);
}

fn configure_ppi_level(gicr_base: usize, gicr_size: usize, irq: u32) {
    let Some(clear_mask) = lowlevel_logic::gic_ppi_level_clear_mask(irq) else {
        return;
    };
    let offset = GICR_ICFGR0 + ((irq as usize / 16) * 4);
    let mut config = read_reg(gicr_base, gicr_size, offset);
    config &= !clear_mask;
    write_reg(gicr_base, gicr_size, offset, config);
}

fn enable_irq(base: usize, size: usize, enable_base: usize, irq: u32) {
    let enable_offset = lowlevel_logic::gic_reg_offset(enable_base, irq, 32);
    let enable_bit = lowlevel_logic::gic_enable_bit(irq);
    write_reg(base, size, enable_offset, enable_bit);
}

fn init_gicv2() {
    let gicd_base = drivers::gicd_base();
    let gicd_size = drivers::gicd_size();
    let gicc_base = drivers::gicc_base();
    let gicc_size = drivers::gicc_size();
    let timer_irq = drivers::timer_irq();

    write_reg(gicd_base, gicd_size, GICD_CTLR, GICD_CTLR_ENABLE_G0);
    write_reg(gicd_base, gicd_size, GICD_IGROUPR, 0);

    set_priority(gicd_base, gicd_size, GICD_IPRIORITYR, timer_irq);

    let target_offset = lowlevel_logic::gic_reg_offset(GICD_ITARGETSR, timer_irq, 4);
    let mut targets = read_reg(gicd_base, gicd_size, target_offset);
    let byte_shift = lowlevel_logic::gic_byte_shift(timer_irq);
    targets = lowlevel_logic::gic_set_byte_field(targets, byte_shift, 0x01);
    write_reg(gicd_base, gicd_size, target_offset, targets);

    enable_irq(gicd_base, gicd_size, GICD_ISENABLER, timer_irq);
    enable_irq(gicd_base, gicd_size, GICD_ISENABLER, SGI_RESCHED);
    configure_gicd_ppi_level(gicd_base, gicd_size, timer_irq);

    write_reg(gicc_base, gicc_size, GICC_CTLR, GICC_CTLR_ENABLE);
    write_reg(gicc_base, gicc_size, GICC_PMR, 0xff);
    write_reg(gicc_base, gicc_size, GICC_BPR, 0);
}

fn gicr_frame_stride(typer_low: u32) -> usize {
    if typer_low & GICR_TYPER_VLPIS != 0 {
        GICR_FRAME_V4
    } else {
        GICR_FRAME_V3
    }
}

fn gicr_cpu_window_by_index(cpu_id: u32) -> Option<(usize, usize)> {
    let region_base = drivers::gicr_base();
    let region_size = drivers::gicr_size();
    let mut offset = 0usize;
    let mut index = 0u32;
    loop {
        let frame = region_base.checked_add(offset)?;
        if !lowlevel_logic::dt_reg_contains(region_base, region_size, frame) {
            return None;
        }
        let typer_low = read_reg(region_base, region_size, offset + GICR_TYPER);
        let stride = gicr_frame_stride(typer_low);
        if index == cpu_id {
            return Some((frame, stride));
        }
        if typer_low & GICR_TYPER_LAST != 0 {
            return None;
        }
        offset = offset.checked_add(stride)?;
        index = index.saturating_add(1);
        if offset >= region_size {
            return None;
        }
    }
}

fn gicr_cpu_window(cpu_id: u32) -> Option<(usize, usize)> {
    gicr_cpu_window_by_index(cpu_id).or_else(|| gicr_cpu_window_by_affinity(cpu_id))
}

fn gicr_cpu_window_by_affinity(cpu_id: u32) -> Option<(usize, usize)> {
    let region_base = drivers::gicr_base();
    let region_size = drivers::gicr_size();
    let mut offset = 0usize;
    loop {
        let frame = region_base.checked_add(offset)?;
        if !lowlevel_logic::dt_reg_contains(region_base, region_size, frame) {
            return None;
        }
        let typer_low = read_reg(region_base, region_size, offset + GICR_TYPER);
        let typer_high = read_reg(region_base, region_size, offset + GICR_TYPER + 4);
        let stride = gicr_frame_stride(typer_low);
        if (typer_high & 0xff) == cpu_id {
            return Some((frame, stride));
        }
        if typer_low & GICR_TYPER_LAST != 0 {
            return None;
        }
        offset = offset.checked_add(stride)?;
        if offset >= region_size {
            return None;
        }
    }
}

fn init_gicv3_cpu_interface(gicr_base: usize, gicr_size: usize) {
    let timer_irq = drivers::timer_irq();
    wake_redistributor(gicr_base, gicr_size);
    write_reg(gicr_base, gicr_size, GICR_IGROUPR0, 0xffff_ffff);
    write_reg(gicr_base, gicr_size, GICR_ISENABLER0, 0x0000_ffff);
    set_priority(gicr_base, gicr_size, GICR_IPRIORITYR, SGI_RESCHED);
    if timer_irq < 32 {
        set_priority(gicr_base, gicr_size, GICR_IPRIORITYR, timer_irq);
        configure_ppi_level(gicr_base, gicr_size, timer_irq);
        enable_irq(gicr_base, gicr_size, GICR_ISENABLER0, timer_irq);
    }
    write_icc_pmr_el1(ICC_PMR_ALLOW_ALL);
    write_icc_bpr1_el1(0);
    write_icc_ctlr_el1(ICC_CTLR_EL1_EOIMODE_DROP_DEACTIVATE);
    write_icc_igrpen1_el1(ICC_IGRPEN1_EL1_ENABLE);
    isb();
}

fn init_gicv3_v4() {
    let gicd_base = drivers::gicd_base();
    let gicd_size = drivers::gicd_size();
    let timer_irq = drivers::timer_irq();

    write_reg(gicd_base, gicd_size, GICD_CTLR, 0);
    write_reg(
        gicd_base,
        gicd_size,
        GICD_CTLR,
        GICD_CTLR_ARE_NS | GICD_CTLR_ENABLE_G1NS,
    );

    let (gicr_base, gicr_size) = gicr_cpu_window(0).unwrap_or((drivers::gicr_base(), GICR_FRAME_V4));
    init_gicv3_cpu_interface(gicr_base, gicr_size);

    if timer_irq >= 32 {
        set_priority(gicd_base, gicd_size, GICD_IPRIORITYR, timer_irq);
        enable_irq(gicd_base, gicd_size, GICD_ISENABLER, timer_irq);
    }
}

fn enable_icc_sre_el1() {
    let mut sre: u64;
    // SAFETY: ICC_SRE_EL1.SRE must be set before the EL1 CPU interface
    // system registers (PMR/IGRPEN1/SGI1R/IAR1) are usable.
    unsafe {
        core::arch::asm!(
            "mrs {value}, s3_0_c12_c12_5",
            "orr {value}, {value}, #0x7",
            "msr s3_0_c12_c12_5, {value}",
            "isb",
            value = inout(reg) 0u64 => sre,
            options(nomem, nostack, preserves_flags),
        );
    }
    let _ = sre;
}

/// Enable this CPU's architectural GICv3 CPU interface even if the
/// redistributor window is still unknown.
pub fn enable_cpu_interface() {
    match drivers::gic_version() {
        drivers::GicVersion::GicV3V4 => {
            enable_icc_sre_el1();
            write_icc_pmr_el1(ICC_PMR_ALLOW_ALL);
            write_icc_bpr1_el1(0);
            write_icc_ctlr_el1(ICC_CTLR_EL1_EOIMODE_DROP_DEACTIVATE);
            write_icc_igrpen1_el1(ICC_IGRPEN1_EL1_ENABLE);
            isb();
        }
        drivers::GicVersion::GicV2 => {}
    }
}

/// Wake this CPU's redistributor and enable its GICv3/v4 CPU interface.
pub fn init_current_cpu(cpu_id: u32) {
    match drivers::gic_version() {
        drivers::GicVersion::GicV2 => {}
        drivers::GicVersion::GicV3V4 => {
            if let Some((gicr_base, gicr_size)) = gicr_cpu_window(cpu_id) {
                init_gicv3_cpu_interface(gicr_base, gicr_size);
            }
        }
    }
}

fn wake_redistributor(gicr_base: usize, gicr_size: usize) {
    let mut waker = read_reg(gicr_base, gicr_size, GICR_WAKER);
    waker &= !GICR_WAKER_PROCESSOR_SLEEP;
    write_reg(gicr_base, gicr_size, GICR_WAKER, waker);
    crate::kernel_lowlevel::cpu::mmio_barrier();

    for _ in 0..100_000 {
        if read_reg(gicr_base, gicr_size, GICR_WAKER) & GICR_WAKER_CHILDREN_ASLEEP == 0 {
            break;
        }
        core::hint::spin_loop();
    }
}

/// Initialize the platform interrupt controller.
pub fn controller_name() -> &'static str {
    match drivers::gic_version() {
        drivers::GicVersion::GicV2 => "ARM GICv2 interrupt controller",
        drivers::GicVersion::GicV3V4 => "ARM GICv3/v4 interrupt controller",
    }
}

pub fn init() {
    match drivers::gic_version() {
        drivers::GicVersion::GicV2 => init_gicv2(),
        drivers::GicVersion::GicV3V4 => init_gicv3_v4(),
    }
}

/// Enable the timer interrupt.
pub fn enable_timer_interrupt() {
    // The timer PPI is enabled during GIC initialization. The timer driver
    // programs CNTP_CTL_EL0 and the compare value.
}

/// Acknowledge an interrupt and return the interrupt ID.
pub fn acknowledge_interrupt() -> u32 {
    match drivers::gic_version() {
        drivers::GicVersion::GicV2 => {
            let iar = read_reg(drivers::gicc_base(), drivers::gicc_size(), GICC_IAR);
            lowlevel_logic::gic_interrupt_id(iar)
        }
        drivers::GicVersion::GicV3V4 => lowlevel_logic::gic_interrupt_id(read_icc_iar1_el1()),
    }
}

/// Signal end of interrupt.
pub fn end_of_interrupt(interrupt_id: u32) {
    if interrupt_id == SPURIOUS_INTERRUPT_ID {
        return;
    }

    match drivers::gic_version() {
        drivers::GicVersion::GicV2 => {
            write_reg(
                drivers::gicc_base(),
                drivers::gicc_size(),
                GICC_EOIR,
                interrupt_id,
            );
        }
        drivers::GicVersion::GicV3V4 => write_icc_eoir1_el1(interrupt_id),
    }
}

fn isb() {
    // SAFETY: ISB is a local CPU synchronization barrier.
    unsafe {
        core::arch::asm!("isb", options(nomem, nostack, preserves_flags));
    }
}

fn read_icc_iar1_el1() -> u32 {
    let value: u64;
    // SAFETY: ICC_IAR1_EL1 is the architectural GICv3/v4 interrupt acknowledge register.
    unsafe {
        core::arch::asm!(
            "mrs {value}, ICC_IAR1_EL1",
            value = out(reg) value,
            options(nomem, nostack, preserves_flags),
        );
    }
    value as u32
}

fn write_icc_eoir1_el1(interrupt_id: u32) {
    let value = interrupt_id as u64;
    // SAFETY: EOIR writes complete interrupt processing for the acknowledged ID.
    unsafe {
        core::arch::asm!(
            "msr ICC_EOIR1_EL1, {value}",
            value = in(reg) value,
            options(nomem, nostack, preserves_flags),
        );
    }
}

fn write_icc_pmr_el1(value: u64) {
    // SAFETY: PMR masks interrupt priorities for the current CPU interface.
    unsafe {
        core::arch::asm!(
            "msr ICC_PMR_EL1, {value}",
            value = in(reg) value,
            options(nomem, nostack, preserves_flags),
        );
    }
}

fn write_icc_bpr1_el1(value: u64) {
    // SAFETY: BPR1 controls group-1 interrupt preemption for the current CPU.
    unsafe {
        core::arch::asm!(
            "msr ICC_BPR1_EL1, {value}",
            value = in(reg) value,
            options(nomem, nostack, preserves_flags),
        );
    }
}

fn write_icc_ctlr_el1(value: u64) {
    // SAFETY: CTLR configures the current CPU's architectural GIC interface.
    unsafe {
        core::arch::asm!(
            "msr ICC_CTLR_EL1, {value}",
            value = in(reg) value,
            options(nomem, nostack, preserves_flags),
        );
    }
}

/// Send SGI `sgi` to `cpu_id`. `dsb ishst` before the write, `isb` after.
pub fn send_sgi(cpu_id: u32, sgi: u32) {
    if !lowlevel_logic::valid_cpu_id(cpu_id, crate::kernel_lowlevel::smp::MAX_CPUS) {
        return;
    }
    match drivers::gic_version() {
        drivers::GicVersion::GicV3V4 => {
            let value = lowlevel_logic::gic_sgi1r(cpu_id, sgi);
            unsafe {
                core::arch::asm!(
                    "dsb ishst",
                    "msr s3_0_c12_c11_5, {value}",
                    "isb",
                    value = in(reg) value,
                    options(nomem, nostack, preserves_flags),
                );
            }
        }
        drivers::GicVersion::GicV2 => {
            let value = lowlevel_logic::gic_sgir(cpu_id, sgi);
            unsafe {
                core::arch::asm!("dsb ishst", options(nomem, nostack, preserves_flags));
            }
            write_reg(drivers::gicd_base(), drivers::gicd_size(), GICD_SGIR, value);
            isb();
        }
    }
}

pub fn send_resched_ipi(cpu_id: u32) {
    let idx = cpu_id as usize;
    if idx < MAX_CPUS {
        IPI_SEND[idx].fetch_add(1, Ordering::Relaxed);
    }
    send_sgi(cpu_id, SGI_RESCHED);
}

pub fn handle_resched_sgi() {
    let cpu = crate::kernel_lowlevel::smp::current_cpu_id() as usize;
    if cpu < MAX_CPUS {
        IPI_RECV[cpu].fetch_add(1, Ordering::Relaxed);
    }
    crate::kernel_lowlevel::cpu_local::set_need_resched();
}

pub fn ipi_send_count(cpu_id: usize) -> u64 {
    IPI_SEND.get(cpu_id).map(|c| c.load(Ordering::Relaxed)).unwrap_or(0)
}

pub fn ipi_recv_count(cpu_id: usize) -> u64 {
    IPI_RECV.get(cpu_id).map(|c| c.load(Ordering::Relaxed)).unwrap_or(0)
}

fn write_icc_igrpen1_el1(value: u64) {
    // SAFETY: IGRPEN1 enables non-secure group-1 interrupt signaling locally.
    unsafe {
        core::arch::asm!(
            "msr ICC_IGRPEN1_EL1, {value}",
            value = in(reg) value,
            options(nomem, nostack, preserves_flags),
        );
    }
}
