#![allow(dead_code)]
#![allow(static_mut_refs)]
//! Channel Kernel Object
//!
//! Channels are the primary IPC mechanism in Zircon. They provide
//! bidirectional message passing between processes.
//!
//! This module implements:
//! - Channel creation and destruction
//! - Message sending and receiving
//! - Handle management for channels

use crate::kernel_objects::types::{
    default_rights_for_object, ObjectType, Rights, RIGHT_SAME_RIGHTS,
};
use crate::syscall::{syscall_logic, HandleValue, ZxError, ZxResult};
use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};

use super::object_logic;

/// Maximum message size for channels
pub const MAX_CHANNEL_MSG_SIZE: usize = 65536;

/// Maximum number of handles that can be sent in a message
pub const MAX_CHANNEL_MSG_HANDLES: usize = 64;

const CHANNEL_HANDLE_START: u32 = 0x9300_0000;
const MAX_CHANNEL_OBJECTS: usize = 256;
const MAX_CHANNEL_QUEUE_MESSAGES: usize = 32;

/// Channel message
#[repr(C)]
#[derive(Debug, Clone)]
pub struct ChannelMessage {
    /// Message data (bytes)
    pub data: Vec<u8>,
    /// Handles being sent (transferred, not copied)
    pub handles: Vec<u32>,
    /// Whether this message is valid
    pub valid: bool,
}

impl ChannelMessage {
    pub fn new(data: Vec<u8>, handles: Vec<u32>) -> Self {
        Self::from_parts(data, handles)
    }

    pub fn from_parts(data: Vec<u8>, handles: Vec<u32>) -> Self {
        Self {
            data,
            handles,
            valid: true,
        }
    }

    pub fn empty() -> Self {
        Self {
            data: Vec::new(),
            handles: Vec::new(),
            valid: true,
        }
    }
}

/// Channel states
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelState {
    /// Channel is active
    Active,
    /// One end is closed
    PeerClosed,
    /// Both ends are closed
    Closed,
}

/// Channel kernel object
pub struct Channel {
    /// Channel handle (first end)
    pub handle0: HandleValue,
    /// Channel handle (second end)
    pub handle1: HandleValue,
    /// Message queue for endpoint 0
    pub queue0: VecDeque<ChannelMessage>,
    /// Message queue for endpoint 1
    pub queue1: VecDeque<ChannelMessage>,
    /// Channel state
    pub state: ChannelState,
    /// Reference count
    pub ref_count: AtomicU32,
    /// Maximum message size
    pub max_msg_size: usize,
    /// Rights for the first endpoint handle
    pub rights0: u32,
    /// Rights for the second endpoint handle
    pub rights1: u32,
}

impl Channel {
    /// Create a new channel
    ///
    /// Returns two handles: one for each endpoint
    pub fn create() -> Option<(HandleValue, HandleValue)> {
        // Allocate handle values (in real implementation, would use handle table)
        let h0 = HandleValue(100); // Placeholder
        let h1 = HandleValue(101); // Placeholder

        Some((h0, h1))
    }

    /// Create a new channel with specific handles
    pub fn new(handle0: HandleValue, handle1: HandleValue) -> Self {
        Self {
            handle0,
            handle1,
            queue0: VecDeque::new(),
            queue1: VecDeque::new(),
            state: ChannelState::Active,
            ref_count: AtomicU32::new(2), // Two endpoints
            max_msg_size: MAX_CHANNEL_MSG_SIZE,
            rights0: default_rights_for_object(ObjectType::Channel),
            rights1: default_rights_for_object(ObjectType::Channel),
        }
    }

    fn endpoint_rights(&self, endpoint: HandleValue) -> Option<u32> {
        if endpoint == self.handle0 {
            Some(self.rights0)
        } else if endpoint == self.handle1 {
            Some(self.rights1)
        } else {
            None
        }
    }

    fn set_endpoint_rights(&mut self, endpoint: HandleValue, rights: u32) -> bool {
        if endpoint == self.handle0 {
            self.rights0 = rights;
            true
        } else if endpoint == self.handle1 {
            self.rights1 = rights;
            true
        } else {
            false
        }
    }

