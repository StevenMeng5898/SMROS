// Pure capability-arena decisions shared by the kernel and the Verus harness.
//
// Macro bodies use literals, not these consts. Verus treats a const from this
// file as external when the macro expands inside the harness.

pub type CapId = u64;

pub const CAP_NONE: CapId = 0;
pub const CAP_GEN_MAX: u32 = 0xFFFF_FFFE;
pub const CAP_OWNER_KERNEL: u32 = 0xFFFF_FFFF;
pub const CAP_ARENA_LIMIT: usize = 65_536;
pub const CAP_LINK_NONE: u32 = u32::MAX;

pub const CAP_STATE_FREE: u8 = 0;
pub const CAP_STATE_LIVE: u8 = 1;
pub const CAP_STATE_REVOKED: u8 = 2;
pub const CAP_STATE_ZOMBIE: u8 = 3;

// Same bits as `((index + 1) << 32) | gen` while `gen` fits in 32 bits.
// Mul/add keeps the split expressible in a Verus spec, which has no shift.
macro_rules! smros_cap_id_encode_body {
    ($index:expr, $gen:expr) => {{
        (($index as u64) + 1) * 0x1_0000_0000u64 + ($gen as u64)
    }};
}

macro_rules! smros_cap_id_decode_body {
    ($id:expr, $len:expr) => {{
        let index_tag = $id / 0x1_0000_0000u64;
        let generation = $id % 0x1_0000_0000u64;
        if index_tag == 0 || index_tag > ($len as u64) {
            None
        } else {
            Some((((index_tag - 1) as usize), (generation as u32)))
        }
    }};
}

macro_rules! smros_cap_gen_step_body {
    ($gen:expr, $max:expr) => {{
        if $gen >= $max {
            None
        } else {
            Some($gen + 1)
        }
    }};
}

macro_rules! smros_cap_release_decision_body {
    ($slot_refs_after:expr, $children:expr) => {{
        if $slot_refs_after > 0 {
            0u8
        } else if $children == 0 {
            1u8
        } else {
            2u8
        }
    }};
}

macro_rules! smros_cap_audit_node_body {
    (
        $state:expr,
        $retired:expr,
        $slot_refs:expr,
        $children:expr,
        $depth:expr,
        $parent:expr,
        $rights:expr,
        $parent_state:expr,
        $parent_rights:expr,
        $parent_depth:expr,
        $has_parent:expr
    ) => {{
        let state_ok = $state <= 3u8;
        let retired_ok = !$retired || $state == 0u8;
        let live_ok = $state != 1u8 || $slot_refs > 0;
        let zombie_ok = $state != 3u8 || ($slot_refs == 0 && $children > 0);
        let free_ok = $state != 0u8
            || ($slot_refs == 0 && $children == 0 && $depth == 0 && $parent == 0xFFFF_FFFFu32);
        let root_ok = $has_parent || ($parent == 0xFFFF_FFFFu32 && ($state == 0u8 || $depth == 0));
        let parent_ok = !$has_parent
            || ($parent != 0xFFFF_FFFFu32
                && $state != 0u8
                && $parent_state != 0u8
                && ($depth as u32) == ($parent_depth as u32) + 1
                && ($rights & !$parent_rights) == 0);
        state_ok && retired_ok && live_ok && zombie_ok && free_ok && root_ok && parent_ok
    }};
}

macro_rules! smros_cap_count_state_body {
    ($wrap:ident, $nodes:expr, $state:expr, $i:ident, $n:ident, [$($inv:tt)*]) => {
        $wrap!({
            let mut $i: usize = 0;
            let mut $n: usize = 0;
            while $i < $nodes.len()
                $($inv)*
            {
                if $nodes[$i] == $state {
                    $n = $n + 1;
                }
                $i = $i + 1;
            }
            $n
        })
    };
}
