//! RISC-V64 supervisor interrupt control.

const SIE_STIE: usize = 1 << 5;

pub fn controller_name() -> &'static str {
    "RISC-V supervisor interrupt controller"
}

pub fn init() {
    unsafe {
        core::arch::asm!(
            "csrs sie, {mask}",
            mask = in(reg) SIE_STIE,
            options(nomem, nostack),
        );
    }
}

pub fn enable_timer_interrupt() {
    unsafe {
        core::arch::asm!(
            "csrs sie, {mask}",
            mask = in(reg) SIE_STIE,
            options(nomem, nostack),
        );
    }
}

pub fn acknowledge_interrupt() -> u32 {
    crate::kernel_lowlevel::timer::interrupt_id()
}

pub fn end_of_interrupt(_interrupt_id: u32) {}

pub fn enable_cpu_interface() {}

pub fn send_sgi(_cpu_id: u32, _sgi: u32) {}

pub fn send_resched_ipi(_cpu_id: u32) {}

pub fn handle_resched_sgi() {}

pub fn ipi_send_count(_cpu_id: usize) -> u64 {
    0
}

pub fn ipi_recv_count(_cpu_id: usize) -> u64 {
    0
}
