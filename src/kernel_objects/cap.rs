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

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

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

/// One occupied process-table slot, already encoded the way the arena stores it.
#[derive(Clone, Copy)]
pub struct ProcessCapRef {
    pub pid: u32,
    pub handle: u32,
    pub cap: CapId,
}

/// H, checked rather than proved: arena.handles and every process table name
/// the same (pid, handle, cap) pairs. Returns false when a non-zero cap is
/// missing on either side. CAP_NONE rows are placeholders and are not part of H.
pub fn cap_tables_match_handles(tables: &[ProcessCapRef]) -> bool {
    with_cap_arena(|arena| {
        let mut rows = Vec::new();
        let mut cursor = 0usize;
        while cursor < tables.len() {
            if rows.try_reserve(1).is_err() {
                return false;
            }
            rows.push((tables[cursor].pid, tables[cursor].handle, tables[cursor].cap));
            cursor += 1;
        }
        arena.handle_image_matches(&rows)
    })
}

/// Same comparison as [`cap_tables_match_handles`]. A miss is `BadState`.
pub fn cap_require_handle_image(tables: &[ProcessCapRef]) -> Result<(), CapError> {
    if cap_tables_match_handles(tables) {
        Ok(())
    } else {
        Err(CapError::BadState)
    }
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
    smros_close_slot_arena_ok!(cap, arena_ok)
}

pub fn cap_shadow_fork_caps(parent_pid: u32, child_pid: u32) -> Result<Vec<(u32, u64)>, ()> {
    let caps = cap_fork_pid(parent_pid, child_pid).map_err(|_| ())?;
    let mut cursor = 0usize;
    while cursor < caps.len() {
        if caps[cursor].1 != CAP_NONE {
            return Err(());
        }
        cursor += 1;
    }
    Ok(caps)
}

pub fn with_cap_arena<R>(f: impl FnOnce(&mut CapArena) -> R) -> R {
    let mut guard = CAP_ARENA.lock();
    f(&mut guard)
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

pub fn cap_mint_at(
    pid: u32,
    handle: u32,
    koid: u64,
    object: u32,
    otype: u8,
    rights: u32,
) -> Result<CapId, CapError> {
    CAP_ARENA
        .lock()
        .mint_at(pid, handle, koid, object, otype, rights)
}

pub fn cap_derive_at(
    parent: CapId,
    rights: u32,
    owner: u32,
    handle: u32,
) -> Result<CapId, CapError> {
    CAP_ARENA.lock().derive_at(parent, rights, owner, handle)
}

pub fn cap_release_pid(pid: u32) -> Result<usize, CapError> {
    CAP_ARENA.lock().release_pid(pid)
}

pub fn cap_rename_pid(from_pid: u32, to_pid: u32) -> Result<(), CapError> {
    CAP_ARENA.lock().rename_pid(from_pid, to_pid)
}

pub fn cap_fork_pid(parent_pid: u32, child_pid: u32) -> Result<Vec<(u32, CapId)>, CapError> {
    let mut guard = CAP_ARENA.lock();
    guard.fork_pid(parent_pid, child_pid)?;
    Ok(guard.child_bindings(child_pid))
}

static FORK_SHADOW_PID: AtomicU32 = AtomicU32::new(0xF000_0000);

pub fn cap_alloc_fork_pid() -> u32 {
    FORK_SHADOW_PID.fetch_add(1, Ordering::Relaxed)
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

pub fn cap_parent_of(id: CapId) -> Option<CapId> {
    CAP_ARENA.lock().parent_of(id)
}

pub fn cap_derive_many(
    parents: &[CapId],
    owner: u32,
    out: &mut Vec<CapId>,
) -> Result<(), CapError> {
    out.try_reserve_exact(parents.len())
        .map_err(|_| CapError::NoMemory)?;
    let start = out.len();
    for parent in parents {
        let step = {
            let mut guard = CAP_ARENA.lock();
            derive_many_in(&mut guard, &[*parent], owner, None)
        };
        match step {
            Ok(ids) => out.extend(ids),
            Err(error) => {
                let made: Vec<CapId> = out.drain(start..).collect();
                if let Err(close_error) = cap_close_many(&made) {
                    return Err(close_error);
                }
                return Err(error);
            }
        }
    }
    Ok(())
}
