// HB8-004 negative-control stub (commit A).
// Always returns true so host contracts fail until the real predicate lands.
// No alloc, no unsafe.

#[allow(unused_macros)]
macro_rules! smros_kernel_resident_range_contains_body {
    ($address:expr, $len:expr, $ranges:expr) => {{
        let _ = ($address, $len, $ranges);
        true
    }};
}

pub(crate) fn kernel_resident_range_contains(
    address: usize,
    len: usize,
    ranges: &[(usize, usize)],
) -> bool {
    smros_kernel_resident_range_contains_body!(address, len, ranges)
}
