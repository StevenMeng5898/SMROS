#![cfg_attr(target_arch = "x86_64", allow(unused_macros))]

include!("lowlevel_logic_shared.rs");

pub(crate) fn segment_end(
    valid: bool,
    base: usize,
    page_count: usize,
    page_size: usize,
) -> Option<usize> {
    smros_ll_segment_end_body!(valid, base, page_count, page_size)
}

pub(crate) fn memory_capacity_ok(
    segment_count: usize,
    page_count: usize,
    valid_page_count: usize,
    max_segments: usize,
    max_pages: usize,
) -> bool {
    smros_ll_memory_capacity_ok_body!(
        segment_count,
        page_count,
        valid_page_count,
        max_segments,
        max_pages
    )
}

pub(crate) fn permission_writable<T: Copy + PartialEq>(
    permission: T,
    write: T,
    read_write: T,
) -> bool {
    smros_ll_permission_writable_body!(permission, write, read_write)
}

pub(crate) fn permission_executable<T: Copy + PartialEq>(
    permission: T,
    execute: T,
    read_execute: T,
) -> bool {
    smros_ll_permission_executable_body!(permission, execute, read_execute)
}

pub(crate) fn process_index_valid(index: usize, max_processes: usize) -> bool {
    smros_ll_process_index_valid_body!(index, max_processes)
}

pub(crate) fn thread_state_runnable<T: Copy + PartialEq>(state: T, ready: T, running: T) -> bool {
    smros_ll_thread_state_runnable_body!(state, ready, running)
}

pub(crate) fn thread_id_idle<T: Copy + PartialEq>(id: T, idle: T) -> bool {
    smros_ll_thread_id_idle_body!(id, idle)
}

