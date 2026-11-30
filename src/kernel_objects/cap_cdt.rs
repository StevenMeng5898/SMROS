// Capability derivation tree on a caller-provided slot slice.
// Slot 0 is unused so cap id 0 means "none". The kernel arena and the host
// tests both call these functions. Freeing a node with children is refused:
// close turns it into a zombie until the last child is gone.

pub const CAP_NONE: u64 = 0;
pub const CAP_EMPTY: u8 = 0;
pub const CAP_LIVE: u8 = 1;
pub const CAP_REVOKED: u8 = 2;
pub const CAP_ZOMBIE: u8 = 3;
pub const CAP_RETIRED: u8 = 4;
pub const CAP_GEN_MAX: u32 = u32::MAX;
pub const CAP_REVOKE_SELF: u32 = 1;

pub const CAP_RIGHT_DUPLICATE: u64 = 1 << 0;
pub const CAP_RIGHT_TRANSFER: u64 = 1 << 1;
pub const CAP_RIGHT_READ: u64 = 1 << 2;
pub const CAP_RIGHT_WRITE: u64 = 1 << 3;
pub const CAP_RIGHT_EXECUTE: u64 = 1 << 4;
pub const CAP_RIGHT_MAP: u64 = 1 << 5;
pub const CAP_RIGHT_INSPECT: u64 = 1 << 15;
pub const CAP_RIGHT_REVOKE: u64 = 1 << 25;
pub const CAP_SAME_RIGHTS: u64 = 1 << 63;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CapNode {
    pub koid: u64,
    pub rights: u64,
    pub gen: u32,
    pub owner: u64,
    pub parent: u64,
    pub first_child: u64,
    pub next_sibling: u64,
    pub prev_sibling: u64,
    pub state: u8,
    pub child_count: u32,
    pub handle_refs: u16,
    pub revoking: bool,
}

impl CapNode {
    pub const fn empty() -> Self {
        Self {
            koid: 0,
            rights: 0,
            gen: 1,
            owner: 0,
            parent: CAP_NONE,
            first_child: CAP_NONE,
            next_sibling: CAP_NONE,
            prev_sibling: CAP_NONE,
            state: CAP_EMPTY,
            child_count: 0,
            handle_refs: 0,
            revoking: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapError {
    Missing,
    Denied,
    BadState,
    Full,
    BadRights,
}

pub fn cap_pack(index: u32, gen: u32) -> u64 {
    ((index as u64) << 32) | (gen as u64)
}

pub fn cap_index(id: u64) -> u32 {
    (id >> 32) as u32
}

pub fn cap_generation(id: u64) -> u32 {
    id as u32
}

pub fn rights_subset(child: u64, parent: u64) -> bool {
    child & !parent == 0
}

pub fn attenuate(parent: u64, requested: u64, known: u64) -> Option<u64> {
    let requested = if requested == CAP_SAME_RIGHTS {
        parent
    } else {
        requested
    };
    if rights_subset(requested, parent) && rights_subset(requested, known) {
        Some(requested)
    } else {
        None
    }
}

/// POSIX errno for a capability failure. Missing or unreadable -> EBADF (9).
/// A write/map that the rights refuse -> EACCES (13).
pub fn cap_error_errno(missing: bool, write_denied: bool) -> u32 {
    if missing {
        9
    } else if write_denied {
        13
    } else {
        0
    }
}

pub fn open_flag_rights(readable: bool, writable: bool, executable: bool) -> u64 {
    let mut rights = CAP_RIGHT_INSPECT;
    if readable {
        rights |= CAP_RIGHT_READ;
    }
    if writable {
        rights |= CAP_RIGHT_WRITE;
    }
    if executable {
        rights |= CAP_RIGHT_EXECUTE | CAP_RIGHT_MAP;
    }
    rights
}

fn slot<'a>(slots: &'a [CapNode], id: u64) -> Option<&'a CapNode> {
    let index = cap_index(id) as usize;
    let node = slots.get(index)?;
    if index == 0 || node.gen != cap_generation(id) || node.state == CAP_EMPTY || node.state == CAP_RETIRED {
        return None;
    }
    Some(node)
}

fn slot_mut<'a>(slots: &'a mut [CapNode], id: u64) -> Option<&'a mut CapNode> {
    let index = cap_index(id) as usize;
    if index == 0 || index >= slots.len() {
        return None;
    }
    if slots[index].gen != cap_generation(id)
        || slots[index].state == CAP_EMPTY
        || slots[index].state == CAP_RETIRED
    {
        return None;
    }
    Some(&mut slots[index])
}

