// Kernel and host unit tests only. Object-id scans live here until one
// entry point replaces them. This file is not included by Verus.
include!("handle_namespace_macros.rs");

use core::sync::atomic::AtomicU32;

pub static HNS_COMMIT_ENCODE_FAULTS: AtomicU32 = AtomicU32::new(0);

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
}
