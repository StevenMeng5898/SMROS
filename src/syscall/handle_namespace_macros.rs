// M3-3 and M3-4 move these macros into the shared file one at a time.
// Delete this file when that move is finished.

macro_rules! smros_hns_free_slots_body {
    ($wrap:ident, $slots:expr, $limit:expr, $i:ident, $holes:ident, [$($inv:tt)*]) => {{
        let mut $holes: usize = 0;
        let mut $i: usize = 0;
        while $i < $slots.len() {
            $($inv)*
            if $slots[$i].value.is_none() && !$slots[$i].retired {
                $holes = $holes + 1;
            }
            $i = $i + 1;
        }
        let slot_len = $slots.len();
        let unallocated = if $limit > slot_len { $limit - slot_len } else { 0 };
        $holes + unallocated
    }};
}

macro_rules! smros_hns_find_free_body {
    ($wrap:ident, $slots:expr, $i:ident, $found:ident, [$($inv:tt)*]) => {{
        let mut $found: Option<usize> = None;
        let mut $i: usize = 0;
        while $i < $slots.len() {
            $($inv)*
            if $found.is_none() && $slots[$i].value.is_none() && !$slots[$i].retired {
                $found = Some($i);
            }
            $i = $i + 1;
        }
        $found
    }};
}

macro_rules! smros_hns_lookup_body {
    ($wrap:ident, $slots:expr, $handle:expr) => {{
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
        $wrap!(answer)
    }};
}

macro_rules! smros_hns_close_body {
    ($wrap:ident, $slots:expr, $handle:expr) => {{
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
        $wrap!(result)
    }};
}

macro_rules! smros_hns_insert_body {
    ($wrap:ident, $slots:expr, $limit:expr, $value:expr, $i:ident, $found:ident, [$($inv:tt)*]) => {{
        let found = smros_hns_find_free_body!($wrap, $slots, $i, $found, [$($inv)*]);
        let result: Result<u32, HandleNamespaceError>;
        if found.is_some() {
            let index = found.unwrap();
            let generation = $slots[index].generation;
            let encoded = smros_handle_encode_body!(
                index, generation, 1024usize, 0x000f_ffffu32, 0x4000_0000u32, 10
            );
            if encoded.is_none() {
                result = Err(HandleNamespaceError::Invalid);
            } else {
                $slots[index] = HandleSlot {
                    generation,
                    retired: false,
                    value: Some($value),
                };
                result = Ok(encoded.unwrap());
            }
        } else if $slots.len() >= $limit {
            result = Err(HandleNamespaceError::Full);
        } else if $slots.try_reserve(1).is_err() {
            result = Err(HandleNamespaceError::Full);
        } else {
            let index = $slots.len();
            let encoded = smros_handle_encode_body!(
                index, 1u32, 1024usize, 0x000f_ffffu32, 0x4000_0000u32, 10
            );
            if encoded.is_none() {
                result = Err(HandleNamespaceError::Invalid);
            } else {
                $slots.push(HandleSlot {
                    generation: 1,
                    retired: false,
                    value: Some($value),
                });
                result = Ok(encoded.unwrap());
            }
        }
        result
    }};
}

