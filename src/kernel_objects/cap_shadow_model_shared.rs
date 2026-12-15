// Capability shadow model shared by the kernel and the Verus harness.
//
// The operation bodies are macros so the code Verus checks is the code the
// kernel expands on the real arena vectors. No proof or ghost syntax lives
// here: loop invariants and decreases clauses are spliced in by the harness,
// and the kernel passes an empty splice. Index assignment is illegal on a
// Verus `&mut Vec`; the write helper uses `Vec::set` under `verus_exec_expr`
// and ordinary assignment under `smros_plain_expr`.
//
// Allocation follows `alloc_index`: pop `free_head` and keep that slot's
// generation, otherwise append a generation-1 node. Freeing follows
// `free_node`: generation steps until `0xFFFF_FFFE`, then the slot retires
// and leaves the free list. Close cascades through zombie and revoked
// ancestors, matching `CapArena::cascade`.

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
            retired: false,
            state: 0u8,
            koid: 0,
            object: 0,
            otype: 0,
            rights: 0,
            owner: 0,
            parent: 0xFFFF_FFFFu32,
            first_child: 0xFFFF_FFFFu32,
            next_sibling: 0xFFFF_FFFFu32,
            prev_sibling: 0xFFFF_FFFFu32,
            children: 0,
            slot_refs: 0,
            depth: 0,
            next_free: 0xFFFF_FFFFu32,
        }
    };
}

// Generation exhausted: keep `gen`, do not link the slot.
macro_rules! smros_cap_model_retired {
    ($node:expr) => {{
        let mut cleared = smros_cap_model_absent!($node.gen);
        cleared.retired = true;
        cleared
    }};
}

// Overwrite `nodes[index]` with the post-free node and publish the free-list
// head. Returns true when the slot was pushed back on the free list.
macro_rules! smros_cap_model_clear_freed {
    ($wrap:ident, $nodes:expr, $index:expr, $free_head:expr) => {{
        let doomed = $nodes[$index];
        let stepped = smros_cap_gen_step_body!(doomed.gen, 0xFFFF_FFFEu32);
        match stepped {
            None => {
                let cleared = smros_cap_model_retired!(doomed);
                smros_cap_model_write!($wrap, $nodes, $index, cleared);
                false
            }
            Some(next_gen) => {
                let mut cleared = smros_cap_model_absent!(next_gen);
                cleared.next_free = *$free_head;
                smros_cap_model_write!($wrap, $nodes, $index, cleared);
                *$free_head = $index as u32;
                true
            }
        }
    }};
}

macro_rules! smros_cap_model_live {
    ($gen:expr, $koid:expr, $object:expr, $otype:expr, $rights:expr, $owner:expr, $parent:expr, $depth:expr) => {
        CapModelNode {
            present: true,
            gen: $gen,
            retired: false,
            state: 1u8,
            koid: $koid,
            object: $object,
            otype: $otype,
            rights: $rights,
            owner: $owner,
            parent: $parent,
            first_child: 0xFFFF_FFFFu32,
            next_sibling: 0xFFFF_FFFFu32,
            prev_sibling: 0xFFFF_FFFFu32,
            children: 0,
            slot_refs: 1,
            depth: $depth,
            next_free: 0xFFFF_FFFFu32,
        }
    };
}

// Pop a reusable slot or append one. On success `*$out_index` / `*$out_gen`
// name the slot. Failure writes nothing.
macro_rules! smros_cap_model_alloc {
    ($wrap:ident, $nodes:expr, $slots:expr, $free_head:expr, $limit:expr, $out_index:expr, $out_gen:expr) => {{
        if *$free_head != 0xFFFF_FFFFu32 {
            let index = *$free_head as usize;
            if index >= $nodes.len() {
                false
            } else {
                let free_node = $nodes[index];
                if free_node.present
                    || free_node.retired
                    || free_node.state != 0u8
                    || $slots.try_reserve(1).is_err()
                {
                    false
                } else {
                    *$free_head = free_node.next_free;
                    *$out_index = index as u32;
                    *$out_gen = free_node.gen;
                    true
                }
            }
        } else if $nodes.len() >= $limit
            || $nodes.len() >= 0xFFFF_FFFEusize
            || $nodes.try_reserve(1).is_err()
            || $slots.try_reserve(1).is_err()
        {
            false
        } else {
            let index = $nodes.len() as u32;
            $nodes.push(smros_cap_model_absent!(1u32));
            *$out_index = index;
            *$out_gen = 1u32;
            true
        }
    }};
}

