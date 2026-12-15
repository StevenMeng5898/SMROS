//! Lightweight compatibility kernel objects.
//!
//! This module backs syscall interfaces whose full kernel subsystem is not
//! present yet. The objects still have real handle lifetime, signal bits,
//! properties, and optional byte queues, so interface-level tests do not rely
//! on silent fallthrough behavior.

#![allow(dead_code)]
#![allow(static_mut_refs)]

use super::{
    default_rights_for_object, object_logic, rights_are_valid, HandleValue, ObjectType, ZxError,
    ZxResult, INVALID_HANDLE,
};
use alloc::collections::VecDeque;
use alloc::vec::Vec;

const COMPAT_HANDLE_START: u32 = 0x8000_0000;
// Linux descriptors are backed by compatibility objects. Keep enough object
// slots for a full per-process descriptor table plus kernel-side objects that
// remain live during a POSIX test.
const MAX_COMPAT_OBJECTS: usize = 4096;
const MAX_COMPAT_QUEUE_BYTES: usize = 65536;

#[derive(Clone)]
pub struct CompatObject {
    pub handle: HandleValue,
    pub obj_type: ObjectType,
    pub peer: Option<HandleValue>,
    pub signals: u32,
    pub property_value: u64,
    pub options: u32,
    pub state_value: u64,
    pub rights: u32,
    pub queue: VecDeque<u8>,
    pub closed: bool,
    pub waiters: VecDeque<usize>,
}

impl CompatObject {
    fn new(
        handle: HandleValue,
        obj_type: ObjectType,
        peer: Option<HandleValue>,
        rights: u32,
    ) -> Self {
        Self {
            handle,
            obj_type,
            peer,
            signals: 0,
            property_value: 0,
            options: 0,
            state_value: 0,
            rights,
            queue: VecDeque::new(),
            closed: false,
            waiters: VecDeque::new(),
        }
    }
}

pub struct CompatObjectTable {
    objects: Vec<CompatObject>,
    next_handle: u32,
}

impl CompatObjectTable {
    pub const fn new() -> Self {
        Self {
            objects: Vec::new(),
            next_handle: COMPAT_HANDLE_START,
        }
    }

    fn alloc_handle(&mut self) -> Option<HandleValue> {
        if self.next_handle == INVALID_HANDLE {
            return None;
        }

        let handle = self.next_handle;
        self.next_handle = self.next_handle.checked_add(1)?;

        if object_logic::handle_is_valid(handle, INVALID_HANDLE) {
            Some(HandleValue(handle))
        } else {
            None
        }
    }

    pub fn create(&mut self, obj_type: ObjectType) -> ZxResult<HandleValue> {
        self.create_with_options_and_rights(obj_type, 0, default_rights_for_object(obj_type))
    }

    pub fn create_with_options(
        &mut self,
        obj_type: ObjectType,
        options: u32,
    ) -> ZxResult<HandleValue> {
        self.create_with_options_and_rights(obj_type, options, default_rights_for_object(obj_type))
    }

    pub fn create_with_options_and_rights(
        &mut self,
        obj_type: ObjectType,
        options: u32,
        rights: u32,
    ) -> ZxResult<HandleValue> {
        if self.objects.len() >= MAX_COMPAT_OBJECTS {
            return Err(ZxError::ErrNoMemory);
        }
        if !rights_are_valid(rights) {
            return Err(ZxError::ErrInvalidArgs);
        }
        if !crate::kernel_lowlevel::kernel_budget::heap_room_for(
            crate::kernel_lowlevel::kernel_budget::object_bytes(),
        ) || self.objects.try_reserve(1).is_err()
        {
            return Err(ZxError::ErrNoMemory);
        }

        let handle = self.alloc_handle().ok_or(ZxError::ErrNoMemory)?;
        let mut object = CompatObject::new(handle, obj_type, None, rights);
        object.options = options;
        self.objects.push(object);
        let user = match crate::syscall::publish_created_handle(handle.0, obj_type) {
            Ok(user) => user,
            Err(error) => {
                self.objects.pop();
                return Err(error);
            }
        };
        Ok(HandleValue(user))
    }

