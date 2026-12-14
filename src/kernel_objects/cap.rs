//! Kernel object ids for the capability layer.
//!
//! M1 issues a monotonic koid. The koid counter is a lock-free atomic, so
//! taking an id never spins on `cap_lock` and is safe from IRQ context and
//! from a thread preempted on the same CPU. Later steps that hang
//! capabilities, revocation, and audit records off `cap_lock` must mask IRQs
//! and register a lock-order rank there.

include!("cap_logic_shared.rs");

#[macro_use]
#[allow(unused_macros)]
mod ko_rights_for_cap {
    include!("object_logic_shared.rs");
}

use alloc::vec::Vec;

use super::cap_lock::CapLock;

include!("cap_arena_logic_shared.rs");
include!("cap_arena.rs");
include!("cap_shadow_policy_logic_shared.rs");

use core::sync::atomic::{AtomicU64, Ordering};

static KOIDS: AtomicU64 = AtomicU64::new(KOID_FIRST);

/// Next never-reused object id. Panics when the injective range is exhausted.
pub fn alloc_koid() -> u64 {
    // One compare-exchange per id (`try_update` / AcqRel): a value is handed
    // out only by the CPU whose exchange moved `next` past it.
    match KOIDS.try_update(Ordering::AcqRel, Ordering::Acquire, |next| {
        smros_cap_koid_step_body!(next).map(|koid| koid + 1)
    }) {
        Ok(koid) => koid,
        Err(_) => panic!("koid space exhausted"),
    }
}

pub fn object_key_for_koid(koid: u64) -> u32 {
    match smros_cap_koid_step_body!(koid) {
        Some(koid) => koid as u32,
        None => panic!("koid is outside the object-key range"),
    }
}

static CAP_ARENA: CapLock<CapArena> = CapLock::new(CapArena::new(CAP_ARENA_LIMIT));
pub static CAP_SHADOW_MISMATCH: AtomicU64 = AtomicU64::new(0);
static CAP_RELEASE_FAULT: AtomicU64 = AtomicU64::new(0);

pub fn cap_release_faults() -> u64 {
    CAP_RELEASE_FAULT.load(Ordering::Relaxed)
}

pub fn note_cap_release_fault() {
    CAP_RELEASE_FAULT.fetch_add(1, Ordering::Relaxed);
}

fn cap_error_tag(error: CapError) -> u8 {
    match error {
        CapError::NoMemory => 0,
        CapError::BadHandle => 1,
        CapError::AccessDenied => 2,
        CapError::BadState => 3,
        CapError::Corrupt => 4,
    }
}

pub fn cap_error_namespace_tag(error: CapError) -> u8 {
    let tag = cap_error_tag(error);
    smros_cap_error_namespace_body!(tag)
}

pub fn cap_slot_drop_allowed(cap: CapId, arena_ok: bool) -> bool {
    smros_cap_close_slot_policy_body!(cap, arena_ok)
}

pub fn cap_shadow_fork_caps(
    parent_pid: u32,
    child_pid: u32,
    parent_caps: &[u64],
) -> Result<Vec<u64>, ()> {
    if parent_pid == child_pid {
        return Err(());
    }
    let mut slots = Vec::new();
    if slots.try_reserve(parent_caps.len().saturating_mul(2)).is_err() {
        return Err(());
    }
    let mut index = 0usize;
    while index < parent_caps.len() {
        slots.push(CapShadowSlot {
            pid: parent_pid,
            handle: index as u32,
            cap: parent_caps[index],
            koid: 0,
            object: 0,
            otype: 0,
            rights: 0,
        });
        index += 1;
    }
    let forked = smros_cap_model_fork_body!(
        smros_plain_expr, slots, parent_pid, child_pid, i, [], j, [], count, need, []
    );
    if !forked {
        return Err(());
    }
    let mut child_caps = Vec::new();
    if child_caps.try_reserve(parent_caps.len()).is_err() {
        return Err(());
    }
    let mut cursor = 0usize;
    while cursor < slots.len() {
        if slots[cursor].pid == child_pid {
            child_caps.push(slots[cursor].cap);
        }
        cursor += 1;
    }
    if child_caps.len() != parent_caps.len() {
        return Err(());
    }
    Ok(child_caps)
}

pub fn cap_mint_root(
    koid: u64,
    object: u32,
    otype: u8,
    rights: u32,
    owner: u32,
) -> Result<CapId, CapError> {
    CAP_ARENA
        .lock()
        .mint_root(koid, object, otype, rights, owner)
}

pub fn cap_derive(parent: CapId, rights: u32, owner: u32) -> Result<CapId, CapError> {
    CAP_ARENA.lock().derive(parent, rights, owner)
}

pub fn cap_close(id: CapId) -> Result<(), CapError> {
    CAP_ARENA.lock().close(id)
}

pub fn cap_set_owner(id: CapId, owner: u32) -> Result<(), CapError> {
    cap_set_owners(&[id], owner)
}

pub fn cap_set_owners(ids: &[CapId], owner: u32) -> Result<(), CapError> {
    let mut guard = CAP_ARENA.lock();
    let mut index = 0usize;
    while index < ids.len() {
        let id = ids[index];
        index += 1;
        if id == CAP_NONE {
            continue;
        }
        if guard.live_parent_facts(id).is_none() {
            return Err(CapError::BadHandle);
        }
    }
    index = 0;
    while index < ids.len() {
        let id = ids[index];
        index += 1;
        if id == CAP_NONE {
            continue;
        }
        guard.set_owner(id, owner)?;
    }
    Ok(())
}

pub fn cap_release_residuals_live() -> bool {
    CAP_ARENA.lock().residuals_still_present()
}

pub fn cap_get(id: CapId) -> Option<CapView> {
    CAP_ARENA.lock().get(id)
}

pub fn cap_audit() -> Result<CapAuditStats, CapError> {
    CAP_ARENA.lock().audit()
}

pub fn cap_close_many(ids: &[CapId]) -> Result<(), CapError> {
    CAP_ARENA.lock().close_ids(ids)
}

pub fn cap_derive_many(
    parents: &[CapId],
    owner: u32,
    out: &mut Vec<CapId>,
) -> Result<(), CapError> {
    let mut guard = CAP_ARENA.lock();
    let mut made = 0usize;
    for parent in parents {
        let rights = guard.get(*parent).map(|view| view.rights).unwrap_or(0);
        match guard.derive(*parent, rights, owner) {
            Ok(id) => {
                out.push(id);
                made += 1;
            }
            Err(error) => {
                let start = out.len() - made;
                let mut rollback_error = None;
                while out.len() > start {
                    if let Some(id) = out.pop() {
                        if let Err(close_error) = guard.close(id) {
                            if rollback_error.is_none() {
                                rollback_error = Some(close_error);
                            }
                        }
                    }
                }
                return Err(rollback_error.unwrap_or(error));
            }
        }
    }
    Ok(())
}