// ---------------------------------------------------------------- mint
macro_rules! smros_cap_model_mint_body {
    ($wrap:ident, $nodes:expr, $slots:expr, $free_head:expr, $limit:expr, $pid:expr, $handle:expr,
     $koid:expr, $object:expr, $otype:expr, $rights:expr) => {
        $wrap!({
            let mut index: u32 = 0;
            let mut gen: u32 = 1;
            if smros_cap_model_alloc!(
                $wrap, $nodes, $slots, $free_head, $limit, &mut index, &mut gen
            ) {
                let node = smros_cap_model_live!(
                    gen, $koid, $object, $otype, $rights, $pid, 0xFFFF_FFFFu32, 0u16
                );
                smros_cap_model_write!($wrap, $nodes, index as usize, node);
                $slots.push(CapShadowSlot {
                    pid: $pid,
                    handle: $handle,
                    cap: ((index as u64) + 1) * 0x1_0000_0000u64 + (gen as u64),
                    koid: $koid,
                    object: $object,
                    otype: $otype,
                    rights: $rights,
                });
                true
            } else {
                false
            }
        })
    };
}

// ---------------------------------------------------------------- derive
macro_rules! smros_cap_model_derive_body {
    ($wrap:ident, $nodes:expr, $slots:expr, $free_head:expr, $limit:expr, $parent_slot:expr,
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
                    {
                        false
                    } else {
                        let mut index: u32 = 0;
                        let mut gen: u32 = 1;
                        if !smros_cap_model_alloc!(
                            $wrap, $nodes, $slots, $free_head, $limit, &mut index, &mut gen
                        ) {
                            false
                        } else {
                            let node = smros_cap_model_live!(
                                gen,
                                parent.koid,
                                parent.object,
                                parent.otype,
                                $rights,
                                $pid,
                                p as u32,
                                parent.depth + 1
                            );
                            smros_cap_model_write!($wrap, $nodes, index as usize, node);
                            let mut updated_parent = $nodes[p];
                            updated_parent.children = parent.children + 1;
                            smros_cap_model_write!($wrap, $nodes, p, updated_parent);
                            $slots.push(CapShadowSlot {
                                pid: $pid,
                                handle: $handle,
                                cap: ((index as u64) + 1) * 0x1_0000_0000u64 + (gen as u64),
                                koid: parent.koid,
                                object: parent.object,
                                otype: parent.otype,
                                rights: $rights,
                            });
                            true
                        }
                    }
                }
            }
        })
    };
}

// ---------------------------------------------------------------- close
// Mark live and zombie nodes in `subtree` revoked. `keep_root` skips `root`.
macro_rules! smros_cap_model_revoke_mark_body {
    ($wrap:ident, $nodes:expr, $subtree:expr, $root:expr, $keep_root:expr, $i:ident, $count:ident, [$($inv:tt)*], [$($pre:tt)*], [$($step:tt)*], [$($after:tt)*]) => {
        $wrap!({
        let mut $i: usize = 0;
        let mut $count: u32 = 0;
        while $i < $subtree.len()
            $($inv)*
        {
            $($pre)*
            let idx = $subtree[$i];
            if !($keep_root && idx == $root) && (idx as usize) < $nodes.len() {
                let state = $nodes[idx as usize].state;
                if state == 1u8 || state == 3u8 {
                    let mut updated = $nodes[idx as usize];
                    updated.state = 2u8;
                    smros_cap_model_write!($wrap, $nodes, idx as usize, updated);
                    if $count != u32::MAX {
                        $count = $count + 1;
                    }
                }
            }
            $i = $i + 1;
            $($step)*
        }
        $($after)*
        $count
        })
    };
}

