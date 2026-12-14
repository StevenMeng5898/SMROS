// Capability shadow model shared by the kernel and the Verus harness.
//
// The operation bodies are macros so the code Verus checks is the code the
// kernel expands. No proof or ghost syntax lives here: loop invariants and
// decreases clauses are spliced in by the harness, and the kernel passes an
// empty splice. Index assignment is illegal on a Verus `&mut Vec`; the write
// helper uses `Vec::set` under `verus_exec_expr` and ordinary assignment
// under `smros_plain_expr`.

macro_rules! smros_cap_model_write {
    (verus_exec_expr, $vec:expr, $idx:expr, $val:expr) => {{
        let _prev = $vec.set($idx, $val);
    }};
    (smros_plain_expr, $vec:expr, $idx:expr, $val:expr) => {{
        $vec[$idx] = $val;
    }};
}

macro_rules! smros_cap_model_absent {
    ($gen:expr) => {
        CapModelNode {
            present: false,
            gen: $gen,
            state: 0u8,
            koid: 0,
            object: 0,
            otype: 0,
            rights: 0,
            owner: 0,
            parent: 0xFFFF_FFFFu32,
            depth: 0,
            children: 0,
            slot_refs: 0,
        }
    };
}

macro_rules! smros_cap_model_retired {
    ($node:expr) => {{
        if $node.gen >= 0xFFFF_FFFEu32 {
            smros_cap_model_absent!(0u32)
        } else {
            smros_cap_model_absent!($node.gen + 1)
        }
    }};
}

// ---------------------------------------------------------------- mint
macro_rules! smros_cap_model_mint_body {
    ($wrap:ident, $nodes:expr, $slots:expr, $limit:expr, $pid:expr, $handle:expr,
     $koid:expr, $object:expr, $otype:expr, $rights:expr) => {
        $wrap!({
            if $nodes.len() >= $limit || $nodes.len() >= 0xFFFF_FFFEusize {
                false
            } else if $nodes.try_reserve(1).is_err() || $slots.try_reserve(1).is_err() {
                false
            } else {
                let index = $nodes.len() as u32;
                let node = CapModelNode {
                    present: true,
                    gen: 1,
                    state: 1u8,
                    koid: $koid,
                    object: $object,
                    otype: $otype,
                    rights: $rights,
                    owner: $pid,
                    parent: 0xFFFF_FFFFu32,
                    depth: 0,
                    children: 0,
                    slot_refs: 1,
                };
                $nodes.push(node);
                $slots.push(CapShadowSlot {
                    pid: $pid,
                    handle: $handle,
                    cap: ((index as u64) + 1) * 0x1_0000_0000u64 + 1u64,
                    koid: $koid,
                    object: $object,
                    otype: $otype,
                    rights: $rights,
                });
                true
            }
        })
    };
}

// ---------------------------------------------------------------- derive
macro_rules! smros_cap_model_derive_body {
    ($wrap:ident, $nodes:expr, $slots:expr, $limit:expr, $parent_slot:expr,
     $pid:expr, $handle:expr, $rights:expr) => {
        $wrap!({
            if $parent_slot >= $slots.len() {
                false
            } else {
                let pslot = $slots[$parent_slot];
                let ptag = pslot.cap / 0x1_0000_0000u64;
                let pgen = pslot.cap % 0x1_0000_0000u64;
                if pslot.cap == 0 || ptag == 0 || ptag > $nodes.len() as u64 {
                    false
                } else {
                    let p = (ptag - 1) as usize;
                    let parent = $nodes[p];
                    if !parent.present
                        || parent.gen as u64 != pgen
                        || parent.state != 1u8
                        || ($rights & !parent.rights) != 0
                        || parent.depth == u16::MAX
                        || parent.children == u32::MAX
                        || $nodes.len() >= $limit
                        || $nodes.len() >= 0xFFFF_FFFEusize
                        || $nodes.try_reserve(1).is_err()
                        || $slots.try_reserve(1).is_err()
                    {
                        false
                    } else {
                        let index = $nodes.len() as u32;
                        let node = CapModelNode {
                            present: true,
                            gen: 1,
                            state: 1u8,
                            koid: parent.koid,
                            object: parent.object,
                            otype: parent.otype,
                            rights: $rights,
                            owner: $pid,
                            parent: p as u32,
                            depth: parent.depth + 1,
                            children: 0,
                            slot_refs: 1,
                        };
                        $nodes.push(node);
                        let mut updated_parent = $nodes[p];
                        updated_parent.children = parent.children + 1;
                        smros_cap_model_write!($wrap, $nodes, p, updated_parent);
                        $slots.push(CapShadowSlot {
                            pid: $pid,
                            handle: $handle,
                            cap: ((index as u64) + 1) * 0x1_0000_0000u64 + 1u64,
                            koid: parent.koid,
                            object: parent.object,
                            otype: parent.otype,
                            rights: $rights,
                        });
                        true
                    }
                }
            }
        })
    };
}

