//! HB8-RC-004 host contracts for the kernel-resident copy predicate.
//!
//! The predicate is included from the kernel source so host and kernel share
//! one definition.

#[allow(dead_code)]
mod resident_predicate {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src/syscall/linux_runtime_lock_shared.rs"
    ));
}

use resident_predicate::kernel_resident_range_contains;

fn contains(address: usize, len: usize, ranges: &[(usize, usize)]) -> bool {
    kernel_resident_range_contains(address, len, ranges)
}

#[test]
fn range_start_is_inside() {
    let ranges = [(0x1000usize, 0x2000usize)];
    assert!(contains(0x1000, 16, &ranges));
}

#[test]
fn last_byte_inside_is_allowed() {
    let ranges = [(0x1000usize, 0x2000usize)];
    assert!(contains(0x2000 - 16, 16, &ranges));
}

#[test]
fn end_exclusive_is_outside() {
    let ranges = [(0x1000usize, 0x2000usize)];
    assert!(!contains(0x2000, 1, &ranges));
}

#[test]
fn span_crossing_end_is_outside() {
    let ranges = [(0x1000usize, 0x2000usize)];
    assert!(!contains(0x1FF0, 32, &ranges));
}

#[test]
fn before_start_is_outside() {
    let ranges = [(0x1000usize, 0x2000usize)];
    assert!(!contains(0x0FF0, 32, &ranges));
}

#[test]
fn zero_length_is_allowed() {
    let ranges = [(0x1000usize, 0x2000usize)];
    assert!(contains(0, 0, &ranges));
    assert!(contains(0x1000, 0, &ranges));
    assert!(contains(usize::MAX, 0, &ranges));
}

#[test]
fn null_pointer_nonzero_len_is_rejected() {
    let ranges = [(0usize, usize::MAX)];
    assert!(!contains(0, 16, &ranges));
}

#[test]
fn checked_add_overflow_is_rejected() {
    let ranges = [(0x1000usize, usize::MAX)];
    assert!(!contains(usize::MAX - 8, 16, &ranges));
    assert!(!contains(usize::MAX, 1, &ranges));
}

#[test]
fn one_of_several_ranges_is_enough() {
    let ranges = [(0x1000usize, 0x1100usize), (0x4000usize, 0x5000usize)];
    assert!(contains(0x4010, 16, &ranges));
    assert!(!contains(0x2000, 16, &ranges));
    assert!(!contains(0x10F0, 32, &ranges));
}

#[test]
fn span_across_adjacent_ranges_is_outside() {
    let ranges = [(0x1000usize, 0x1100usize), (0x1100usize, 0x1200usize)];
    assert!(contains(0x10F0, 16, &ranges));
    assert!(contains(0x1100, 16, &ranges));
    assert!(!contains(0x10F0, 32, &ranges));
}

#[test]
fn empty_whitelist_rejects_nonzero_len() {
    assert!(!contains(0x1000, 16, &[]));
    assert!(contains(0x1000, 0, &[]));
}

#[test]
fn read_list_rejects_an_unlisted_text_span() {
    let read = [
        (0x2000usize, 0x3000usize),
        (0x3000usize, 0x4000usize),
        (0x5000usize, 0x6000usize),
        (0x7000usize, 0x8000usize),
    ];
    assert!(!contains(0x1100, 16, &read));
    assert!(contains(0x2100, 16, &read));
}

#[test]
fn write_list_rejects_a_read_only_span() {
    let write = [
        (0x3000usize, 0x4000usize),
        (0x5000usize, 0x6000usize),
        (0x7000usize, 0x8000usize),
    ];
    assert!(!contains(0x2100, 16, &write));
    assert!(contains(0x3100, 16, &write));
}

#[test]
fn heap_interval_accepts_a_stack_like_span() {
    let ranges = [(0x5000usize, 0x6000usize)];
    assert!(contains(0x5100, 16, &ranges));
    assert!(!contains(0x4FF0, 32, &ranges));
}