// Free revoked nodes in `subtree` that have no refs and no children, then
// cascade with the same ancestor step close uses. An absent node is not a
// victim: freeing it again would push a slot that is already off the tree.
// Returns false on fuel exhaustion or a subtree index past `nodes`.
macro_rules! smros_cap_model_reclaim_body {
    ($wrap:ident, $nodes:expr, $free_head:expr, $subtree:expr, $fuel:expr, $steps:ident, $cursor:ident, $victim:ident, $progress:ident, $corrupt:ident, $idx:ident, $parent:ident, $up:ident, [$($inv:tt)*], [$($step_pre:tt)*], [$($inner_inv:tt)*], [$($inner_dec:tt)*], $node:ident, [$($scan:tt)*], [$($picked:tt)*], [$($none_proof:tt)*], [$($before_free:tt)*], $walk:ident, [$($walk_inv:tt)*], [$($walk_pre:tt)*], [$($walk_step:tt)*], [$($walk_done:tt)*], [$($freed:tt)*], [$($after:tt)*]) => {
        $wrap!({
        let mut $steps: usize = 0;
        let mut $corrupt = false;
        let mut $progress = true;
        while $progress && $steps < $fuel && !$corrupt
            $($inv)*
        {
            $steps = $steps + 1;
            $($step_pre)*
            let mut $victim: Option<u32> = None;
            let mut $cursor: usize = 0;
            while $cursor < $subtree.len() && $victim.is_none() && !$corrupt
                $($inner_inv)*
                $($inner_dec)*
            {
                if ($subtree[$cursor] as usize) >= $nodes.len() {
                    $cursor = $cursor + 1;
                    $corrupt = true;
                } else {
                    let $idx = $subtree[$cursor];
                    let $node = $nodes[$subtree[$cursor] as usize];
                    $($scan)*
                    $cursor = $cursor + 1;
                    if $node.present && $node.state == 2u8 && $node.slot_refs == 0 && $node.children == 0 {
                        $victim = Some($idx);
                    }
                    $($picked)*
                }
            }
            match $victim {
                None => {
                    $($none_proof)*
                    $progress = false;
                }
                Some($idx) => {
                    let $parent = $nodes[$idx as usize].parent;
                    $($before_free)*
                    if $parent != 0xFFFF_FFFFu32 && ($parent as usize) < $nodes.len() {
                        let mut parent_node = $nodes[$parent as usize];
                        if parent_node.children > 0 {
                            parent_node.children = parent_node.children - 1;
                            smros_cap_model_write!($wrap, $nodes, $parent as usize, parent_node);
                        }
                    }
                    let _pushed = smros_cap_model_clear_freed!($wrap, $nodes, $idx as usize, $free_head);
                    $($freed)*
                    let mut $up = $parent;
                    let mut $walk: usize = 0;
                    while $walk < $nodes.len() && $up != 0xFFFF_FFFFu32
                        $($walk_inv)*
                    {
                        $($walk_pre)*
                        $walk = $walk + 1;
                        smros_cap_model_cascade_body!($wrap, $nodes, $free_head, $up);
                        $($walk_step)*
                    }
                    $($walk_done)*
                }
            }
        }
        $($after)*
        !$corrupt && !$progress
        })
    };
}

// One ancestor step: free a revoked or zombie node that has no refs and no
// children, then move to its parent. Close and reclaim call this same step.
macro_rules! smros_cap_model_cascade_body {
    ($wrap:ident, $nodes:expr, $free_head:expr, $up:ident) => {
        if ($up as usize) >= $nodes.len() {
            $up = 0xFFFF_FFFFu32;
        } else {
            let ancestor = $nodes[$up as usize];
            if ancestor.present
                && (ancestor.state == 3u8 || ancestor.state == 2u8)
                && ancestor.slot_refs == 0
                && ancestor.children == 0
            {
                let next = ancestor.parent;
                if next != 0xFFFF_FFFFu32 && (next as usize) < $nodes.len() {
                    let mut next_parent = $nodes[next as usize];
                    if next_parent.children > 0 {
                        next_parent.children = next_parent.children - 1;
                        smros_cap_model_write!($wrap, $nodes, next as usize, next_parent);
                    }
                }
                let _pushed_ancestor = smros_cap_model_clear_freed!(
                    $wrap, $nodes, $up as usize, $free_head
                );
                $up = next;
            } else {
                $up = 0xFFFF_FFFFu32;
            }
        }
    };
}

