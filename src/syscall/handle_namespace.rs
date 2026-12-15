// Kernel and host unit tests only. Object-id scans live here until one
// entry point replaces them. This file is not included by Verus.
// Transfer macros live in handle_namespace_logic_shared.rs (included first).

#[cfg(test)]
use core::sync::atomic::AtomicU32;

#[cfg(test)]
pub static HNS_COMMIT_ENCODE_FAULTS: AtomicU32 = AtomicU32::new(0);

include!("../kernel_objects/cap_shadow_policy_logic_shared.rs");

// Syscall close_slot and the host test expand this same body. `$close` is
// `cap_close` in the kernel and the host arena stand-in in the test.
#[allow(unused_macros)]
macro_rules! smros_process_close_slot_body {
    ($handles:expr, $handle:expr, $close:path) => {{
        let value = $handles
            .lookup($handle)
            .copied()
            .ok_or(HandleNamespaceError::Invalid)?;
        $handles.close_slot_with_arena($handle, value.cap, |cap| {
            smros_close_slot_arena_ok!(cap, $close(cap).is_ok())
        })
    }};
}

fn cap_slot_drop_allowed(cap: u64, arena_ok: bool) -> bool {
    let _namespace = smros_cap_error_namespace_body!(0u8);
    smros_close_slot_arena_ok!(cap, arena_ok)
}

macro_rules! smros_plain_expr {
    ($e:expr) => {
        $e
    };
}

impl<T> HandleNamespace<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            slots: Vec::new(),
            limit,
        }
    }

    pub fn slots(&self) -> &[HandleSlot<T>] {
        &self.slots
    }

    pub fn free_slots(&self) -> usize {
        smros_hns_free_slots_body!(smros_plain_expr, self.slots, self.limit, i, holes, [])
    }
}

impl<T: Copy> HandleNamespace<T> {
    pub fn lookup(&self, handle: u32) -> Option<&T> {
        smros_hns_lookup_body!(smros_plain_expr, self.slots, handle)
    }

    pub fn close(&mut self, handle: u32) -> Result<T, HandleNamespaceError> {
        smros_hns_close_body!(smros_plain_expr, self.slots, handle)
    }

    pub fn insert_encoded(&mut self, value: T) -> Result<u32, HandleNamespaceError> {
        smros_hns_insert_body!(smros_plain_expr, self.slots, self.limit, value, i, found, [])
    }

    pub fn transfer_to(
        &mut self,
        dest: &mut Self,
        handles: &[u32],
    ) -> Result<Vec<u32>, HandleNamespaceError> {
        let (moved, out) = smros_hns_transfer_check_body!(
            smros_plain_expr, self.slots, dest.slots, dest.limit, handles, k, j, [], []
        )?;
        smros_hns_transfer_commit_body!(
            smros_plain_expr, self.slots, dest.slots, moved, handles, out, k, [], []
        )
    }

    pub fn transfer_within(&mut self, handles: &[u32]) -> Result<Vec<u32>, HandleNamespaceError> {
        let (moved, out) = smros_hns_transfer_within_check_body!(
            smros_plain_expr, self.slots, self.limit, handles, k, j, [], []
        )?;
        smros_hns_transfer_within_commit_body!(
            smros_plain_expr, self.slots, moved, handles, out, k, [], []
        )
    }
}

pub fn encode_process_handle(index: usize, generation: u32) -> Option<u32> {
    smros_handle_encode_body!(
        index,
        generation,
        PROCESS_HANDLE_SLOTS,
        PROCESS_HANDLE_GENERATION_MAX,
        PROCESS_HANDLE_PREFIX,
        PROCESS_HANDLE_INDEX_BITS
    )
}

pub fn decode_process_handle(value: u32) -> Option<(usize, u32)> {
    smros_handle_decode_body!(
        value,
        PROCESS_HANDLE_PREFIX,
        PROCESS_HANDLE_PREFIX_MASK,
        PROCESS_HANDLE_INDEX_MASK,
        PROCESS_HANDLE_INDEX_BITS,
        PROCESS_HANDLE_SLOTS
    )
}

pub fn authorize_handle_use(
    found: bool,
    actual_type: u8,
    expected_type: u8,
    rights: u32,
    required_rights: u32,
) -> Result<(), HandleNamespaceError> {
    match smros_handle_authorize_body!(found, actual_type, expected_type, rights, required_rights) {
        0 => Ok(()),
        2 => Err(HandleNamespaceError::WrongType),
        3 => Err(HandleNamespaceError::AccessDenied),
        _ => Err(HandleNamespaceError::Missing),
    }
}

fn next_generation(generation: u32) -> Option<u32> {
    smros_handle_next_generation_body!(generation, PROCESS_HANDLE_GENERATION_MAX)
}

