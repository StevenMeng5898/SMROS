// Capability arena and derivation tree. Ordinary Rust: the loops stay here.
// The kernel compiles this file and does not call it yet.

macro_rules! smros_plain_expr {
    ($e:expr) => {
        $e
    };
}

include!("cap_shadow_model_types.rs");
include!("cap_shadow_model_shared.rs");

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

static CAP_CLOSE_MANY_FAULTS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

pub fn arm_cap_close_many_fault(count: u32) {
    CAP_CLOSE_MANY_FAULTS.store(count, core::sync::atomic::Ordering::Relaxed);
}

fn take_close_fault() -> bool {
    let current = CAP_CLOSE_MANY_FAULTS.load(core::sync::atomic::Ordering::Relaxed);
    if current == 0 {
        false
    } else {
        CAP_CLOSE_MANY_FAULTS.store(current - 1, core::sync::atomic::Ordering::Relaxed);
        true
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
        let mut slots = Vec::new();
        let admitted = smros_cap_model_mint_body!(
            smros_plain_expr,
            self.nodes,
            slots,
            &mut self.free_head,
            self.limit,
            owner,
            0u32,
            koid,
            object,
            otype,
            rights
        );
        if !admitted {
            return Err(self.alloc_failure());
        }
        self.recompute_used();
        self.rebuild_links();
        let cap = slots[0].cap;
        let Some((index, gen)) = smros_cap_id_decode_body!(cap, self.nodes.len()) else {
            return Err(CapError::Corrupt);
        };
        if smros_cap_id_encode_body!(index as u32, gen) != cap {
            return Err(CapError::Corrupt);
        }
        Ok(cap)
    }

    pub fn derive(&mut self, parent: CapId, rights: u32, owner: u32) -> Result<CapId, CapError> {
        let parent_index = self.require_live(parent)?;
        let parent_node = self.nodes[parent_index];
        let mut slots = Vec::new();
        slots.push(self.shadow_slot(parent_node.owner, 0, parent, parent_node));
        let admitted = smros_cap_model_derive_body!(
            smros_plain_expr,
            self.nodes,
            slots,
            &mut self.free_head,
            self.limit,
            0usize,
            owner,
            1u32,
            rights
        );
        if !admitted {
            return Err(self.derive_failure(parent, rights));
        }
        self.recompute_used();
        self.rebuild_links();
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

    pub fn revoke(&mut self, id: CapId, keep_root: bool) -> Result<u32, CapError> {
        let index = self.require_held(id)?;
        let subtree = self.collect_subtree(index as u32)?;
        let mut revoked = 0u32;
        let mut cursor = 0usize;
        while cursor < subtree.len() {
            let idx = subtree[cursor];
            cursor += 1;
            if keep_root && idx == index as u32 {
                continue;
            }
            let state = self.nodes[idx as usize].state;
            if state == CAP_STATE_LIVE || state == CAP_STATE_ZOMBIE {
                self.nodes[idx as usize].state = CAP_STATE_REVOKED;
                revoked += 1;
            }
        }
        self.reclaim_revoked(&subtree)?;
        self.rebuild_links();
        Ok(revoked)
    }

    pub fn set_owner(&mut self, id: CapId, owner: u32) -> Result<(), CapError> {
        let index = self.require_live(id)?;
        let node = self.nodes[index];
        let mut slots = Vec::new();
        slots.push(self.shadow_slot(node.owner, 0, id, node));
        let moved = smros_cap_model_transfer_body!(
            smros_plain_expr, self.nodes, slots, 0usize, node.owner, owner
        );
        if !moved {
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
        cursor = 0;
        while cursor < unique.len() {
            let id = unique[cursor];
            let node = self.node_of(id);
            slots.push(self.shadow_slot(1, cursor as u32, id, node));
            cursor += 1;
        }
        let expected = slots.len();
        let closed = smros_cap_model_release_pid_body!(
            smros_plain_expr,
            self.nodes,
            slots,
            &mut self.free_head,
            1u32,
            g,
            bound,
            [],
            [],
            j,
            [],
            ci,
            []
        );
        if closed != expected {
            self.note_residuals(&unique);
            return Err(CapError::BadState);
        }
        self.recompute_used();
        self.rebuild_links();
        Ok(())
    }

    fn shadow_slot(&self, pid: u32, handle: u32, cap: CapId, node: CapModelNode) -> CapShadowSlot {
        CapShadowSlot {
            pid,
            handle,
            cap,
            koid: node.koid,
            object: node.object,
            otype: node.otype,
            rights: node.rights,
        }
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

    fn recompute_used(&mut self) {
        let mut used = 0usize;
        let mut index = 0usize;
        while index < self.nodes.len() {
            if self.nodes[index].present {
                used += 1;
            }
            index += 1;
        }
        self.used = used;
    }

    fn rebuild_links(&mut self) {
        let mut index = 0usize;
        while index < self.nodes.len() {
            self.nodes[index].first_child = CAP_LINK_NONE;
            self.nodes[index].next_sibling = CAP_LINK_NONE;
            self.nodes[index].prev_sibling = CAP_LINK_NONE;
            index += 1;
        }
        index = 0;
        while index < self.nodes.len() {
            let parent = self.nodes[index].parent;
            if self.nodes[index].present && parent != CAP_LINK_NONE && (parent as usize) < self.nodes.len()
            {
                let old_first = self.nodes[parent as usize].first_child;
                self.nodes[index].next_sibling = old_first;
                self.nodes[index].prev_sibling = CAP_LINK_NONE;
                if old_first != CAP_LINK_NONE {
                    self.nodes[old_first as usize].prev_sibling = index as u32;
                }
                self.nodes[parent as usize].first_child = index as u32;
            }
            index += 1;
        }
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

    pub fn audit(&self) -> Result<CapAuditStats, CapError> {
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