    pub fn has_rights(&self, endpoint: HandleValue, required: u32) -> bool {
        self.endpoint_rights(endpoint)
            .map(|rights| crate::kernel_objects::rights_contain(rights, required))
            .unwrap_or(false)
    }

    /// 写入前的全部检查，与 write_owned 的检查顺序一致。成功表示目标队列可用；不修改任何状态。
    pub fn check_write(
        &self,
        endpoint: HandleValue,
        data_len: usize,
        handle_count: usize,
    ) -> ZxResult {
        if self.state != ChannelState::Active {
            return Err(ZxError::ErrPeerClosed);
        }
        if !self.has_rights(endpoint, Rights::Write as u32) {
            return Err(ZxError::ErrAccessDenied);
        }
        if !object_logic::channel_message_fits(
            data_len,
            handle_count,
            self.max_msg_size,
            MAX_CHANNEL_MSG_HANDLES,
        ) {
            return Err(ZxError::ErrInvalidArgs);
        }
        let queue = if endpoint == self.handle0 {
            &self.queue1
        } else if endpoint == self.handle1 {
            &self.queue0
        } else {
            return Err(ZxError::ErrInvalidArgs);
        };
        if queue.len() >= MAX_CHANNEL_QUEUE_MESSAGES {
            return Err(ZxError::ErrShouldWait);
        }
        Ok(())
    }

    /// Write a message to the channel
    pub fn write(&mut self, endpoint: HandleValue, data: &[u8], handles: &[u32]) -> ZxResult {
        self.check_write(endpoint, data.len(), handles.len())?;
        self.write_owned(endpoint, data.to_vec(), handles.to_vec())
    }

    pub fn write_owned(
        &mut self,
        endpoint: HandleValue,
        data: Vec<u8>,
        handles: Vec<u32>,
    ) -> ZxResult {
        self.check_write(endpoint, data.len(), handles.len())?;
        let queue = if endpoint == self.handle0 {
            &mut self.queue1
        } else if endpoint == self.handle1 {
            &mut self.queue0
        } else {
            return Err(ZxError::ErrInvalidArgs);
        };
        queue.push_back(ChannelMessage::from_parts(data, handles));
        Ok(())
    }

    pub fn write_with_transfer(
        &mut self,
        endpoint: HandleValue,
        data: Vec<u8>,
        handles: Vec<u32>,
        transfer: impl FnOnce(&[u32]) -> ZxResult<Vec<u32>>,
    ) -> ZxResult {
        self.check_write(endpoint, data.len(), handles.len())?;
        let handles = if handles.is_empty() {
            handles
        } else {
            transfer(&handles)?
        };
        self.write_owned(endpoint, data, handles)
    }

    /// Read a message from the channel
    pub fn read(
        &mut self,
        endpoint: HandleValue,
        out_data: &mut Vec<u8>,
        out_handles: &mut Vec<u32>,
    ) -> ZxResult {
        if self.state != ChannelState::Active {
            return Err(ZxError::ErrPeerClosed);
        }
        if !self.has_rights(endpoint, Rights::Read as u32) {
            return Err(ZxError::ErrAccessDenied);
        }

        // Get the queue for this endpoint
        let queue = if endpoint == self.handle0 {
            &mut self.queue0
        } else if endpoint == self.handle1 {
            &mut self.queue1
        } else {
            return Err(ZxError::ErrInvalidArgs);
        };

        // Pop the first message
        if let Some(msg) = queue.pop_front() {
            *out_data = msg.data;
            *out_handles = msg.handles;
            Ok(())
        } else {
            Err(ZxError::ErrShouldWait)
        }
    }

    /// Close one endpoint of the channel
    pub fn close_endpoint(&mut self, endpoint: HandleValue) -> ZxResult {
        if endpoint == self.handle0 {
            self.queue0.clear();
            self.ref_count.fetch_sub(1, Ordering::Relaxed);
        } else if endpoint == self.handle1 {
            self.queue1.clear();
            self.ref_count.fetch_sub(1, Ordering::Relaxed);
        } else {
            return Err(ZxError::ErrInvalidArgs);
        }

        if self.ref_count.load(Ordering::Relaxed) == 0 {
            self.state = ChannelState::Closed;
        } else {
            self.state = ChannelState::PeerClosed;
        }

        Ok(())
    }

