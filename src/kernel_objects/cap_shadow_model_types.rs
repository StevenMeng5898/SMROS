// Plain Rust copies of the shadow-model records. The Verus harness repeats
// these field-for-field inside `verus!`; Verus treats a type brought in by
// `include!` as external and will not reason about it.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CapModelNode {
    pub present: bool,
    pub gen: u32,
    pub state: u8,
    pub koid: u64,
    pub object: u32,
    pub otype: u8,
    pub rights: u32,
    pub owner: u32,
    pub parent: u32,
    pub depth: u16,
    pub children: u32,
    pub slot_refs: u32,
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
