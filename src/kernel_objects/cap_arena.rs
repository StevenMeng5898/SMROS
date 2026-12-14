// Capability arena and derivation tree. Ordinary Rust: the loops stay here.
// The kernel compiles this file and does not call it yet.

macro_rules! smros_plain_expr {
    ($e:expr) => {
        $e
    };
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CapState {
    Free = 0,
    Live = 1,
    Revoked = 2,
    Zombie = 3,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CapNode {
    pub gen: u32,
    pub retired: bool,
    pub state: CapState,
    pub koid: u64,
    pub object: u32,
    pub otype: u8,
    pub rights: u32,
    pub owner: u32,
    pub parent: u32,
    pub first_child: u32,
    pub next_sibling: u32,
    pub prev_sibling: u32,
    pub children: u32,
    pub slot_refs: u16,
    pub depth: u16,
    pub next_free: u32,
}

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
}

impl CapNode {
    fn blank(gen: u32) -> Self {
        Self {
            gen,
            retired: false,
            state: CapState::Free,
            koid: 0,
            object: 0,
            otype: 0,
            rights: 0,
            owner: 0,
            parent: CAP_LINK_NONE,
            first_child: CAP_LINK_NONE,
            next_sibling: CAP_LINK_NONE,
            prev_sibling: CAP_LINK_NONE,
            children: 0,
            slot_refs: 0,
            depth: 0,
            next_free: CAP_LINK_NONE,
        }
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
        let index = self.alloc_index()?;
        let gen = self.nodes[index as usize].gen;
        let mut node = CapNode::blank(gen);
        node.state = CapState::Live;
        node.koid = koid;
        node.object = object;
        node.otype = otype;
        node.rights = rights;
        node.owner = owner;
        node.slot_refs = 1;
        self.nodes[index as usize] = node;
        self.used += 1;
        Ok(smros_cap_id_encode_body!(index, gen))
    }

    pub fn derive(&mut self, parent: CapId, rights: u32, owner: u32) -> Result<CapId, CapError> {
        let parent_index = self.require_live(parent)?;
        let parent_node = self.nodes[parent_index];
        if !smros_ko_rights_subset_body!(rights, parent_node.rights) {
            return Err(CapError::AccessDenied);
        }
        if parent_node.depth == u16::MAX || parent_node.children == u32::MAX {
            return Err(CapError::Corrupt);
        }
        let index = self.alloc_index()?;
        let gen = self.nodes[index as usize].gen;
        let old_first = parent_node.first_child;
        let mut node = CapNode::blank(gen);
        node.state = CapState::Live;
        node.koid = parent_node.koid;
        node.object = parent_node.object;
        node.otype = parent_node.otype;
        node.rights = rights;
        node.owner = owner;
        node.parent = parent_index as u32;
        node.slot_refs = 1;
        node.depth = parent_node.depth + 1;
        node.next_sibling = old_first;
        self.nodes[index as usize] = node;
        if old_first != CAP_LINK_NONE {
            self.nodes[old_first as usize].prev_sibling = index;
        }
        self.nodes[parent_index].first_child = index;
        self.nodes[parent_index].children += 1;
        self.used += 1;
        Ok(smros_cap_id_encode_body!(index, gen))
    }

    pub fn close(&mut self, id: CapId) -> Result<(), CapError> {
        // Reject before any write. A later Err would leave the handle table
        // and the arena disagreeing if the caller had already dropped the slot.
        self.close_precheck(id)?;
        let index = self.require_held(id)?;
        let node = self.nodes[index];
        if node.slot_refs == 0 {
            return Err(CapError::BadState);
        }
        let slot_refs_after = node.slot_refs - 1;
        let decision = smros_cap_release_decision_body!(slot_refs_after, node.children);
        if decision == 0 {
            self.nodes[index].slot_refs = slot_refs_after;
            return Ok(());
        }
        if decision == 2 {
            self.nodes[index].slot_refs = slot_refs_after;
            if node.state == CapState::Live {
                self.nodes[index].state = CapState::Zombie;
            }
            return Ok(());
        }
        if decision != 1 {
            return Err(CapError::Corrupt);
        }
        let parent = node.parent;
        self.free_node(index as u32)?;
        self.cascade(parent)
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
            if state == CapState::Live || state == CapState::Zombie {
                self.nodes[idx as usize].state = CapState::Revoked;
                revoked += 1;
            }
        }
        self.reclaim_revoked(&subtree)?;
        Ok(revoked)
    }

    pub fn set_owner(&mut self, id: CapId, owner: u32) -> Result<(), CapError> {
        let index = self.require_live(id)?;
        self.nodes[index].owner = owner;
        Ok(())
    }

    pub fn live_parent_facts(&self, id: CapId) -> Option<(CapView, u16, u32)> {
        let (index, gen) = smros_cap_id_decode_body!(id, self.nodes.len())?;
        let node = self.nodes[index];
        if node.gen != gen || node.state != CapState::Live {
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
        if node.gen != gen || node.state != CapState::Live {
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
                if node.state != CapState::Free || chain_contains(&free, index as u32) {
                    return Err(CapError::Corrupt);
                }
            }
            let on_free = chain_contains(&free, index as u32);
            if node.state == CapState::Free {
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
            if node.state != CapState::Free {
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

    fn alloc_index(&mut self) -> Result<u32, CapError> {
        if self.free_head != CAP_LINK_NONE {
            let index = self.free_head;
            if index as usize >= self.nodes.len() {
                return Err(CapError::Corrupt);
            }
            let node = self.nodes[index as usize];
            if node.retired || node.state != CapState::Free {
                return Err(CapError::Corrupt);
            }
            self.free_head = node.next_free;
            self.nodes[index as usize].next_free = CAP_LINK_NONE;
            return Ok(index);
        }
        if self.nodes.len() >= self.limit || self.nodes.len() >= u32::MAX as usize {
            return Err(CapError::NoMemory);
        }
        self.nodes.try_reserve(1).map_err(|_| CapError::NoMemory)?;
        let index = self.nodes.len() as u32;
        self.nodes.push(CapNode::blank(1));
        Ok(index)
    }

    fn require_live(&self, id: CapId) -> Result<usize, CapError> {
        let index = self.require_held(id)?;
        if self.nodes[index].state != CapState::Live {
            return Err(CapError::BadState);
        }
        Ok(index)
    }

    fn require_held(&self, id: CapId) -> Result<usize, CapError> {
        let Some((index, gen)) = smros_cap_id_decode_body!(id, self.nodes.len()) else {
            return Err(CapError::BadHandle);
        };
        let node = self.nodes[index];
        if node.gen != gen || node.state == CapState::Free {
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
                && (ancestor.state == CapState::Zombie || ancestor.state == CapState::Revoked);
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
        if node.state == CapState::Free || node.retired {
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
                let mut cleared = CapNode::blank(node.gen);
                cleared.retired = true;
                self.nodes[index as usize] = cleared;
            }
            Some(next_gen) => {
                let mut cleared = CapNode::blank(next_gen);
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
            if node.state != CapState::Zombie && node.state != CapState::Revoked {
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
                if node.state != CapState::Revoked {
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
                || child_node.state == CapState::Free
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
            if node.state != CapState::Free || node.retired {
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
