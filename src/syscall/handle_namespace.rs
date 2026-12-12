// Kernel and host unit tests only. Object-id scans live here until one
// entry point replaces them. This file is not included by Verus.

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
        let index = self.reserve_slot()?;
        self.slots[index].value = Some(value);
        Ok(())
    }
}