pub(crate) fn vma_size(start: usize, end: usize) -> usize {
    smros_ll_vma_size_body!(start, end)
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
pub(crate) fn mmio_addr(base: usize, offset: usize) -> Option<usize> {
    smros_ll_mmio_addr_body!(base, offset)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn uart_control(uarten: u32, txe: u32, rxe: u32) -> u32 {
    smros_ll_uart_control_body!(uarten, txe, rxe)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn uart_lcrh(word_len_8: u32, fifo_enable: u32) -> u32 {
    smros_ll_uart_lcrh_body!(word_len_8, fifo_enable)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn uart_has_byte(flags: u32, rx_empty_flag: u32) -> bool {
    smros_ll_uart_has_byte_body!(flags, rx_empty_flag)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn uart_tx_ready(flags: u32, tx_full_flag: u32) -> bool {
    smros_ll_uart_tx_ready_body!(flags, tx_full_flag)
}

pub(crate) fn ascii_printable(byte: u8) -> bool {
    smros_ll_ascii_printable_body!(byte)
}

#[cfg(target_arch = "aarch64")]
#[allow(dead_code)]
pub(crate) fn hex_digit(nibble: u8) -> u8 {
    smros_ll_hex_digit_body!(nibble)
}

pub(crate) fn timer_period(frequency: u64) -> u64 {
    smros_ll_timer_period_body!(frequency)
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
pub(crate) fn timer_compare(current: u64, period: u64) -> u64 {
    smros_ll_timer_compare_body!(current, period)
}

pub(crate) fn timer_tick_is_new(last: u64, current: u64) -> bool {
    smros_ll_timer_tick_is_new_body!(last, current)
}

pub(crate) fn timer_elapsed_ticks(last: u64, now: u64) -> u64 {
    smros_ll_timer_elapsed_ticks_body!(last, now)
}

pub(crate) fn gic_ppi_level_clear_mask(irq: u32) -> Option<u32> {
    smros_ll_gic_ppi_level_clear_mask_body!(irq)
}

pub(crate) fn timer_program_compare(periodic: u64, armed: u64, requested: u64) -> u64 {
    smros_ll_timer_program_compare_body!(periodic, armed, requested)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TimerRearmDecision {
    Arm,
    Skip,
}

pub(crate) fn timer_rearm_decision(
    deadline: Option<u64>,
    now: u64,
    tick: u64,
) -> TimerRearmDecision {
    if smros_ll_timer_rearm_decision_body!(deadline, now, tick) {
        TimerRearmDecision::Arm
    } else {
        TimerRearmDecision::Skip
    }
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn timer_compare_needs_rearm(hardware: u64, now: u64) -> bool {
    smros_ll_timer_compare_needs_rearm_body!(hardware, now)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn timer_rearm_compare(now: u64, period: u64) -> u64 {
    smros_ll_timer_rearm_compare_body!(now, period)
}

pub(crate) fn timer_tick_count(counter: u64, period: u64) -> u64 {
    smros_ll_timer_tick_count_body!(counter, period)
}

pub(crate) fn timer_counter_nanoseconds(counter: u64, frequency: u64) -> u64 {
    smros_ll_timer_counter_nanoseconds_body!(counter, frequency)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn timer_ctl(enable: u64, imask: u64) -> u64 {
    smros_ll_timer_ctl_body!(enable, imask)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn gic_reg_offset(base_offset: usize, irq: u32, field_width: usize) -> usize {
    smros_ll_gic_reg_offset_body!(base_offset, irq, field_width)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn gic_byte_shift(irq: u32) -> usize {
    smros_ll_gic_byte_shift_body!(irq)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn gic_set_byte_field(value: u32, byte_shift: usize, field: u8) -> u32 {
    smros_ll_gic_set_byte_field_body!(value, byte_shift, field)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn gic_enable_bit(irq: u32) -> u32 {
    smros_ll_gic_enable_bit_body!(irq)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn gic_interrupt_id(iar: u32) -> u32 {
    smros_ll_gic_interrupt_id_body!(iar)
}

#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
pub(crate) fn gic_is_sgi(intid: u32) -> bool {
    smros_ll_gic_is_sgi_body!(intid)
}

#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
pub(crate) fn gic_sgi1r(cpu_id: u32, sgi: u32) -> u64 {
    let mpidr = crate::kernel_lowlevel::smp::cpu_mpidr(cpu_id as usize);
    let aff0 = (mpidr & 0xf) as u32;
    smros_ll_gic_sgi1r_body!(aff0, sgi)
}

#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
pub(crate) fn gic_sgir(cpu_id: u32, sgi: u32) -> u32 {
    smros_ll_gic_sgir_body!(cpu_id, sgi)
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
pub(crate) fn dt_reg_valid(base: usize, size: usize) -> bool {
    smros_ll_dt_reg_valid_body!(base, size)
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
pub(crate) fn dt_reg_contains(base: usize, size: usize, addr: usize) -> bool {
    smros_ll_dt_reg_contains_body!(base, size, addr)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn dt_irq_valid(irq: u32, max_irqs: u32) -> bool {
    smros_ll_dt_irq_valid_body!(irq, max_irqs)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn dt_platform_index(candidate: usize, platform_count: usize, fallback: usize) -> usize {
    smros_ll_dt_platform_index_body!(candidate, platform_count, fallback)
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
pub(crate) fn fdt_range_valid(offset: usize, len: usize, total: usize) -> bool {
    smros_ll_fdt_range_valid_body!(offset, len, total)
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
pub(crate) fn fdt_align4(offset: usize) -> Option<usize> {
    smros_ll_fdt_align4_body!(offset)
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
pub(crate) fn fdt_cells_to_bytes(cells: usize) -> Option<usize> {
    smros_ll_fdt_cells_to_bytes_body!(cells)
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
pub(crate) fn fdt_reg_tuple_bytes(address_cells: usize, size_cells: usize) -> Option<usize> {
    smros_ll_fdt_reg_tuple_bytes_body!(address_cells, size_cells)
}

#[cfg(any(target_arch = "aarch64", target_arch = "riscv64"))]
pub(crate) fn fdt_reg_tuple_offset(
    index: usize,
    address_cells: usize,
    size_cells: usize,
) -> Option<usize> {
    smros_ll_fdt_reg_tuple_offset_body!(index, address_cells, size_cells)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn dt_gic_irq(kind: u32, hwirq: u32, max_irqs: u32) -> Option<u32> {
    smros_ll_dt_gic_irq_body!(kind, hwirq, max_irqs)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn dt_timer_irq_index(entry_count: usize) -> usize {
    smros_ll_dt_timer_irq_index_body!(entry_count)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn cpu_id_from_mpidr(mpidr: u64) -> u32 {
    smros_ll_cpu_id_from_mpidr_body!(mpidr)
}

pub(crate) fn valid_cpu_id(cpu_id: u32, max_cpus: usize) -> bool {
    smros_ll_valid_cpu_id_body!(cpu_id, max_cpus)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn display_mpidr(cpu_id: u32) -> u64 {
    smros_ll_display_mpidr_body!(cpu_id)
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn psci_success(result: i64, success: i64, on_pending: i64) -> bool {
    smros_ll_psci_success_body!(result, success, on_pending)
}
