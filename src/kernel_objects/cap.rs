//! Kernel object ids for the capability layer.
//!
//! M1 issues a monotonic koid. Later steps hang capabilities, revocation,
//! and audit records off the same lock.

include!("cap_logic_shared.rs");

use super::cap_lock::CapLock;

struct KoidAllocator {
    next: u64,
}

static KOIDS: CapLock<KoidAllocator> = CapLock::new(KoidAllocator { next: KOID_FIRST });

/// Next never-reused object id. Panics when the injective range is exhausted.
pub fn alloc_koid() -> u64 {
    let mut allocator = KOIDS.lock();
    let Some(koid) = smros_cap_koid_step_body!(allocator.next) else {
        panic!("koid space exhausted");
    };
    allocator.next = koid + 1;
    koid
}

pub fn object_key_for_koid(koid: u64) -> u32 {
    match smros_cap_koid_step_body!(koid) {
        Some(koid) => koid as u32,
        None => panic!("koid is outside the object-key range"),
    }
}