// ---------------------------------------------------------------- close
// Removes slots[slot]. CAP_NONE only drops the slot. A live cap with more
// references decrements slot_refs. The last reference with children becomes
// a zombie. The last reference with no children frees the node, bumps or
// retires generation, decrements the parent, and cascades through zombie
// ancestors that no longer have references or children.
macro_rules! smros_cap_model_close_body {
    ($wrap:ident, $nodes:expr, $slots:expr, $slot:expr, $i:ident, [$($inv:tt)*], [$($proof:tt)*]) => {
        $wrap!({
            if $slot >= $slots.len() {
                false
            } else {
                let s = $slots[$slot];
                if s.cap == 0 {
                    let _removed = $slots.swap_remove($slot);
                    true
                } else {
                    let tag = s.cap / 0x1_0000_0000u64;
                    let gen = s.cap % 0x1_0000_0000u64;
                    if tag == 0 || tag > $nodes.len() as u64 {
                        false
                    } else {
                        let k = (tag - 1) as usize;
                        let node = $nodes[k];
                        if !node.present || node.gen as u64 != gen || node.slot_refs == 0 {
                            false
                        } else {
                            let _removed = $slots.swap_remove($slot);
                            if node.slot_refs > 1 {
                                let mut updated = node;
                                updated.slot_refs = node.slot_refs - 1;
                                smros_cap_model_write!($wrap, $nodes, k, updated);
                                true
                            } else if node.children > 0 {
                                let mut updated = node;
                                updated.slot_refs = 0;
                                if node.state == 1u8 {
                                    updated.state = 3u8;
                                }
                                smros_cap_model_write!($wrap, $nodes, k, updated);
                                true
                            } else {
                                let cleared = smros_cap_model_retired!(node);
                                smros_cap_model_write!($wrap, $nodes, k, cleared);
                                let mut up = node.parent;
                                if up != 0xFFFF_FFFFu32 {
                                    let mut parent_node = $nodes[up as usize];
                                    parent_node.children = parent_node.children - 1;
                                    smros_cap_model_write!($wrap, $nodes, up as usize, parent_node);
                                }
                                let mut $i: usize = 0;
                                let mut keep_going: bool = true;
                                while $i < $nodes.len() && up != 0xFFFF_FFFFu32
                                    $($inv)*
                                {
                                    $($proof)*
                                    $i = $i + 1;
                                    let ancestor = $nodes[up as usize];
                                    if ancestor.present
                                        && ancestor.state == 3u8
                                        && ancestor.slot_refs == 0
                                        && ancestor.children == 0
                                    {
                                        let cleared_ancestor = smros_cap_model_retired!(ancestor);
                                        smros_cap_model_write!($wrap, $nodes, up as usize, cleared_ancestor);
                                        let next = ancestor.parent;
                                        if next != 0xFFFF_FFFFu32 {
                                            let mut next_parent = $nodes[next as usize];
                                            next_parent.children = next_parent.children - 1;
                                            smros_cap_model_write!($wrap, $nodes, next as usize, next_parent);
                                        }
                                        up = next;
                                    } else {
                                        up = 0xFFFF_FFFFu32;
                                        keep_going = true;
                                    }
                                }
                                keep_going
                            }
                        }
                    }
                }
            }
        })
    };
}