macro_rules! smros_hns_transfer_check_body {
    ($wrap:ident, $src_slots:expr, $dst_slots:expr, $dst_limit:expr, $handles:expr, $k:ident, $j:ident, [$($inv_resolve:tt)*], [$($inv_distinct:tt)*]) => {{
        let count = $handles.len();
        let mut moved = Vec::new();
        let mut out = Vec::new();
        let result: Result<(Vec<_>, Vec<u32>), HandleNamespaceError>;
        if count == 0 {
            result = Ok((moved, out));
        } else if moved.try_reserve_exact(count).is_err() || out.try_reserve_exact(count).is_err() {
            result = Err(HandleNamespaceError::Full);
        } else {
            let mut failed = false;
            let mut $k: usize = 0;
            while $k < count {
                $($inv_resolve)*
                let decoded = smros_handle_decode_body!(
                    $handles[$k], 0x4000_0000u32, 0xC000_0000u32, 0x3ffu32, 10, 1024usize
                );
                if decoded.is_none() {
                    failed = true;
                } else {
                    let pair = decoded.unwrap();
                    let index = pair.0;
                    let generation = pair.1;
                    if index >= $src_slots.len() {
                        failed = true;
                    } else {
                        let retired = $src_slots[index].retired;
                        let slot_generation = $src_slots[index].generation;
                        let occupied = $src_slots[index].value.is_some();
                        let matches =
                            smros_handle_generation_matches_body!(slot_generation, generation);
                        if retired || !matches || !occupied {
                            failed = true;
                        } else {
                            moved.push($src_slots[index].value.unwrap());
                        }
                    }
                }
                $k = $k + 1;
            }
            let mut $j: usize = 0;
            while $j < count {
                $($inv_distinct)*
                let mut $k: usize = $j + 1;
                while $k < count {
                    if $handles[$j] == $handles[$k] {
                        failed = true;
                    }
                    $k = $k + 1;
                }
                $j = $j + 1;
            }
            let mut holes: usize = 0;
            let mut hole_index: usize = 0;
            while hole_index < $dst_slots.len() {
                if $dst_slots[hole_index].value.is_none() && !$dst_slots[hole_index].retired {
                    holes = holes + 1;
                }
                hole_index = hole_index + 1;
            }
            let dst_len = $dst_slots.len();
            let unallocated = if $dst_limit > dst_len { $dst_limit - dst_len } else { 0 };
            let free = holes + unallocated;
            let need_new = if holes >= count { 0 } else { count - holes };
            if failed {
                result = Err(HandleNamespaceError::Missing);
            } else if free < count {
                result = Err(HandleNamespaceError::Full);
            } else if need_new > 0 && $dst_slots.try_reserve(need_new).is_err() {
                result = Err(HandleNamespaceError::Full);
            } else {
                result = Ok((moved, out));
            }
        }
        result
    }};
}

macro_rules! smros_hns_transfer_within_check_body {
    ($wrap:ident, $slots:expr, $limit:expr, $handles:expr, $k:ident, $j:ident, [$($inv_resolve:tt)*], [$($inv_distinct:tt)*]) => {{
        smros_hns_transfer_check_body!(
            $wrap, $slots, $slots, $limit, $handles, $k, $j, [$($inv_resolve)*], [$($inv_distinct)*]
        )
    }};
}

macro_rules! smros_hns_transfer_commit_body {
    ($wrap:ident, $src_slots:expr, $dst_slots:expr, $moved:expr, $handles:expr, $out:expr, $k:ident, [$($inv_insert:tt)*], [$($inv_close:tt)*]) => {{
        let mut out = $out;
        let moved = $moved;
        let saved_len = $dst_slots.len();
        let mut undo_index: Vec<usize> = Vec::new();
        let mut undo_generation: Vec<u32> = Vec::new();
        let mut undo_retired: Vec<bool> = Vec::new();
        let mut failed = false;
        let mut $k: usize = 0;
        while $k < moved.len() {
            $($inv_insert)*
            if failed {
                $k = $k + 1;
                continue;
            }
            let mut scan: usize = 0;
            let mut found: Option<usize> = None;
            while scan < $dst_slots.len() {
                if found.is_none() && $dst_slots[scan].value.is_none() && !$dst_slots[scan].retired {
                    found = Some(scan);
                }
                scan = scan + 1;
            }
            let index = if found.is_some() {
                found.unwrap()
            } else {
                let index = $dst_slots.len();
                $dst_slots.push(HandleSlot {
                    generation: 1,
                    retired: false,
                    value: None,
                });
                index
            };
            if index < saved_len {
                undo_index.push(index);
                undo_generation.push($dst_slots[index].generation);
                undo_retired.push($dst_slots[index].retired);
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
            if encoded.is_none() {
                failed = true;
            } else {
                $dst_slots[index] = HandleSlot {
                    generation,
                    retired: false,
                    value: Some(moved[$k]),
                };
                out.push(encoded.unwrap());
            }
            $k = $k + 1;
        }
        if failed {
            let mut undo = undo_index.len();
            while undo > 0 {
                undo = undo - 1;
                let index = undo_index[undo];
                $dst_slots[index] = HandleSlot {
                    generation: undo_generation[undo],
                    retired: undo_retired[undo],
                    value: None,
                };
            }
            $dst_slots.truncate(saved_len);
            Err(HandleNamespaceError::Invalid)
        } else {
            $k = 0;
            while $k < $handles.len() {
                $($inv_close)*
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
            Ok(out)
        }
    }};
}

macro_rules! smros_hns_transfer_within_commit_body {
    ($wrap:ident, $slots:expr, $moved:expr, $handles:expr, $out:expr, $k:ident, [$($inv_insert:tt)*], [$($inv_close:tt)*]) => {{
        smros_hns_transfer_commit_body!(
            $wrap, $slots, $slots, $moved, $handles, $out, $k, [$($inv_insert)*], [$($inv_close)*]
        )
    }};
}