pub fn fd_slot_available(open_fds: usize, limit: usize, replacing: bool) -> bool {
    smros_handle_fd_slot_available_body!(open_fds, limit, replacing)
}

/// Id stored in a Linux fd description.
pub fn fd_stored_object_id(published_user: u32, resolved_kernel: u32) -> u32 {
    let _ = published_user;
    resolved_kernel
}

impl<T> HandleNamespace<T> {
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(|slot| slot.value.is_none())
    }

    pub fn try_clone(&self) -> Result<Self, ()>
    where
        T: Clone,
    {
        let mut slots = Vec::new();
        slots.try_reserve_exact(self.slots.len()).map_err(|_| ())?;
        slots.extend_from_slice(&self.slots);
        Ok(Self {
            slots,
            limit: self.limit,
        })
    }

    pub fn for_each_value(&self, mut f: impl FnMut(usize, u32, &T)) {
        for (index, slot) in self.slots.iter().enumerate() {
            if let Some(value) = slot.value.as_ref() {
                f(index, slot.generation, value);
            }
        }
    }

    pub fn for_each_value_mut(&mut self, mut f: impl FnMut(&mut T)) {
        for slot in self.slots.iter_mut() {
            if let Some(value) = slot.value.as_mut() {
                f(value);
            }
        }
    }
}

impl<T: Copy> HandleNamespace<T> {
    /// Kernel-internal scan for an adopted object id. User lookup does not call this.
    pub fn find_by_object(&self, object: u32, object_id: impl Fn(&T) -> u32) -> Option<&T> {
        self.slots.iter().find_map(|slot| {
            slot.value
                .as_ref()
                .filter(|value| !slot.retired && object_id(value) == object)
        })
    }

    pub fn encoded_handle_for_object(
        &self,
        object: u32,
        object_id: impl Fn(&T) -> u32,
    ) -> Option<u32> {
        self.slots.iter().enumerate().find_map(|(index, slot)| {
            let value = slot.value.as_ref()?;
            if slot.retired || object_id(value) != object {
                return None;
            }
            encode_process_handle(index, slot.generation)
        })
    }

    pub fn insert_external(&mut self, value: T) -> Result<(), HandleNamespaceError> {
        self.insert_encoded(value).map(|_| ())
    }

    pub fn preview_insert_handles(&self, count: usize) -> Result<Vec<u32>, HandleNamespaceError> {
        if count == 0 {
            return Ok(Vec::new());
        }
        if self.free_slots() < count {
            return Err(HandleNamespaceError::Full);
        }
        let mut taken = Vec::new();
        if taken.try_reserve_exact(self.slots.len().saturating_add(count)).is_err() {
            return Err(HandleNamespaceError::Full);
        }
        let mut cursor = 0usize;
        while cursor < self.slots.len() {
            let slot = &self.slots[cursor];
            taken.push(slot.value.is_some() || slot.retired);
            cursor += 1;
        }
        let mut len = self.slots.len();
        let mut out = Vec::new();
        if out.try_reserve_exact(count).is_err() {
            return Err(HandleNamespaceError::Full);
        }
        let mut produced = 0usize;
        while produced < count {
            let mut found: Option<usize> = None;
            let mut scan = 0usize;
            while scan < len {
                if found.is_none() && !taken[scan] {
                    found = Some(scan);
                }
                scan += 1;
            }
            let index = if let Some(index) = found {
                index
            } else if len >= self.limit {
                return Err(HandleNamespaceError::Full);
            } else {
                taken.push(false);
                let index = len;
                len += 1;
                index
            };
            taken[index] = true;
            let generation = if index < self.slots.len() {
                self.slots[index].generation
            } else {
                1u32
            };
            let Some(encoded) = encode_process_handle(index, generation) else {
                return Err(HandleNamespaceError::Invalid);
            };
            out.push(encoded);
            produced += 1;
        }
        Ok(out)
    }

    pub fn lookup_mut(&mut self, handle: u32) -> Option<&mut T> {
        let (index, generation) = decode_process_handle(handle)?;
        let slot = self.slots.get_mut(index)?;
        if slot.retired || slot.generation != generation {
            return None;
        }
        slot.value.as_mut()
    }

    /// Drop `handle` only when the arena close succeeded. A failing arena
    /// close leaves the handle in the table. `CAP_NONE` has no arena node.
    pub fn close_slot_with_arena(
        &mut self,
        handle: u32,
        cap: u64,
        close_arena: impl FnOnce(u64) -> bool,
    ) -> Result<T, HandleNamespaceError> {
        if self.lookup(handle).is_none() {
            return Err(HandleNamespaceError::Invalid);
        }
        let arena_ok = cap == 0 || close_arena(cap);
        if !cap_slot_drop_allowed(cap, arena_ok) {
            return Err(HandleNamespaceError::Invalid);
        }
        self.close(handle)
            .map_err(|_| HandleNamespaceError::Invalid)
    }
}