// ---------------------------------------------------------------- transfer
// Moves one slot to dest and sets the arena owner in the same step.
// CAP_NONE moves without touching the arena. A live cap whose slot_refs is
// not 1 is rejected: this kernel never aliases one cap across slots, and a
// shared owner update would be ambiguous. Failure leaves both vectors unchanged.
macro_rules! smros_cap_model_transfer_body {
    ($wrap:ident, $nodes:expr, $slots:expr, $slot:expr, $src:expr, $dest:expr) => {
        $wrap!({
            if $slot >= $slots.len() {
                false
            } else {
                let s = $slots[$slot];
                if s.pid != $src {
                    false
                } else if s.cap == 0 {
                    let mut moved_none = $slots[$slot];
                    moved_none.pid = $dest;
                    smros_cap_model_write!($wrap, $slots, $slot, moved_none);
                    true
                } else {
                    let tag = s.cap / 0x1_0000_0000u64;
                    let gen = s.cap % 0x1_0000_0000u64;
                    if tag == 0 || tag > $nodes.len() as u64 {
                        false
                    } else {
                        let k = (tag - 1) as usize;
                        let node = $nodes[k];
                        if !node.present
                            || node.gen as u64 != gen
                            || node.state != 1u8
                            || node.slot_refs != 1
                        {
                            false
                        } else {
                            let mut updated_owner = node;
                            updated_owner.owner = $dest;
                            smros_cap_model_write!($wrap, $nodes, k, updated_owner);
                            let mut moved_slot = s;
                            moved_slot.pid = $dest;
                            smros_cap_model_write!($wrap, $slots, $slot, moved_slot);
                            true
                        }
                    }
                }
            }
        })
    };
}

// ---------------------------------------------------------------- fork
// Appends one CAP_NONE slot per parent slot, owned by the child. The arena
// is not an argument: fork does not derive. M4-3 shadow mode, not M4-4.
macro_rules! smros_cap_model_fork_body {
    ($wrap:ident, $slots:expr, $parent_pid:expr, $child_pid:expr, $i:ident, [$($inv:tt)*], $j:ident, [$($inv2:tt)*], $count:ident, $need:ident, [$($proof:tt)*]) => {
        $wrap!({
            let $count = $slots.len();
            let mut $need: usize = 0;
            let mut $i: usize = 0;
            while $i < $slots.len()
                $($inv)*
            {
                if $slots[$i].pid == $parent_pid {
                    $need = $need + 1;
                }
                $i = $i + 1;
            }
            if $slots.try_reserve($need).is_err() {
                false
            } else {
                let mut $j: usize = 0;
                while $j < $count
                    $($inv2)*
                {
                    let s = $slots[$j];
                    if s.pid == $parent_pid {
                        $slots.push(CapShadowSlot {
                            pid: $child_pid,
                            handle: s.handle,
                            cap: 0,
                            koid: s.koid,
                            object: s.object,
                            otype: s.otype,
                            rights: s.rights,
                        });
                    }
                    $j = $j + 1;
                    $($proof)*
                }
                true
            }
        })
    };
}

// ---------------------------------------------------------------- release
// Closes every slot of pid. Each step expands the close macro with the same
// wrapper. The harness splices decreases clauses for both loops and for the
// cascade inside close. Stops on the first close that fails. Returns how
// many slots were closed.
macro_rules! smros_cap_model_release_pid_body {
    ($wrap:ident, $nodes:expr, $slots:expr, $pid:expr, $g:ident, [$($inv:tt)*], [$($proof:tt)*], $j:ident, [$($find_inv:tt)*], [$($close_inv:tt)*]) => {
        $wrap!({
            let mut closed: usize = 0;
            let mut $g: usize = 0;
            let bound = $slots.len();
            while $g < bound
                $($inv)*
            {
                $($proof)*
                $g = $g + 1;
                let mut found: Option<usize> = None;
                let mut $j: usize = 0;
                while $j < $slots.len()
                    $($find_inv)*
                {
                    if found.is_none() && $slots[$j].pid == $pid {
                        found = Some($j);
                    }
                    $j = $j + 1;
                }
                match found {
                    Some(idx) => {
                        if smros_cap_model_close_body!(
                            $wrap, $nodes, $slots, idx, ci, [$($close_inv)*], []
                        ) {
                            closed = closed + 1;
                        } else {
                            break;
                        }
                    }
                    None => {
                        break;
                    }
                }
            }
            closed
        })
    };
}