    pub fn create_pair(&mut self, obj_type: ObjectType) -> ZxResult<(HandleValue, HandleValue)> {
        if self.objects.len() + 2 > MAX_COMPAT_OBJECTS {
            return Err(ZxError::ErrNoMemory);
        }
        if !crate::kernel_lowlevel::kernel_budget::heap_room_for(
            crate::kernel_lowlevel::kernel_budget::object_bytes().saturating_mul(2),
        ) || self.objects.try_reserve(2).is_err()
        {
            return Err(ZxError::ErrNoMemory);
        }

        let left = self.alloc_handle().ok_or(ZxError::ErrNoMemory)?;
        let right = self.alloc_handle().ok_or(ZxError::ErrNoMemory)?;
        let rights = default_rights_for_object(obj_type);
        self.objects
            .push(CompatObject::new(left, obj_type, Some(right), rights));
        self.objects
            .push(CompatObject::new(right, obj_type, Some(left), rights));
        let user_left = match crate::syscall::publish_created_handle(left.0, obj_type) {
            Ok(user) => user,
            Err(error) => {
                self.objects.pop();
                self.objects.pop();
                return Err(error);
            }
        };
        let user_right = match crate::syscall::publish_created_handle(right.0, obj_type) {
            Ok(user) => user,
            Err(error) => {
                crate::syscall::revoke_created_handle(user_left);
                self.objects.pop();
                self.objects.pop();
                return Err(error);
            }
        };
        Ok((HandleValue(user_left), HandleValue(user_right)))
    }

