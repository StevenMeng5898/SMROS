// HB8-004: a kernel-thread buffer may be raw-copied only when the whole
// span sits inside one named [base, end) range. No alloc, no unsafe.
//
// len == 0 is allowed (nothing is copied). address == 0 with a nonzero
// length is rejected even if a range covers it. checked_add overflow is
// rejected. A span that crosses from one range into the next is rejected.

#[allow(unused_macros)]
macro_rules! smros_kernel_resident_range_contains_body {
    ($address:expr, $len:expr, $ranges:expr) => {{
        if $len == 0 {
            true
        } else if $address == 0 {
            false
        } else {
            match $address.checked_add($len) {
                Some(end) => {
                    let mut allowed = false;
                    let mut index = 0usize;
                    while index < $ranges.len() {
                        let (base, limit) = $ranges[index];
                        if $address >= base && end <= limit {
                            allowed = true;
                            break;
                        }
                        index += 1;
                    }
                    allowed
                }
                None => false,
            }
        }
    }};
}

pub(crate) fn kernel_resident_range_contains(
    address: usize,
    len: usize,
    ranges: &[(usize, usize)],
) -> bool {
    smros_kernel_resident_range_contains_body!(address, len, ranges)
}