// Removes slots[slot]. CAP_NONE only drops the slot. A cap with more
// references decrements slot_refs. The last reference with children becomes
// a zombie when the node was live; a revoked node stays revoked. The last
// reference with no children frees the node (generation step or retire) and
// cascades through zombie or revoked ancestors that no longer have
// references or children.
macro_rules! smros_cap_model_close_body {
    ($wrap:ident, $nodes:expr, $slots:expr, $free_head:expr, $slot:expr, $k:ident, $i:ident, $up:ident, [$($begin:tt)*], [$($inv:tt)*], [$($proof:tt)*], [$($step:tt)*], [$($free_proof:tt)*], [$($kept:tt)*], [$($exit:tt)*], [$($done:tt)*], [$($fail_len:tt)*], [$($fail_tag:tt)*], [$($fail_k:tt)*], [$($fail_node:tt)*]) => {
        $wrap!({
            $($begin)*
            if $slot >= $slots.len() {
                $($fail_len)*
                false
            } else {
                let s = $slots[$slot];
                if s.cap == 0 {
                    let _removed = $slots.swap_remove($slot);
                    $($done)*
                    true
                } else {
                    let tag = s.cap / 0x1_0000_0000u64;
                    let gen = s.cap % 0x1_0000_0000u64;
                    if tag == 0 || tag > $nodes.len() as u64 {
                        $($fail_tag)*
                        false
                    } else {
                        let $k = (tag - 1) as usize;
                        if $k >= $nodes.len() {
                            $($fail_k)*
                            false
                        } else {
                        let node = $nodes[$k];
                        if !node.present || node.gen as u64 != gen || node.slot_refs == 0 {
                            $($fail_node)*
                            false
                        } else {
                            let _removed = $slots.swap_remove($slot);
                            if node.slot_refs > 1 {
                                let mut updated = node;
                                updated.slot_refs = node.slot_refs - 1;
                                smros_cap_model_write!($wrap, $nodes, $k, updated);
                                $($kept)*
                                $($done)*
                                true
                            } else if node.children > 0 {
                                let mut updated = node;
                                updated.slot_refs = 0;
                                if node.state == 1u8 {
                                    updated.state = 3u8;
                                }
                                smros_cap_model_write!($wrap, $nodes, $k, updated);
                                $($kept)*
                                $($done)*
                                true
                            } else {
                                if node.parent != 0xFFFF_FFFFu32
                                    && (node.parent as usize) < $nodes.len()
                                {
                                    let mut parent_node = $nodes[node.parent as usize];
                                    if parent_node.children > 0 {
                                        parent_node.children = parent_node.children - 1;
                                        smros_cap_model_write!(
                                            $wrap, $nodes, node.parent as usize, parent_node
                                        );
                                    }
                                }
                                let _pushed = smros_cap_model_clear_freed!(
                                    $wrap, $nodes, $k, $free_head
                                );
                                $($free_proof)*
                                let mut $up = node.parent;
                                let mut $i: usize = 0;
                                while $i < $nodes.len() && $up != 0xFFFF_FFFFu32
                                    $($inv)*
                                {
                                    $($proof)*
                                    $i = $i + 1;
                                    smros_cap_model_cascade_body!($wrap, $nodes, $free_head, $up);
                                    $($step)*
                                }
                                $($exit)*
                                $($done)*
                                true
                            }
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
// A child that already owns a row is rejected before any append. That keeps
// (pid, handle) unique even when a child row would copy a parent handle.
macro_rules! smros_cap_model_fork_body {
    ($wrap:ident, $slots:expr, $parent_pid:expr, $child_pid:expr, $i:ident, [$($inv:tt)*], [$($ipre:tt)*], [$($iproof:tt)*], $j:ident, [$($inv2:tt)*], [$($jpre:tt)*], $s:ident, [$($jmid:tt)*], $count:ident, $need:ident, $child_seen:ident, [$($between:tt)*], [$($proof:tt)*], [$($after:tt)*]) => {
        $wrap!({
            let $count = $slots.len();
            let mut $need: usize = 0;
            let mut $child_seen: bool = false;
            let mut $i: usize = 0;
            while $i < $slots.len()
                $($inv)*
            {
                $($ipre)*
                if $slots[$i].pid == $child_pid {
                    $child_seen = true;
                }
                if $slots[$i].pid == $parent_pid {
                    $need = $need + 1;
                }
                $i = $i + 1;
                $($iproof)*
            }
            if $parent_pid == $child_pid || $child_seen || $slots.try_reserve($need).is_err() {
                false
            } else {
                $($between)*
                let mut $j: usize = 0;
                while $j < $count
                    $($inv2)*
                {
                    $($jpre)*
                    let $s = $slots[$j];
                    $($jmid)*
                    if $s.pid == $parent_pid {
                        $slots.push(CapShadowSlot {
                            pid: $child_pid,
                            handle: $s.handle,
                            cap: 0,
                            koid: $s.koid,
                            object: $s.object,
                            otype: $s.otype,
                            rights: $s.rights,
                        });
                    }
                    $j = $j + 1;
                    $($proof)*
                }
                $($after)*
                true
            }
        })
    };
}

// ---------------------------------------------------------------- release
// Closes every slot of pid. Each step expands the close macro with the same
// wrapper. The harness splices decreases clauses for both loops and for the
// cascade inside close. Stops on the first close that fails. Returns how
// many slots were closed. Callers pass the real cap in each slot; a vector
// of CAP_NONE is not a stand-in for those caps.
macro_rules! smros_cap_model_release_pid_body {
    ($wrap:ident, $nodes:expr, $slots:expr, $free_head:expr, $pid:expr, $g:ident, $bound:ident, $closed:ident, $found:ident, $stop:ident, [$($inv:tt)*], [$($proof:tt)*], $j:ident, [$($find_inv:tt)*], $ci:ident, $k:ident, $up:ident, $idx:ident, [$($cbegin:tt)*], [$($close_inv:tt)*], [$($cproof:tt)*], [$($cstep:tt)*], [$($cfree:tt)*], [$($ckept:tt)*], [$($cexit:tt)*], [$($cdone:tt)*], [$($posted:tt)*], [$($failbreak:tt)*], [$($nonebreak:tt)*], [$($flen:tt)*], [$($ftag:tt)*], [$($fk:tt)*], [$($fnode:tt)*], [$($after:tt)*]) => {
        $wrap!({
            let mut $closed: usize = 0;
            let mut $g: usize = 0;
            let mut $stop: bool = false;
            let $bound = $slots.len();
            while $g < $bound && !$stop
                $($inv)*
            {
                $($proof)*
                $g = $g + 1;
                let mut $found: Option<usize> = None;
                let mut $j: usize = 0;
                while $j < $slots.len()
                    $($find_inv)*
                {
                    if $found.is_none() && $slots[$j].pid == $pid {
                        $found = Some($j);
                    }
                    $j = $j + 1;
                }
                match $found {
                    Some($idx) => {
                        if smros_cap_model_close_body!(
                            $wrap, $nodes, $slots, $free_head, $idx, $k, $ci, $up, [$($cbegin)*], [$($close_inv)*], [$($cproof)*], [$($cstep)*], [$($cfree)*], [$($ckept)*], [$($cexit)*], [$($cdone)*], [$($flen)*], [$($ftag)*], [$($fk)*], [$($fnode)*]
                        ) {
                            if $closed != usize::MAX {
                                $closed = $closed + 1;
                            }
                            $($posted)*
                        } else {
                            $($failbreak)*
                            $stop = true;
                        }
                    }
                    None => {
                        $($nonebreak)*
                        $stop = true;
                    }
                }
            }
            $($after)*
            $closed
        })
    };
}

// α projection. Slots are the complete image of every process-handle row.
// A cap that names a node takes koid/object/otype/rights from that node.
// CAP_NONE keeps the fields stored on the row (fork copies them, cap stays 0).
macro_rules! smros_cap_alpha_project_body {
    ($wrap:ident, $nodes:expr, $rows:expr, $slots:expr, $i:ident, $failed:ident, [$($inv:tt)*], [$($pre:tt)*], [$($step:tt)*], [$($after:tt)*]) => {
        $wrap!({
            let mut $failed = false;
            let mut $i: usize = 0;
            while $i < $rows.len() && !$failed
                $($inv)*
            {
                if $slots.try_reserve(1).is_err() {
                    $failed = true;
                } else {
                    $($pre)*
                    let row = $rows[$i];
                    let cap = row.cap;
                    let tag = cap / 0x1_0000_0000u64;
                    let mut koid = row.koid;
                    let mut object = row.object;
                    let mut otype = row.otype;
                    let mut rights = row.rights;
                    if cap != 0 && tag >= 1 && tag <= $nodes.len() as u64 {
                        let node = $nodes[(tag - 1) as usize];
                        koid = node.koid;
                        object = node.object;
                        otype = node.otype;
                        rights = node.rights;
                    }
                    $slots.push(CapShadowSlot {
                        pid: row.pid,
                        handle: row.handle,
                        cap,
                        koid,
                        object,
                        otype,
                        rights,
                    });
                    $i = $i + 1;
                    $($step)*
                }
            }
            $($after)*
            !$failed
        })
    };
}

// Replace rows with the slot vector the model just produced.
macro_rules! smros_cap_alpha_writeback_body {
    ($wrap:ident, $rows:expr, $slots:expr, $p:ident, $failed:ident, [$($begin:tt)*], [$($pad_pre:tt)*], [$($pad:tt)*], [$($pad_step:tt)*], $i:ident, [$($inv:tt)*], [$($copy_pre:tt)*], [$($step:tt)*], [$($after:tt)*]) => {
        $wrap!({
            $($begin)*
            let mut $failed = false;
            #[cfg(test)]
            {
                if take_writeback_fault() {
                    $failed = true;
                }
            }
            let extra = if $slots.len() > $rows.len() {
                $slots.len() - $rows.len()
            } else {
                0
            };
            // Reserve before truncate. A failed reserve must leave rows intact.
            if extra > 0 && $rows.try_reserve(extra).is_err() {
                $failed = true;
            }
            if !$failed && $slots.len() < $rows.len() {
                $rows.truncate($slots.len());
            }
            if !$failed {
                $($pad_pre)*
                let mut $p: usize = 0;
                while $rows.len() < $slots.len()
                    $($pad)*
                {
                    $rows.push(CapHandleRow {
                        pid: 0,
                        handle: 0,
                        cap: 0,
                        koid: 0,
                        object: 0,
                        otype: 0,
                        rights: 0,
                    });
                    $($pad_step)*
                    $p = $p + 1;
                }
                let mut $i: usize = 0;
                while $i < $slots.len()
                    $($inv)*
                {
                    $($copy_pre)*
                    let slot = $slots[$i];
                    let row = CapHandleRow {
                        pid: slot.pid,
                        handle: slot.handle,
                        cap: slot.cap,
                        koid: slot.koid,
                        object: slot.object,
                        otype: slot.otype,
                        rights: slot.rights,
                    };
                    smros_cap_model_write!($wrap, $rows, $i, row);
                    $i = $i + 1;
                    $($step)*
                }
                $($after)*
            }
            !$failed
        })
    };
}

// Sibling links are derived from `parent`. cm_inv does not read them.
macro_rules! smros_cap_rebuild_links_body {
    ($wrap:ident, $nodes:expr, $i:ident, [$($clear_inv:tt)*], [$($clear_pre:tt)*], [$($clear_step:tt)*], $j:ident, $parent:ident, $old_first:ident, [$($link_inv:tt)*], [$($link_pre:tt)*], [$($link_ok:tt)*], [$($link_old:tt)*], [$($link_step:tt)*]) => {
        $wrap!({
            let mut $i: usize = 0;
            while $i < $nodes.len()
                $($clear_inv)*
            {
                $($clear_pre)*
                let mut cleared = $nodes[$i];
                cleared.first_child = 0xFFFF_FFFFu32;
                cleared.next_sibling = 0xFFFF_FFFFu32;
                cleared.prev_sibling = 0xFFFF_FFFFu32;
                smros_cap_model_write!($wrap, $nodes, $i, cleared);
                $i = $i + 1;
                $($clear_step)*
            }
            let mut $j: usize = 0;
            while $j < $nodes.len()
                $($link_inv)*
            {
                $($link_pre)*
                let $parent = $nodes[$j].parent;
                if $nodes[$j].present && $parent != 0xFFFF_FFFFu32 && ($parent as usize) < $nodes.len()
                {
                    $($link_ok)*
                    let $old_first = $nodes[$parent as usize].first_child;
                    let mut child = $nodes[$j];
                    child.next_sibling = $old_first;
                    child.prev_sibling = 0xFFFF_FFFFu32;
                    smros_cap_model_write!($wrap, $nodes, $j, child);
                    if $old_first != 0xFFFF_FFFFu32 && ($old_first as usize) < $nodes.len() {
                        $($link_old)*
                        let mut previous = $nodes[$old_first as usize];
                        previous.prev_sibling = $j as u32;
                        smros_cap_model_write!($wrap, $nodes, $old_first as usize, previous);
                    }
                    let mut parent_node = $nodes[$parent as usize];
                    parent_node.first_child = $j as u32;
                    smros_cap_model_write!($wrap, $nodes, $parent as usize, parent_node);
                }
                $j = $j + 1;
                $($link_step)*
            }
        })
    };
}

// Rename every `from` row to `to`. The first loop only checks. The second
// loop writes. A conflict in the first loop returns 1 and leaves both
// vectors unchanged. 2 is the corrupt code; under cm_inv that arm is dead.
// MUT-rename-pid-partial anchor: the conflict check stays in the first pass,
// before any owner or pid store.
macro_rules! smros_cap_rows_rename_pid_body {
    ($wrap:ident, $nodes:expr, $rows:expr, $from:expr, $to:expr, $failed:ident, $c:ident, [$($cinv:tt)*], [$($cpre:tt)*], [$($hpre:tt)*], $seen:ident, $handle:ident, $k:ident, [$($kinv:tt)*], [$($kpre:tt)*], [$($kpost:tt)*], [$($cmid:tt)*], [$($cpost:tt)*], [$($failproof:tt)*], [$($checked:tt)*], $index:ident, $w:ident, [$($winv:tt)*], [$($wpre:tt)*], [$($wdead:tt)*], [$($wown:tt)*], [$($wrow:tt)*], [$($wpost:tt)*], [$($after:tt)*]) => {
        $wrap!({
            let mut $failed: u8 = 0;
            let mut $c: usize = 0;
            while $c < $rows.len() && $failed == 0
                $($cinv)*
            {
                $($cpre)*
                let $handle = $rows[$c].handle;
                let mut $seen: bool = false;
                $($hpre)*
                if $rows[$c].pid == $from {
                    let mut $k: usize = 0;
                    while $k < $rows.len()
                        $($kinv)*
                    {
                        $($kpre)*
                        if $rows[$k].pid == $to && $rows[$k].handle == $handle {
                            $seen = true;
                        }
                        $k = $k + 1;
                        $($kpost)*
                    }
                    $($cmid)*
                    if $seen {
                        $failed = 1;
                    } else if $rows[$c].cap != 0 {
                        let cap = $rows[$c].cap;
                        match smros_cap_id_decode_body!(cap, $nodes.len()) {
                            None => {
                                $failed = 2;
                            }
                            Some((index, gen)) => {
                                if $nodes[index].gen != gen || $nodes[index].owner != $from {
                                    $failed = 1;
                                }
                            }
                        }
                    }
                }
                if $failed == 0 {
                    $c = $c + 1;
                    $($cpost)*
                }
            }
            if $failed != 0 {
                $($failproof)*
                $failed
            } else {
                $($checked)*
                let mut $w: usize = 0;
                while $w < $rows.len() && $failed == 0
                    $($winv)*
                {
                    $($wpre)*
                    if $rows[$w].pid == $from {
                        let cap = $rows[$w].cap;
                        if cap != 0 {
                            match smros_cap_id_decode_body!(cap, $nodes.len()) {
                                None => {
                                    $($wdead)*
                                    $failed = 2;
                                }
                                Some(($index, _gen)) => {
                                    let mut updated = $nodes[$index];
                                    updated.owner = $to;
                                    smros_cap_model_write!($wrap, $nodes, $index, updated);
                                    $($wown)*
                                }
                            }
                        }
                        if $failed == 0 {
                            let mut renamed = $rows[$w];
                            renamed.pid = $to;
                            smros_cap_model_write!($wrap, $rows, $w, renamed);
                            $($wrow)*
                        }
                    }
                    if $failed == 0 {
                        $w = $w + 1;
                        $($wpost)*
                    }
                }
                $($after)*
                $failed
            }
        })
    };
}
