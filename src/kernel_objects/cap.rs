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

include!("cap_arena_logic_shared.rs");
include!("cap_arena.rs");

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
