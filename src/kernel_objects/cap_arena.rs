// Capability arena and derivation tree. Ordinary Rust: the loops stay here.
// `cap.rs` calls mint, derive, close, transfer, fork, release, and audit.

macro_rules! smros_plain_expr {
    ($e:expr) => {
        $e
    };
}

include!("cap_shadow_model_types.rs");
include!("cap_shadow_model_shared.rs");
include!("cap_arena_ops_shared.rs");

/// `matched == false` is `BadState`. `cap_require_handle_image` calls this.
pub fn cap_image_miss(matched: bool) -> Result<(), CapError> {
    if !matched {
        Err(CapError::BadState)
    } else {
        Ok(())
    }
}

impl PartialEq<CapState> for u8 {
    fn eq(&self, other: &CapState) -> bool {
        *self == (*other as u8)
    }
}

impl PartialEq<u8> for CapState {
    fn eq(&self, other: &u8) -> bool {
        (*self as u8) == *other
    }
}

fn blank_node(gen: u32) -> CapModelNode {
    smros_cap_model_absent!(gen)
}

// Fault injection is a host-test hook. Production builds cannot arm it.
#[cfg(test)]
static CAP_CLOSE_MANY_FAULTS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

#[cfg(test)]
pub fn arm_cap_close_many_fault(count: u32) {
    CAP_CLOSE_MANY_FAULTS.store(count, core::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
static CAP_PROJECT_FAULTS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

#[cfg(test)]
pub fn arm_cap_project_fault(count: u32) {
    CAP_PROJECT_FAULTS.store(count, core::sync::atomic::Ordering::Relaxed);
}

// Thread-local so a parallel host test cannot consume another test's fault.
#[cfg(test)]
std::thread_local! {
    static CAP_WRITEBACK_FAULTS: core::cell::Cell<u32> = core::cell::Cell::new(0);
}

#[cfg(test)]
pub fn arm_cap_writeback_fault(count: u32) {
    CAP_WRITEBACK_FAULTS.with(|faults| faults.set(count));
}

#[cfg(test)]
fn take_writeback_fault() -> bool {
    CAP_WRITEBACK_FAULTS.with(|faults| {
        let current = faults.get();
        if current == 0 {
            false
        } else {
            faults.set(current - 1);
            true
        }
    })
}

fn take_project_fault() -> bool {
    #[cfg(test)]
    {
        let current = CAP_PROJECT_FAULTS.load(core::sync::atomic::Ordering::Relaxed);
        if current == 0 {
            false
        } else {
            CAP_PROJECT_FAULTS.store(current - 1, core::sync::atomic::Ordering::Relaxed);
            true
        }
    }
    #[cfg(not(test))]
    {
        false
    }
}

fn take_close_fault() -> bool {
    #[cfg(test)]
    {
        let current = CAP_CLOSE_MANY_FAULTS.load(core::sync::atomic::Ordering::Relaxed);
        if current == 0 {
            false
        } else {
            CAP_CLOSE_MANY_FAULTS.store(current - 1, core::sync::atomic::Ordering::Relaxed);
            true
        }
    }
    #[cfg(not(test))]
    {
        false
    }
}

fn dedup_caps(ids: &[CapId]) -> Vec<CapId> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while cursor < ids.len() {
        let id = ids[cursor];
        cursor += 1;
        if id == CAP_NONE {
            continue;
        }
        let mut seen = false;
        let mut scan = 0usize;
        while scan < out.len() {
            if out[scan] == id {
                seen = true;
            }
            scan += 1;
        }
        if !seen {
            out.push(id);
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CapState {
    Free = 0,
    Live = 1,
    Revoked = 2,
    Zombie = 3,
}

pub type CapNode = CapModelNode;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CapError {
    NoMemory,
    BadHandle,
    AccessDenied,
    BadState,
    Corrupt,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CapView {
    pub koid: u64,
    pub object: u32,
    pub otype: u8,
    pub rights: u32,
    pub owner: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CapAuditStats {
    pub nodes: usize,
    pub live: usize,
    pub zombie: usize,
    pub revoked: usize,
    pub free: usize,
    pub retired: usize,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CapArena {
    nodes: Vec<CapNode>,
    free_head: u32,
    used: usize,
    limit: usize,
    residuals: Vec<CapId>,
    /// Complete process-handle image. α reads this with `nodes`, not a
    /// one-off vector of the caps touched by the current call.
    handles: Vec<CapHandleRow>,
}

/// Derive one child per parent, copying the parent's rights.
/// `fail_after == Some(k)` fails after the k-th successful derive (0-based)
/// and closes every child this call created.
pub fn derive_many_in(
    arena: &mut CapArena,
    parents: &[CapId],
    owner: u32,
    fail_after: Option<usize>,
) -> Result<Vec<CapId>, CapError> {
    let mut out = Vec::new();
    out.try_reserve_exact(parents.len())
        .map_err(|_| CapError::NoMemory)?;
    let mut index = 0usize;
    while index < parents.len() {
        let parent = parents[index];
        let rights = arena
            .get(parent)
            .map(|view| view.rights)
            .ok_or(CapError::BadHandle)?;
        let id = match arena.derive(parent, rights, owner) {
            Ok(id) => id,
            Err(error) => {
                rollback_derived(arena, &mut out);
                return Err(error);
            }
        };
        out.push(id);
        if fail_after == Some(index) {
            rollback_derived(arena, &mut out);
            return Err(CapError::BadState);
        }
        index += 1;
    }
    Ok(out)
}

fn rollback_derived(arena: &mut CapArena, out: &mut Vec<CapId>) {
    while let Some(id) = out.pop() {
        let _ = arena.close(id);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapAuditViolation {
    pub pid: u32,
    pub cap: CapId,
    pub reason: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapSlotAudit {
    pub slot_count: usize,
    pub violations: usize,
    pub unreferenced: usize,
    pub kept: Vec<CapAuditViolation>,
    pub skipped_dup_check: u8,
}

/// `reason`: 1 = not live, 2 = owner mismatch, 3 = duplicate cap.
pub fn audit_cap_slots(arena: &CapArena, rows: &[(u32, CapId)]) -> CapSlotAudit {
    let mut kept = Vec::new();
    let mut violations = 0usize;
    let mut record = |pid: u32, cap: CapId, reason: u8| {
        violations += 1;
        if kept.len() < 8 && kept.try_reserve(1).is_ok() {
            kept.push(CapAuditViolation { pid, cap, reason });
        }
    };
    let mut row = 0usize;
    while row < rows.len() {
        let pid = rows[row].0;
        let cap = rows[row].1;
        row += 1;
        match arena.get(cap) {
            Some(view) if view.owner == pid => {}
            Some(_) => record(pid, cap, 2),
            None => record(pid, cap, 1),
        }
    }
    let mut skipped_dup_check = 0u8;
    let mut ids = Vec::new();
    if ids.try_reserve_exact(rows.len()).is_err() {
        skipped_dup_check = 1;
    } else {
        let mut index = 0usize;
        while index < rows.len() {
            ids.push(rows[index].1);
            index += 1;
        }
        ids.sort_unstable();
        index = 1;
        while index < ids.len() {
            if ids[index] != CAP_NONE && ids[index] == ids[index - 1] {
                record(0, ids[index], 3);
            }
            index += 1;
        }
    }
    let mut unreferenced = 0usize;
    let mut index = 0usize;
    while index < arena.nodes.len() {
        let node = arena.nodes[index];
        if node.state == CAP_STATE_LIVE && node.owner != CAP_OWNER_KERNEL {
            let id = smros_cap_id_encode_body!(index as u32, node.gen);
            let mut seen = false;
            let mut row = 0usize;
            while row < rows.len() {
                if rows[row].1 == id {
                    seen = true;
                    break;
                }
                row += 1;
            }
            if !seen {
                unreferenced += 1;
            }
        }
        index += 1;
    }
    CapSlotAudit {
        slot_count: rows.len(),
        violations,
        unreferenced,
        kept,
        skipped_dup_check,
    }
}

impl CapArena {
    pub const fn new(limit: usize) -> Self {
        let limit = if limit > CAP_ARENA_LIMIT {
            CAP_ARENA_LIMIT
        } else {
            limit
        };
        Self {
            nodes: Vec::new(),
            free_head: CAP_LINK_NONE,
            used: 0,
            limit,
            residuals: Vec::new(),
            handles: Vec::new(),
        }
    }

    pub fn mint_root(
        &mut self,
        koid: u64,
        object: u32,
        otype: u8,
        rights: u32,
        owner: u32,
    ) -> Result<CapId, CapError> {
        let handle = self.alloc_handle(owner)?;
        self.mint_at(owner, handle, koid, object, otype, rights)
    }

    pub fn mint_at(
        &mut self,
        pid: u32,
        handle: u32,
        koid: u64,
        object: u32,
        otype: u8,
        rights: u32,
    ) -> Result<CapId, CapError> {
        if self.pair_taken(pid, handle) {
            return Err(CapError::BadState);
        }
        if take_project_fault() {
            return Err(CapError::NoMemory);
        }
        let mut slots = Vec::new();
        let mut projected = false;
        let mut reserved = false;
        let mut saved_nodes = Vec::new();
        let mut saved_head = self.free_head;
        let admitted = smros_cap_arena_project_then!(
            smros_plain_expr,
            self.nodes,
            self.handles,
            slots,
            i,
            project_failed,
            [],
            [],
            [],
            [],
            [{
                projected = true;
                if self.handles.try_reserve(1).is_ok() && slots.try_reserve(1).is_ok() {
                    reserved = true;
                    let Ok((snap_nodes, snap_head)) = self.snapshot_nodes() else {
                        return Err(CapError::NoMemory);
                    };
                    saved_nodes = snap_nodes;
                    saved_head = snap_head;
                    let admitted_now = smros_cap_model_mint_body!(
                        smros_plain_expr,
                        self.nodes,
                        slots,
                        &mut self.free_head,
                        self.limit,
                        pid,
                        handle,
                        koid,
                        object,
                        otype,
                        rights
                    );
                    if !admitted_now {
                        self.restore_nodes(&saved_nodes, saved_head);
                    }
                    admitted_now
                } else {
                    false
                }
            }]
        );
        if !projected || !reserved {
            return Err(CapError::NoMemory);
        }
        if !admitted {
            return Err(self.alloc_failure());
        }
        if !smros_cap_arena_writeback_then_rebuild!(
            smros_plain_expr,
            self.nodes,
            self.handles,
            slots,
            p,
            wb_failed,
            [],
            [],
            [],
            [],
            wi,
            [],
            [],
            [],
            [],
            ri,
            [],
            [],
            [],
            rj,
            parent,
            old_first,
            [],
            [],
            [],
            [],
            [],
            [],
            [],
            []
        ) {
            self.restore_nodes(&saved_nodes, saved_head);
            return Err(CapError::NoMemory);
        }
        self.recompute_used();
        let cap = slots[slots.len() - 1].cap;
        let Some((index, gen)) = smros_cap_id_decode_body!(cap, self.nodes.len()) else {
            return Err(CapError::Corrupt);
        };
        if smros_cap_id_encode_body!(index as u32, gen) != cap {
            return Err(CapError::Corrupt);
        }
        Ok(cap)
    }

    pub fn derive(&mut self, parent: CapId, rights: u32, owner: u32) -> Result<CapId, CapError> {
        let handle = self.alloc_handle(owner)?;
        self.derive_at(parent, rights, owner, handle)
    }

    pub fn derive_at(
        &mut self,
        parent: CapId,
        rights: u32,
        owner: u32,
        handle: u32,
    ) -> Result<CapId, CapError> {
        let _parent_index = self.require_live(parent)?;
        if self.pair_taken(owner, handle) {
            return Err(CapError::BadState);
        }
        let mut slots = Vec::new();
        if take_project_fault() || !smros_cap_arena_project_call!(
            smros_plain_expr,
            self.nodes,
            self.handles,
            slots,
            i,
            project_failed,
            [],
            [],
            [],
            []
        ) {
            return Err(CapError::NoMemory);
        }
        let Some(parent_slot) = self.slot_index(&slots, parent) else {
            return Err(CapError::BadHandle);
        };
        if self.handles.try_reserve(1).is_err() || slots.try_reserve(1).is_err() {
            return Err(CapError::NoMemory);
        }
        let Ok((saved_nodes, saved_head)) = self.snapshot_nodes() else {
            return Err(CapError::NoMemory);
        };
        let admitted = smros_cap_model_derive_body!(
            smros_plain_expr,
            self.nodes,
            slots,
            &mut self.free_head,
            self.limit,
            parent_slot,
            owner,
            handle,
            rights
        );
        if !admitted {
            return Err(self.derive_failure(parent, rights));
        }
        if !smros_cap_arena_writeback_call!(
            smros_plain_expr, self.handles, slots, p, wb_failed, [], [], [], [], wi, [], [], [], []
        ) {
            self.restore_nodes(&saved_nodes, saved_head);
            return Err(CapError::NoMemory);
        }
        self.recompute_used();
        smros_cap_arena_rebuild_call!(
            smros_plain_expr, self.nodes, ri, [], [], [], rj, parent, old_first, [], [], [], [], []
        );
        Ok(slots[slots.len() - 1].cap)
    }

    pub fn close(&mut self, id: CapId) -> Result<(), CapError> {
        if id == CAP_NONE {
            return Ok(());
        }
        self.close_ids_inner(&[id], false)
    }

    pub fn close_ids(&mut self, ids: &[CapId]) -> Result<(), CapError> {
        self.close_ids_inner(ids, true)
    }

    // No caller in the kernel image. Host tests and the proof harness call
    // this method directly. The proof is sequential: a caller that touches
    // the arena must go through `with_cap_arena`, which holds the arena lock
    // and masks interrupts. The proof does not cover any other exclusion.
    //
    // Order: mark the subtree, reclaim empty revoked nodes, recount present
    // nodes, then rebuild sibling links. Under the arena invariant the
    // reclaim step finds no empty revoked node, so it returns success and
    // leaves `free_head` unchanged. The `Corrupt` arm below is reachable
    // only after that invariant has already failed. By then the subtree
    // marks (state 1 or 3 becomes 2) and any frees the reclaim walk already
    // finished (including a child's parent `children` count) are stored.
    // The present-node recount and the sibling rebuild are not stored.
    // A caller that sees `Corrupt` must treat the arena as damaged.
    pub fn revoke(&mut self, id: CapId, keep_root: bool) -> Result<u32, CapError> {
        let index = self.require_held(id)?;
        let subtree = self.collect_subtree(index as u32)?;
        let revoked = smros_cap_model_revoke_mark_body!(
            smros_plain_expr, self.nodes, subtree, index as u32, keep_root, mark_i, marked, [], [], [], []
        );
        let fuel = self.fuel();
        let reclaimed = smros_cap_model_reclaim_body!(
            smros_plain_expr, self.nodes, &mut self.free_head, subtree, fuel, reclaim_steps, cursor, victim, progress, corrupt, idx, parent, up, [], [], [], [], node, [], [], [], [], walk, [], [], [], [], [], []
        );
        if !reclaimed {
            // Reachable only when the arena invariant is already broken.
            // Stored: subtree marks (state 1 or 3 to 2) and frees the
            // reclaim walk finished, including a parent's children count.
            // Not stored: the present-node recount and the sibling rebuild.
            // The caller must treat the arena as damaged.
            return Err(CapError::Corrupt);
        }
        self.recompute_used();
        self.rebuild_links();
        Ok(revoked)
    }

    pub fn set_owner(&mut self, id: CapId, owner: u32) -> Result<(), CapError> {
        let index = self.require_live(id)?;
        let node = self.nodes[index];
        let mut slots = Vec::new();
        if !self.project_slots(&mut slots) {
            return Err(CapError::NoMemory);
        }
        let Some(slot) = self.slot_index(&slots, id) else {
            return Err(CapError::BadHandle);
        };
        let handle = slots[slot].handle;
        if node.owner != owner && self.pair_taken(owner, handle) {
            return Err(CapError::BadState);
        }
        let moved = smros_cap_model_transfer_body!(
            smros_plain_expr, self.nodes, slots, slot, node.owner, owner
        );
        if !moved {
            return Err(CapError::BadState);
        }
        if !self.write_slots(&slots) {
            return Err(CapError::NoMemory);
        }
        Ok(())
    }

    /// Move one live cap to `new_pid` and `new_handle` in one step.
    /// The model transfer changes the pid; the handle write is the namespace's
    /// new encoded handle. `moved == false` leaves the arena unchanged.
    pub fn retarget(&mut self, id: CapId, new_pid: u32, new_handle: u32) -> Result<(), CapError> {
        let index = self.require_live(id)?;
        let node = self.nodes[index];
        let mut slots = Vec::new();
        if !self.project_slots(&mut slots) {
            return Err(CapError::NoMemory);
        }
        let Some(slot) = self.slot_index(&slots, id) else {
            return Err(CapError::BadHandle);
        };
        let old_pid = node.owner;
        let old_handle = slots[slot].handle;
        if old_pid == new_pid && old_handle == new_handle {
            return Ok(());
        }
        if self.pair_taken_except(&slots, new_pid, new_handle, slot) {
            return Err(CapError::BadState);
        }
        if old_handle != new_handle && self.pair_taken_except(&slots, new_pid, old_handle, slot) {
            let bridge = if self.pair_taken_except(&slots, old_pid, new_handle, slot) {
                self.alloc_handle(old_pid)?
            } else {
                new_handle
            };
            let mut bridged = slots[slot];
            bridged.handle = bridge;
            smros_cap_model_write!(smros_plain_expr, slots, slot, bridged);
        }
        let moved = smros_cap_model_transfer_body!(
            smros_plain_expr, self.nodes, slots, slot, old_pid, new_pid
        );
        if !moved {
            return Err(CapError::BadState);
        }
        if slots[slot].handle != new_handle {
            let mut renamed = slots[slot];
            renamed.handle = new_handle;
            smros_cap_model_write!(smros_plain_expr, slots, slot, renamed);
        }
        if !self.write_slots(&slots) {
            return Err(CapError::NoMemory);
        }
        Ok(())
    }

    pub fn fork_pid(&mut self, parent_pid: u32, child_pid: u32) -> Result<(), CapError> {
        let mut slots = Vec::new();
        if take_project_fault() || !smros_cap_arena_project_call!(
            smros_plain_expr,
            self.nodes,
            self.handles,
            slots,
            i,
            project_failed,
            [],
            [],
            [],
            []
        ) {
            return Err(CapError::NoMemory);
        }
        let extra = slots.len();
        if self.handles.try_reserve(extra).is_err() || slots.try_reserve(extra).is_err() {
            return Err(CapError::NoMemory);
        }
        let forked = smros_cap_model_fork_body!(
            smros_plain_expr, slots, parent_pid, child_pid, i, [], [], [], j, [], [], s, [], count, need, child_seen, [], [], []
        );
        if !forked {
            return Err(CapError::BadState);
        }
        let mut cursor = 0usize;
        while cursor < slots.len() {
            if slots[cursor].pid == child_pid && slots[cursor].cap != CAP_NONE {
                return Err(CapError::Corrupt);
            }
            cursor += 1;
        }
        if !smros_cap_arena_writeback_call!(
            smros_plain_expr, self.handles, slots, p, wb_failed, [], [], [], [], wi, [], [], [], []
        ) {
            return Err(CapError::NoMemory);
        }
        smros_cap_arena_rebuild_call!(
            smros_plain_expr, self.nodes, ri, [], [], [], rj, parent, old_first, [], [], [], [], []
        );
        Ok(())
    }

    pub fn child_caps(&self, pid: u32) -> Vec<CapId> {
        let mut out = Vec::new();
        let mut cursor = 0usize;
        while cursor < self.handles.len() {
            if self.handles[cursor].pid == pid {
                out.push(self.handles[cursor].cap);
            }
            cursor += 1;
        }
        out
    }

    pub fn handle_image_matches(&self, tables: &[(u32, u32, CapId)]) -> bool {
        let mut cursor = 0usize;
        while cursor < tables.len() {
            let (pid, handle, cap) = tables[cursor];
            cursor += 1;
            if cap == CAP_NONE {
                continue;
            }
            let bindings = self.child_bindings(pid);
            let mut seen = false;
            let mut at = 0usize;
            while at < bindings.len() {
                if bindings[at].0 == handle && bindings[at].1 == cap {
                    seen = true;
                }
                at += 1;
            }
            if !seen {
                return false;
            }
        }
        let mut pid_marks: Vec<u32> = Vec::new();
        cursor = 0;
        while cursor < tables.len() {
            let pid = tables[cursor].0;
            cursor += 1;
            let mut known = false;
            let mut mark = 0usize;
            while mark < pid_marks.len() {
                if pid_marks[mark] == pid {
                    known = true;
                }
                mark += 1;
            }
            if known {
                continue;
            }
            if pid_marks.try_reserve(1).is_err() {
                return false;
            }
            pid_marks.push(pid);
            let bindings = self.child_bindings(pid);
            let mut at = 0usize;
            while at < bindings.len() {
                let (handle, cap) = bindings[at];
                at += 1;
                if cap == CAP_NONE {
                    continue;
                }
                let mut found = false;
                let mut table_at = 0usize;
                while table_at < tables.len() {
                    if tables[table_at].0 == pid && tables[table_at].1 == handle && tables[table_at].2 == cap {
                        found = true;
                    }
                    table_at += 1;
                }
                if !found {
                    return false;
                }
            }
        }
        true
    }

    pub fn child_bindings(&self, pid: u32) -> Vec<(u32, CapId)> {
        let mut out = Vec::new();
        let mut cursor = 0usize;
        while cursor < self.handles.len() {
            if self.handles[cursor].pid == pid {
                out.push((self.handles[cursor].handle, self.handles[cursor].cap));
            }
            cursor += 1;
        }
        out
    }

    pub fn rename_handle(&mut self, pid: u32, old_handle: u32, new_handle: u32) -> Result<(), CapError> {
        if old_handle == new_handle {
            return Ok(());
        }
        if self.pair_taken(pid, new_handle) {
            return Err(CapError::BadState);
        }
        let mut cursor = 0usize;
        while cursor < self.handles.len() {
            if self.handles[cursor].pid == pid && self.handles[cursor].handle == old_handle {
                self.handles[cursor].handle = new_handle;
                return Ok(());
            }
            cursor += 1;
        }
        Err(CapError::BadHandle)
    }

    pub fn release_pid(&mut self, pid: u32) -> Result<usize, CapError> {
        let mut slots = Vec::new();
        if take_project_fault() || !smros_cap_arena_project_call!(
            smros_plain_expr,
            self.nodes,
            self.handles,
            slots,
            i,
            project_failed,
            [],
            [],
            [],
            []
        ) {
            return Err(CapError::NoMemory);
        }
        let mut expected = 0usize;
        let mut cursor = 0usize;
        while cursor < slots.len() {
            if slots[cursor].pid == pid {
                expected += 1;
            }
            cursor += 1;
        }
        if expected == 0 {
            return Ok(0);
        }
        let Ok((saved_nodes, saved_head)) = self.snapshot_nodes() else {
            return Err(CapError::NoMemory);
        };
        let closed = smros_cap_model_release_pid_body!(
            smros_plain_expr,
            self.nodes,
            slots,
            &mut self.free_head,
            pid,
            g,
            bound,
            closed_n,
            found,
            smros_release_stop,
            [],
            [],
            j,
            [],
            ci,
            k,
            up,
            idx,
            [],
            [],
            [],
            [],
            [],
            [],
            [],
            [],
            [],
            [],
            [],
            [],
            [],
            [],
            [],
            []
        );
        if !smros_cap_arena_writeback_call!(
            smros_plain_expr, self.handles, slots, p, wb_failed, [], [], [], [], wi, [], [], [], []
        ) {
            self.restore_nodes(&saved_nodes, saved_head);
            return Err(CapError::NoMemory);
        }
        if closed != expected {
            self.note_pid_residuals(pid);
            return Err(CapError::BadState);
        }
        self.recompute_used();
        smros_cap_arena_rebuild_call!(
            smros_plain_expr, self.nodes, ri, [], [], [], rj, parent, old_first, [], [], [], [], []
        );
        Ok(closed)
    }

    pub fn rename_pid(&mut self, from_pid: u32, to_pid: u32) -> Result<(), CapError> {
        if from_pid == to_pid {
            return Ok(());
        }
        let code = smros_cap_rows_rename_pid_body!(
            smros_plain_expr, self.nodes, self.handles, from_pid, to_pid, failed, c, [], [], [], seen, handle, k, [], [], [], [], [], [], [], index, w, [], [], [], [], [], [], []
        );
        if code == 2 {
            return Err(CapError::Corrupt);
        }
        if code != 0 {
            return Err(CapError::BadState);
        }
        Ok(())
    }

    pub fn residuals_still_present(&self) -> bool {
        let mut index = 0usize;
        while index < self.residuals.len() {
            if self.is_held(self.residuals[index]) {
                return true;
            }
            index += 1;
        }
        false
    }

    fn close_ids_inner(&mut self, ids: &[CapId], batch: bool) -> Result<(), CapError> {
        let unique = dedup_caps(ids);
        if batch && take_close_fault() {
            self.note_residuals(&unique);
            return Err(CapError::BadState);
        }
        let mut cursor = 0usize;
        while cursor < unique.len() {
            self.close_ready(unique[cursor])?;
            cursor += 1;
        }
        if unique.is_empty() {
            return Ok(());
        }
        let mut slots = Vec::new();
        if take_project_fault() || !smros_cap_arena_project_call!(
            smros_plain_expr,
            self.nodes,
            self.handles,
            slots,
            i,
            project_failed,
            [],
            [],
            [],
            []
        ) {
            self.note_residuals(&unique);
            return Err(CapError::NoMemory);
        }
        let Ok((saved_nodes, saved_head)) = self.snapshot_nodes() else {
            self.note_residuals(&unique);
            return Err(CapError::NoMemory);
        };
        let mut closed = 0usize;
        cursor = 0;
        while cursor < unique.len() {
            let id = unique[cursor];
            cursor += 1;
            let Some(slot) = self.slot_index(&slots, id) else {
                break;
            };
            let ok = smros_cap_model_close_body!(
                smros_plain_expr, self.nodes, slots, &mut self.free_head, slot, k, ci, up, [], [], [], [], [], [], [], [], [], [], [], []
            );
            if !ok {
                break;
            }
            closed += 1;
        }
        if !smros_cap_arena_writeback_call!(
            smros_plain_expr, self.handles, slots, p, wb_failed, [], [], [], [], wi, [], [], [], []
        ) {
            self.restore_nodes(&saved_nodes, saved_head);
            return Err(CapError::NoMemory);
        }
        if closed != unique.len() {
            self.note_residuals(&unique);
            return Err(CapError::BadState);
        }
        self.recompute_used();
        smros_cap_arena_rebuild_call!(
            smros_plain_expr, self.nodes, ri, [], [], [], rj, parent, old_first, [], [], [], [], []
        );
        Ok(())
    }

    fn project_slots(&self, slots: &mut Vec<CapShadowSlot>) -> bool {
        if take_project_fault() {
            return false;
        }
        smros_cap_arena_project_call!(
            smros_plain_expr, self.nodes, self.handles, slots, i, project_failed, [], [], [], []
        )
    }

    fn write_slots(&mut self, slots: &Vec<CapShadowSlot>) -> bool {
        smros_cap_arena_writeback_call!(
            smros_plain_expr, self.handles, slots, p, wb_failed, [], [], [], [], i, [], [], [], []
        )
    }

    fn slot_index(&self, slots: &[CapShadowSlot], cap: CapId) -> Option<usize> {
        let mut cursor = 0usize;
        while cursor < slots.len() {
            if slots[cursor].cap == cap {
                return Some(cursor);
            }
            cursor += 1;
        }
        None
    }

    fn pair_taken(&self, pid: u32, handle: u32) -> bool {
        let mut cursor = 0usize;
        while cursor < self.handles.len() {
            if self.handles[cursor].pid == pid && self.handles[cursor].handle == handle {
                return true;
            }
            cursor += 1;
        }
        false
    }

    fn pair_taken_except(&self, slots: &[CapShadowSlot], pid: u32, handle: u32, except: usize) -> bool {
        let mut cursor = 0usize;
        while cursor < slots.len() {
            if cursor != except && slots[cursor].pid == pid && slots[cursor].handle == handle {
                return true;
            }
            cursor += 1;
        }
        false
    }

    fn alloc_handle(&self, pid: u32) -> Result<u32, CapError> {
        let mut candidate = 1u32;
        let mut guard = 0usize;
        let limit = self.handles.len().saturating_add(2);
        while guard < limit {
            if !self.pair_taken(pid, candidate) {
                return Ok(candidate);
            }
            candidate = candidate.saturating_add(1);
            guard += 1;
        }
        Err(CapError::NoMemory)
    }

    fn note_pid_residuals(&mut self, pid: u32) {
        let mut ids = Vec::new();
        let mut cursor = 0usize;
        while cursor < self.handles.len() {
            if self.handles[cursor].pid == pid && self.handles[cursor].cap != CAP_NONE {
                ids.push(self.handles[cursor].cap);
            }
            cursor += 1;
        }
        self.note_residuals(&ids);
    }

    fn note_residuals_from_slots(&mut self, slots: &[CapShadowSlot], pid: u32) {
        let mut ids = Vec::new();
        let mut cursor = 0usize;
        while cursor < slots.len() {
            if slots[cursor].pid == pid && slots[cursor].cap != CAP_NONE {
                ids.push(slots[cursor].cap);
            }
            cursor += 1;
        }
        self.note_residuals(&ids);
    }

    fn node_of(&self, id: CapId) -> CapModelNode {
        if let Some((index, _gen)) = smros_cap_id_decode_body!(id, self.nodes.len()) {
            if index < self.nodes.len() {
                return self.nodes[index];
            }
        }
        blank_node(1)
    }

    fn is_held(&self, id: CapId) -> bool {
        self.require_held(id).is_ok()
    }

    pub fn holds_cap(&self, id: CapId) -> bool {
        self.is_held(id)
    }

    fn snapshot_nodes(&self) -> Result<(Vec<CapModelNode>, u32), CapError> {
        let mut saved = Vec::new();
        if saved.try_reserve(self.nodes.len()).is_err() {
            return Err(CapError::NoMemory);
        }
        let mut index = 0usize;
        while index < self.nodes.len() {
            saved.push(self.nodes[index]);
            index += 1;
        }
        Ok((saved, self.free_head))
    }

    fn restore_nodes(&mut self, saved: &Vec<CapModelNode>, free_head: u32) {
        self.nodes.clear();
        let mut index = 0usize;
        while index < saved.len() {
            self.nodes.push(saved[index]);
            index += 1;
        }
        self.free_head = free_head;
    }

    fn note_residuals(&mut self, ids: &[CapId]) {
        let mut cursor = 0usize;
        while cursor < ids.len() {
            let id = ids[cursor];
            cursor += 1;
            if !self.residuals.contains(&id) {
                let _ = self.residuals.try_reserve(1);
                self.residuals.push(id);
            }
        }
    }

    fn alloc_failure(&self) -> CapError {
        if self.free_head != CAP_LINK_NONE {
            let index = self.free_head as usize;
            if index >= self.nodes.len() {
                return CapError::Corrupt;
            }
            let node = self.nodes[index];
            if node.present || node.retired || node.state != CAP_STATE_FREE {
                return CapError::Corrupt;
            }
        }
        CapError::NoMemory
    }

    fn derive_failure(&self, parent: CapId, rights: u32) -> CapError {
        let Ok(index) = self.require_live(parent) else {
            return CapError::BadHandle;
        };
        let node = self.nodes[index];
        if (rights & !node.rights) != 0 {
            return CapError::AccessDenied;
        }
        if node.depth == u16::MAX || node.children == u32::MAX {
            return CapError::Corrupt;
        }
        self.alloc_failure()
    }

    // `used` is arena accounting only. cm_inv does not read it.
    fn recompute_used(&mut self) {
        self.used = smros_cap_arena_recompute_used_body!(
            smros_plain_expr, self.nodes, used, index, [], [], []
        );
    }

    fn rebuild_links(&mut self) {
        smros_cap_arena_rebuild_call!(
            smros_plain_expr, self.nodes, i, [], [], [], j, parent, old_first, [], [], [], [], []
        );
    }

    pub fn live_parent_facts(&self, id: CapId) -> Option<(CapView, u16, u32)> {
        let (index, gen) = smros_cap_id_decode_body!(id, self.nodes.len())?;
        let node = self.nodes[index];
        if node.gen != gen || node.state != CAP_STATE_LIVE {
            return None;
        }
        Some((
            CapView {
                koid: node.koid,
                object: node.object,
                otype: node.otype,
                rights: node.rights,
                owner: node.owner,
            },
            node.depth,
            node.children,
        ))
    }

    pub fn get(&self, id: CapId) -> Option<CapView> {
        let (index, gen) = smros_cap_id_decode_body!(id, self.nodes.len())?;
        let node = self.nodes[index];
        if node.gen != gen || node.state != CAP_STATE_LIVE {
            return None;
        }
        Some(CapView {
            koid: node.koid,
            object: node.object,
            otype: node.otype,
            rights: node.rights,
            owner: node.owner,
        })
    }

    pub fn parent_of(&self, id: CapId) -> Option<CapId> {
        let (index, gen) = smros_cap_id_decode_body!(id, self.nodes.len())?;
        let node = self.nodes[index];
        if node.gen != gen || node.state != CAP_STATE_LIVE || node.parent == CAP_LINK_NONE {
            return None;
        }
        let parent_index = node.parent as usize;
        if parent_index >= self.nodes.len() {
            return None;
        }
        let parent = self.nodes[parent_index];
        Some(smros_cap_id_encode_body!(node.parent, parent.gen))
    }

    /// Object id for a live, revoked, or zombie node. A stale or missing id is `u32::MAX`.
    pub fn object_of(&self, id: CapId) -> u32 {
        let Some((index, gen)) = smros_cap_id_decode_body!(id, self.nodes.len()) else {
            return u32::MAX;
        };
        let node = self.nodes[index];
        if node.gen != gen || node.state == CAP_STATE_FREE {
            return u32::MAX;
        }
        node.object
    }

    pub fn audit(&self) -> Result<CapAuditStats, CapError> {
        if self.residuals_still_present() {
            return Err(CapError::BadState);
        }
        let free = self.free_chain()?;
        let mut states: Vec<u8> = Vec::new();
        let mut retired = 0usize;
        let mut index = 0usize;
        while index < self.nodes.len() {
            let node = self.nodes[index];
            states.push(node.state as u8);
            if node.retired {
                retired += 1;
                if node.state != CAP_STATE_FREE || chain_contains(&free, index as u32) {
                    return Err(CapError::Corrupt);
                }
            }
            let on_free = chain_contains(&free, index as u32);
            if node.state == CAP_STATE_FREE {
                if !node.retired && !on_free {
                    return Err(CapError::Corrupt);
                }
            } else if on_free {
                return Err(CapError::Corrupt);
            }
            index += 1;
        }
        let mut fuel = self.fuel();
        index = 0;
        while index < self.nodes.len() {
            let node = self.nodes[index];
            let has_parent = node.parent != CAP_LINK_NONE;
            let (parent_state, parent_rights, parent_depth) = if has_parent {
                if node.parent as usize >= self.nodes.len() {
                    return Err(CapError::Corrupt);
                }
                let parent = self.nodes[node.parent as usize];
                (parent.state as u8, parent.rights, parent.depth)
            } else {
                (0u8, 0u32, 0u16)
            };
            let local_ok = smros_cap_audit_node_body!(
                node.state as u8,
                node.retired,
                node.slot_refs,
                node.children,
                node.depth,
                node.parent,
                node.rights,
                parent_state,
                parent_rights,
                parent_depth,
                has_parent
            );
            if !local_ok {
                return Err(CapError::Corrupt);
            }
            if node.state != CAP_STATE_FREE {
                let seen = self.walk_children(index as u32, &mut fuel)?;
                if seen != node.children {
                    return Err(CapError::Corrupt);
                }
            }
            index += 1;
        }
        let live = smros_cap_count_state_body!(smros_plain_expr, states, 1u8, i, n, []);
        let revoked = smros_cap_count_state_body!(smros_plain_expr, states, 2u8, i, n, []);
        let zombie = smros_cap_count_state_body!(smros_plain_expr, states, 3u8, i, n, []);
        if live + revoked + zombie != self.used {
            return Err(CapError::Corrupt);
        }
        if self.used + free.len() + retired != self.nodes.len() {
            return Err(CapError::Corrupt);
        }
        Ok(CapAuditStats {
            nodes: self.nodes.len(),
            live,
            zombie,
            revoked,
            free: free.len(),
            retired,
        })
    }

    fn fuel(&self) -> usize {
        let doubled = self.nodes.len().saturating_mul(2);
        if doubled == 0 {
            1
        } else {
            doubled
        }
    }

    fn require_live(&self, id: CapId) -> Result<usize, CapError> {
        let index = self.require_held(id)?;
        if self.nodes[index].state != CAP_STATE_LIVE {
            return Err(CapError::BadState);
        }
        Ok(index)
    }

    fn require_held(&self, id: CapId) -> Result<usize, CapError> {
        let Some((index, gen)) = smros_cap_id_decode_body!(id, self.nodes.len()) else {
            return Err(CapError::BadHandle);
        };
        let node = self.nodes[index];
        if node.gen != gen || node.state == CAP_STATE_FREE {
            return Err(CapError::BadHandle);
        }
        Ok(index)
    }

    pub fn close_ready(&self, id: CapId) -> Result<(), CapError> {
        if id == CAP_NONE {
            return Ok(());
        }
        self.close_precheck(id)
    }

    fn close_precheck(&self, id: CapId) -> Result<(), CapError> {
        let index = self.require_held(id)?;
        let node = self.nodes[index];
        if node.slot_refs == 0 {
            return Err(CapError::BadState);
        }
        if node.slot_refs > 1 || node.children > 0 {
            return Ok(());
        }
        self.free_precheck(index as u32)?;
        let mut parent = node.parent;
        let mut seen = 0usize;
        while parent != CAP_LINK_NONE {
            if seen >= self.nodes.len() || parent as usize >= self.nodes.len() {
                return Err(CapError::Corrupt);
            }
            seen += 1;
            let ancestor = self.nodes[parent as usize];
            if ancestor.children == 0 {
                return Err(CapError::Corrupt);
            }
            let next_children = ancestor.children - 1;
            let cascade = ancestor.slot_refs == 0
                && next_children == 0
                && (ancestor.state == CAP_STATE_ZOMBIE || ancestor.state == CAP_STATE_REVOKED);
            if !cascade {
                return Ok(());
            }
            self.free_precheck(parent)?;
            parent = ancestor.parent;
        }
        Ok(())
    }

    fn free_precheck(&self, index: u32) -> Result<(), CapError> {
        if index as usize >= self.nodes.len() || self.used == 0 {
            return Err(CapError::Corrupt);
        }
        let node = self.nodes[index as usize];
        if node.state == CAP_STATE_FREE || node.retired {
            return Err(CapError::Corrupt);
        }
        if node.parent != CAP_LINK_NONE {
            if node.parent as usize >= self.nodes.len()
                || self.nodes[node.parent as usize].children == 0
            {
                return Err(CapError::Corrupt);
            }
        }
        if node.prev_sibling != CAP_LINK_NONE && node.prev_sibling as usize >= self.nodes.len() {
            return Err(CapError::Corrupt);
        }
        if node.next_sibling != CAP_LINK_NONE && node.next_sibling as usize >= self.nodes.len() {
            return Err(CapError::Corrupt);
        }
        Ok(())
    }

    // Sibling-unlink free. `revoke` does not call this. Comments in the
    // shadow model still name it, so the method stays. The proof does not
    // cover this body.
    #[allow(dead_code)]
    fn free_node(&mut self, index: u32) -> Result<(), CapError> {
        self.free_precheck(index)?;
        let node = self.nodes[index as usize];
        if node.prev_sibling != CAP_LINK_NONE {
            self.nodes[node.prev_sibling as usize].next_sibling = node.next_sibling;
        } else if node.parent != CAP_LINK_NONE {
            self.nodes[node.parent as usize].first_child = node.next_sibling;
        }
        if node.next_sibling != CAP_LINK_NONE {
            self.nodes[node.next_sibling as usize].prev_sibling = node.prev_sibling;
        }
        if node.parent != CAP_LINK_NONE {
            self.nodes[node.parent as usize].children -= 1;
        }
        let stepped = smros_cap_gen_step_body!(node.gen, CAP_GEN_MAX);
        match stepped {
            None => {
                let mut cleared = blank_node(node.gen);
                cleared.retired = true;
                self.nodes[index as usize] = cleared;
            }
            Some(next_gen) => {
                let mut cleared = blank_node(next_gen);
                cleared.next_free = self.free_head;
                self.nodes[index as usize] = cleared;
                self.free_head = index;
            }
        }
        self.used -= 1;
        Ok(())
    }

    // Ancestor walk used with `free_node`. `revoke` does not call this.
    // The proof does not cover this body.
    #[allow(dead_code)]
    fn cascade(&mut self, mut parent: u32) -> Result<(), CapError> {
        let mut steps = 0usize;
        let fuel = self.fuel();
        while parent != CAP_LINK_NONE {
            if steps >= fuel || parent as usize >= self.nodes.len() {
                return Err(CapError::Corrupt);
            }
            steps += 1;
            let node = self.nodes[parent as usize];
            if node.slot_refs != 0 || node.children != 0 {
                return Ok(());
            }
            if node.state != CAP_STATE_ZOMBIE && node.state != CAP_STATE_REVOKED {
                return Ok(());
            }
            let grand = node.parent;
            self.free_node(parent)?;
            parent = grand;
        }
        Ok(())
    }

    fn collect_subtree(&self, root: u32) -> Result<Vec<u32>, CapError> {
        if root as usize >= self.nodes.len() {
            return Err(CapError::Corrupt);
        }
        let fuel_cap = self.fuel();
        let mut out: Vec<u32> = Vec::new();
        let mut stack: Vec<u32> = Vec::new();
        stack.push(root);
        let mut pops = 0usize;
        while let Some(idx) = stack.pop() {
            if pops >= fuel_cap || idx as usize >= self.nodes.len() {
                return Err(CapError::Corrupt);
            }
            pops += 1;
            out.push(idx);
            let mut child = self.nodes[idx as usize].first_child;
            let mut walked = 0usize;
            while child != CAP_LINK_NONE {
                if walked >= fuel_cap || child as usize >= self.nodes.len() {
                    return Err(CapError::Corrupt);
                }
                walked += 1;
                stack.push(child);
                child = self.nodes[child as usize].next_sibling;
            }
        }
        Ok(out)
    }

    // Older reclaim loop. `revoke` expands the shared reclaim macro instead.
    // The proof does not cover this body.
    #[allow(dead_code)]
    fn reclaim_revoked(&mut self, subtree: &[u32]) -> Result<(), CapError> {
        let mut steps = 0usize;
        let fuel = self.fuel();
        loop {
            if steps >= fuel {
                return Err(CapError::Corrupt);
            }
            steps += 1;
            let mut victim: Option<u32> = None;
            let mut cursor = 0usize;
            while cursor < subtree.len() {
                let idx = subtree[cursor];
                cursor += 1;
                if idx as usize >= self.nodes.len() {
                    return Err(CapError::Corrupt);
                }
                let node = self.nodes[idx as usize];
                if node.state != CAP_STATE_REVOKED {
                    continue;
                }
                let decision = smros_cap_release_decision_body!(node.slot_refs, node.children);
                if decision == 1 {
                    victim = Some(idx);
                    break;
                }
            }
            let Some(idx) = victim else {
                return Ok(());
            };
            let parent = self.nodes[idx as usize].parent;
            self.free_node(idx)?;
            self.cascade(parent)?;
        }
    }

    fn walk_children(&self, parent: u32, fuel: &mut usize) -> Result<u32, CapError> {
        let mut child = self.nodes[parent as usize].first_child;
        let mut prev = CAP_LINK_NONE;
        let mut seen = 0u32;
        while child != CAP_LINK_NONE {
            if *fuel == 0 || child as usize >= self.nodes.len() {
                return Err(CapError::Corrupt);
            }
            *fuel -= 1;
            let child_node = self.nodes[child as usize];
            if child_node.parent != parent
                || child_node.prev_sibling != prev
                || child_node.state == CAP_STATE_FREE
            {
                return Err(CapError::Corrupt);
            }
            prev = child;
            child = child_node.next_sibling;
            seen += 1;
        }
        Ok(seen)
    }

    fn free_chain(&self) -> Result<Vec<u32>, CapError> {
        let mut out: Vec<u32> = Vec::new();
        let mut cur = self.free_head;
        let mut steps = 0usize;
        let fuel = self.fuel();
        while cur != CAP_LINK_NONE {
            if steps >= fuel || cur as usize >= self.nodes.len() || chain_contains(&out, cur) {
                return Err(CapError::Corrupt);
            }
            steps += 1;
            let node = self.nodes[cur as usize];
            if node.state != CAP_STATE_FREE || node.retired {
                return Err(CapError::Corrupt);
            }
            out.push(cur);
            cur = node.next_free;
        }
        Ok(out)
    }
}

fn chain_contains(chain: &[u32], index: u32) -> bool {
    let mut cursor = 0usize;
    while cursor < chain.len() {
        if chain[cursor] == index {
            return true;
        }
        cursor += 1;
    }
    false
}
