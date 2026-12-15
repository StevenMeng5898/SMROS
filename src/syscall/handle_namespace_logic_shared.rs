// Per-process handle slots.
//
// A user-visible handle is either an encoded slot (index + generation) or the
// object id of a kernel object adopted into the same table (channels, Linux
// description handles). Closing a slot bumps its generation, so a reused slot
// rejects the previous encoded value. The kernel table used by EL1 is separate
// and is not represented here.

pub const PROCESS_HANDLE_SLOTS: usize = 1024;
pub const PROCESS_HANDLE_INDEX_BITS: u32 = 10;
pub const PROCESS_HANDLE_PREFIX: u32 = 0x4000_0000;
pub const PROCESS_HANDLE_PREFIX_MASK: u32 = 0xC000_0000;
pub const PROCESS_HANDLE_INDEX_MASK: u32 = (1 << PROCESS_HANDLE_INDEX_BITS) - 1;
pub const PROCESS_HANDLE_GENERATION_MAX: u32 = (1 << (30 - PROCESS_HANDLE_INDEX_BITS)) - 1;

macro_rules! smros_handle_generation_matches_body {
    ($slot_generation:expr, $handle_generation:expr) => {{
        $slot_generation == $handle_generation
    }};
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleNamespaceError {
    Missing,
    WrongType,
    AccessDenied,
    Full,
    Invalid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandleSlot<T> {
    pub generation: u32,
    /// Set when the generation reaches `PROCESS_HANDLE_GENERATION_MAX`.
    /// A retired slot is never handed out again.
    pub retired: bool,
    pub value: Option<T>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandleNamespace<T> {
    slots: Vec<HandleSlot<T>>,
    limit: usize,
}

macro_rules! smros_handle_encode_body {
    ($index:expr, $generation:expr, $slots:expr, $gen_max:expr, $prefix:expr, $index_bits:expr) => {{
        if $index >= $slots || $generation == 0 || $generation > $gen_max {
            None
        } else {
            Some($prefix | ($generation << $index_bits) | ($index as u32))
        }
    }};
}

macro_rules! smros_handle_decode_body {
    ($value:expr, $prefix:expr, $prefix_mask:expr, $index_mask:expr, $index_bits:expr, $slots:expr) => {{
        if $value & $prefix_mask != $prefix {
            None
        } else {
            let index = ($value & $index_mask) as usize;
            let generation = ($value & !$prefix_mask) >> $index_bits;
            if index >= $slots || generation == 0 {
                None
            } else {
                Some((index, generation))
            }
        }
    }};
}

/// `0` allowed, `1` missing, `2` wrong type, `3` access denied.
macro_rules! smros_handle_authorize_body {
    ($found:expr, $actual_type:expr, $expected_type:expr, $rights:expr, $required_rights:expr) => {{
        if !$found {
            1u8
        } else if $actual_type != $expected_type {
            2u8
        } else if ($rights & $required_rights) != $required_rights {
            3u8
        } else {
            0u8
        }
    }};
}

macro_rules! smros_handle_next_generation_body {
    ($generation:expr, $gen_max:expr) => {{
        if $generation >= $gen_max {
            None
        } else {
            Some($generation + 1)
        }
    }};
}

macro_rules! smros_handle_fd_slot_available_body {
    ($open_fds:expr, $limit:expr, $replacing:expr) => {{
        $replacing || $open_fds < $limit
    }};
}

// Loop invariants are supplied by the caller (`[]` in the kernel). The whole
// body is wrapped so a Verus harness can pass `verus_exec_expr` without
// changing the value the kernel observes through `smros_plain_expr`.
macro_rules! smros_hns_free_slots_body {
    ($wrap:ident, $slots:expr, $limit:expr, $i:ident, $holes:ident, [$($inv:tt)*]) => {
        $wrap!({
            let mut $holes: usize = 0;
            let mut $i: usize = 0;
            while $i < $slots.len()
                $($inv)*
            {
                if $slots[$i].value.is_none() && !$slots[$i].retired {
                    $holes = $holes + 1;
                }
                $i = $i + 1;
            }
            let slot_len = $slots.len();
            let unallocated = if $limit > slot_len { $limit - slot_len } else { 0 };
            $holes + unallocated
        })
    };
}

macro_rules! smros_hns_find_free_body {
    ($wrap:ident, $slots:expr, $i:ident, $found:ident, [$($inv:tt)*]) => {
        $wrap!({
            let mut $found: Option<usize> = None;
            let mut $i: usize = 0;
            while $i < $slots.len()
                $($inv)*
            {
                if $found.is_none() && $slots[$i].value.is_none() && !$slots[$i].retired {
                    $found = Some($i);
                }
                $i = $i + 1;
            }
            $found
        })
    };
}

macro_rules! smros_hns_lookup_body {
    ($wrap:ident, $slots:expr, $handle:expr) => {
        $wrap!({
            let decoded = smros_handle_decode_body!(
                $handle, 0x4000_0000u32, 0xC000_0000u32, 0x3ffu32, 10, 1024usize
            );
            let answer = if decoded.is_none() {
                None
            } else {
                let pair = decoded.unwrap();
                let index = pair.0;
                let generation = pair.1;
                if index >= $slots.len() {
                    None
                } else if $slots[index].retired
                    || !smros_handle_generation_matches_body!($slots[index].generation, generation)
                    || $slots[index].value.is_none()
                {
                    None
                } else {
                    $slots[index].value.as_ref()
                }
            };
            answer
        })
    };
}

macro_rules! smros_hns_close_body {
    ($wrap:ident, $slots:expr, $handle:expr) => {
        $wrap!({
            let decoded = smros_handle_decode_body!(
                $handle, 0x4000_0000u32, 0xC000_0000u32, 0x3ffu32, 10, 1024usize
            );
            let mut result: Result<_, HandleNamespaceError> = Err(HandleNamespaceError::Missing);
            if decoded.is_some() {
                let pair = decoded.unwrap();
                let index = pair.0;
                let generation = pair.1;
                if index < $slots.len() {
                    let slot_generation = $slots[index].generation;
                    let matches = smros_handle_generation_matches_body!(slot_generation, generation);
                    let occupied = $slots[index].value.is_some();
                    if !$slots[index].retired && matches && occupied {
                        let old = $slots[index].value.unwrap();
                        let next = smros_handle_next_generation_body!(slot_generation, 0x000f_ffffu32);
                        if next.is_some() {
                            $slots[index] = HandleSlot {
                                generation: next.unwrap(),
                                retired: false,
                                value: None,
                            };
                        } else {
                            $slots[index] = HandleSlot {
                                generation: slot_generation,
                                retired: true,
                                value: None,
                            };
                        }
                        result = Ok(old);
                    }
                }
            }
            result
        })
    };
}

macro_rules! smros_hns_insert_body {
    ($wrap:ident, $slots:expr, $limit:expr, $value:expr, $i:ident, $found:ident, [$($inv:tt)*]) => {
        smros_hns_insert_body!(
            $wrap, $slots, $limit, $value, $i, $found, idx, gen, enc, [$($inv)*], []
        )
    };
    ($wrap:ident, $slots:expr, $limit:expr, $value:expr, $i:ident, $found:ident, $idx:ident, $gen:ident, $enc:ident, [$($inv:tt)*], [$($ok_proof:tt)*]) => {
        $wrap!({
            let found = smros_hns_find_free_body!($wrap, $slots, $i, $found, [$($inv)*]);
            let result: Result<u32, HandleNamespaceError>;
            if found.is_some() {
                let $idx = found.unwrap();
                let $gen = $slots[$idx].generation;
                let $enc = smros_handle_encode_body!(
                    $idx, $gen, 1024usize, 0x000f_ffffu32, 0x4000_0000u32, 10
                );
                if $enc.is_none() {
                    result = Err(HandleNamespaceError::Invalid);
                } else {
                    $slots[$idx] = HandleSlot {
                        generation: $gen,
                        retired: false,
                        value: Some($value),
                    };
                    $($ok_proof)*
                    result = Ok($enc.unwrap());
                }
            } else if $slots.len() >= $limit {
                result = Err(HandleNamespaceError::Full);
            } else if $slots.try_reserve(1).is_err() {
                result = Err(HandleNamespaceError::Full);
            } else {
                let $idx = $slots.len();
                let $gen: u32 = 1;
                let $enc = smros_handle_encode_body!(
                    $idx, $gen, 1024usize, 0x000f_ffffu32, 0x4000_0000u32, 10
                );
                if $enc.is_none() {
                    result = Err(HandleNamespaceError::Invalid);
                } else {
                    $slots.push(HandleSlot {
                        generation: $gen,
                        retired: false,
                        value: Some($value),
                    });
                    $($ok_proof)*
                    result = Ok($enc.unwrap());
                }
            }
            result
        })
    };
}

macro_rules! smros_hns_transfer_check_body {
    ($wrap:ident, $src_slots:expr, $dst_slots:expr, $dst_limit:expr, $handles:expr, $k:ident, $j:ident, [$($inv_resolve:tt)*], [$($inv_distinct:tt)*]) => {
        smros_hns_transfer_check_body!(
            $wrap, $src_slots, $dst_slots, $dst_limit, $handles, $k, $j, holes, hole_index, acc, failed,
            [$($inv_resolve)*], [$($inv_distinct)*], [], [], [], []
        )
    };
    ($wrap:ident, $src_slots:expr, $dst_slots:expr, $dst_limit:expr, $handles:expr, $k:ident, $j:ident, $holes:ident, $hi:ident, $acc:ident, $failed:ident, [$($inv_resolve:tt)*], [$($inv_distinct:tt)*], [$($inv_inner:tt)*], [$($inv_holes:tt)*], [$($tail:tt)*], [$($after:tt)*]) => {
        $wrap!({
            let count = $handles.len();
            let mut $acc = Vec::new();
            let mut out = Vec::new();
            let result: Result<(Vec<_>, Vec<u32>), HandleNamespaceError>;
            if count == 0 {
                result = Ok(($acc, out));
            } else if $acc.try_reserve(count).is_err() || out.try_reserve(count).is_err() {
                result = Err(HandleNamespaceError::Full);
            } else {
                let mut $failed = false;
                let mut $k: usize = 0;
                while $k < $handles.len()
                    $($inv_resolve)*
                {
                    let decoded = smros_handle_decode_body!(
                        $handles[$k], 0x4000_0000u32, 0xC000_0000u32, 0x3ffu32, 10, 1024usize
                    );
                    if decoded.is_none() {
                        $failed = true;
                    } else {
                        let pair = decoded.unwrap();
                        let index = pair.0;
                        let generation = pair.1;
                        if index >= $src_slots.len() {
                            $failed = true;
                        } else {
                            let retired = $src_slots[index].retired;
                            let slot_generation = $src_slots[index].generation;
                            let occupied = $src_slots[index].value.is_some();
                            let matches =
                                smros_handle_generation_matches_body!(slot_generation, generation);
                            if retired || !matches || !occupied {
                                $failed = true;
                            } else {
                                $acc.push($src_slots[index].value.unwrap());
                            }
                        }
                    }
                    $k = $k + 1;
                }
                let mut $j: usize = 0;
                while $j < $handles.len()
                    $($inv_distinct)*
                {
                    let mut $k: usize = $j + 1;
                    while $k < $handles.len()
                        $($inv_inner)*
                    {
                        if $handles[$j] == $handles[$k] {
                            $failed = true;
                        }
                        $k = $k + 1;
                    }
                    $j = $j + 1;
                }
                let mut $holes: usize = 0;
                let mut $hi: usize = 0;
                while $hi < $dst_slots.len()
                    $($inv_holes)*
                {
                    if $dst_slots[$hi].value.is_none() && !$dst_slots[$hi].retired {
                        $holes = $holes + 1;
                    }
                    $hi = $hi + 1;
                }
                let dst_len = $dst_slots.len();
                let unallocated = if $dst_limit > dst_len { $dst_limit - dst_len } else { 0 };
                let free = $holes + unallocated;
                let need_new = if $holes >= count { 0 } else { count - $holes };
                $($tail)*
                if $failed {
                    result = Err(HandleNamespaceError::Missing);
                } else if free < count {
                    result = Err(HandleNamespaceError::Full);
                } else if need_new > 0 && $dst_slots.try_reserve(need_new).is_err() {
                    result = Err(HandleNamespaceError::Full);
                } else {
                    result = Ok(($acc, out));
                }
                $($after)*
            }
            result
        })
    };
}

macro_rules! smros_hns_transfer_within_check_body {
    ($wrap:ident, $slots:expr, $limit:expr, $handles:expr, $k:ident, $j:ident, [$($inv_resolve:tt)*], [$($inv_distinct:tt)*]) => {
        smros_hns_transfer_check_body!(
            $wrap, $slots, $slots, $limit, $handles, $k, $j, [$($inv_resolve)*], [$($inv_distinct)*]
        )
    };
    ($wrap:ident, $slots:expr, $limit:expr, $handles:expr, $k:ident, $j:ident, $holes:ident, $hi:ident, $acc:ident, $failed:ident, [$($inv_resolve:tt)*], [$($inv_distinct:tt)*], [$($inv_inner:tt)*], [$($inv_holes:tt)*]) => {
        smros_hns_transfer_check_body!(
            $wrap, $slots, $slots, $limit, $handles, $k, $j, $holes, $hi, $acc, $failed,
            [$($inv_resolve)*], [$($inv_distinct)*], [$($inv_inner)*], [$($inv_holes)*], [], []
        )
    };
}

macro_rules! smros_hns_transfer_commit_body {
    ($wrap:ident, $src_slots:expr, $dst_slots:expr, $moved:expr, $handles:expr, $out:expr, $k:ident, [$($inv_insert:tt)*], [$($inv_close:tt)*]) => {
        smros_hns_transfer_commit_body!(
            $wrap, $src_slots, $dst_slots, $moved, $handles, $out, $k, scan, pick, vals, out_slot, failed,
            undo, undo_index, undo_generation, undo_retired, saved_len,
            [$($inv_insert)*], [$($inv_close)*], [], [], [], [], [], []
        )
    };
    ($wrap:ident, $src_slots:expr, $dst_slots:expr, $moved:expr, $handles:expr, $out:expr, $k:ident, $scan:ident, $pick:ident, $vals:ident, $out_id:ident, $failed:ident, $undo:ident, $undo_index:ident, $undo_generation:ident, $undo_retired:ident, $saved_len:ident, [$($inv_insert:tt)*], [$($inv_close:tt)*], [$($inv_scan:tt)*], [$($before_place:tt)*], [$($ok_proof:tt)*], [$($prove_enc:tt)*], [$($undo_inv:tt)*], [$($pop_inv:tt)*]) => {
        $wrap!({
            let $out_id = $out;
            let $vals = $moved;
            let result = if $vals.len() == 0 {
                Ok($out_id)
            } else {
            let $saved_len = $dst_slots.len();
            let mut $undo_index = Vec::new();
            let mut $undo_generation = Vec::new();
            let mut $undo_retired = Vec::new();
            let mut $out_id = $out_id;
            let mut $failed = false;
            let mut $k: usize = 0;
            while $k < $vals.len()
                $($inv_insert)*
            {
                if $failed {
                    $k = $k + 1;
                    continue;
                }
                let mut $scan: usize = 0;
                let mut $pick: Option<usize> = None;
                while $scan < $dst_slots.len()
                    $($inv_scan)*
                {
                    if $pick.is_none() && $dst_slots[$scan].value.is_none() && !$dst_slots[$scan].retired {
                        $pick = Some($scan);
                    }
                    $scan = $scan + 1;
                }
                $($before_place)*
                let index = if $pick.is_some() {
                    $pick.unwrap()
                } else {
                    $dst_slots.push(HandleSlot {
                        generation: 1,
                        retired: false,
                        value: None,
                    });
                    $dst_slots.len() - 1
                };
                if index < $saved_len {
                    $undo_index.push(index);
                    $undo_generation.push($dst_slots[index].generation);
                    $undo_retired.push($dst_slots[index].retired);
                }
                let generation = $dst_slots[index].generation;
                let encoded = smros_handle_encode_body!(
                    index, generation, 1024usize, 0x000f_ffffu32, 0x4000_0000u32, 10
                );
                #[cfg(test)]
                let encoded = if HNS_COMMIT_ENCODE_FAULTS.load(core::sync::atomic::Ordering::Relaxed) > 0 {
                    HNS_COMMIT_ENCODE_FAULTS.fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
                    None
                } else {
                    encoded
                };
                $($prove_enc)*
                if encoded.is_none() {
                    $failed = true;
                } else {
                    $dst_slots[index] = HandleSlot {
                        generation,
                        retired: false,
                        value: Some($vals[$k]),
                    };
                    $out_id.push(encoded.unwrap());
                }
                $($ok_proof)*
                $k = $k + 1;
            }
            if $failed {
                let mut $undo = $undo_index.len();
                while $undo > 0
                    $($undo_inv)*
                {
                    $undo = $undo - 1;
                    let index = $undo_index[$undo];
                    if index < $dst_slots.len() {
                        $dst_slots[index] = HandleSlot {
                            generation: $undo_generation[$undo],
                            retired: $undo_retired[$undo],
                            value: None,
                        };
                    }
                }
                while $dst_slots.len() > $saved_len
                    $($pop_inv)*
                {
                    let _ = $dst_slots.pop();
                }
                Err(HandleNamespaceError::Invalid)
            } else {
            $k = 0;
            while $k < $handles.len()
                $($inv_close)*
            {
                let decoded = smros_handle_decode_body!(
                    $handles[$k], 0x4000_0000u32, 0xC000_0000u32, 0x3ffu32, 10, 1024usize
                );
                if decoded.is_some() {
                    let pair = decoded.unwrap();
                    let index = pair.0;
                    if index < $src_slots.len() {
                        let generation = $src_slots[index].generation;
                        let next = smros_handle_next_generation_body!(generation, 0x000f_ffffu32);
                        if next.is_some() {
                            $src_slots[index] = HandleSlot {
                                generation: next.unwrap(),
                                retired: false,
                                value: None,
                            };
                        } else {
                            $src_slots[index] = HandleSlot {
                                generation,
                                retired: true,
                                value: None,
                            };
                        }
                    }
                }
                $k = $k + 1;
            }
            Ok($out_id)
            }
            };
            result
        })
    };
}

macro_rules! smros_hns_transfer_within_commit_body {
    ($wrap:ident, $slots:expr, $moved:expr, $handles:expr, $out:expr, $k:ident, [$($inv_insert:tt)*], [$($inv_close:tt)*]) => {
        smros_hns_transfer_commit_body!(
            $wrap, $slots, $slots, $moved, $handles, $out, $k, [$($inv_insert)*], [$($inv_close)*]
        )
    };
    ($wrap:ident, $slots:expr, $moved:expr, $handles:expr, $out:expr, $k:ident, $scan:ident, $pick:ident, $vals:ident, $out_id:ident, $failed:ident, $undo:ident, $undo_index:ident, $undo_generation:ident, $undo_retired:ident, $saved_len:ident, [$($inv_insert:tt)*], [$($inv_close:tt)*], [$($inv_scan:tt)*], [$($before_place:tt)*], [$($ok_proof:tt)*], [$($prove_enc:tt)*], [$($undo_inv:tt)*], [$($pop_inv:tt)*]) => {
        smros_hns_transfer_commit_body!(
            $wrap, $slots, $slots, $moved, $handles, $out, $k, $scan, $pick, $vals, $out_id, $failed,
            $undo, $undo_index, $undo_generation, $undo_retired, $saved_len,
            [$($inv_insert)*], [$($inv_close)*], [$($inv_scan)*], [$($before_place)*], [$($ok_proof)*], [$($prove_enc)*], [$($undo_inv)*], [$($pop_inv)*]
        )
    };
}
