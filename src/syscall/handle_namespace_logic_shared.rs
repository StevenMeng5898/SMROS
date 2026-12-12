// Per-process handle slots.
//
// A user-visible handle is either an encoded slot (index + generation) or the
// object id of a kernel object adopted into the same table (channels, Linux
// description handles). Closing a slot bumps its generation, so a reused slot
// rejects the previous encoded value. The kernel table used by EL1 is separate
// and is not represented here.

pub const PROCESS_HANDLE_SLOTS: usize = 1024;
pub const PROCESS_HANDLE_INDEX_BITS: u32 = 10;
pub const PROCESS_HANDLE_PREFIX: u32 = 0x4000_0000;
pub const PROCESS_HANDLE_PREFIX_MASK: u32 = 0xC000_0000;
pub const PROCESS_HANDLE_INDEX_MASK: u32 = (1 << PROCESS_HANDLE_INDEX_BITS) - 1;
pub const PROCESS_HANDLE_GENERATION_MAX: u32 = (1 << (30 - PROCESS_HANDLE_INDEX_BITS)) - 1;

macro_rules! smros_handle_generation_matches_body {
    ($slot_generation:expr, $handle_generation:expr) => {{
        $slot_generation == $handle_generation
    }};
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleNamespaceError {
    Missing,
    WrongType,
    AccessDenied,
    Full,
    Invalid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandleSlot<T> {
    pub generation: u32,
    /// Set when the generation reaches `PROCESS_HANDLE_GENERATION_MAX`.
    /// A retired slot is never handed out again.
    pub retired: bool,
    pub value: Option<T>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandleNamespace<T> {
    slots: Vec<HandleSlot<T>>,
    limit: usize,
}

macro_rules! smros_handle_encode_body {
    ($index:expr, $generation:expr, $slots:expr, $gen_max:expr, $prefix:expr, $index_bits:expr) => {{
        if $index >= $slots || $generation == 0 || $generation > $gen_max {
            None
        } else {
            Some($prefix | ($generation << $index_bits) | ($index as u32))
        }
    }};
}

macro_rules! smros_handle_decode_body {
    ($value:expr, $prefix:expr, $prefix_mask:expr, $index_mask:expr, $index_bits:expr, $slots:expr) => {{
        if $value & $prefix_mask != $prefix {
            None
        } else {
            let index = ($value & $index_mask) as usize;
            let generation = ($value & !$prefix_mask) >> $index_bits;
            if index >= $slots || generation == 0 {
                None
            } else {
                Some((index, generation))
            }
        }
    }};
}

/// `0` allowed, `1` missing, `2` wrong type, `3` access denied.
macro_rules! smros_handle_authorize_body {
    ($found:expr, $actual_type:expr, $expected_type:expr, $rights:expr, $required_rights:expr) => {{
        if !$found {
            1u8
        } else if $actual_type != $expected_type {
            2u8
        } else if ($rights & $required_rights) != $required_rights {
            3u8
        } else {
            0u8
        }
    }};
}

macro_rules! smros_handle_next_generation_body {
    ($generation:expr, $gen_max:expr) => {{
        if $generation >= $gen_max {
            None
        } else {
            Some($generation + 1)
        }
    }};
}

macro_rules! smros_handle_fd_slot_available_body {
    ($open_fds:expr, $limit:expr, $replacing:expr) => {{
        $replacing || $open_fds < $limit
    }};
}
