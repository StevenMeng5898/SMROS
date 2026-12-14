// Plain Rust copies of the shadow-model records. The Verus harness repeats
// these field-for-field inside `verus!`; Verus treats a type brought in by
// `include!` as external and will not reason about it.
//
// `next_free` plus the caller's `free_head` is the allocation chain. It is
// the same LIFO order as `CapArena::alloc_index`. `retired` nodes stay at
// their generation and are not linked. Sibling fields are rebuilt from
// `parent` after each arena update; the proved macros preserve them when
// they copy a node and set them on nodes they create.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CapModelNode {
    pub present: bool,
    pub gen: u32,
    pub retired: bool,
    pub state: u8,
    pub koid: u64,
    pub object: u32,
    pub otype: u8,
    pub rights: u32,
    pub owner: u32,
    pub parent: u32,
    pub first_child: u32,
    pub next_sibling: u32,
    pub prev_sibling: u32,
    pub children: u32,
    pub slot_refs: u32,
    pub depth: u16,
    pub next_free: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CapShadowSlot {
    pub pid: u32,
    pub handle: u32,
    pub cap: u64,
    pub koid: u64,
    pub object: u32,
    pub otype: u8,
    pub rights: u32,
}

/// One row of a process handle table: the real `(pid, handle, cap)` plus the
/// object fields stored beside that handle. α reads every row, not a vector
/// built for a single call.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CapHandleRow {
    pub pid: u32,
    pub handle: u32,
    pub cap: u64,
    pub koid: u64,
    pub object: u32,
    pub otype: u8,
    pub rights: u32,
}