fn alloc_slot(slots: &mut [CapNode]) -> Result<u64, CapError> {
    let index = slots
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, node)| node.state == CAP_EMPTY)
        .map(|(index, _)| index)
        .ok_or(CapError::Full)?;
    let gen = slots[index].gen;
    if gen == 0 || gen == CAP_GEN_MAX {
        slots[index].state = CAP_RETIRED;
        return Err(CapError::Full);
    }
    Ok(cap_pack(index as u32, gen))
}

fn link_child(slots: &mut [CapNode], parent: u64, child: u64) {
    let parent_index = cap_index(parent) as usize;
    let previous = slots[parent_index].first_child;
    slots[parent_index].first_child = child;
    slots[parent_index].child_count = slots[parent_index].child_count.saturating_add(1);
    let child_index = cap_index(child) as usize;
    slots[child_index].parent = parent;
    slots[child_index].next_sibling = previous;
    slots[child_index].prev_sibling = CAP_NONE;
    if previous != CAP_NONE {
        let previous_index = cap_index(previous) as usize;
        slots[previous_index].prev_sibling = child;
    }
}

fn unlink_child(slots: &mut [CapNode], child: u64) {
    let child_index = cap_index(child) as usize;
    let parent = slots[child_index].parent;
    let prev = slots[child_index].prev_sibling;
    let next = slots[child_index].next_sibling;
    if prev != CAP_NONE {
        let prev_index = cap_index(prev) as usize;
        if prev_index < slots.len() {
            slots[prev_index].next_sibling = next;
        }
    } else if parent != CAP_NONE {
        let parent_index = cap_index(parent) as usize;
        if parent_index < slots.len() && slots[parent_index].first_child == child {
            slots[parent_index].first_child = next;
        }
    }
    if next != CAP_NONE {
        let next_index = cap_index(next) as usize;
        if next_index < slots.len() {
            slots[next_index].prev_sibling = prev;
        }
    }
    if parent != CAP_NONE {
        let parent_index = cap_index(parent) as usize;
        if parent_index < slots.len() {
            slots[parent_index].child_count = slots[parent_index].child_count.saturating_sub(1);
        }
    }
    slots[child_index].parent = CAP_NONE;
    slots[child_index].next_sibling = CAP_NONE;
    slots[child_index].prev_sibling = CAP_NONE;
}

fn free_node(slots: &mut [CapNode], id: u64) -> Result<(), CapError> {
    let index = cap_index(id) as usize;
    if slots[index].child_count != 0 || slots[index].first_child != CAP_NONE {
        return Err(CapError::BadState);
    }
    unlink_child(slots, id);
    let next_gen = slots[index].gen.saturating_add(1);
    let retired = next_gen == CAP_GEN_MAX;
    slots[index] = CapNode::empty();
    slots[index].gen = if retired { CAP_GEN_MAX } else { next_gen };
    slots[index].state = if retired { CAP_RETIRED } else { CAP_EMPTY };
    Ok(())
}

pub fn cap_create_root(
    slots: &mut [CapNode],
    koid: u64,
    rights: u64,
    owner: u64,
) -> Result<u64, CapError> {
    let id = alloc_slot(slots)?;
    let index = cap_index(id) as usize;
    slots[index].koid = koid;
    slots[index].rights = rights;
    slots[index].owner = owner;
    slots[index].state = CAP_LIVE;
    slots[index].handle_refs = 1;
    Ok(id)
}

pub fn cap_derive(
    slots: &mut [CapNode],
    parent: u64,
    requested: u64,
    known: u64,
    owner: u64,
) -> Result<u64, CapError> {
    let (koid, rights, revoking) = {
        let node = slot(slots, parent).ok_or(CapError::Missing)?;
        if node.state != CAP_LIVE || node.revoking {
            return Err(CapError::BadState);
        }
        if node.rights & CAP_RIGHT_DUPLICATE == 0 {
            return Err(CapError::Denied);
        }
        let rights = attenuate(node.rights, requested, known).ok_or(CapError::BadRights)?;
        (node.koid, rights, node.revoking)
    };
    if revoking {
        return Err(CapError::BadState);
    }
    let id = alloc_slot(slots)?;
    let index = cap_index(id) as usize;
    slots[index].koid = koid;
    slots[index].rights = rights;
    slots[index].owner = owner;
    slots[index].state = CAP_LIVE;
    slots[index].handle_refs = 1;
    link_child(slots, parent, id);
    Ok(id)
}

