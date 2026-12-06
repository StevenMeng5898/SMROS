extern crate alloc;
extern crate self as bitflags;

#[macro_export]
macro_rules! bitflags {
    ($($tt:tt)*) => {};
}

pub const INVALID_HANDLE: u32 = 0xFFFF_FFFF;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandleValue(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectType {
    Event = 5,
    EventPair = 12,
    Socket = 4,
    Timer = 9,
    Semaphore = 26,
    MessageQueue = 33,
    TimerFd = 36,
}

#[repr(u32)]
pub enum Rights {
    Transfer = 1 << 1,
    Duplicate = 1 << 2,
    Read = 1 << 3,
    Write = 1 << 4,
    Signal = 1 << 5,
    SignalPeer = 1 << 13,
}

pub type ZxResult<T = ()> = Result<T, ZxError>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZxError {
    ErrNoMemory,
    ErrInvalidArgs,
    ErrBadHandle,
    ErrPeerClosed,
    ErrNotFound,
    ErrAccessDenied,
    ErrShouldWait,
}

pub fn default_rights_for_object(_object_type: ObjectType) -> u32 {
    Rights::Transfer as u32 | Rights::Read as u32 | Rights::Write as u32
}

pub fn rights_are_valid(_rights: u32) -> bool {
    true
}

pub fn rights_contain(rights: u32, required: u32) -> bool {
    rights & required == required
}

pub mod kernel_objects {
    pub use crate::{default_rights_for_object, rights_are_valid, ObjectType, Rights};

    pub mod channel {
        pub const CHANNEL_SIGNAL_READABLE: u32 = 1 << 0;
        pub const CHANNEL_SIGNAL_PEER_CLOSED: u32 = 1 << 2;
    }
}

pub(crate) mod object_logic {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../src/kernel_objects/object_logic_shared.rs"
    ));

    pub fn handle_is_valid(handle: u32, invalid: u32) -> bool {
        smros_ko_handle_is_valid_body!(handle, invalid)
    }

    pub fn signal_update(current: u32, clear_mask: u32, set_mask: u32) -> u32 {
        smros_ko_signal_update_body!(current, clear_mask, set_mask)
    }

    pub fn empty_peer_queue_read_error(peer_open: bool) -> super::ZxError {
        smros_ko_empty_peer_queue_read_error_body!(
            peer_open,
            super::ZxError::ErrShouldWait,
            super::ZxError::ErrPeerClosed
        )
    }
}

pub(crate) mod syscall {
    use std::cell::Cell;

    thread_local! {
        static REMAP: Cell<Option<(u32, u32)>> = const { Cell::new(None) };
    }

    pub(crate) fn set_remap(from: u32, to: u32) {
        REMAP.with(|slot| slot.set(Some((from, to))));
    }

    pub(crate) fn publish_created_handle(
        handle: u32,
        _obj_type: super::ObjectType,
    ) -> super::ZxResult<u32> {
        Ok(handle)
    }

    pub(crate) fn revoke_created_handle(_handle: u32) {}

    pub(crate) fn el0_resolve_handle(handle: u32) -> Option<u32> {
        REMAP.with(|slot| match slot.get() {
            Some((from, to)) if from == handle => Some(to),
            _ => Some(handle),
        })
    }

    pub(crate) mod syscall_logic {
        pub(crate) fn event_signal_mask() -> u32 {
            u32::MAX
        }
        pub(crate) fn eventpair_signal_mask() -> u32 {
            u32::MAX
        }
        pub(crate) fn user_signal_mask() -> u32 {
            u32::MAX
        }
        pub(crate) fn signal_mask_allowed(
            clear_mask: u32,
            set_mask: u32,
            allowed_mask: u32,
        ) -> bool {
            (clear_mask | set_mask) & !allowed_mask == 0
        }
    }
}

pub(crate) mod kernel_lowlevel {
    pub(crate) mod kernel_budget {
        pub(crate) fn heap_room_for(_extra: usize) -> bool {
            true
        }
        pub(crate) fn object_bytes() -> usize {
            0
        }
    }
}

#[path = "../../../src/kernel_objects/compat.rs"]
mod compat;

use compat::CompatObjectTable;
use kernel_objects::channel::CHANNEL_SIGNAL_PEER_CLOSED;

#[test]
fn close_marks_the_peer_closed_and_drops_the_object() {
    let mut table = CompatObjectTable::new();
    let (left, right) = table
        .create_pair(ObjectType::EventPair)
        .expect("pair");
    assert!(table.close_and_take_waiters(left).0);
    assert_eq!(
        table.signals(right).unwrap() & CHANNEL_SIGNAL_PEER_CLOSED,
        CHANNEL_SIGNAL_PEER_CLOSED
    );
    assert!(!table.close_and_take_waiters(left).0);
}

#[test]
fn encoded_user_handle_close_only_closes_the_original_object() {
    let mut table = CompatObjectTable::new();
    let (left, right) = table
        .create_pair(ObjectType::EventPair)
        .expect("pair");
    syscall::set_remap(0x1000, left.0);
    assert!(table.close_and_take_waiters(HandleValue(0x1000)).0);
    assert_eq!(
        table.signals(right).unwrap() & CHANNEL_SIGNAL_PEER_CLOSED,
        CHANNEL_SIGNAL_PEER_CLOSED
    );
}

#[test]
fn write_wakes_the_reader_parked_on_the_queued_peer() {
    let mut table = CompatObjectTable::new();
    let (read, write) = table.create_pair(ObjectType::EventPair).expect("pair");
    assert!(table.park_read_waiter(read, 42));
    assert_eq!(
        table.take_read_waiter(write),
        None,
        "the write end must not own the blocked reader"
    );
    table.write_bytes(write, b"a").expect("write");
    assert_eq!(table.take_queued_waiter(write), Some(42));
    assert_eq!(table.take_read_waiter(read), None);
}

#[test]
fn close_write_end_releases_the_blocked_reader() {
    let mut table = CompatObjectTable::new();
    let (read, write) = table.create_pair(ObjectType::EventPair).expect("pair");
    assert!(table.park_read_waiter(read, 7));
    let (closed, waiter, peer_waiter) = table.close_and_take_waiters(write);
    assert!(closed);
    assert!(waiter.is_empty());
    assert_eq!(peer_waiter, vec![7]);
}

#[test]
fn second_pipe_reader_keeps_the_first_waiter() {
    let mut table = CompatObjectTable::new();
    let (read, write) = table.create_pair(ObjectType::EventPair).expect("pair");
    assert!(table.park_read_waiter(read, 1));
    assert!(table.park_read_waiter(read, 2));
    table.write_bytes(write, b"a").expect("write");
    assert_eq!(table.take_queued_waiter(write), Some(1));
    assert_eq!(table.take_queued_waiter(write), Some(2));
}