    /// Close both endpoints
    pub fn close(&mut self) -> ZxResult {
        self.close_endpoint(self.handle0)?;
        self.close_endpoint(self.handle1)?;
        self.state = ChannelState::Closed;
        Ok(())
    }

    /// Check if channel is valid
    pub fn is_valid(&self) -> bool {
        self.state == ChannelState::Active
    }

    /// Get signal state (for wait operations)
    pub fn get_signal_state(&self, endpoint: HandleValue) -> u32 {
        let queue = if endpoint == self.handle0 {
            &self.queue0
        } else {
            &self.queue1
        };

        object_logic::channel_signal_state(
            !queue.is_empty(),
            self.state == ChannelState::PeerClosed,
            CHANNEL_SIGNAL_READABLE,
            CHANNEL_SIGNAL_PEER_CLOSED,
        )
    }
}

/// Channel signal flags
pub const CHANNEL_SIGNAL_READABLE: u32 = 1 << 0;
pub const CHANNEL_SIGNAL_WRITABLE: u32 = 1 << 1;
pub const CHANNEL_SIGNAL_PEER_CLOSED: u32 = 1 << 2;

/// Channel table - manages all channels in the system
pub struct ChannelTable {
    /// Active channels
    pub channels: Vec<Channel>,
    /// Next channel ID
    pub next_id: AtomicU32,
}

impl ChannelTable {
    pub const fn new() -> Self {
        Self {
            channels: Vec::new(),
            next_id: AtomicU32::new(CHANNEL_HANDLE_START),
        }
    }

    /// Create a new channel
    pub fn create_channel(&mut self) -> Option<(HandleValue, HandleValue)> {
        if self.channels.len() >= MAX_CHANNEL_OBJECTS {
            return None;
        }

        let h0 = HandleValue(self.next_id.fetch_add(1, Ordering::Relaxed));
        let h1 = HandleValue(self.next_id.fetch_add(1, Ordering::Relaxed));

        let channel = Channel::new(h0, h1);
        self.channels.push(channel);

        Some((h0, h1))
    }

    /// Get channel by handle
    pub fn peer_endpoint(&self, handle: HandleValue) -> Option<HandleValue> {
        let resolved = crate::syscall::el0_resolve_handle(handle.0)?;
        self.channels.iter().find_map(|channel| {
            if channel.handle0.0 == resolved {
                Some(channel.handle1)
            } else if channel.handle1.0 == resolved {
                Some(channel.handle0)
            } else {
                None
            }
        })
    }

    pub fn get_channel(&mut self, handle: HandleValue) -> Option<&mut Channel> {
        let resolved = crate::syscall::el0_resolve_handle(handle.0)?;
        self.channels.iter_mut().find(|channel| {
            channel.handle0.0 == resolved || channel.handle1.0 == resolved
        })
    }

    /// Remove a channel
    pub fn remove_channel(&mut self, handle: HandleValue) -> bool {
        let Some(resolved) = crate::syscall::el0_resolve_handle(handle.0) else {
            return false;
        };
        let handle = HandleValue(resolved);
        if let Some(pos) = self
            .channels
            .iter()
            .position(|c| c.handle0 == handle || c.handle1 == handle)
        {
            let _ = self.channels[pos].close_endpoint(handle);
            if self.channels[pos].state == ChannelState::Closed {
                self.channels.remove(pos);
            }
            true
        } else {
            false
        }
    }

    pub fn write_message(&mut self, handle: HandleValue, data: &[u8]) -> ZxResult {
        match self.get_channel(handle) {
            Some(channel) => channel.write(handle, data, &[]),
            None => Err(ZxError::ErrNotFound),
        }
    }

    pub fn read_message(&mut self, handle: HandleValue, out: &mut Vec<u8>) -> ZxResult {
        let mut handles = Vec::new();
        match self.get_channel(handle) {
            Some(channel) => channel.read(handle, out, &mut handles),
            None => Err(ZxError::ErrNotFound),
        }
    }

    pub fn take_message(&mut self, handle: HandleValue) -> ZxResult<(Vec<u8>, Vec<u32>)> {
        let mut data = Vec::new();
        let mut handles = Vec::new();
        self.get_channel(handle)
            .ok_or(ZxError::ErrNotFound)?
            .read(handle, &mut data, &mut handles)?;
        Ok((data, handles))
    }