    pub fn contains(&self, handle: HandleValue) -> bool {
        self.objects.iter().any(|object| {
            crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0) && !object.closed
        })
    }

    pub fn object_type(&self, handle: HandleValue) -> Option<ObjectType> {
        self.objects
            .iter()
            .find(|object| {
                crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0)
                    && !object.closed
            })
            .map(|object| object.obj_type)
    }

    pub fn is_type(&self, handle: HandleValue, obj_type: ObjectType) -> bool {
        self.object_type(handle) == Some(obj_type)
    }

    pub fn rights(&self, handle: HandleValue) -> Option<u32> {
        self.objects
            .iter()
            .find(|object| {
                crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0)
                    && !object.closed
            })
            .map(|object| object.rights)
    }

    pub fn has_rights(&self, handle: HandleValue, required: u32) -> bool {
        self.rights(handle)
            .map(|rights| super::rights_contain(rights, required))
            .unwrap_or(false)
    }

    pub fn options(&self, handle: HandleValue) -> Option<u32> {
        self.objects
            .iter()
            .find(|object| {
                crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0)
                    && !object.closed
            })
            .map(|object| object.options)
    }

    pub fn set_state_value(&mut self, handle: HandleValue, value: u64) -> bool {
        if let Some(object) = self.objects.iter_mut().find(|object| {
            crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0) && !object.closed
        }) {
            object.state_value = value;
            true
        } else {
            false
        }
    }

    pub fn state_value(&self, handle: HandleValue) -> Option<u64> {
        self.objects
            .iter()
            .find(|object| {
                crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0)
                    && !object.closed
            })
            .map(|object| object.state_value)
    }

    pub fn signal_mask(&self, handle: HandleValue) -> Option<u32> {
        let object_type = self.object_type(handle)?;
        let mask = match object_type {
            ObjectType::Event => crate::syscall::syscall_logic::event_signal_mask(),
            ObjectType::EventPair => crate::syscall::syscall_logic::eventpair_signal_mask(),
            _ => crate::syscall::syscall_logic::user_signal_mask(),
        };
        Some(mask)
    }

    // N-6 F2: no `close` that wakes from `&mut self` (the kobj guard is held
    // there). Callers use `close_handle`, which wakes after the guard drops.

    pub fn close_and_take_waiters(
        &mut self,
        handle: HandleValue,
    ) -> (bool, Vec<usize>, Vec<usize>) {
        let Some(index) = self.objects.iter().position(|object| {
            crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0) && !object.closed
        }) else {
            return (false, Vec::new(), Vec::new());
        };

        let peer = self.objects[index].peer;
        let waiters: Vec<usize> = self.objects[index].waiters.drain(..).collect();
        self.objects[index].closed = true;
        self.objects[index].queue.clear();

        let mut peer_waiters = Vec::new();
        if let Some(peer) = peer {
            if let Some(peer_object) = self
                .objects
                .iter_mut()
                .find(|object| object.handle == peer && !object.closed)
            {
                peer_object.signals |= crate::kernel_objects::channel::CHANNEL_SIGNAL_PEER_CLOSED;
                peer_object.peer = None;
                peer_waiters.extend(peer_object.waiters.drain(..));
            }
        }

        self.objects.swap_remove(index);
        (true, waiters, peer_waiters)
    }

    pub fn signals(&self, handle: HandleValue) -> Option<u32> {
        self.objects
            .iter()
            .find(|object| {
                crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0)
                    && !object.closed
            })
            .map(|object| object.signals)
    }

    pub fn queued_bytes(&self, handle: HandleValue) -> Option<usize> {
        self.objects
            .iter()
            .find(|object| {
                crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0)
                    && !object.closed
            })
            .map(|object| object.queue.len())
    }

    pub fn update_signals(
        &mut self,
        handle: HandleValue,
        clear_mask: u32,
        set_mask: u32,
    ) -> Option<u32> {
        self.objects
            .iter_mut()
            .find(|object| {
                crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0)
                    && !object.closed
            })
            .map(|object| {
                object.signals = object_logic::signal_update(object.signals, clear_mask, set_mask);
                object.signals
            })
    }

    pub fn update_signals_checked(
        &mut self,
        handle: HandleValue,
        clear_mask: u32,
        set_mask: u32,
    ) -> ZxResult<u32> {
        let allowed_mask = self.signal_mask(handle).ok_or(ZxError::ErrNotFound)?;
        if !crate::syscall::syscall_logic::signal_mask_allowed(clear_mask, set_mask, allowed_mask) {
            return Err(ZxError::ErrInvalidArgs);
        }
        self.update_signals(handle, clear_mask, set_mask)
            .ok_or(ZxError::ErrNotFound)
    }

    pub fn signal_peer(
        &mut self,
        handle: HandleValue,
        clear_mask: u32,
        set_mask: u32,
    ) -> ZxResult<u32> {
        let (peer, allowed_mask) = self
            .objects
            .iter()
            .find(|object| {
                crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0)
                    && !object.closed
            })
            .map(|object| {
                let allowed_mask = match object.obj_type {
                    ObjectType::EventPair => crate::syscall::syscall_logic::eventpair_signal_mask(),
                    _ => crate::syscall::syscall_logic::user_signal_mask(),
                };
                (object.peer, allowed_mask)
            })
            .ok_or(ZxError::ErrNotFound)?;
        if !crate::syscall::syscall_logic::signal_mask_allowed(clear_mask, set_mask, allowed_mask) {
            return Err(ZxError::ErrInvalidArgs);
        }
        let peer = peer.ok_or(ZxError::ErrPeerClosed)?;

        self.update_signals(peer, clear_mask, set_mask)
            .ok_or(ZxError::ErrPeerClosed)
    }

    pub fn property(&self, handle: HandleValue) -> Option<u64> {
        self.objects
            .iter()
            .find(|object| {
                crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0)
                    && !object.closed
            })
            .map(|object| object.property_value)
    }

    pub fn set_property(&mut self, handle: HandleValue, value: u64) -> bool {
        if let Some(object) = self.objects.iter_mut().find(|object| {
            crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0) && !object.closed
        }) {
            object.property_value = value;
            true
        } else {
            false
        }
    }

    pub fn write_bytes(&mut self, handle: HandleValue, bytes: &[u8]) -> ZxResult<usize> {
        if !self.has_rights(handle, super::Rights::Write as u32) {
            return Err(ZxError::ErrAccessDenied);
        }
        let target = {
            let object = self
                .objects
                .iter()
                .find(|object| {
                    crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0)
                        && !object.closed
                })
                .ok_or(ZxError::ErrNotFound)?;
            object.peer.unwrap_or(handle)
        };

        let object = self
            .objects
            .iter_mut()
            .find(|object| object.handle == target && !object.closed)
            .ok_or(ZxError::ErrPeerClosed)?;

        if object.queue.len().saturating_add(bytes.len()) > MAX_COMPAT_QUEUE_BYTES {
            return Err(ZxError::ErrNoMemory);
        }

        for byte in bytes {
            object.queue.push_back(*byte);
        }
        if !bytes.is_empty() {
            object.signals |= crate::kernel_objects::channel::CHANNEL_SIGNAL_READABLE;
        }

        Ok(bytes.len())
    }

    pub fn park_read_waiter(&mut self, handle: HandleValue, thread: usize) -> bool {
        let Some(object) = self.objects.iter_mut().find(|object| {
            crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0) && !object.closed
        }) else {
            return false;
        };
        if object.queue.is_empty() {
            if object.waiters.iter().any(|waiter| *waiter == thread) {
                return true;
            }
            if object.waiters.len() >= 8 {
                return false;
            }
            object.waiters.push_back(thread);
            true
        } else {
            false
        }
    }

    pub fn take_read_waiter(&mut self, handle: HandleValue) -> Option<usize> {
        let object = self.objects.iter_mut().find(|object| {
            crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0) && !object.closed
        })?;
        object.waiters.pop_front()
    }

    pub fn remove_read_waiter(&mut self, handle: HandleValue, thread: usize) {
        let Some(object) = self.objects.iter_mut().find(|object| {
            crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0) && !object.closed
        }) else {
            return;
        };
        object.waiters.retain(|waiter| *waiter != thread);
    }

    /// Bytes written on `handle` land on the peer queue. The blocked reader
    /// is parked on that queued object, not on the write end.
    pub fn take_queued_waiter(&mut self, handle: HandleValue) -> Option<usize> {
        let target = {
            let object = self.objects.iter().find(|object| {
                crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0)
                    && !object.closed
            })?;
            object.peer.unwrap_or(handle)
        };
        self.objects
            .iter_mut()
            .find(|object| object.handle == target && !object.closed)?
            .waiters
            .pop_front()
    }

    pub fn read_bytes(&mut self, handle: HandleValue, out: &mut [u8]) -> ZxResult<usize> {
        if !self.has_rights(handle, super::Rights::Read as u32) {
            return Err(ZxError::ErrAccessDenied);
        }
        let object = self
            .objects
            .iter_mut()
            .find(|object| {
                crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0)
                    && !object.closed
            })
            .ok_or(ZxError::ErrNotFound)?;

        if object.queue.is_empty() {
            return Err(object_logic::empty_peer_queue_read_error(
                object.peer.is_some(),
            ));
        }

        let mut read = 0usize;
        while read < out.len() {
            let Some(byte) = object.queue.pop_front() else {
                break;
            };
            out[read] = byte;
            read += 1;
        }

        if object.queue.is_empty() {
            object.signals &= !crate::kernel_objects::channel::CHANNEL_SIGNAL_READABLE;
        }

        Ok(read)
    }

    pub fn restore_read_bytes(&mut self, handle: HandleValue, bytes: &[u8]) -> bool {
        let Some(object) = self.objects.iter_mut().find(|object| {
            crate::syscall::el0_resolve_handle(handle.0) == Some(object.handle.0) && !object.closed
        }) else {
            return false;
        };
        if object.queue.len().saturating_add(bytes.len()) > MAX_COMPAT_QUEUE_BYTES {
            return false;
        }
        for byte in bytes.iter().rev() {
            object.queue.push_front(*byte);
        }
        if !bytes.is_empty() {
            object.signals |= crate::kernel_objects::channel::CHANNEL_SIGNAL_READABLE;
        }
        true
    }
}