pub fn cap_close(slots: &mut [CapNode], id: u64) -> Result<(), CapError> {
    let state = slot(slots, id).ok_or(CapError::Missing)?.state;
    if state != CAP_LIVE && state != CAP_REVOKED && state != CAP_ZOMBIE {
        return Err(CapError::Missing);
    }
    let index = cap_index(id) as usize;
    slots[index].handle_refs = 0;
    if slots[index].child_count == 0 {
        let mut cursor = slots[index].parent;
        free_node(slots, id)?;
        while cursor != CAP_NONE {
            let parent_index = cap_index(cursor) as usize;
            if parent_index >= slots.len() {
                break;
            }
            let parent_state = slots[parent_index].state;
            if parent_state == CAP_ZOMBIE
                && slots[parent_index].child_count == 0
                && slots[parent_index].handle_refs == 0
            {
                let next = slots[parent_index].parent;
                free_node(slots, cursor)?;
                cursor = next;
            } else {
                break;
            }
        }
    } else if slots[index].state == CAP_LIVE {
        slots[index].state = CAP_ZOMBIE;
    }
    Ok(())
}

fn mark_revoked(slots: &mut [CapNode], id: u64, out: &mut u32) {
    let mut stack = [CAP_NONE; 64];
    let mut depth = 0usize;
    stack[depth] = id;
    depth += 1;
    while depth > 0 {
        depth -= 1;
        let current = stack[depth];
        let Some(node) = slot(slots, current) else {
            continue;
        };
        if node.state == CAP_LIVE || node.state == CAP_ZOMBIE {
            let index = cap_index(current) as usize;
            slots[index].state = CAP_REVOKED;
            slots[index].revoking = false;
            *out = out.saturating_add(1);
        }
        let mut child = slot(slots, current).map(|node| node.first_child).unwrap_or(CAP_NONE);
        while child != CAP_NONE {
            if depth < stack.len() {
                stack[depth] = child;
                depth += 1;
            }
            child = slot(slots, child).map(|node| node.next_sibling).unwrap_or(CAP_NONE);
        }
    }
}

pub fn cap_revoke(slots: &mut [CapNode], root: u64, flags: u32) -> Result<u32, CapError> {
    let node = slot(slots, root).ok_or(CapError::Missing)?;
    if node.state != CAP_LIVE && node.state != CAP_ZOMBIE {
        return Err(CapError::BadState);
    }
    if node.rights & CAP_RIGHT_REVOKE == 0 {
        return Err(CapError::Denied);
    }
    let index = cap_index(root) as usize;
    slots[index].revoking = true;
    let mut count = 0u32;
    let mut child = slots[index].first_child;
    while child != CAP_NONE {
        let next = slot(slots, child).map(|node| node.next_sibling).unwrap_or(CAP_NONE);
        mark_revoked(slots, child, &mut count);
        child = next;
    }
    if flags & CAP_REVOKE_SELF != 0 {
        if slots[index].state == CAP_LIVE || slots[index].state == CAP_ZOMBIE {
            slots[index].state = CAP_REVOKED;
            count = count.saturating_add(1);
        }
    }
    slots[index].revoking = false;
    Ok(count)
}

pub fn cap_live(slots: &[CapNode], id: u64) -> bool {
    slot(slots, id).is_some_and(|node| node.state == CAP_LIVE)
}

pub fn cap_rights(slots: &[CapNode], id: u64) -> Option<u64> {
    slot(slots, id).map(|node| node.rights)
}

pub fn cap_koid(slots: &[CapNode], id: u64) -> Option<u64> {
    slot(slots, id).map(|node| node.koid)
}

/// Every live descendant's rights are a subset of each ancestor's rights.
pub fn cap_attenuation_holds(slots: &[CapNode]) -> bool {
    for node in slots.iter().skip(1) {
        if node.state != CAP_LIVE && node.state != CAP_ZOMBIE && node.state != CAP_REVOKED {
            continue;
        }
        let mut parent = node.parent;
        let mut guard = 0u32;
        while parent != CAP_NONE {
            let Some(ancestor) = slot(slots, parent) else {
                return false;
            };
            if ancestor.koid != node.koid || !rights_subset(node.rights, ancestor.rights) {
                return false;
            }
            parent = ancestor.parent;
            guard = guard.saturating_add(1);
            if guard > 64 {
                return false;
            }
        }
    }
    true
}