    pub fn restore_message(
        &mut self,
        handle: HandleValue,
        data: Vec<u8>,
        handles: Vec<u32>,
    ) -> ZxResult {
        let channel = self.get_channel(handle).ok_or(ZxError::ErrNotFound)?;
        if !channel.has_rights(handle, Rights::Read as u32) {
            return Err(ZxError::ErrAccessDenied);
        }
        let queue = if handle == channel.handle0 {
            &mut channel.queue0
        } else if handle == channel.handle1 {
            &mut channel.queue1
        } else {
            return Err(ZxError::ErrInvalidArgs);
        };
        if queue.len() >= MAX_CHANNEL_QUEUE_MESSAGES {
            return Err(ZxError::ErrShouldWait);
        }
        queue.push_front(ChannelMessage::new(data, handles));
        Ok(())
    }

    pub fn rights(&mut self, handle: HandleValue) -> Option<u32> {
        self.get_channel(handle)
            .and_then(|channel| channel.endpoint_rights(handle))
    }

    pub fn duplicate_endpoint_rights(
        &mut self,
        handle: HandleValue,
        requested_rights: u32,
        replace: bool,
    ) -> ZxResult {
        let Some(resolved) = crate::syscall::el0_resolve_handle(handle.0) else {
            return Err(ZxError::ErrBadHandle);
        };
        let handle = HandleValue(resolved);
        let index = self
            .channels
            .iter()
            .position(|channel| channel.handle0 == handle || channel.handle1 == handle)
            .ok_or(ZxError::ErrBadHandle)?;
        let existing_rights = self.channels[index]
            .endpoint_rights(handle)
            .ok_or(ZxError::ErrNotFound)?;
        let allowed = if replace {
            object_logic::replace_rights_allowed(
                existing_rights,
                requested_rights,
                RIGHT_SAME_RIGHTS,
                crate::kernel_objects::RIGHTS_ALL,
            )
        } else {
            object_logic::duplicate_rights_allowed(
                existing_rights,
                requested_rights,
                Rights::Duplicate as u32,
                RIGHT_SAME_RIGHTS,
                crate::kernel_objects::RIGHTS_ALL,
            )
        };
        if !allowed {
            return Err(ZxError::ErrAccessDenied);
        }
        let rights = if requested_rights == RIGHT_SAME_RIGHTS {
            existing_rights
        } else {
            requested_rights
        };

        if replace {
            if !self.channels[index].set_endpoint_rights(handle, rights) {
                return Err(ZxError::ErrNotFound);
            }
        }
        Ok(())
    }
}

/// Global channel table
static mut CHANNEL_TABLE: ChannelTable = ChannelTable::new();

/// Initialize channel subsystem
pub fn init() {
    let mut serial = crate::kernel_lowlevel::serial::Serial::new();
    serial.init();
    serial.write_str("[CHANNEL] Channel subsystem initialized\n");
}

/// Get global channel table
#[cfg(not(test))]
pub fn channel_table() -> super::kobj_lock::KobjTableGuard<ChannelTable> {
    super::kobj_lock::lock_table(unsafe { &mut CHANNEL_TABLE })
}

#[cfg(test)]
pub fn channel_table() -> &'static mut ChannelTable {
    unsafe { &mut CHANNEL_TABLE }
}

// ============================================================================
// Channel Syscalls (Zircon)
// ============================================================================

/// Zircon sys_channel_create implementation
pub fn sys_channel_create(
    options: u32,
    out_handle0: &mut u32,
    out_handle1: &mut u32,
) -> crate::syscall::ZxResult {
    if options != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }

    let Some((h0, h1)) = channel_table().create_channel() else {
        return Err(ZxError::ErrNoMemory);
    };
    let user0 = match crate::syscall::publish_created_handle(h0.0, ObjectType::Channel) {
        Ok(user) => user,
        Err(error) => {
            let _ = crate::syscall::with_raw_object_close(|| {
                let _ = channel_table().remove_channel(h0);
                let _ = channel_table().remove_channel(h1);
            });
            return Err(error);
        }
    };
    let user1 = match crate::syscall::publish_created_handle(h1.0, ObjectType::Channel) {
        Ok(user) => user,
        Err(error) => {
            crate::syscall::revoke_created_handle(user0);
            let _ = crate::syscall::with_raw_object_close(|| {
                let _ = channel_table().remove_channel(h0);
                let _ = channel_table().remove_channel(h1);
            });
            return Err(error);
        }
    };
    *out_handle0 = user0;
    *out_handle1 = user1;
    Ok(())
}