static mut COMPAT_OBJECT_TABLE: CompatObjectTable = CompatObjectTable::new();

#[cfg(not(test))]
pub fn table() -> super::kobj_lock::KobjTableGuard<CompatObjectTable> {
    super::kobj_lock::lock_table(unsafe { &mut COMPAT_OBJECT_TABLE })
}

#[cfg(test)]
pub fn table() -> &'static mut CompatObjectTable {
    unsafe { &mut COMPAT_OBJECT_TABLE }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PosixCompatResourceCounts {
    pub timers: usize,
    pub ipc_objects: usize,
}

pub fn posix_resource_counts() -> PosixCompatResourceCounts {
    let mut counts = PosixCompatResourceCounts::default();
    for object in &table().objects {
        match object.obj_type {
            ObjectType::Timer | ObjectType::TimerFd => counts.timers += 1,
            ObjectType::Semaphore | ObjectType::MessageQueue => counts.ipc_objects += 1,
            _ => {}
        }
    }
    counts
}

pub fn create_object(obj_type: ObjectType) -> ZxResult<HandleValue> {
    table().create(obj_type)
}

pub fn create_object_with_options(obj_type: ObjectType, options: u32) -> ZxResult<HandleValue> {
    table().create_with_options(obj_type, options)
}

pub fn create_object_with_rights(obj_type: ObjectType, rights: u32) -> ZxResult<HandleValue> {
    table().create_with_options_and_rights(obj_type, 0, rights)
}

pub fn create_pair(obj_type: ObjectType) -> ZxResult<(HandleValue, HandleValue)> {
    table().create_pair(obj_type)
}

pub fn queued_bytes(handle: HandleValue) -> Option<usize> {
    table().queued_bytes(handle)
}

pub fn handle_known(handle: HandleValue) -> bool {
    table().contains(handle)
}

pub fn close_handle(handle: HandleValue) -> bool {
    // N-6 F2: take the waiters under the kobj guard, wake them after it drops.
    let (closed, waiters, peer_waiters) = table().close_and_take_waiters(handle);
    for thread in waiters.into_iter().chain(peer_waiters) {
        wake_compat_waiter(thread);
    }
    closed
}

fn wake_compat_waiter(thread: usize) {
    #[cfg(not(test))]
    {
        let _ = crate::kernel_objects::scheduler::scheduler()
            .wake_or_post_token(crate::kernel_lowlevel::thread::ThreadId(thread));
    }
    #[cfg(test)]
    let _ = thread;
}
