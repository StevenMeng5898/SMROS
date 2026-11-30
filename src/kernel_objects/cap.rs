//! Kernel object ids, the capability arena, and the audit ring.
//!
//! Every global in this module sits behind `cap_lock`.

include!("cap_logic_shared.rs");

use super::cap_cdt::{
    cap_close, cap_create_root, cap_derive, cap_koid, cap_live, cap_revoke, cap_rights, CapError,
    CapNode,
};
use super::cap_lock::CapLock;

pub use super::cap_cdt::CAP_RIGHT_DUPLICATE;

const ARENA_LEN: usize = 1024;
const AUDIT_LEN: usize = 64;

#[derive(Clone, Copy)]
pub struct AuditRecord {
    pub seq: u64,
    pub op: u8,
    pub cap: u64,
    pub koid: u64,
    pub rights: u64,
    pub result: u8,
}

struct CapGlobals {
    next_koid: u64,
    slots: [CapNode; ARENA_LEN],
    audit: [AuditRecord; AUDIT_LEN],
    audit_seq: u64,
    audit_written: u64,
    audit_dropped: u64,
}

const fn empty_slots() -> [CapNode; ARENA_LEN] {
    [CapNode::empty(); ARENA_LEN]
}

const fn empty_audit() -> [AuditRecord; AUDIT_LEN] {
    [AuditRecord {
        seq: 0,
        op: 0,
        cap: 0,
        koid: 0,
        rights: 0,
        result: 0,
    }; AUDIT_LEN]
}

static CAPS: CapLock<CapGlobals> = CapLock::new(CapGlobals {
    next_koid: KOID_FIRST,
    slots: empty_slots(),
    audit: empty_audit(),
    audit_seq: 0,
    audit_written: 0,
    audit_dropped: 0,
});

pub const AUDIT_DERIVE: u8 = 1;
pub const AUDIT_CLOSE: u8 = 2;
pub const AUDIT_REVOKE: u8 = 3;
pub const AUDIT_CREATE: u8 = 4;

fn audit(globals: &mut CapGlobals, op: u8, cap: u64, koid: u64, rights: u64, result: u8) {
    globals.audit_seq = globals.audit_seq.saturating_add(1);
    let record = AuditRecord {
        seq: globals.audit_seq,
        op,
        cap,
        koid,
        rights,
        result,
    };
    if globals.audit_written == u64::MAX {
        globals.audit_dropped = globals.audit_dropped.saturating_add(1);
        return;
    }
    let index = (globals.audit_written as usize) % AUDIT_LEN;
    globals.audit[index] = record;
    globals.audit_written = globals.audit_written.saturating_add(1);
}

/// Next never-reused object id. Panics when the injective range is exhausted.
pub fn alloc_koid() -> u64 {
    let mut globals = CAPS.lock();
    let Some(koid) = smros_cap_koid_step_body!(globals.next_koid) else {
        panic!("koid space exhausted");
    };
    globals.next_koid = koid + 1;
    koid
}

pub fn object_key_for_koid(koid: u64) -> u32 {
    match smros_cap_koid_step_body!(koid) {
        Some(koid) => koid as u32,
        None => panic!("koid is outside the object-key range"),
    }
}

const KNOWN_RIGHTS: u64 = 0x03ff_ffff;

pub fn cap_root(koid: u64, rights: u64, owner: u64) -> Result<u64, CapError> {
    let mut globals = CAPS.lock();
    let id = cap_create_root(&mut globals.slots, koid, rights, owner);
    let result = if id.is_ok() { 0 } else { 1 };
    audit(&mut globals, AUDIT_CREATE, id.unwrap_or(0), koid, rights, result);
    id
}

pub fn cap_mint(parent: u64, requested: u64, owner: u64) -> Result<u64, CapError> {
    let mut globals = CAPS.lock();
    let koid = cap_koid(&globals.slots, parent).unwrap_or(0);
    let id = cap_derive(&mut globals.slots, parent, requested, KNOWN_RIGHTS, owner);
    let result = if id.is_ok() { 0 } else { 1 };
    audit(&mut globals, AUDIT_DERIVE, id.unwrap_or(parent), koid, requested, result);
    id
}

pub fn cap_drop(id: u64) -> Result<(), CapError> {
    let mut globals = CAPS.lock();
    let koid = cap_koid(&globals.slots, id).unwrap_or(0);
    let result = cap_close(&mut globals.slots, id);
    audit(&mut globals, AUDIT_CLOSE, id, koid, 0, if result.is_ok() { 0 } else { 1 });
    result
}

pub fn cap_kill(id: u64, flags: u32) -> Result<u32, CapError> {
    let mut globals = CAPS.lock();
    let koid = cap_koid(&globals.slots, id).unwrap_or(0);
    let result = cap_revoke(&mut globals.slots, id, flags);
    let code = if result.is_ok() { 0 } else { 1 };
    audit(&mut globals, AUDIT_REVOKE, id, koid, flags as u64, code);
    result
}

pub fn cap_is_live(id: u64) -> bool {
    let globals = CAPS.lock();
    cap_live(&globals.slots, id)
}

pub fn cap_held_rights(id: u64) -> Option<u64> {
    let globals = CAPS.lock();
    cap_rights(&globals.slots, id)
}

pub fn audit_len() -> usize {
    let globals = CAPS.lock();
    core::cmp::min(globals.audit_written as usize, AUDIT_LEN)
}

pub fn audit_record(index_from_oldest_kept: usize) -> Option<AuditRecord> {
    let globals = CAPS.lock();
    let kept = core::cmp::min(globals.audit_written, AUDIT_LEN as u64) as usize;
    if index_from_oldest_kept >= kept {
        return None;
    }
    let start = globals.audit_written.saturating_sub(kept as u64);
    let index = (start as usize + index_from_oldest_kept) % AUDIT_LEN;
    Some(globals.audit[index])
}

pub fn audit_dropped() -> u64 {
    CAPS.lock().audit_dropped
}

pub fn audit_append_for_test(op: u8) -> u64 {
    let mut globals = CAPS.lock();
    audit(&mut globals, op, 1, 1, 0, 0);
    globals.audit_seq
}