/// Zircon sys_channel_read implementation
pub fn sys_channel_read(
    handle: u32,
    options: u32,
    bytes_ptr: usize,
    bytes_len: usize,
    handles_ptr: usize,
    handles_count: usize,
    out_bytes_actual: &mut usize,
    out_handles_actual: &mut usize,
) -> crate::syscall::ZxResult {
    if options != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !syscall_logic::channel_buffers_valid(bytes_ptr, bytes_len, handles_ptr, handles_count) {
        return Err(ZxError::ErrInvalidArgs);
    }

    let Some(resolved) = crate::syscall::el0_resolve_handle(handle) else {
        return Err(ZxError::ErrBadHandle);
    };
    let h = HandleValue(resolved);
    let (data, handles) = {
        let mut table = channel_table();
        let channel = table.get_channel(h).ok_or(ZxError::ErrNotFound)?;
        let queue = if h == channel.handle0 {
            &mut channel.queue0
        } else if h == channel.handle1 {
            &mut channel.queue1
        } else {
            return Err(ZxError::ErrInvalidArgs);
        };
        let Some(message) = queue.front() else {
            return Err(ZxError::ErrShouldWait);
        };
        *out_bytes_actual = message.data.len();
        *out_handles_actual = message.handles.len();
        if message.data.len() > bytes_len || message.handles.len() > handles_count {
            return Err(ZxError::ErrOutOfRange);
        }
        let message = queue.pop_front().ok_or(ZxError::ErrShouldWait)?;
        (message.data, message.handles)
    };
    let data_len = data.len();
    let handle_len = handles.len();
    let copy = (|| {
        if data_len != 0 {
            crate::syscall::zx_write_user_bytes(bytes_ptr, &data)?;
        }
        if handle_len != 0 {
            let mut packed = Vec::new();
            packed
                .try_reserve_exact(handle_len.saturating_mul(4))
                .map_err(|_| ZxError::ErrNoMemory)?;
            for handle in &handles {
                packed.extend_from_slice(&handle.to_ne_bytes());
            }
            crate::syscall::zx_write_user_bytes(handles_ptr, &packed)?;
        }
        Ok(())
    })();
    if copy.is_err() {
        let _ = channel_table().restore_message(h, data, handles);
        return copy;
    }
    *out_bytes_actual = data_len;
    *out_handles_actual = handle_len;
    Ok(())
}

/// Zircon sys_channel_write implementation
pub fn sys_channel_write(
    handle: u32,
    options: u32,
    bytes_ptr: usize,
    bytes_count: usize,
    handles_ptr: usize,
    handles_count: usize,
) -> crate::syscall::ZxResult {
    if options != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }
    if !syscall_logic::channel_buffers_valid(bytes_ptr, bytes_count, handles_ptr, handles_count) {
        return Err(ZxError::ErrInvalidArgs);
    }

    let Some(resolved) = crate::syscall::el0_resolve_handle(handle) else {
        return Err(ZxError::ErrBadHandle);
    };
    let h = HandleValue(resolved);
    let data = if bytes_count == 0 {
        Vec::new()
    } else {
        crate::syscall::zx_read_user_bytes(bytes_ptr, bytes_count)?
    };
    let handles = if handles_count == 0 {
        Vec::new()
    } else {
        let packed = crate::syscall::zx_read_user_bytes(
            handles_ptr,
            handles_count.saturating_mul(core::mem::size_of::<u32>()),
        )?;
        let mut out = Vec::new();
        out.try_reserve_exact(handles_count)
            .map_err(|_| ZxError::ErrNoMemory)?;
        for chunk in packed.chunks_exact(4) {
            out.push(u32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }
        out
    };
    let transfer_requested = crate::syscall::uaccess::el0_syscall_active() && !handles.is_empty();
    let mut table = channel_table();
    let peer = table.peer_endpoint(h).ok_or(ZxError::ErrBadHandle)?;
    let channel = table.get_channel(h).ok_or(ZxError::ErrBadHandle)?;
    if transfer_requested {
        channel.write_with_transfer(h, data, handles, |hs| {
            crate::syscall::transfer_channel_handles_to(peer.0, hs)
        })
    } else {
        channel.write_owned(h, data, handles)
    }
}

/// Zircon sys_channel_call_noretry implementation
pub fn sys_channel_call_noretry(
    handle: u32,
    options: u32,
    wr_bytes_ptr: usize,
    wr_num_bytes: usize,
    wr_num_handles: usize,
    rd_bytes_ptr: usize,
    rd_num_bytes: usize,
    rd_num_handles: usize,
    out_actual_bytes: &mut usize,
    out_actual_handles: &mut usize,
) -> crate::syscall::ZxResult {
    if wr_num_handles != 0 || rd_num_handles != 0 {
        return Err(ZxError::ErrInvalidArgs);
    }

    // Atomic write+read operation
    // Write first, then read
    sys_channel_write(handle, options, wr_bytes_ptr, wr_num_bytes, 0, 0)?;
    sys_channel_read(
        handle,
        options,
        rd_bytes_ptr,
        rd_num_bytes,
        0,
        0,
        out_actual_bytes,
        out_actual_handles,
    )
}

pub(crate) fn security_probe_channel_write_precheck() -> bool {
    use core::cell::Cell;
    let calls = Cell::new(0u32);
    let mut channel = Channel::new(HandleValue(1), HandleValue(2));
    if !channel.set_endpoint_rights(HandleValue(1), Rights::Write as u32) {
        return false;
    }
    for _ in 0..MAX_CHANNEL_QUEUE_MESSAGES {
        if channel
            .write_owned(HandleValue(1), Vec::new(), Vec::new())
            .is_err()
        {
            return false;
        }
    }
    let full = channel.write_with_transfer(HandleValue(1), Vec::new(), vec![7], |handles| {
        calls.set(calls.get().saturating_add(1));
        Ok(handles.to_vec())
    });
    if full != Err(ZxError::ErrShouldWait) || calls.get() != 0 {
        return false;
    }
    if channel.queue1.len() != MAX_CHANNEL_QUEUE_MESSAGES {
        return false;
    }
    if !channel.set_endpoint_rights(HandleValue(1), 0) {
        return false;
    }
    let denied = channel.write_with_transfer(HandleValue(1), Vec::new(), vec![7], |handles| {
        calls.set(calls.get().saturating_add(1));
        Ok(handles.to_vec())
    });
    if denied != Err(ZxError::ErrAccessDenied) || calls.get() != 0 {
        return false;
    }
    if !channel.set_endpoint_rights(HandleValue(1), Rights::Write as u32) {
        return false;
    }
    let too_many = channel.write_with_transfer(
        HandleValue(1),
        Vec::new(),
        alloc::vec![0; MAX_CHANNEL_MSG_HANDLES + 1],
        |handles| {
            calls.set(calls.get().saturating_add(1));
            Ok(handles.to_vec())
        },
    );
    if too_many != Err(ZxError::ErrInvalidArgs) || calls.get() != 0 {
        return false;
    }
    channel.state = ChannelState::PeerClosed;
    let closed = channel.write_with_transfer(HandleValue(1), Vec::new(), vec![7], |handles| {
        calls.set(calls.get().saturating_add(1));
        Ok(handles.to_vec())
    });
    if closed != Err(ZxError::ErrPeerClosed) || calls.get() != 0 {
        return false;
    }
    let mut fresh = Channel::new(HandleValue(3), HandleValue(4));
    if !fresh.set_endpoint_rights(HandleValue(3), Rights::Write as u32) {
        return false;
    }
    let wrote = fresh.write_with_transfer(HandleValue(3), Vec::new(), vec![7], |handles| {
        calls.set(calls.get().saturating_add(1));
        Ok(handles.to_vec())
    });
    wrote.is_ok() && calls.get() == 1 && fresh.queue1.len() == 1
}
