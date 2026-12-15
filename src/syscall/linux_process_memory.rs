use alloc::string::String;
use alloc::vec::Vec;
#[cfg(target_arch = "aarch64")]
use core::marker::PhantomData;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};



use crate::kernel_lowlevel::memory::{PageFrameAllocator, PAGE_SIZE};
#[cfg(target_arch = "aarch64")]
use crate::kernel_lowlevel::Aarch64AddressSpace;
use crate::kernel_objects::ObjectType;

use super::{linux_process, linux_task, syscall_logic, SysError};

include!("linux_process_memory_logic_shared.rs");
include!("linux_runtime_lock_shared.rs");

static LINUX_MEMORY_GENERATION: AtomicUsize = AtomicUsize::new(0);
const LINUX_SHARED_FILE_PAGE_CACHE_LIMIT: usize = 64;
const LINUX_MAX_PROCESS_MAPPINGS: usize = 4096;

fn bump_memory_generation() {
    LINUX_MEMORY_GENERATION.fetch_add(1, Ordering::SeqCst);
}

pub(crate) fn memory_generation() -> usize {
    LINUX_MEMORY_GENERATION.load(Ordering::SeqCst)
}

#[derive(Clone)]
pub(crate) enum LinuxMappingSource {
    Anonymous,
    File {
        fd: usize,
        offset: u64,
        path: String,
        object_id: u64,
        backing_len: usize,
    },
    SharedMemory {
        id: u32,
    },
}

impl LinuxMappingSource {
    fn try_clone_for_fork(&self) -> Result<Self, SysError> {
        self.try_slice(0)
    }

    fn try_slice(&self, delta: usize) -> Result<Self, SysError> {
        match self {
            Self::Anonymous => Ok(Self::Anonymous),
            Self::File {
                fd,
                offset,
                path,
                object_id,
                backing_len,
            } => {
                let mut sliced_path = String::new();
                sliced_path
                    .try_reserve_exact(path.len())
                    .map_err(|_| SysError::ENOMEM)?;
                sliced_path.push_str(path);
                Ok(Self::File {
                    fd: *fd,
                    offset: offset.saturating_add(delta as u64),
                    path: sliced_path,
                    object_id: *object_id,
                    backing_len: *backing_len,
                })
            }
            Self::SharedMemory { id } => Ok(Self::SharedMemory { id: *id }),
        }
    }
}

pub(crate) struct LinuxProcessMapping {
    pub addr: usize,
    pub len: usize,
    pub prot: usize,
    pub flags: usize,
    pub pages: Vec<LinuxPageBacking>,
    pub source: LinuxMappingSource,
}

#[derive(Clone, Copy)]
pub(crate) struct LinuxFileMappingSyncRange {
    pub fd: usize,
    pub address: usize,
    pub file_offset: usize,
    pub len: usize,
}

struct LinuxMappingMetadataPlan {
    mappings: Vec<LinuxProcessMapping>,
    removed: Vec<LinuxPageBacking>,
    shared_attachments: Vec<LinuxSharedAttachmentRecord>,
    detached: Vec<(u32, usize)>,
}

impl LinuxMappingMetadataPlan {
    fn try_clone_mapping(mapping: &LinuxProcessMapping) -> Result<LinuxProcessMapping, SysError> {
        let mut pages = Vec::new();
        pages
            .try_reserve_exact(mapping.pages.len())
            .map_err(|_| SysError::ENOMEM)?;
        pages.extend_from_slice(&mapping.pages);
        Ok(LinuxProcessMapping {
            addr: mapping.addr,
            len: mapping.len,
            prot: mapping.prot,
            flags: mapping.flags,
            pages,
            source: mapping.source.try_clone_for_fork()?,
        })
    }

    fn try_clone_mapping_metadata(memory: &LinuxProcessMemory) -> Result<Self, SysError> {
        let mut mappings = Vec::new();
        mappings
            .try_reserve_exact(memory.mappings.len())
            .map_err(|_| SysError::ENOMEM)?;
        for mapping in &memory.mappings {
            mappings.push(Self::try_clone_mapping(mapping)?);
        }

        let mut shared_attachments = Vec::new();
        shared_attachments
            .try_reserve_exact(memory.shared_attachments.len())
            .map_err(|_| SysError::ENOMEM)?;
        shared_attachments.extend_from_slice(&memory.shared_attachments);
        Ok(Self {
            mappings,
            removed: Vec::new(),
            shared_attachments,
            detached: Vec::new(),
        })
    }

    fn try_mapping_piece(
        mapping: &LinuxProcessMapping,
        start: usize,
        end: usize,
        prot: usize,
    ) -> Result<LinuxProcessMapping, SysError> {
        let start_page = (start - mapping.addr) / PAGE_SIZE;
        let end_page = (end - mapping.addr) / PAGE_SIZE;
        let mut pages = Vec::new();
        pages
            .try_reserve_exact(end_page - start_page)
            .map_err(|_| SysError::ENOMEM)?;
        pages.extend_from_slice(&mapping.pages[start_page..end_page]);
        Ok(LinuxProcessMapping {
            addr: start,
            len: end - start,
            prot,
            flags: mapping.flags,
            pages,
            source: mapping.source.try_slice(start - mapping.addr)?,
        })
    }

    fn try_transform_range(
        &mut self,
        address: usize,
        len: usize,
        replacement_prot: Option<usize>,
    ) -> Result<(), SysError> {
        let end = address.checked_add(len).ok_or(SysError::EINVAL)?;
        let mut mapping_count = 0usize;
        let mut removed_count = 0usize;
        for mapping in &self.mappings {
            if !ranges_overlap(address, len, mapping.addr, mapping.len) {
                mapping_count = mapping_count.checked_add(1).ok_or(SysError::ENOMEM)?;
                continue;
            }
            let mapping_end = mapping.addr + mapping.len;
            let overlap_start = core::cmp::max(address, mapping.addr);
            let overlap_end = core::cmp::min(end, mapping_end);
            mapping_count = mapping_count
                .checked_add(usize::from(overlap_start > mapping.addr))
                .and_then(|count| count.checked_add(usize::from(replacement_prot.is_some())))
                .and_then(|count| count.checked_add(usize::from(overlap_end < mapping_end)))
                .ok_or(SysError::ENOMEM)?;
            if replacement_prot.is_none() {
                removed_count = removed_count
                    .checked_add((overlap_end - overlap_start) / PAGE_SIZE)
                    .ok_or(SysError::ENOMEM)?;
            }
        }

        let mut transformed = Vec::new();
        transformed
            .try_reserve_exact(mapping_count)
            .map_err(|_| SysError::ENOMEM)?;
        self.removed
            .try_reserve_exact(removed_count)
            .map_err(|_| SysError::ENOMEM)?;

        let mappings = core::mem::take(&mut self.mappings);
        for mapping in mappings {
            if !ranges_overlap(address, len, mapping.addr, mapping.len) {
                transformed.push(mapping);
                continue;
            }
            let mapping_end = mapping.addr + mapping.len;
            let overlap_start = core::cmp::max(address, mapping.addr);
            let overlap_end = core::cmp::min(end, mapping_end);
            let start_page = (overlap_start - mapping.addr) / PAGE_SIZE;
            let end_page = (overlap_end - mapping.addr) / PAGE_SIZE;
            if replacement_prot.is_none() {
                self.removed
                    .extend_from_slice(&mapping.pages[start_page..end_page]);
            }
            if overlap_start > mapping.addr {
                transformed.push(Self::try_mapping_piece(
                    &mapping,
                    mapping.addr,
                    overlap_start,
                    mapping.prot,
                )?);
            }
            if let Some(prot) = replacement_prot {
                transformed.push(Self::try_mapping_piece(
                    &mapping,
                    overlap_start,
                    overlap_end,
                    prot,
                )?);
            }
            if overlap_end < mapping_end {
                transformed.push(Self::try_mapping_piece(
                    &mapping,
                    overlap_end,
                    mapping_end,
                    mapping.prot,
                )?);
            }
        }
        self.mappings = transformed;
        Ok(())
    }

    fn try_reserve_mapping_slot(&mut self) -> Result<(), SysError> {
        self.mappings
            .try_reserve_exact(1)
            .map_err(|_| SysError::ENOMEM)
    }

    fn insert_mapping(&mut self, mapping: LinuxProcessMapping) {
        let index = self
            .mappings
            .iter()
            .position(|candidate| candidate.addr > mapping.addr)
            .unwrap_or(self.mappings.len());
        self.mappings.insert(index, mapping);
    }

    fn take_mapping(&mut self, address: usize, len: usize) -> Option<LinuxProcessMapping> {
        let index = self
            .mappings
            .iter()
            .position(|mapping| mapping.addr == address && mapping.len == len)?;
        Some(self.mappings.remove(index))
    }

    fn try_reserve_attachment_slot(&mut self) -> Result<(), SysError> {
        self.shared_attachments
            .try_reserve_exact(1)
            .map_err(|_| SysError::ENOMEM)
    }

    fn try_prepare_attachment_reconciliation(&mut self) -> Result<(), SysError> {
        self.detached
            .try_reserve_exact(self.shared_attachments.len())
            .map_err(|_| SysError::ENOMEM)
    }

    fn reconcile_shared_attachments(&mut self) {
        let mappings = &self.mappings;
        let detached = &mut self.detached;
        self.shared_attachments.retain(|attachment| {
            let has_mapping = mappings.iter().any(|mapping| {
                matches!(
                    mapping.source,
                    LinuxMappingSource::SharedMemory { id } if id == attachment.object_id
                ) && ranges_overlap(attachment.addr, attachment.len, mapping.addr, mapping.len)
            });
            if !has_mapping {
                detached.push(
                    linux_shared_attachment_detached_reference(*attachment, &[])
                        .expect("missing shared mapping detaches the attachment"),
                );
            }
            has_mapping
        });
    }
}

#[derive(Clone, Copy)]
struct LinuxMappedPage {
    address: usize,
    backing: LinuxPageBacking,
    prot: usize,
}

#[derive(Clone, Copy)]
struct LinuxPageProtectionChange {
    address: usize,
    old_prot: usize,
    new_prot: usize,
}

pub(crate) struct BrkState {
    pub start: usize,
    pub current: usize,
    pub limit: usize,
    pub pages: Vec<LinuxPageBacking>,
}

impl BrkState {
    fn new() -> Self {
        Self {
            start: LINUX_BRK_BASE,
            current: LINUX_BRK_BASE,
            limit: LINUX_BRK_LIMIT,
            pages: Vec::new(),
        }
    }
}

#[derive(Clone, Copy)]
struct LinuxPrivatePageHint {
    address: usize,
    pfn: u64,
}

pub(crate) struct LinuxProcessMemory {
    pub pid: usize,
    generation: usize,
    /// Address-space metadata charged to `pid` until this object is dropped.
    address_space_accounted: usize,
    /// mmap page-metadata charged to `pid` and released by munmap.
    mapping_accounted: usize,
    private_page_tracking_enabled: bool,
    private_page_hints: Vec<LinuxPrivatePageHint>,
    #[cfg(target_arch = "aarch64")]
    pub address_space: Aarch64AddressSpace,
    #[cfg(not(target_arch = "aarch64"))]
    address_space: FallbackAddressSpace,
    pub mappings: Vec<LinuxProcessMapping>,
    shared_attachments: Vec<LinuxSharedAttachmentRecord>,
    pub initial_stack: Option<(usize, usize)>,
    pub next_addr: usize,
    pub brk: BrkState,
}

#[cfg(not(target_arch = "aarch64"))]
struct FallbackAddressSpace {
    root_paddr: u64,
    #[cfg(target_arch = "riscv64")]
    cached_leaf_table: u64,
    #[cfg(target_arch = "riscv64")]
    cached_vpn2: usize,
    #[cfg(target_arch = "riscv64")]
    cached_vpn1: usize,
}

#[cfg(target_arch = "riscv64")]
// POSIX condition-variable stress cases hold up to 200 forked address spaces
// before reaping them. Each address space currently needs roughly forty Sv39
// tables for the staged user mappings, so keep bounded storage for that peak
// plus headroom for concurrent workloads.
const RISCV_PAGE_TABLE_COUNT: usize = 16384;

#[cfg(target_arch = "riscv64")]
const RISCV_PTE_V: u64 = 1 << 0;
#[cfg(target_arch = "riscv64")]
const RISCV_PTE_R: u64 = 1 << 1;
#[cfg(target_arch = "riscv64")]
const RISCV_PTE_W: u64 = 1 << 2;
#[cfg(target_arch = "riscv64")]
const RISCV_PTE_X: u64 = 1 << 3;
#[cfg(target_arch = "riscv64")]
const RISCV_PTE_U: u64 = 1 << 4;
#[cfg(target_arch = "riscv64")]
const RISCV_PTE_A: u64 = 1 << 6;
#[cfg(target_arch = "riscv64")]
const RISCV_PTE_D: u64 = 1 << 7;
#[cfg(target_arch = "riscv64")]
const RISCV_PTE_PPN_MASK: u64 = 0x003f_ffff_ffff_fc00;

#[cfg(target_arch = "riscv64")]
#[repr(C, align(4096))]
struct RiscvPageTable {
    entries: [u64; 512],
}

#[cfg(target_arch = "riscv64")]
impl RiscvPageTable {
    const fn new() -> Self {
        Self { entries: [0; 512] }
    }
}

#[cfg(target_arch = "riscv64")]
static mut RISCV_PAGE_TABLE_POOL: [RiscvPageTable; RISCV_PAGE_TABLE_COUNT] =
    [const { RiscvPageTable::new() }; RISCV_PAGE_TABLE_COUNT];
#[cfg(target_arch = "riscv64")]
static RISCV_PAGE_TABLE_USED: [AtomicBool; RISCV_PAGE_TABLE_COUNT] =
    [const { AtomicBool::new(false) }; RISCV_PAGE_TABLE_COUNT];

#[cfg(target_arch = "riscv64")]
fn reset_riscv_page_tables() {
    for index in 0..RISCV_PAGE_TABLE_COUNT {
        if RISCV_PAGE_TABLE_USED[index].swap(false, Ordering::AcqRel) {
            let table = unsafe {
                core::ptr::addr_of_mut!(RISCV_PAGE_TABLE_POOL)
                    .cast::<RiscvPageTable>()
                    .add(index)
            };
            unsafe { table.write(RiscvPageTable::new()) };
        }
    }
}

#[cfg(target_arch = "riscv64")]
fn alloc_riscv_page_table() -> Option<u64> {
    for index in 0..RISCV_PAGE_TABLE_COUNT {
        if RISCV_PAGE_TABLE_USED[index]
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            let table = unsafe {
                core::ptr::addr_of_mut!(RISCV_PAGE_TABLE_POOL)
                    .cast::<RiscvPageTable>()
                    .add(index)
            };
            unsafe { table.write(RiscvPageTable::new()) };
            return Some(table as u64);
        }
    }
    None
}

#[cfg(target_arch = "riscv64")]
fn riscv_page_table_index(paddr: u64) -> Option<usize> {
    let base = core::ptr::addr_of!(RISCV_PAGE_TABLE_POOL) as u64;
    let size = core::mem::size_of::<RiscvPageTable>() as u64;
    let offset = paddr.checked_sub(base)?;
    if offset % size != 0 {
        return None;
    }
    let index = usize::try_from(offset / size).ok()?;
    (index < RISCV_PAGE_TABLE_COUNT).then_some(index)
}

#[cfg(target_arch = "riscv64")]
unsafe fn free_riscv_page_table(paddr: u64) {
    let Some(index) = riscv_page_table_index(paddr) else {
        return;
    };
    if !RISCV_PAGE_TABLE_USED[index].swap(false, Ordering::AcqRel) {
        return;
    }
    let table = core::ptr::addr_of_mut!(RISCV_PAGE_TABLE_POOL)
        .cast::<RiscvPageTable>()
        .add(index);
    let entries = (*table).entries;
    for entry in entries {
        if let Some(child) = riscv_table_from_pte(entry) {
            free_riscv_page_table(child as u64);
        }
    }
    table.write(RiscvPageTable::new());
}

#[cfg(target_arch = "riscv64")]
fn riscv_table_from_pte(pte: u64) -> Option<*mut RiscvPageTable> {
    if pte & RISCV_PTE_V == 0 || pte & (RISCV_PTE_R | RISCV_PTE_W | RISCV_PTE_X | RISCV_PTE_U) != 0
    {
        return None;
    }
    let paddr = ((pte & RISCV_PTE_PPN_MASK) >> 10) << 12;
    riscv_page_table_index(paddr).map(|_| paddr as *mut RiscvPageTable)
}

#[cfg(target_arch = "riscv64")]
fn riscv_table_pte(paddr: u64) -> u64 {
    RISCV_PTE_V | (((paddr >> 12) << 10) & RISCV_PTE_PPN_MASK)
}

#[cfg(target_arch = "riscv64")]
unsafe fn clone_riscv_page_table(root_paddr: u64) -> Option<u64> {
    let cloned_root = alloc_riscv_page_table()?;
    let source = root_paddr as *const RiscvPageTable;
    let destination = cloned_root as *mut RiscvPageTable;
    (*destination).entries.copy_from_slice(&(*source).entries);
    for index in 0..(*source).entries.len() {
        let entry = (*source).entries[index];
        let Some(child) = riscv_table_from_pte(entry) else {
            continue;
        };
        let Some(cloned_child) = clone_riscv_page_table(child as u64) else {
            free_riscv_page_table(cloned_root);
            return None;
        };
        (*destination).entries[index] = riscv_table_pte(cloned_child);
    }
    Some(cloned_root)
}

#[cfg(target_arch = "riscv64")]
fn riscv_leaf_pte(paddr: u64, readable: bool, writable: bool, executable: bool, user: bool) -> u64 {
    let mut pte = RISCV_PTE_V | RISCV_PTE_A;
    if readable {
        pte |= RISCV_PTE_R;
    }
    if writable {
        pte |= RISCV_PTE_W | RISCV_PTE_D;
    }
    if executable {
        pte |= RISCV_PTE_X;
    }
    if user {
        pte |= RISCV_PTE_U;
    }
    pte | (((paddr >> 12) << 10) & RISCV_PTE_PPN_MASK)
}

#[cfg(target_arch = "riscv64")]
unsafe fn riscv_leaf_table(
    root_paddr: u64,
    vaddr: usize,
    create: bool,
) -> Option<*mut RiscvPageTable> {
    let vpn = [
        (vaddr >> 12) & 0x1ff,
        (vaddr >> 21) & 0x1ff,
        (vaddr >> 30) & 0x1ff,
    ];
    let mut table = root_paddr as *mut RiscvPageTable;
    for level in [2usize, 1usize] {
        let entry = (*table).entries[vpn[level]];
        if entry & RISCV_PTE_V == 0 {
            if !create {
                return None;
            }
            let child = alloc_riscv_page_table()?;
            (*table).entries[vpn[level]] = riscv_table_pte(child);
            table = child as *mut RiscvPageTable;
        } else {
            table = riscv_table_from_pte(entry)?;
        }
    }
    Some(table)
}

#[cfg(target_arch = "riscv64")]
unsafe fn riscv_leaf_slot(root_paddr: u64, vaddr: usize, create: bool) -> Option<*mut u64> {
    let table = riscv_leaf_table(root_paddr, vaddr, create)?;
    let vpn0 = (vaddr >> 12) & 0x1ff;
    Some((*table).entries.as_mut_ptr().add(vpn0))
}

#[cfg(target_arch = "riscv64")]
unsafe fn riscv_map_page(
    root_paddr: u64,
    vaddr: usize,
    paddr: u64,
    readable: bool,
    writable: bool,
    executable: bool,
    user: bool,
) -> Result<(), SysError> {
    let slot = riscv_leaf_slot(root_paddr, vaddr, true).ok_or(SysError::ENOMEM)?;
    let current = *slot;
    if current & RISCV_PTE_V != 0 {
        return Err(SysError::EINVAL);
    }
    *slot = riscv_leaf_pte(paddr, readable, writable, executable, user);
    Ok(())
}

#[cfg(target_arch = "riscv64")]
unsafe fn riscv_translate_user(root_paddr: u64, vaddr: usize, write: bool) -> Option<usize> {
    let slot = riscv_leaf_slot(root_paddr, vaddr, false)?;
    let pte = *slot;
    if pte & (RISCV_PTE_V | RISCV_PTE_U) != (RISCV_PTE_V | RISCV_PTE_U)
        || pte & (RISCV_PTE_R | RISCV_PTE_W | RISCV_PTE_X) == 0
        || (write && pte & RISCV_PTE_W == 0)
    {
        return None;
    }
    let paddr = ((pte & RISCV_PTE_PPN_MASK) >> 10) << 12;
    paddr
        .checked_add((vaddr & (PAGE_SIZE - 1)) as u64)
        .and_then(|address| usize::try_from(address).ok())
}

#[cfg(target_arch = "riscv64")]
impl FallbackAddressSpace {
    fn clone_for_fork(parent: &Self) -> Result<Self, SysError> {
        let root_paddr =
            unsafe { clone_riscv_page_table(parent.root_paddr) }.ok_or(SysError::ENOMEM)?;
        Ok(Self {
            root_paddr,
            cached_leaf_table: 0,
            cached_vpn2: usize::MAX,
            cached_vpn1: usize::MAX,
        })
    }

    fn new(_pid: usize) -> Result<Self, SysError> {
        let root_paddr = alloc_riscv_page_table().ok_or(SysError::ENOMEM)?;
        // Keep the kernel image, kernel data/stack, and firmware handoff
        // addresses available after switching to the process's Sv39 root.
        unsafe {
            let root = root_paddr as *mut RiscvPageTable;
            (*root).entries[2] = riscv_leaf_pte(0x8000_0000, true, true, true, false);
            let uart = crate::kernel_lowlevel::drivers::uart_base();
            if uart != 0 {
                riscv_map_page(
                    root_paddr,
                    crate::kernel_lowlevel::RISCV_USER_UART_ALIAS,
                    (uart & !(PAGE_SIZE - 1)) as u64,
                    true,
                    true,
                    false,
                    false,
                )?;
            }
            let mut virtio_mmio_index = 0;
            while let Some(reg) =
                crate::kernel_lowlevel::drivers::virtio_mmio_reg(virtio_mmio_index)
            {
                let page_base = reg.base & !(PAGE_SIZE - 1);
                let page_count = reg
                    .size
                    .checked_add(PAGE_SIZE - 1)
                    .ok_or(SysError::ENOMEM)?
                    / PAGE_SIZE;
                let mut page_index = 0;
                while page_index < page_count {
                    let page_offset = page_index.checked_mul(PAGE_SIZE).ok_or(SysError::ENOMEM)?;
                    let page = page_base.checked_add(page_offset).ok_or(SysError::ENOMEM)?;
                    let alias_base = crate::kernel_lowlevel::virtio_mmio_user_alias(page_base)
                        .ok_or(SysError::EINVAL)?;
                    let alias_page = alias_base
                        .checked_add(page_offset)
                        .ok_or(SysError::ENOMEM)?;
                    riscv_map_page(
                        root_paddr,
                        alias_page,
                        page as u64,
                        true,
                        true,
                        false,
                        false,
                    )?;
                    page_index += 1;
                }
                virtio_mmio_index += 1;
            }
        }
        Ok(Self {
            root_paddr,
            cached_leaf_table: 0,
            cached_vpn2: usize::MAX,
            cached_vpn1: usize::MAX,
        })
    }

    fn root_paddr(&self) -> u64 {
        self.root_paddr
    }

    fn table_page_count(&self) -> usize {
        1
    }

    fn map_user_page_no_flush(
        &mut self,
        vaddr: usize,
        pfn: u64,
        readable: bool,
        writable: bool,
        executable: bool,
    ) -> Result<(), SysError> {
        let paddr = crate::kernel_lowlevel::memory::PageFrameAllocator::pfn_address(pfn)
            .ok_or(SysError::ENOMEM)?;
        let vpn2 = (vaddr >> 30) & 0x1ff;
        let vpn1 = (vaddr >> 21) & 0x1ff;
        if self.cached_leaf_table == 0 || self.cached_vpn2 != vpn2 || self.cached_vpn1 != vpn1 {
            let table = unsafe { riscv_leaf_table(self.root_paddr, vaddr, true) }
                .ok_or(SysError::ENOMEM)?;
            self.cached_leaf_table = table as u64;
            self.cached_vpn2 = vpn2;
            self.cached_vpn1 = vpn1;
        }
        let vpn0 = (vaddr >> 12) & 0x1ff;
        unsafe {
            let slot = (self.cached_leaf_table as *mut RiscvPageTable)
                .as_mut()
                .ok_or(SysError::ENOMEM)?
                .entries
                .as_mut_ptr()
                .add(vpn0);
            if *slot & RISCV_PTE_V != 0 {
                return Err(SysError::EINVAL);
            }
            *slot = riscv_leaf_pte(paddr as u64, readable, writable, executable, true);
        }
        Ok(())
    }

    fn map_user_page(
        &mut self,
        vaddr: usize,
        pfn: u64,
        readable: bool,
        writable: bool,
        executable: bool,
    ) -> Result<(), SysError> {
        self.map_user_page_no_flush(vaddr, pfn, readable, writable, executable)?;
        crate::kernel_lowlevel::cpu::flush_tlb();
        Ok(())
    }

    fn protect_user_page(
        &mut self,
        vaddr: usize,
        readable: bool,
        writable: bool,
        executable: bool,
    ) -> Result<(), SysError> {
        unsafe {
            let slot = riscv_leaf_slot(self.root_paddr, vaddr, false).ok_or(SysError::EINVAL)?;
            let pte = *slot;
            if pte & (RISCV_PTE_V | RISCV_PTE_U) != (RISCV_PTE_V | RISCV_PTE_U) {
                return Err(SysError::EINVAL);
            }
            let paddr = ((pte & RISCV_PTE_PPN_MASK) >> 10) << 12;
            *slot = riscv_leaf_pte(paddr, readable, writable, executable, true);
        }
        crate::kernel_lowlevel::cpu::flush_tlb();
        Ok(())
    }

    fn unmap_user_page(&mut self, vaddr: usize) -> Result<u64, SysError> {
        unsafe {
            let slot = riscv_leaf_slot(self.root_paddr, vaddr, false).ok_or(SysError::EINVAL)?;
            let pte = *slot;
            if pte & (RISCV_PTE_V | RISCV_PTE_U) != (RISCV_PTE_V | RISCV_PTE_U) {
                return Err(SysError::EINVAL);
            }
            *slot = 0;
            let pfn = ((pte & RISCV_PTE_PPN_MASK) >> 10) as u64;
            crate::kernel_lowlevel::cpu::flush_tlb();
            Ok(pfn)
        }
    }

    fn copy_to_user(&self, vaddr: usize, bytes: &[u8]) -> Result<(), SysError> {
        if !super::syscall_logic::user_buffer_valid(vaddr, bytes.len()) {
            return Err(SysError::EFAULT);
        }
        let mut offset = 0usize;
        while offset < bytes.len() {
            let address = vaddr.checked_add(offset).ok_or(SysError::EFAULT)?;
            let physical = unsafe { riscv_translate_user(self.root_paddr, address, true) }
                .ok_or(SysError::EFAULT)?;
            let chunk = core::cmp::min(
                PAGE_SIZE - (address & (PAGE_SIZE - 1)),
                bytes.len() - offset,
            );
            unsafe {
                core::ptr::copy_nonoverlapping(
                    bytes.as_ptr().add(offset),
                    physical as *mut u8,
                    chunk,
                );
            }
            offset += chunk;
        }
        Ok(())
    }

    fn copy_from_user(&self, vaddr: usize, out: &mut [u8]) -> Result<(), SysError> {
        if !super::syscall_logic::user_buffer_valid(vaddr, out.len()) {
            return Err(SysError::EFAULT);
        }
        let mut offset = 0usize;
        while offset < out.len() {
            let address = vaddr.checked_add(offset).ok_or(SysError::EFAULT)?;
            let physical = unsafe { riscv_translate_user(self.root_paddr, address, false) }
                .ok_or(SysError::EFAULT)?;
            let chunk = core::cmp::min(PAGE_SIZE - (address & (PAGE_SIZE - 1)), out.len() - offset);
            unsafe {
                core::ptr::copy_nonoverlapping(
                    physical as *const u8,
                    out.as_mut_ptr().add(offset),
                    chunk,
                );
            }
            offset += chunk;
        }
        Ok(())
    }

    fn writable_physical(&self, vaddr: usize) -> Option<usize> {
        unsafe { riscv_translate_user(self.root_paddr, vaddr, true) }
    }
}

#[cfg(target_arch = "riscv64")]
impl Drop for FallbackAddressSpace {
    fn drop(&mut self) {
        unsafe { free_riscv_page_table(self.root_paddr) };
    }
}

#[cfg(target_arch = "x86_64")]
impl FallbackAddressSpace {
    fn new(pid: usize) -> Result<Self, SysError> {
        let root_paddr = pid.checked_mul(PAGE_SIZE).ok_or(SysError::ENOMEM)? as u64;
        Ok(Self { root_paddr })
    }

    fn root_paddr(&self) -> u64 {
        self.root_paddr
    }

    fn table_page_count(&self) -> usize {
        1
    }

    fn map_user_page(
        &mut self,
        _vaddr: usize,
        _pfn: u64,
        _readable: bool,
        _writable: bool,
        _executable: bool,
    ) -> Result<(), SysError> {
        Ok(())
    }

    fn protect_user_page(
        &mut self,
        _vaddr: usize,
        _readable: bool,
        _writable: bool,
        _executable: bool,
    ) -> Result<(), SysError> {
        Ok(())
    }

    fn unmap_user_page(&mut self, _vaddr: usize) -> Result<u64, SysError> {
        Ok(0)
    }

    fn copy_to_user(&self, vaddr: usize, bytes: &[u8]) -> Result<(), SysError> {
        x86_64_raw_copy_to_user(vaddr, bytes)
    }

    fn copy_from_user(&self, vaddr: usize, out: &mut [u8]) -> Result<(), SysError> {
        x86_64_raw_copy_from_user(vaddr, out)
    }
}

/// Weak x86_64 copy. aarch64 does not compile these functions; a call from an
/// aarch64 target is a compile error rather than a silent raw-pointer fallback.
#[cfg(target_arch = "x86_64")]
fn x86_64_raw_copy_to_user(vaddr: usize, bytes: &[u8]) -> Result<(), SysError> {
    if !super::syscall_logic::user_buffer_valid(vaddr, bytes.len()) {
        return Err(SysError::EFAULT);
    }
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), vaddr as *mut u8, bytes.len());
    }
    Ok(())
}

#[cfg(target_arch = "x86_64")]
fn x86_64_raw_copy_from_user(vaddr: usize, out: &mut [u8]) -> Result<(), SysError> {
    if !super::syscall_logic::user_buffer_valid(vaddr, out.len()) {
        return Err(SysError::EFAULT);
    }
    unsafe {
        core::ptr::copy_nonoverlapping(vaddr as *const u8, out.as_mut_ptr(), out.len());
    }
    Ok(())
}

pub(crate) struct LinuxMemoryStats {
    pub mapping_count: usize,
    pub mapped_bytes: usize,
    pub committed_pages: usize,
    pub brk_start: usize,
    pub brk_current: usize,
    pub brk_limit: usize,
    pub brk_committed_pages: usize,
}

#[derive(Clone)]
pub(crate) struct LinuxMemoryMappingSnapshot {
    pub addr: usize,
    pub len: usize,
    pub prot: usize,
    pub flags: usize,
    pub pfns: Vec<u64>,
    pub source: LinuxMappingSource,
}

struct LinuxProcessMemoryRuntime {
    memories: Vec<LinuxProcessMemory>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinuxProcessMemoryResourceCounts {
    pub private_pages: usize,
    pub shared_pages: usize,
    pub page_table_pages: usize,
    pub(crate) process_pids: [usize; linux_process::LINUX_PROCESS_LIMIT],
    pub(crate) process_count: usize,
}

impl LinuxProcessMemoryResourceCounts {
    const fn new() -> Self {
        Self {
            private_pages: 0,
            shared_pages: 0,
            page_table_pages: 0,
            process_pids: [0; linux_process::LINUX_PROCESS_LIMIT],
            process_count: 0,
        }
    }
}

struct LinuxSharedPageRuntime {
    // Records stay sorted by (object_id, page_index) so fork/COW operations use
    // logarithmic lookups instead of scanning every shared page.
    pages: Vec<LinuxSharedPageRecord>,
    mmap_objects: Vec<LinuxSharedMmapObject>,
    next_mmap_object_id: u32,
}

struct LinuxSharedMmapObject {
    object_id: u32,
    file_object_id: Option<u64>,
    file_backing_len: Option<usize>,
}

impl LinuxSharedPageRuntime {
    const fn new() -> Self {
        Self {
            pages: Vec::new(),
            mmap_objects: Vec::new(),
            next_mmap_object_id: u32::MAX,
        }
    }
}

#[derive(Clone)]
pub(crate) struct LinuxSharedAttachmentClone {
    pub object_id: u32,
    pub attachment_addr: usize,
    pub attachment_len: usize,
    pub addr: usize,
    pub len: usize,
    pub pages: Vec<LinuxPageBacking>,
    owns_attachment_reference: bool,
}

impl LinuxProcessMemoryRuntime {
    const fn new() -> Self {
        Self {
            memories: Vec::new(),
        }
    }
}

static LINUX_PROCESS_MEMORY_RUNTIME: LinuxRuntimeLock<LinuxProcessMemoryRuntime> =
    LinuxRuntimeLock::new(LinuxProcessMemoryRuntime::new());
static LINUX_SHARED_PAGE_RUNTIME: LinuxRuntimeLock<LinuxSharedPageRuntime> =
    LinuxRuntimeLock::new(LinuxSharedPageRuntime::new());

fn with_runtime<R>(operation: impl FnOnce(&mut LinuxProcessMemoryRuntime) -> R) -> R {
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let mut runtime = LINUX_PROCESS_MEMORY_RUNTIME.lock();
    let result = operation(&mut runtime);
    drop(runtime);
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    result
}

fn with_shared_pages<R>(operation: impl FnOnce(&mut LinuxSharedPageRuntime) -> R) -> R {
    let interrupt_state = crate::kernel_lowlevel::cpu::mask_interrupts();
    let mut runtime = LINUX_SHARED_PAGE_RUNTIME.lock();
    let result = operation(&mut runtime);
    drop(runtime);
    crate::kernel_lowlevel::cpu::restore_interrupts(interrupt_state);
    result
}

fn shared_backing_installable(page: LinuxPageBacking) -> bool {
    match page {
        LinuxPageBacking::Private { .. } => true,
        LinuxPageBacking::Shared {
            object_id,
            page_index,
            pfn,
        } => shared_page(object_id, page_index).is_some_and(|record| record.pfn == pfn),
    }
}

fn shared_page(object_id: u32, page_index: usize) -> Option<LinuxSharedPageRecord> {
    with_shared_pages(|runtime| {
        let index = runtime
            .pages
            .binary_search_by_key(&(object_id, page_index), |page| {
                (page.object_id, page.page_index)
            })
            .ok()?;
        runtime.pages.get(index).copied()
    })
}

fn linux_shared_file_page_cacheable(runtime: &LinuxSharedPageRuntime, object_id: u32) -> bool {
    runtime
        .mmap_objects
        .iter()
        .any(|object| object.object_id == object_id && object.file_object_id.is_some())
}

fn remove_empty_shared_mmap_object_locked(runtime: &mut LinuxSharedPageRuntime, object_id: u32) {
    if !runtime.pages.iter().any(|page| page.object_id == object_id) {
        runtime
            .mmap_objects
            .retain(|object| object.object_id != object_id);
    }
}

fn prune_cached_shared_file_pages(runtime: &mut LinuxSharedPageRuntime) {
    let cached = runtime
        .pages
        .iter()
        .filter(|page| {
            page.references == 0 && linux_shared_file_page_cacheable(runtime, page.object_id)
        })
        .count();
    let mut evict = cached.saturating_sub(LINUX_SHARED_FILE_PAGE_CACHE_LIMIT);
    if evict == 0 {
        return;
    }
    let mut cacheable_objects = Vec::new();
    if cacheable_objects
        .try_reserve_exact(runtime.mmap_objects.len())
        .is_err()
    {
        return;
    }
    cacheable_objects.extend(
        runtime
            .mmap_objects
            .iter()
            .filter(|object| object.file_object_id.is_some())
            .map(|object| object.object_id),
    );
    runtime.pages.retain(|page| {
        if evict != 0 && page.references == 0 && cacheable_objects.contains(&page.object_id) {
            evict -= 1;
            PageFrameAllocator::free(page.pfn);
            false
        } else {
            true
        }
    });
    runtime.mmap_objects.retain(|object| {
        runtime
            .pages
            .iter()
            .any(|page| page.object_id == object.object_id)
    });
}

fn acquire_or_register_shared_page(
    object_id: u32,
    page_index: usize,
    candidate_pfn: u64,
) -> Option<u64> {
    with_shared_pages(|runtime| {
        if let Ok(index) = runtime
            .pages
            .binary_search_by_key(&(object_id, page_index), |page| {
                (page.object_id, page.page_index)
            })
        {
            if runtime.pages[index].references == 0
                && linux_shared_file_page_cacheable(runtime, object_id)
            {
                zero_cached_shared_file_tail(runtime, index);
                runtime.pages[index].references = 1;
                return Some(runtime.pages[index].pfn);
            }
            runtime.pages[index].references =
                linux_shared_reference_acquire(runtime.pages[index].references)?;
            return Some(runtime.pages[index].pfn);
        }
        if runtime.pages.try_reserve(1).is_err() {
            return None;
        }
        let index = runtime
            .pages
            .binary_search_by_key(&(object_id, page_index), |page| {
                (page.object_id, page.page_index)
            })
            .unwrap_err();
        runtime.pages.insert(
            index,
            LinuxSharedPageRecord {
                object_id,
                page_index,
                pfn: candidate_pfn,
                references: 1,
                named: true,
            },
        );
        Some(candidate_pfn)
    })
}

fn private_page_details(
    memory: &LinuxProcessMemory,
    address: usize,
    pfn: u64,
) -> Option<(usize, usize)> {
    for mapping in &memory.mappings {
        if address < mapping.addr || address >= mapping.addr.saturating_add(mapping.len) {
            continue;
        }
        let page_index = (address - mapping.addr) / PAGE_SIZE;
        if mapping.pages.get(page_index).copied() != Some(LinuxPageBacking::Private { pfn }) {
            return None;
        }
        let prot = LinuxProcessMemory::mapping_page_prot(&mapping.source, mapping.prot, page_index);
        let shared = LinuxPageBacking::Shared {
            object_id: LINUX_FORK_PRIVATE_OBJECT_ID,
            page_index: usize::try_from(pfn).ok()?,
            pfn,
        };
        return Some((prot, linux_page_protection_for_backing(shared, prot)));
    }
    if address >= memory.brk.start
        && address
            < memory
                .brk
                .start
                .saturating_add(memory.brk.pages.len() * PAGE_SIZE)
    {
        let page_index = (address - memory.brk.start) / PAGE_SIZE;
        if memory.brk.pages.get(page_index).copied() == Some(LinuxPageBacking::Private { pfn }) {
            let prot = LINUX_PROT_READ | LINUX_PROT_WRITE;
            let shared = LinuxPageBacking::Shared {
                object_id: LINUX_FORK_PRIVATE_OBJECT_ID,
                page_index: usize::try_from(pfn).ok()?,
                pfn,
            };
            return Some((prot, linux_page_protection_for_backing(shared, prot)));
        }
    }
    None
}

fn promote_private_backing(memory: &mut LinuxProcessMemory, address: usize, pfn: u64) {
    for mapping in &mut memory.mappings {
        if address < mapping.addr || address >= mapping.addr.saturating_add(mapping.len) {
            continue;
        }
        let page_index = (address - mapping.addr) / PAGE_SIZE;
        if mapping.pages.get(page_index).copied() == Some(LinuxPageBacking::Private { pfn }) {
            mapping.pages[page_index] = LinuxPageBacking::Shared {
                object_id: LINUX_FORK_PRIVATE_OBJECT_ID,
                page_index: usize::try_from(pfn).unwrap_or(0),
                pfn,
            };
        }
        return;
    }
    if address >= memory.brk.start
        && address
            < memory
                .brk
                .start
                .saturating_add(memory.brk.pages.len() * PAGE_SIZE)
    {
        let page_index = (address - memory.brk.start) / PAGE_SIZE;
        if memory.brk.pages.get(page_index).copied() == Some(LinuxPageBacking::Private { pfn }) {
            memory.brk.pages[page_index] = LinuxPageBacking::Shared {
                object_id: LINUX_FORK_PRIVATE_OBJECT_ID,
                page_index: usize::try_from(pfn).unwrap_or(0),
                pfn,
            };
        }
    }
}

fn promote_tracked_private_fork_pages(memory: &mut LinuxProcessMemory) -> Result<(), SysError> {
    let hints = core::mem::take(&mut memory.private_page_hints);
    if hints.is_empty() {
        return Ok(());
    }
    let mut tracked = Vec::new();
    tracked
        .try_reserve_exact(hints.len())
        .map_err(|_| SysError::ENOMEM)?;
    for hint in hints {
        if let Some((prot, cow_prot)) = private_page_details(memory, hint.address, hint.pfn) {
            tracked.push((hint.address, hint.pfn, prot, cow_prot));
        }
    }
    if tracked.is_empty() {
        return Ok(());
    }

    tracked.sort_unstable_by_key(|(_, pfn, _, _)| *pfn);
    let mut additions = Vec::new();
    additions
        .try_reserve_exact(tracked.len())
        .map_err(|_| SysError::ENOMEM)?;
    let mut index = 0usize;
    while index < tracked.len() {
        let pfn = tracked[index].1;
        let mut next = index + 1;
        while next < tracked.len() && tracked[next].1 == pfn {
            next += 1;
        }
        additions.push(LinuxSharedPageRecord {
            object_id: LINUX_FORK_PRIVATE_OBJECT_ID,
            page_index: usize::try_from(pfn).map_err(|_| SysError::ENOMEM)?,
            pfn,
            references: next - index,
            named: true,
        });
        index = next;
    }
    with_shared_pages(|runtime| {
        linux_merge_shared_page_records_in_place(&mut runtime.pages, &additions)
            .ok_or(SysError::ENOMEM)
    })?;

    let mut protections = Vec::new();
    protections
        .try_reserve_exact(tracked.len())
        .map_err(|_| SysError::ENOMEM)?;
    for (address, pfn, prot, cow_prot) in tracked {
        promote_private_backing(memory, address, pfn);
        if cow_prot != prot {
            protections.push((address, cow_prot));
        }
    }
    for (address, prot) in protections {
        memory.protect_page(address, prot)?;
    }
    Ok(())
}

fn promote_private_fork_pages(memory: &mut LinuxProcessMemory) -> Result<(), SysError> {
    if memory.private_page_tracking_enabled {
        return promote_tracked_private_fork_pages(memory);
    }
    let mut private_page_count = 0usize;
    for mapping in &mut memory.mappings {
        private_page_count = private_page_count
            .checked_add(
                mapping
                    .pages
                    .iter()
                    .filter(|page| matches!(page, LinuxPageBacking::Private { .. }))
                    .count(),
            )
            .ok_or(SysError::ENOMEM)?;
    }
    private_page_count = private_page_count
        .checked_add(
            memory
                .brk
                .pages
                .iter()
                .filter(|page| matches!(page, LinuxPageBacking::Private { .. }))
                .count(),
        )
        .ok_or(SysError::ENOMEM)?;

    if private_page_count == 0 {
        memory.private_page_tracking_enabled = true;
        return Ok(());
    }

    let mut private_pfns = Vec::new();
    private_pfns
        .try_reserve_exact(private_page_count)
        .map_err(|_| SysError::ENOMEM)?;
    for mapping in &memory.mappings {
        for page in &mapping.pages {
            if let LinuxPageBacking::Private { pfn } = *page {
                private_pfns.push(pfn);
            }
        }
    }
    for page in &memory.brk.pages {
        if let LinuxPageBacking::Private { pfn } = *page {
            private_pfns.push(pfn);
        }
    }

    private_pfns.sort_unstable();
    let mut additions = Vec::new();
    additions
        .try_reserve_exact(private_pfns.len())
        .map_err(|_| SysError::ENOMEM)?;
    let mut private_index = 0usize;
    while private_index < private_pfns.len() {
        let pfn = private_pfns[private_index];
        let mut next_index = private_index + 1;
        while next_index < private_pfns.len() && private_pfns[next_index] == pfn {
            next_index += 1;
        }
        additions.push(LinuxSharedPageRecord {
            object_id: LINUX_FORK_PRIVATE_OBJECT_ID,
            page_index: usize::try_from(pfn).map_err(|_| SysError::ENOMEM)?,
            pfn,
            references: next_index - private_index,
            named: true,
        });
        private_index = next_index;
    }

    if !additions.is_empty() {
        with_shared_pages(|runtime| {
            linux_merge_shared_page_records_in_place(&mut runtime.pages, &additions)
                .ok_or(SysError::ENOMEM)
        })?;
    }

    for mapping in &mut memory.mappings {
        for page in &mut mapping.pages {
            if let LinuxPageBacking::Private { pfn } = *page {
                *page = LinuxPageBacking::Shared {
                    object_id: LINUX_FORK_PRIVATE_OBJECT_ID,
                    page_index: usize::try_from(pfn).map_err(|_| SysError::ENOMEM)?,
                    pfn,
                };
            }
        }
    }
    for page in &mut memory.brk.pages {
        if let LinuxPageBacking::Private { pfn } = *page {
            *page = LinuxPageBacking::Shared {
                object_id: LINUX_FORK_PRIVATE_OBJECT_ID,
                page_index: usize::try_from(pfn).map_err(|_| SysError::ENOMEM)?,
                pfn,
            };
        }
    }
    memory.private_page_tracking_enabled = true;

    let mut protections = Vec::new();
    protections
        .try_reserve(memory.mappings.len().saturating_add(1))
        .map_err(|_| SysError::ENOMEM)?;
    for mapping in &memory.mappings {
        for (page_index, page) in mapping.pages.iter().copied().enumerate() {
            let prot =
                LinuxProcessMemory::mapping_page_prot(&mapping.source, mapping.prot, page_index);
            let cow_prot = linux_page_protection_for_backing(page, prot);
            if cow_prot != prot {
                protections.push((mapping.addr + page_index * PAGE_SIZE, cow_prot));
            }
        }
    }
    for (page_index, page) in memory.brk.pages.iter().copied().enumerate() {
        let prot = LINUX_PROT_READ | LINUX_PROT_WRITE;
        let cow_prot = linux_page_protection_for_backing(page, prot);
        if cow_prot != prot {
            protections.push((memory.brk.start + page_index * PAGE_SIZE, cow_prot));
        }
    }
    for (address, prot) in protections {
        memory.protect_page(address, prot)?;
    }
    Ok(())
}

fn acquire_cached_shared_page(object_id: u32, page_index: usize) -> Option<u64> {
    with_shared_pages(|runtime| {
        let index = runtime
            .pages
            .binary_search_by_key(&(object_id, page_index), |page| {
                (page.object_id, page.page_index)
            })
            .ok()?;
        if runtime.pages[index].references == 0 {
            if !linux_shared_file_page_cacheable(runtime, object_id) {
                return None;
            }
            zero_cached_shared_file_tail(runtime, index);
            runtime.pages[index].references = 1;
            return Some(runtime.pages[index].pfn);
        }
        runtime.pages[index].references =
            linux_shared_reference_acquire(runtime.pages[index].references)?;
        Some(runtime.pages[index].pfn)
    })
}

fn acquire_shared_page(object_id: u32, page_index: usize) -> bool {
    with_shared_pages(|runtime| {
        let Ok(index) = runtime
            .pages
            .binary_search_by_key(&(object_id, page_index), |page| {
                (page.object_id, page.page_index)
            })
        else {
            return false;
        };
        let page = &mut runtime.pages[index];
        let Some(references) = linux_shared_reference_acquire(page.references) else {
            return false;
        };
        page.references = references;
        true
    })
}

fn release_shared_page(object_id: u32, page_index: usize) -> Option<u64> {
    with_shared_pages(|runtime| {
        let index = runtime
            .pages
            .binary_search_by_key(&(object_id, page_index), |page| {
                (page.object_id, page.page_index)
            })
            .ok()?;
        let references = linux_shared_reference_release(runtime.pages[index].references)?;
        runtime.pages[index].references = references;
        if references != 0 {
            return None;
        }
        if runtime.pages[index].named && linux_shared_file_page_cacheable(runtime, object_id) {
            runtime.pages[index].references = 0;
            prune_cached_shared_file_pages(runtime);
            return None;
        }
        let pfn = runtime.pages.remove(index).pfn;
        remove_empty_shared_mmap_object_locked(runtime, object_id);
        Some(pfn)
    })
}

fn release_shared_backings(backings: &[LinuxPageBacking]) {
    // Process teardown can release tens of thousands of COW pages. Apply all
    // reference decrements under one lock, then free the resulting PFNs.
    let shared_count = backings
        .iter()
        .filter(|backing| matches!(backing, LinuxPageBacking::Shared { .. }))
        .count();
    if shared_count == 0 {
        return;
    }

    let mut keys = Vec::new();
    let mut removed_keys = Vec::new();
    let mut released_pfns = Vec::new();
    if keys.try_reserve_exact(shared_count).is_err()
        || removed_keys.try_reserve_exact(shared_count).is_err()
        || released_pfns.try_reserve_exact(shared_count).is_err()
    {
        for backing in backings {
            if let LinuxPageBacking::Shared {
                object_id,
                page_index,
                ..
            } = *backing
            {
                if let Some(pfn) = release_shared_page(object_id, page_index) {
                    PageFrameAllocator::free(pfn);
                }
            }
        }
        return;
    }
    for backing in backings {
        if let LinuxPageBacking::Shared {
            object_id,
            page_index,
            ..
        } = *backing
        {
            keys.push((object_id, page_index));
        }
    }
    keys.sort_unstable();

    with_shared_pages(|runtime| {
        for (object_id, page_index) in keys.iter().copied() {
            let Ok(index) = runtime
                .pages
                .binary_search_by_key(&(object_id, page_index), |page| {
                    (page.object_id, page.page_index)
                })
            else {
                continue;
            };
            let Some(references) = linux_shared_reference_release(runtime.pages[index].references)
            else {
                continue;
            };
            runtime.pages[index].references = references;
            if references != 0
                || (runtime.pages[index].named
                    && linux_shared_file_page_cacheable(runtime, object_id))
            {
                continue;
            }
            released_pfns.push(runtime.pages[index].pfn);
            removed_keys.push((object_id, page_index));
        }
        runtime.pages.retain(|page| {
            removed_keys
                .binary_search(&(page.object_id, page.page_index))
                .is_err()
        });
        runtime.mmap_objects.retain(|object| {
            runtime
                .pages
                .iter()
                .any(|page| page.object_id == object.object_id)
        });
        prune_cached_shared_file_pages(runtime);
    });

    for pfn in released_pfns {
        PageFrameAllocator::free(pfn);
    }
}

fn zero_cached_shared_file_tail(runtime: &LinuxSharedPageRuntime, index: usize) {
    let Some(page) = runtime.pages.get(index).copied() else {
        return;
    };
    let Some(object) = runtime
        .mmap_objects
        .iter()
        .find(|object| object.object_id == page.object_id)
    else {
        return;
    };
    let Some(file_backing_len) = object.file_backing_len else {
        return;
    };
    let Some(page_start) = page.page_index.checked_mul(PAGE_SIZE) else {
        return;
    };
    let Some(page_end) = page_start.checked_add(PAGE_SIZE) else {
        return;
    };
    if file_backing_len >= page_end {
        return;
    }
    let tail_offset = file_backing_len.saturating_sub(page_start);
    if tail_offset >= PAGE_SIZE {
        return;
    }
    let Some(physical) = PageFrameAllocator::pfn_address(page.pfn) else {
        return;
    };
    unsafe {
        core::ptr::write_bytes(
            (physical as *mut u8).add(tail_offset),
            0,
            PAGE_SIZE - tail_offset,
        );
    }
}

fn shared_mmap_object(source: &LinuxMappingSource) -> Result<(u32, usize), SysError> {
    with_shared_pages(|runtime| {
        let (file_object_id, file_backing_len, first_page) = match source {
            LinuxMappingSource::Anonymous => (None, None, 0),
            LinuxMappingSource::File {
                offset,
                object_id,
                backing_len,
                ..
            } => {
                let offset = usize::try_from(*offset).map_err(|_| SysError::EINVAL)?;
                (Some(*object_id), Some(*backing_len), offset / PAGE_SIZE)
            }
            LinuxMappingSource::SharedMemory { .. } => return Err(SysError::EINVAL),
        };
        if let Some(file_object_id) = file_object_id {
            if let Some(index) = runtime.mmap_objects.iter().position(|object| {
                object.file_object_id.is_some_and(|current| {
                    linux_shared_file_identity_matches(current, file_object_id)
                })
            }) {
                runtime.mmap_objects[index].file_backing_len = file_backing_len;
                let object = &runtime.mmap_objects[index];
                return Ok((object.object_id, first_page));
            }
        }

        let object_id = runtime.next_mmap_object_id;
        if object_id < 0x8000_0000 {
            return Err(SysError::ENOMEM);
        }
        runtime.next_mmap_object_id = object_id.checked_sub(1).ok_or(SysError::ENOMEM)?;
        runtime
            .mmap_objects
            .try_reserve(1)
            .map_err(|_| SysError::ENOMEM)?;
        runtime.mmap_objects.push(LinuxSharedMmapObject {
            object_id,
            file_object_id,
            file_backing_len,
        });
        Ok((object_id, first_page))
    })
}

fn remove_empty_shared_mmap_object(object_id: u32) {
    with_shared_pages(|runtime| {
        remove_empty_shared_mmap_object_locked(runtime, object_id);
    });
}

pub(crate) fn shared_file_mmap_pages_cached(source: &LinuxMappingSource, len: usize) -> bool {
    let LinuxMappingSource::File {
        offset, object_id, ..
    } = source
    else {
        return false;
    };
    if len == 0 || len % PAGE_SIZE != 0 {
        return false;
    }
    let Ok(offset) = usize::try_from(*offset) else {
        return false;
    };
    let first_page = offset / PAGE_SIZE;
    let page_count = len / PAGE_SIZE;
    with_shared_pages(|runtime| {
        let Some(object) = runtime.mmap_objects.iter().find(|object| {
            object
                .file_object_id
                .is_some_and(|current| linux_shared_file_identity_matches(current, *object_id))
        }) else {
            return false;
        };
        for index in 0..page_count {
            let Some(page_index) = linux_shared_page_index(first_page, index) else {
                return false;
            };
            if !runtime
                .pages
                .iter()
                .any(|page| page.object_id == object.object_id && page.page_index == page_index)
            {
                return false;
            }
        }
        true
    })
}

/// Copy dirty MAP_SHARED pages into a MAP_PRIVATE prefill. Writes to a
/// shared mapping live in the page cache, not the FxFS file, until msync.
pub(crate) fn copy_shared_file_mmap_contents(
    source: &LinuxMappingSource,
    len: usize,
) -> Option<Vec<u8>> {
    let LinuxMappingSource::File {
        offset, object_id, ..
    } = source
    else {
        return None;
    };
    if len == 0 {
        return None;
    }
    let Ok(offset) = usize::try_from(*offset) else {
        return None;
    };
    let first_page = offset / PAGE_SIZE;
    let page_count = len / PAGE_SIZE + usize::from(len % PAGE_SIZE != 0);
    with_shared_pages(|runtime| {
        let object = runtime.mmap_objects.iter().find(|object| {
            object
                .file_object_id
                .is_some_and(|current| linux_shared_file_identity_matches(current, *object_id))
        })?;
        let object_id = object.object_id;
        let mut contents = Vec::new();
        contents.try_reserve_exact(len).ok()?;
        contents.resize(len, 0);
        let mut found = false;
        for index in 0..page_count {
            let Some(page_index) = linux_shared_page_index(first_page, index) else {
                continue;
            };
            let Ok(page_slot) = runtime.pages.binary_search_by_key(&(object_id, page_index), |page| {
                (page.object_id, page.page_index)
            }) else {
                continue;
            };
            let pfn = runtime.pages[page_slot].pfn;
            let Some(physical) = PageFrameAllocator::pfn_address(pfn) else {
                continue;
            };
            let dest = index * PAGE_SIZE;
            if dest >= len {
                break;
            }
            let chunk = core::cmp::min(PAGE_SIZE, len - dest);
            unsafe {
                core::ptr::copy_nonoverlapping(
                    physical as *const u8,
                    contents[dest..dest + chunk].as_mut_ptr(),
                    chunk,
                );
            }
            found = true;
        }
        found.then_some(contents)
    })
}

pub(crate) fn remove_shared_page_name(object_id: u32) {
    with_shared_pages(|runtime| {
        for page in &mut runtime.pages {
            if page.object_id == object_id {
                page.named = false;
            }
        }
    });
}

pub(crate) fn register_root(pid: usize) -> Result<u64, SysError> {
    if linux_process::current_pid()? != pid {
        return Err(SysError::ESRCH);
    }
    // A pid whose page tables are still waiting for the previous owner to
    // leave its kernel stack cannot be given to a new address space.
    let irq = lock_deferred_address_spaces();
    reclaim_deferred_except_current_locked();
    unlock_deferred_address_spaces(irq);
    if deferred_address_space_holds_pid(pid) {
        return Err(SysError::EBUSY);
    }
    install_process_memory(pid)
}

fn install_process_memory(pid: usize) -> Result<u64, SysError> {
    with_runtime(|runtime| {
        if runtime.memories.iter().any(|memory| memory.pid == pid) {
            return Err(SysError::EBUSY);
        }
        #[cfg(target_arch = "aarch64")]
        let address_space =
            Aarch64AddressSpace::new_with_kernel_map().map_err(map_address_error)?;
        #[cfg(target_arch = "riscv64")]
        let address_space = match FallbackAddressSpace::new(pid) {
            Ok(address_space) => address_space,
            Err(error) => {
                crate::kobj_err!(
                    "posix-map",
                    "riscv root map failed pid={} error={:?}",
                    pid,
                    error
                );
                return Err(error);
            }
        };
        #[cfg(not(target_arch = "aarch64"))]
        #[cfg(not(target_arch = "riscv64"))]
        let address_space = FallbackAddressSpace::new(pid)?;
        let root_paddr = address_space.root_paddr();
        if root_paddr == 0 {
            return Err(SysError::ENOMEM);
        }
        runtime
            .memories
            .try_reserve(1)
            .map_err(|_| SysError::ENOMEM)?;
        let address_space_accounted = crate::kernel_lowlevel::kernel_budget::address_space_bytes();
        if !crate::kernel_lowlevel::kernel_budget::try_account_process(pid, address_space_accounted)
        {
            return Err(SysError::ENOMEM);
        }
        runtime.memories.push(LinuxProcessMemory {
            pid,
            generation: memory_generation(),
            address_space_accounted,
            mapping_accounted: 0,
            private_page_tracking_enabled: false,
            private_page_hints: Vec::new(),
            address_space,
            mappings: Vec::new(),
            shared_attachments: Vec::new(),
            initial_stack: None,
            next_addr: LINUX_MMAP_BASE,
            brk: BrkState::new(),
        });
        Ok(root_paddr)
    })
}

fn take_deferred_memory_for_pid(pid: usize) -> Option<LinuxProcessMemory> {
    let spaces = deferred_address_spaces();
    for slot in &mut spaces.slots {
        if slot.as_ref().is_some_and(|space| space.memory.pid == pid) {
            return slot.take().map(|space| space.memory);
        }
    }
    None
}

pub(crate) fn with_current<R>(
    operation: impl FnOnce(&mut LinuxProcessMemory) -> Result<R, SysError>,
) -> Result<R, SysError> {
    let pid = match linux_process::current_pid() {
        Ok(pid) => pid,
        Err(err) => {
            if linux_task::kernel_dispatch_active() {
                linux_process::LINUX_DISPATCH_PID
            } else {
                return Err(err);
            }
        }
    };
    with_pid(pid, operation)
}

pub(crate) fn futex_address_key(address: usize) -> usize {
    with_current(|memory| Ok(memory.futex_address_key(address))).unwrap_or(address)
}

fn with_pid<R>(
    pid: usize,
    operation: impl FnOnce(&mut LinuxProcessMemory) -> Result<R, SysError>,
) -> Result<R, SysError> {
    with_runtime(|runtime| {
        let memory = runtime
            .memories
            .iter_mut()
            .find(|memory| memory.pid == pid)
            .ok_or(SysError::ESRCH)?;
        operation(memory)
    })
}

pub(crate) fn copy_from_process(
    pid: usize,
    address: usize,
    out: &mut [u8],
) -> Result<(), SysError> {
    if out.is_empty() {
        return Ok(());
    }
    with_pid(pid, |memory| memory.copy_from_user(address, out))
}

pub(crate) fn copy_to_process(pid: usize, address: usize, bytes: &[u8]) -> Result<(), SysError> {
    if bytes.is_empty() {
        return Ok(());
    }
    with_pid(pid, |memory| memory.copy_to_user(address, bytes))
}

pub(crate) fn reset_launch() {
    bump_memory_generation();
    #[cfg(target_arch = "riscv64")]
    reset_riscv_page_tables();
    // Address spaces parked by a thread that has already switched away are
    // not this thread's page tables.
    let irq = lock_deferred_address_spaces();
    reclaim_deferred_except_current_locked();
    unlock_deferred_address_spaces(irq);
    with_runtime(|runtime| {
        runtime.memories.clear();
    });
    with_shared_pages(|runtime| {
        for page in runtime.pages.drain(..) {
            PageFrameAllocator::free(page.pfn);
        }
        runtime.mmap_objects.clear();
        runtime.next_mmap_object_id = u32::MAX;
    });
}

pub(crate) fn unregister(pid: usize) -> bool {
    let Some(memory) = detach_process_memory(pid) else {
        return false;
    };
    bump_memory_generation();
    drop(memory);
    true
}

/// Detach `pid`'s address space and free it only after `schedule` has switched
/// off the calling thread. Used when the caller is still running on that
/// thread's kernel stack.
pub(crate) fn unregister_after_switch(pid: usize) -> bool {
    let Some(memory) = detach_process_memory(pid) else {
        return false;
    };
    bump_memory_generation();
    let owner = crate::kernel_objects::scheduler::scheduler().current().0;
    defer_address_space(owner, memory);
    true
}

#[cfg(target_arch = "aarch64")]
pub(crate) fn current_user_executable(vaddr: usize) -> bool {
    with_current(|memory| Ok(memory.address_space.user_executable(vaddr))).unwrap_or(false)
}

fn detach_process_memory(pid: usize) -> Option<LinuxProcessMemory> {
    with_runtime(|runtime| {
        let index = runtime
            .memories
            .iter()
            .position(|memory| memory.pid == pid)?;
        Some(runtime.memories.swap_remove(index))
    })
}

struct DeferredAddressSpace {
    owner_thread: usize,
    memory: LinuxProcessMemory,
}

const DEFERRED_ADDRESS_SPACE_SLOTS: usize = 8;

struct DeferredAddressSpaces {
    slots: [Option<DeferredAddressSpace>; DEFERRED_ADDRESS_SPACE_SLOTS],
}

static mut DEFERRED_ADDRESS_SPACES: DeferredAddressSpaces = DeferredAddressSpaces {
    slots: [None, None, None, None, None, None, None, None],
};
static DEFERRED_ADDRESS_SPACES_LOCK: AtomicBool = AtomicBool::new(false);

fn lock_deferred_address_spaces() -> crate::kernel_lowlevel::cpu::IrqState {
    let irq = crate::kernel_lowlevel::cpu::mask_interrupts();
    loop {
        if DEFERRED_ADDRESS_SPACES_LOCK
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            return irq;
        }
        core::hint::spin_loop();
    }
}

fn unlock_deferred_address_spaces(irq: crate::kernel_lowlevel::cpu::IrqState) {
    DEFERRED_ADDRESS_SPACES_LOCK.store(false, Ordering::Release);
    crate::kernel_lowlevel::cpu::restore_interrupts(irq);
}

fn deferred_address_spaces() -> &'static mut DeferredAddressSpaces {
    unsafe { &mut *core::ptr::addr_of_mut!(DEFERRED_ADDRESS_SPACES) }
}

fn defer_address_space(owner_thread: usize, memory: LinuxProcessMemory) {
    let irq = lock_deferred_address_spaces();
    reclaim_deferred_except_current_locked();
    let spaces = deferred_address_spaces();
    if let Some(slot) = spaces.slots.iter_mut().find(|slot| slot.is_none()) {
        *slot = Some(DeferredAddressSpace {
            owner_thread,
            memory,
        });
        unlock_deferred_address_spaces(irq);
        return;
    }
    // Every slot belongs to a thread that has not switched yet. A parked
    // space is not the live TTBR, so drop one of those and keep the new one.
    // Never forget the pages: testsc samples the allocator before the next
    // context switch, and a forgotten space stays charged forever.
    let current = crate::kernel_objects::scheduler::scheduler().current().0;
    let victim = spaces.slots.iter_mut().find_map(|slot| {
        let parked = slot.as_ref()?;
        if parked.owner_thread == current
            && !user_root_is_installed(parked.memory.address_space.root_paddr())
        {
            slot.take().map(|space| space.memory)
        } else {
            None
        }
    });
    if let Some(victim) = victim {
        if let Some(slot) = spaces.slots.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(DeferredAddressSpace {
                owner_thread,
                memory,
            });
        }
        unlock_deferred_address_spaces(irq);
        drop(victim);
        return;
    }
    unlock_deferred_address_spaces(irq);
    if !user_root_is_installed(memory.address_space.root_paddr()) {
        drop(memory);
    } else {
        // The new root is the translation this CPU is walking. Parking failed
        // and freeing it here would unmap the current stack's user tables.
        core::mem::forget(memory);
    }
}

fn user_root_is_installed(root: u64) -> bool {
    root != 0 && installed_user_root() == (root & !0xfff)
}

fn installed_user_root() -> u64 {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let root: u64;
        core::arch::asm!(
            "mrs {root}, ttbr0_el1",
            root = out(reg) root,
            options(nomem, nostack, preserves_flags),
        );
        root & !0xfff
    }
    #[cfg(target_arch = "riscv64")]
    unsafe {
        let satp: usize;
        core::arch::asm!(
            "csrr {satp}, satp",
            satp = out(reg) satp,
            options(nomem, nostack, preserves_flags),
        );
        if satp == 0 {
            0
        } else {
            ((satp & ((1usize << 44) - 1)) << 12) as u64
        }
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "riscv64")))]
    {
        0
    }
}

/// Drop every parked address space and any process pages a kernel-thread
/// test left behind. Call this before the shell prints `meminfo`.
pub(crate) fn reclaim_kernel_test_pages() {
    let _ = deactivate_current_address_space();
    loop {
        let irq = lock_deferred_address_spaces();
        let victim = deferred_address_spaces()
            .slots
            .iter_mut()
            .find_map(|slot| slot.take().map(|space| space.memory));
        unlock_deferred_address_spaces(irq);
        let Some(victim) = victim else {
            break;
        };
        drop(victim);
    }
    with_runtime(|runtime| {
        runtime.memories.clear();
    });
    with_shared_pages(|runtime| {
        for page in runtime.pages.drain(..) {
            PageFrameAllocator::free(page.pfn);
        }
        runtime.mmap_objects.clear();
    });
    crate::kernel_lowlevel::memory::process_manager().reclaim_spawned_processes();
}

pub(crate) fn reclaim_deferred_address_space(owner_thread: usize, current_thread: usize) {
    if owner_thread == 0 || owner_thread == current_thread {
        return;
    }
    let irq = lock_deferred_address_spaces();
    let spaces = deferred_address_spaces();
    for slot in &mut spaces.slots {
        if slot
            .as_ref()
            .is_some_and(|space| space.owner_thread == owner_thread)
        {
            slot.take();
        }
    }
    unlock_deferred_address_spaces(irq);
}

fn deferred_address_space_holds_pid(pid: usize) -> bool {
    let irq = lock_deferred_address_spaces();
    let holds = deferred_address_spaces()
        .slots
        .iter()
        .any(|slot| slot.as_ref().is_some_and(|space| space.memory.pid == pid));
    unlock_deferred_address_spaces(irq);
    holds
}

fn reclaim_deferred_except_current_locked() {
    let spaces = deferred_address_spaces();
    let sched = crate::kernel_objects::scheduler::scheduler();
    for slot in &mut spaces.slots {
        let live = slot.as_ref().is_some_and(|space| {
            sched.thread_context_live(space.owner_thread)
        });
        if !live {
            slot.take();
        }
    }
}

pub(crate) fn deactivate_current_address_space() -> Result<(), SysError> {
    #[cfg(target_arch = "aarch64")]
    if !crate::kernel_lowlevel::mmu::activate_bootstrap_on_current_cpu() {
        return Err(SysError::EIO);
    }
    #[cfg(target_arch = "riscv64")]
    crate::kernel_lowlevel::cpu::deactivate_user_address_space();
    Ok(())
}

pub(crate) fn clone_for_fork(
    parent_pid: usize,
    child_pid: usize,
    mut shared_attachments: Vec<LinuxSharedAttachmentClone>,
) -> Result<u64, SysError> {
    let fork_trace = child_pid < 8 || child_pid % 25 == 0;
    let fork_started = crate::kernel_lowlevel::timer::get_tick_count();
    if fork_trace {
        crate::kobj_debug!(
            "posix-fork",
            "fork-timing begin parent={} child={} tick={}",
            parent_pid,
            child_pid,
            fork_started
        );
    }
    crate::kobj_debug!(
        "posix-fork",
        "riscv clone begin parent={} child={}",
        parent_pid,
        child_pid
    );
    let result = with_runtime(|runtime| {
        crate::kobj_debug!("posix-fork", "riscv clone runtime lock acquired");
        if runtime
            .memories
            .iter()
            .any(|memory| memory.pid == child_pid)
        {
            return Err(SysError::EBUSY);
        }
        runtime.memories.try_reserve(1).map_err(|_| {
            crate::kobj_debug!(
                "posix-fork",
                "clone-error-stage parent={} child={} stage=memory-vector-reserve",
                parent_pid,
                child_pid
            );
            SysError::ENOMEM
        })?;
        let parent_index = runtime
            .memories
            .iter()
            .position(|memory| memory.pid == parent_pid)
            .ok_or(SysError::ESRCH)?;
        promote_private_fork_pages(
            runtime
                .memories
                .get_mut(parent_index)
                .ok_or(SysError::ESRCH)?,
        )
        .map_err(|error| {
            crate::kobj_debug!(
                "posix-fork",
                "clone-error-stage parent={} child={} stage=promote-private error={:?}",
                parent_pid,
                child_pid,
                error
            );
            error
        })?;
        if fork_trace {
            crate::kobj_debug!(
                "posix-fork",
                "fork-timing promoted child={} elapsed={}",
                child_pid,
                crate::kernel_lowlevel::timer::get_tick_count().saturating_sub(fork_started)
            );
        }
        crate::kobj_debug!("posix-fork", "riscv clone parent promotion complete");
        let parent = runtime.memories.get(parent_index).ok_or(SysError::ESRCH)?;

        #[cfg(target_arch = "aarch64")]
        let mut address_space =
            Aarch64AddressSpace::new_for_fork(&parent.address_space, fork_table_allocation_failure)
                .map_err(map_address_error)
                .map_err(|error| {
                    crate::kobj_debug!(
                        "posix-fork",
                        "clone-error-stage parent={} child={} stage=address-space error={:?}",
                        parent_pid,
                        child_pid,
                        error
                    );
                    error
                })?;
        #[cfg(target_arch = "aarch64")]
        address_space.begin_deferred_user_updates();
        #[cfg(target_arch = "riscv64")]
        let address_space = FallbackAddressSpace::clone_for_fork(&parent.address_space)?;
        #[cfg(all(not(target_arch = "aarch64"), not(target_arch = "riscv64")))]
        let address_space = FallbackAddressSpace::new(child_pid)?;
        if fork_trace {
            crate::kobj_debug!(
                "posix-fork",
                "fork-timing address-space child={} elapsed={}",
                child_pid,
                crate::kernel_lowlevel::timer::get_tick_count().saturating_sub(fork_started)
            );
        }
        crate::kobj_debug!("posix-fork", "riscv clone child root allocated");
        let root_paddr = address_space.root_paddr();
        if root_paddr == 0 || root_paddr == parent.address_space.root_paddr() {
            crate::kobj_debug!(
                "posix-fork",
                "clone-error-stage parent={} child={} stage=root-identity child_root={:#x} parent_root={:#x}",
                parent_pid,
                child_pid,
                root_paddr,
                parent.address_space.root_paddr()
            );
            return Err(SysError::ENOMEM);
        }

        let address_space_accounted = crate::kernel_lowlevel::kernel_budget::address_space_bytes();
        if !crate::kernel_lowlevel::kernel_budget::try_account_process(
            child_pid,
            address_space_accounted,
        ) {
            return Err(SysError::ENOMEM);
        }
        let mut child = LinuxProcessMemory {
            pid: child_pid,
            generation: memory_generation(),
            address_space_accounted,
            mapping_accounted: 0,
            private_page_tracking_enabled: true,
            private_page_hints: Vec::new(),
            address_space,
            mappings: Vec::new(),
            shared_attachments: Vec::new(),
            initial_stack: parent.initial_stack,
            next_addr: parent.next_addr,
            brk: BrkState {
                start: parent.brk.start,
                current: parent.brk.current,
                limit: parent.brk.limit,
                pages: Vec::new(),
            },
        };
        child
            .mappings
            .try_reserve_exact(parent.mappings.len())
            .map_err(|_| {
                crate::kobj_debug!(
                    "posix-fork",
                    "clone-error-stage parent={} child={} stage=mapping-vector-reserve count={}",
                    parent_pid,
                    child_pid,
                    parent.mappings.len()
                );
                SysError::ENOMEM
            })?;
        child
            .shared_attachments
            .try_reserve_exact(shared_attachments.len())
            .map_err(|_| {
                crate::kobj_debug!(
                    "posix-fork",
                    "clone-error-stage parent={} child={} stage=attachment-vector-reserve count={}",
                    parent_pid,
                    child_pid,
                    shared_attachments.len()
                );
                SysError::ENOMEM
            })?;

        for mapping in parent.mappings.iter() {
            let source = mapping.source.try_clone_for_fork().map_err(|_| {
                crate::kobj_debug!(
                    "posix-fork",
                    "clone-error-stage parent={} child={} stage=mapping-source-clone",
                    parent_pid,
                    child_pid
                );
                SysError::ENOMEM
            })?;
            if mapping.addr <= 0x1203_00a0 && 0x1203_00a0 < mapping.addr.saturating_add(mapping.len)
            {
                let page_index = (0x1203_00a0 - mapping.addr) / PAGE_SIZE;
                let effective_prot =
                    LinuxProcessMemory::mapping_page_prot(&source, mapping.prot, page_index);
                match &source {
                    LinuxMappingSource::File {
                        offset,
                        backing_len,
                        ..
                    } => crate::kobj_debug!(
                        "fork",
                        "clone mapping addr={:#x} len={:#x} prot={:#x} flags={:#x} page={} effective={:#x} file_offset={:#x} backing_len={:#x}",
                        mapping.addr,
                        mapping.len,
                        mapping.prot,
                        mapping.flags,
                        page_index,
                        effective_prot,
                        offset,
                        backing_len
                    ),
                    LinuxMappingSource::Anonymous | LinuxMappingSource::SharedMemory { .. } => {
                        crate::kobj_debug!(
                            "fork",
                            "clone mapping addr={:#x} len={:#x} prot={:#x} flags={:#x} page={} effective={:#x}",
                            mapping.addr,
                            mapping.len,
                            mapping.prot,
                            mapping.flags,
                            page_index,
                            effective_prot
                        )
                    }
                }
            }
            let attachment_index = shared_attachments.iter().position(|attachment| {
                attachment.addr == mapping.addr
                    && attachment.len == mapping.len
                    && matches!(
                        mapping.source,
                        LinuxMappingSource::SharedMemory { id }
                            if id == attachment.object_id
                    )
            });
            let pages = if let Some(index) = attachment_index {
                let pages = core::mem::take(&mut shared_attachments[index].pages);
                if shared_attachments[index].owns_attachment_reference {
                    child.shared_attachments.push(LinuxSharedAttachmentRecord {
                        object_id: shared_attachments[index].object_id,
                        addr: shared_attachments[index].attachment_addr,
                        len: shared_attachments[index].attachment_len,
                    });
                    shared_attachments[index].owns_attachment_reference = false;
                }
                pages
            } else {
                #[cfg(target_arch = "aarch64")]
                let cloned = if mapping
                    .pages
                    .iter()
                    .all(|page| matches!(page, LinuxPageBacking::Shared { .. }))
                {
                    let pages = clone_shared_linux_fork_pages(&mapping.pages)?;
                    if pages.iter().any(|_| {
                        super::linux_process::fork_failpoint(LinuxForkFailurePoint::SharedReference)
                    }) {
                        LinuxProcessMemory::free_backings(&pages);
                        return Err(SysError::ENOMEM);
                    }
                    Ok(pages)
                } else {
                    let mut page_ops = LinuxProcessForkPageOps::new(&mut child);
                    super::linux_process::clone_linux_fork_pages(
                        &mut page_ops,
                        &mapping.pages,
                        super::linux_process::fork_failpoint,
                    )
                };
                #[cfg(not(target_arch = "aarch64"))]
                let cloned = {
                    let mut page_ops = LinuxProcessForkPageOps::new(&mut child);
                    super::linux_process::clone_linux_fork_pages(
                        &mut page_ops,
                        &mapping.pages,
                        super::linux_process::fork_failpoint,
                    )
                };
                cloned.map_err(|error| {
                    crate::kobj_debug!(
                        "posix-fork",
                        "clone-error-stage parent={} child={} stage=mapping-pages error={:?}",
                        parent_pid,
                        child_pid,
                        error
                    );
                    error
                })?
            };
            #[cfg(target_arch = "aarch64")]
            {
                for (page_index, page) in pages.iter().copied().enumerate() {
                    if !matches!(page, LinuxPageBacking::Private { .. }) {
                        continue;
                    }
                    let page_address = mapping
                        .addr
                        .checked_add(page_index * PAGE_SIZE)
                        .ok_or(SysError::ENOMEM)?;
                    let prot = linux_page_protection_for_backing(
                        page,
                        LinuxProcessMemory::mapping_page_prot(&source, mapping.prot, page_index),
                    );
                    if let Err(error) = child
                        .unmap_page(page_address)
                        .and_then(|_| child.map_page(page_address, page.pfn(), prot))
                    {
                        crate::kobj_debug!(
                            "posix-fork",
                            "clone-error-stage parent={} child={} stage=mapping-private-remap error={:?}",
                            parent_pid,
                            child_pid,
                            error
                        );
                        LinuxProcessMemory::free_backings(&pages);
                        return Err(error);
                    }
                }
            }
            #[cfg(not(target_arch = "aarch64"))]
            {
                #[cfg(target_arch = "riscv64")]
                let map_result: Result<(), SysError> = Ok(());
                #[cfg(not(target_arch = "riscv64"))]
                let map_result = super::linux_process::map_linux_fork_pages_with_protection(
                    &mut LinuxProcessForkPageOps::new(&mut child),
                    mapping.addr,
                    PAGE_SIZE,
                    &pages,
                    |page_index| {
                        linux_page_protection_for_backing(
                            pages[page_index],
                            LinuxProcessMemory::mapping_page_prot(
                                &source,
                                mapping.prot,
                                page_index,
                            ),
                        )
                    },
                    super::linux_process::fork_failpoint,
                );
                if let Err(error) = map_result {
                    crate::kobj_debug!(
                        "posix-fork",
                        "clone-error-stage parent={} child={} stage=mapping-map error={:?}",
                        parent_pid,
                        child_pid,
                        error
                    );
                    LinuxProcessMemory::free_backings(&pages);
                    return Err(error);
                }
            }
            child.mappings.push(LinuxProcessMapping {
                addr: mapping.addr,
                len: mapping.len,
                prot: mapping.prot,
                flags: mapping.flags,
                pages,
                source,
            });
        }

        if shared_attachments
            .iter()
            .any(|attachment| !attachment.pages.is_empty() || attachment.owns_attachment_reference)
        {
            return Err(SysError::EINVAL);
        }

        crate::kobj_debug!("posix-fork", "riscv clone mappings complete");
        if fork_trace {
            crate::kobj_debug!(
                "posix-fork",
                "fork-timing mappings child={} elapsed={}",
                child_pid,
                crate::kernel_lowlevel::timer::get_tick_count().saturating_sub(fork_started)
            );
        }

        #[cfg(target_arch = "aarch64")]
        let brk_pages = if parent
            .brk
            .pages
            .iter()
            .all(|page| matches!(page, LinuxPageBacking::Shared { .. }))
        {
            let pages = clone_shared_linux_fork_pages(&parent.brk.pages)?;
            if pages.iter().any(|_| {
                super::linux_process::fork_failpoint(LinuxForkFailurePoint::SharedReference)
            }) {
                LinuxProcessMemory::free_backings(&pages);
                return Err(SysError::ENOMEM);
            }
            Ok(pages)
        } else {
            super::linux_process::clone_linux_fork_pages(
                &mut LinuxProcessForkPageOps::new(&mut child),
                &parent.brk.pages,
                super::linux_process::fork_failpoint,
            )
        };
        #[cfg(not(target_arch = "aarch64"))]
        let brk_pages = {
            let result = super::linux_process::clone_linux_fork_pages(
                &mut LinuxProcessForkPageOps::new(&mut child),
                &parent.brk.pages,
                super::linux_process::fork_failpoint,
            );
            result
        };
        let brk_pages = brk_pages.map_err(|error| {
            crate::kobj_debug!(
                "posix-fork",
                "clone-error-stage parent={} child={} stage=brk-pages error={:?}",
                parent_pid,
                child_pid,
                error
            );
            error
        })?;
        #[cfg(not(target_arch = "riscv64"))]
        let brk_start = child.brk.start;
        #[cfg(target_arch = "aarch64")]
        for (page_index, page) in brk_pages.iter().copied().enumerate() {
            if !matches!(page, LinuxPageBacking::Private { .. }) {
                continue;
            }
            let page_address = brk_start
                .checked_add(page_index * PAGE_SIZE)
                .ok_or(SysError::ENOMEM)?;
            if let Err(error) = child.unmap_page(page_address).and_then(|_| {
                child.map_page(page_address, page.pfn(), LINUX_PROT_READ | LINUX_PROT_WRITE)
            }) {
                crate::kobj_debug!(
                    "posix-fork",
                    "clone-error-stage parent={} child={} stage=brk-private-remap error={:?}",
                    parent_pid,
                    child_pid,
                    error
                );
                LinuxProcessMemory::free_backings(&brk_pages);
                return Err(error);
            }
        }
        #[cfg(not(target_arch = "aarch64"))]
        {
            #[cfg(target_arch = "riscv64")]
            let map_result: Result<(), SysError> = Ok(());
            #[cfg(not(target_arch = "riscv64"))]
            let map_result = super::linux_process::map_linux_fork_pages(
                &mut LinuxProcessForkPageOps::new(&mut child),
                brk_start,
                PAGE_SIZE,
                &brk_pages,
                LINUX_PROT_READ | LINUX_PROT_WRITE,
                super::linux_process::fork_failpoint,
            );
            if let Err(error) = map_result {
                crate::kobj_debug!(
                    "posix-fork",
                    "clone-error-stage parent={} child={} stage=brk-map error={:?}",
                    parent_pid,
                    child_pid,
                    error
                );
                LinuxProcessMemory::free_backings(&brk_pages);
                return Err(error);
            }
        }
        child.brk.pages = brk_pages;
        crate::kobj_debug!("posix-fork", "riscv clone brk complete");
        if fork_trace {
            crate::kobj_debug!(
                "posix-fork",
                "fork-timing brk child={} elapsed={}",
                child_pid,
                crate::kernel_lowlevel::timer::get_tick_count().saturating_sub(fork_started)
            );
        }
        #[cfg(target_arch = "aarch64")]
        child.address_space.end_deferred_user_updates();
        crate::kernel_lowlevel::cpu::sync_instruction_cache();
        runtime.memories.push(child);
        if fork_trace {
            crate::kobj_debug!(
                "posix-fork",
                "fork-timing complete child={} elapsed={}",
                child_pid,
                crate::kernel_lowlevel::timer::get_tick_count().saturating_sub(fork_started)
            );
        }
        Ok(root_paddr)
    });
    if let Err(error) = &result {
        crate::kobj_debug!(
            "posix-fork",
            "clone-error parent={} child={} error={:?} allocated={} free={}",
            parent_pid,
            child_pid,
            error,
            PageFrameAllocator::allocated_pages(),
            PageFrameAllocator::free_pages()
        );
    }
    if result.is_err() {
        release_shared_attachments(&shared_attachments);
    }
    result
}

#[cfg(target_arch = "aarch64")]
fn fork_table_allocation_failure(allocation: usize) -> bool {
    let point = if allocation == 0 {
        LinuxForkFailurePoint::ChildRoot
    } else {
        LinuxForkFailurePoint::TablePage
    };
    super::linux_process::fork_failpoint(point)
}

struct LinuxProcessForkPageOps<'a> {
    #[cfg(not(target_arch = "aarch64"))]
    #[cfg_attr(target_arch = "riscv64", allow(dead_code))]
    memory: &'a mut LinuxProcessMemory,
    #[cfg(target_arch = "aarch64")]
    _marker: PhantomData<&'a mut LinuxProcessMemory>,
}

impl<'a> LinuxProcessForkPageOps<'a> {
    fn new(memory: &'a mut LinuxProcessMemory) -> Self {
        #[cfg(not(target_arch = "aarch64"))]
        {
            Self { memory }
        }
        #[cfg(target_arch = "aarch64")]
        {
            let _ = memory;
            Self {
                _marker: PhantomData,
            }
        }
    }
}

impl super::linux_process::LinuxForkPageOps for LinuxProcessForkPageOps<'_> {
    type Page = LinuxPageBacking;
    type Error = SysError;

    fn failure_error(&self) -> Self::Error {
        SysError::ENOMEM
    }

    fn is_private(&self, page: Self::Page) -> bool {
        matches!(page, LinuxPageBacking::Private { .. })
    }

    fn allocate_private(&mut self, _parent: Self::Page) -> Result<Self::Page, Self::Error> {
        PageFrameAllocator::alloc()
            .map(|pfn| LinuxPageBacking::Private { pfn })
            .ok_or(SysError::ENOMEM)
    }

    fn copy_private(&mut self, parent: Self::Page, child: Self::Page) -> Result<(), Self::Error> {
        let LinuxPageBacking::Private { pfn: parent_pfn } = parent else {
            return Err(SysError::EINVAL);
        };
        let LinuxPageBacking::Private { pfn: child_pfn } = child else {
            return Err(SysError::EINVAL);
        };
        let parent_physical =
            PageFrameAllocator::pfn_address(parent_pfn).ok_or(SysError::ENOMEM)?;
        let child_physical = PageFrameAllocator::pfn_address(child_pfn).ok_or(SysError::ENOMEM)?;
        unsafe {
            core::ptr::copy_nonoverlapping(
                parent_physical as *const u8,
                child_physical as *mut u8,
                PAGE_SIZE,
            );
        }
        Ok(())
    }

    fn acquire_shared(&mut self, parent: Self::Page) -> Result<Self::Page, Self::Error> {
        let LinuxPageBacking::Shared {
            object_id,
            page_index,
            ..
        } = parent
        else {
            return Err(SysError::EINVAL);
        };
        acquire_shared_page(object_id, page_index)
            .then_some(parent)
            .ok_or(SysError::ENOMEM)
    }

    fn release_page(&mut self, page: Self::Page) {
        LinuxProcessMemory::free_backings(core::slice::from_ref(&page));
    }

    #[cfg(not(target_arch = "aarch64"))]
    fn map_page(
        &mut self,
        address: usize,
        page: Self::Page,
        prot: usize,
    ) -> Result<(), Self::Error> {
        #[cfg(target_arch = "riscv64")]
        {
            self.memory.map_page_no_flush(address, page.pfn(), prot)
        }
        #[cfg(not(target_arch = "riscv64"))]
        {
            self.memory.map_page(address, page.pfn(), prot)
        }
    }

    #[cfg(not(target_arch = "aarch64"))]
    fn unmap_page(&mut self, address: usize) {
        let _ = self.memory.unmap_page(address);
    }
}

#[cfg(target_arch = "aarch64")]
fn clone_shared_linux_fork_pages(
    parent_pages: &[LinuxPageBacking],
) -> Result<Vec<LinuxPageBacking>, SysError> {
    let mut child_pages = Vec::new();
    child_pages
        .try_reserve_exact(parent_pages.len())
        .map_err(|_| SysError::ENOMEM)?;
    child_pages.extend_from_slice(parent_pages);

    let valid = with_shared_pages(|runtime| {
        let contiguous_start = parent_pages.first().and_then(|first| {
            let LinuxPageBacking::Shared {
                object_id,
                page_index,
                ..
            } = *first
            else {
                return None;
            };
            let start = runtime
                .pages
                .binary_search_by_key(&(object_id, page_index), |candidate| {
                    (candidate.object_id, candidate.page_index)
                })
                .ok()?;
            parent_pages
                .iter()
                .enumerate()
                .all(|(offset, page)| {
                    let LinuxPageBacking::Shared {
                        object_id,
                        page_index,
                        ..
                    } = *page
                    else {
                        return false;
                    };
                    runtime.pages.get(start + offset).is_some_and(|candidate| {
                        (candidate.object_id, candidate.page_index) == (object_id, page_index)
                    })
                })
                .then_some(start)
        });
        if let Some(start) = contiguous_start {
            for offset in 0..parent_pages.len() {
                if runtime.pages[start + offset].references == usize::MAX {
                    return false;
                }
            }
            for offset in 0..parent_pages.len() {
                runtime.pages[start + offset].references += 1;
            }
            return true;
        }
        for page in parent_pages.iter().copied() {
            let LinuxPageBacking::Shared {
                object_id,
                page_index,
                ..
            } = page
            else {
                return false;
            };
            let Some(index) = runtime
                .pages
                .binary_search_by_key(&(object_id, page_index), |candidate| {
                    (candidate.object_id, candidate.page_index)
                })
                .ok()
            else {
                return false;
            };
            if runtime.pages[index].references == usize::MAX {
                return false;
            }
        }
        for page in parent_pages.iter().copied() {
            let LinuxPageBacking::Shared {
                object_id,
                page_index,
                ..
            } = page
            else {
                return false;
            };
            let Ok(index) = runtime
                .pages
                .binary_search_by_key(&(object_id, page_index), |candidate| {
                    (candidate.object_id, candidate.page_index)
                })
            else {
                return false;
            };
            runtime.pages[index].references += 1;
        }
        true
    });
    if !valid {
        return Err(SysError::ENOMEM);
    }
    Ok(child_pages)
}

fn kernel_dispatch_copy_allowed(address: usize, len: usize) -> bool {
    linux_task::kernel_dispatch_range_contains(address, len)
        && syscall_logic::user_buffer_valid(address, len)
}

fn el0_entry_forbids_raw_copy() -> bool {
    // aarch64 decides from the per-thread saved SPSR. Other architectures keep
    // their existing weak copy behavior.
    #[cfg(target_arch = "aarch64")]
    {
        crate::syscall::uaccess::el0_syscall_active()
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        false
    }
}

fn kernel_resident_copy_allowed(address: usize, len: usize, write: bool) -> bool {
    // Kernel-thread callers (docker/runc, the user shell) pass kernel C strings
    // and stack buffers into Linux syscalls. There is no Linux process address
    // space on that scheduler thread, so walking user mappings returns ESRCH.
    // An EL0 entry must not use that raw path, even when current_pid() fails
    // after the thread was scheduled out.
    //
    // HB8-004: a failed pid lookup is not enough. The span must sit inside one
    // named subrange. Reads and writes do not share the same list.
    if el0_entry_forbids_raw_copy() {
        return false;
    }
    if linux_process::current_pid().is_ok() {
        return false;
    }
    kernel_resident_range_contains(address, len, &kernel_resident_ranges(write))
}

fn symbol_range(start: usize, end: usize) -> (usize, usize) {
    if end > start {
        (start, end)
    } else {
        (0, 0)
    }
}

/// Named `[base, end)` subranges a kernel thread may raw-copy.
///
/// On aarch64, index 0 is read-only data (empty for writes), index 1 is
/// mutable data together with zeroed storage, index 2 is the heap, and
/// index 3 is the boot stack. Executable bytes are never listed. Other
/// architectures keep the whole linked image, which already covers those
/// same bytes.
fn kernel_resident_ranges(write: bool) -> [(usize, usize); 4] {
    #[cfg(target_arch = "aarch64")]
    {
        aarch64_kernel_resident_ranges(write)
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        let _ = write;
        let image = kernel_image_resident_range();
        [image, (0, 0), (0, 0), (0, 0)]
    }
}

#[cfg(target_arch = "aarch64")]
fn aarch64_kernel_resident_ranges(write: bool) -> [(usize, usize); 4] {
    unsafe extern "C" {
        static __rodata_start: u8;
        static __rodata_end: u8;
        static __data_start: u8;
        static __bss_end: u8;
        static __heap_start: u8;
        static __heap_end: u8;
        static __boot_stack_base: u8;
        static __stack_top: u8;
    }
    let rodata = symbol_range(
        core::ptr::addr_of!(__rodata_start) as usize,
        core::ptr::addr_of!(__rodata_end) as usize,
    );
    let data_bss = symbol_range(
        core::ptr::addr_of!(__data_start) as usize,
        core::ptr::addr_of!(__bss_end) as usize,
    );
    let heap = symbol_range(
        core::ptr::addr_of!(__heap_start) as usize,
        core::ptr::addr_of!(__heap_end) as usize,
    );
    let boot_stack = symbol_range(
        core::ptr::addr_of!(__boot_stack_base) as usize,
        core::ptr::addr_of!(__stack_top) as usize,
    );
    if write {
        [(0, 0), data_bss, heap, boot_stack]
    } else {
        [rodata, data_bss, heap, boot_stack]
    }
}

#[cfg(not(target_arch = "aarch64"))]
fn kernel_image_resident_range() -> (usize, usize) {
    unsafe extern "C" {
        static _start: u8;
        static __kernel_end: u8;
    }
    let start = core::ptr::addr_of!(_start) as usize;
    let end = core::ptr::addr_of!(__kernel_end) as usize;
    if end > start {
        (start, end)
    } else {
        (0, 0)
    }
}

fn in_process_kernel_copy_allowed(address: usize, len: usize, write: bool) -> bool {
    // EL0 SVC must not raw-copy kernel memory, even when this thread has no
    // Linux pid or a kernel dispatch range is registered.
    if el0_entry_forbids_raw_copy() {
        return false;
    }
    kernel_dispatch_copy_allowed(address, len) || kernel_resident_copy_allowed(address, len, write)
}

/// Kernel threads may copy their own resident buffers. An EL0 address must
/// not: a window check does not mean a page is mapped, and a kernel load of
/// an unmapped user address is an EL1 translation fault that halts.
fn el0_direct_copy_from(address: usize, out: &mut [u8]) -> Result<(), SysError> {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        el0_copy_block(address as *const u8, out.as_mut_ptr(), out.len());
        return Ok(());
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        let _ = (address, out);
        Err(SysError::EFAULT)
    }
}

fn el0_direct_copy_to(address: usize, bytes: &[u8]) -> Result<(), SysError> {
    #[cfg(target_arch = "aarch64")]
    unsafe {
        el0_copy_block(bytes.as_ptr(), address as *mut u8, bytes.len());
        return Ok(());
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        let _ = (address, bytes);
        Err(SysError::EFAULT)
    }
}

/// The range is already inside the EL0 window. One `memcpy` of the live
/// TTBR mapping, not a page-table walk.
#[cfg(target_arch = "aarch64")]
unsafe fn el0_copy_block(src: *const u8, dst: *mut u8, len: usize) {
    core::ptr::copy_nonoverlapping(src, dst, len);
}

fn el0_translation_error(error: SysError) -> SysError {
    if error == SysError::ESRCH && el0_entry_forbids_raw_copy() {
        SysError::EFAULT
    } else {
        error
    }
}

pub(crate) fn copy_from_current(address: usize, out: &mut [u8]) -> Result<(), SysError> {
    if out.is_empty() {
        return Ok(());
    }
    #[cfg(target_arch = "aarch64")]
    if crate::syscall::uaccess::el0_syscall_active()
        && !crate::syscall::uaccess::el0_user_range_plausible(
            address,
            out.len(),
            LINUX_USER_BASE,
            LINUX_USER_LIMIT,
        )
    {
        return Err(SysError::EFAULT);
    }
    if in_process_kernel_copy_allowed(address, out.len(), false) {
        return el0_direct_copy_from(address, out);
    }
    // HB8-004, aarch64 only: a kernel thread with no Linux pid used to
    // raw-copy any non-zero pointer. A span outside the resident whitelist
    // fails as EFAULT instead of ESRCH or an EL1 translation fault.
    // Other architectures keep the previous with_current error.
    #[cfg(target_arch = "aarch64")]
    if kernel_thread_without_pid() {
        return Err(SysError::EFAULT);
    }
    with_current(|memory| memory.copy_from_user(address, out)).map_err(el0_translation_error)
}

pub(crate) fn copy_to_current(address: usize, bytes: &[u8]) -> Result<(), SysError> {
    if bytes.is_empty() {
        return Ok(());
    }
    #[cfg(target_arch = "aarch64")]
    if crate::syscall::uaccess::el0_syscall_active()
        && !crate::syscall::uaccess::el0_user_range_plausible(
            address,
            bytes.len(),
            LINUX_USER_BASE,
            LINUX_USER_LIMIT,
        )
    {
        return Err(SysError::EFAULT);
    }
    if in_process_kernel_copy_allowed(address, bytes.len(), true) {
        return el0_direct_copy_to(address, bytes);
    }
    // HB8-004, aarch64 only: same EFAULT mapping as copy_from_current.
    #[cfg(target_arch = "aarch64")]
    if kernel_thread_without_pid() {
        return Err(SysError::EFAULT);
    }
    with_current(|memory| memory.copy_to_user(address, bytes)).map_err(el0_translation_error)
}

fn kernel_thread_without_pid() -> bool {
    !el0_entry_forbids_raw_copy() && linux_process::current_pid().is_err()
}

pub(crate) fn ensure_dispatch_memory(pid: usize) -> Result<(), SysError> {
    if with_pid(pid, |_| Ok(())).is_ok() {
        return Ok(());
    }
    // posix/sectest `reset_linux_process` parks this pid on the shell thread
    // with `unregister_after_switch`, then `reset_launch` keeps that deferred
    // slot because the owner is still current. Reinstall it so later `testsc`
    // `brk` does not see ESRCH/EBUSY.
    if let Some(memory) = take_deferred_memory_for_pid(pid) {
        return with_runtime(|runtime| {
            runtime
                .memories
                .try_reserve(1)
                .map_err(|_| SysError::ENOMEM)?;
            runtime.memories.push(memory);
            Ok(())
        });
    }
    install_process_memory(pid).map(|_| ())
}

#[allow(dead_code)]
pub(crate) fn current_writable_contiguous_physical(
    address: usize,
    len: usize,
) -> Result<(usize, usize, usize), SysError> {
    if len == 0 {
        return Err(SysError::EFAULT);
    }
    let pid = linux_process::current_pid()?;
    with_pid(pid, |memory| {
        let physical = memory.writable_contiguous_physical(address, len)?;
        Ok((pid, memory.generation, physical))
    })
}

#[allow(dead_code)]
pub(crate) fn zero_current(address: usize, len: usize) -> Result<(), SysError> {
    let mut offset = 0usize;
    let zeros = [0u8; 256];
    while offset < len {
        let chunk = core::cmp::min(zeros.len(), len - offset);
        copy_to_current(
            address.checked_add(offset).ok_or(SysError::EFAULT)?,
            &zeros[..chunk],
        )?;
        offset += chunk;
    }
    Ok(())
}

pub(crate) fn current_root_paddr() -> Result<u64, SysError> {
    with_current(|memory| Ok(memory.address_space.root_paddr()))
}

#[cfg(target_arch = "riscv64")]
pub(crate) fn root_paddr_for_pid(pid: usize) -> Option<u64> {
    with_runtime(|runtime| {
        runtime
            .memories
            .iter()
            .find(|memory| memory.pid == pid)
            .map(|memory| memory.address_space.root_paddr())
    })
}

pub(crate) fn register_initial_stack(address: usize, len: usize) -> Result<(), SysError> {
    with_current(|memory| {
        if memory.initial_stack.is_some() || !linux_user_page_range_valid(address, len) {
            return Err(SysError::EINVAL);
        }
        if !memory.range_is_mapped(address, len) {
            return Err(SysError::EFAULT);
        }
        memory.initial_stack = Some((address, len));
        Ok(())
    })
}

pub(crate) fn map_current_with_contents(
    requested: Option<usize>,
    len: usize,
    prot: usize,
    flags: usize,
    source: LinuxMappingSource,
    replace: bool,
    contents: &[u8],
) -> Result<usize, SysError> {
    let (address, detached) =
        with_current(|memory| memory.map(requested, len, prot, flags, source, replace, contents))?;
    release_detached_attachment_references(&detached);
    Ok(address)
}

pub(crate) fn sync_current_file_mappings(
    address: usize,
    len: usize,
) -> Result<Vec<LinuxFileMappingSyncRange>, SysError> {
    with_current(|memory| memory.file_mapping_sync_ranges(address, len))
}

pub(crate) fn protect_current(address: usize, len: usize, prot: usize) -> Result<(), SysError> {
    with_current(|memory| memory.protect(address, len, prot))
}

pub(crate) fn unmap_current(address: usize, len: usize) -> Result<Vec<(u32, usize)>, SysError> {
    with_current(|memory| memory.unmap(address, len))
}

pub(crate) fn shared_attachment_current(id: Option<u32>, address: usize) -> Option<(u32, usize)> {
    with_current(|memory| {
        Ok(memory.shared_attachments.iter().find_map(|attachment| {
            (attachment.addr == address && id.map_or(true, |id| id == attachment.object_id))
                .then_some((attachment.object_id, attachment.len))
        }))
    })
    .ok()
    .flatten()
}

pub(crate) fn brk_current(new_brk: usize) -> Result<usize, SysError> {
    with_current(|memory| memory.update_brk(new_brk))
}

pub(crate) fn remap_current(
    old_address: usize,
    old_len: usize,
    new_len: usize,
    may_move: bool,
    fixed: Option<usize>,
    dont_unmap: bool,
) -> Result<usize, SysError> {
    let (address, detached) = with_current(|memory| {
        memory.remap(old_address, old_len, new_len, may_move, fixed, dont_unmap)
    })?;
    release_detached_attachment_references(&detached);
    Ok(address)
}

fn release_detached_attachment_references(detached: &[(u32, usize)]) {
    for (object_id, _address) in detached {
        let _ = super::release_shared_memory_attachment_reference(*object_id);
    }
}

pub(crate) fn mark_shared(address: usize, len: usize, object_id: u32) -> bool {
    with_current(|memory| {
        let Some(mapping_index) = memory
            .mappings
            .iter()
            .position(|mapping| mapping.addr == address && mapping.len == len)
        else {
            return Ok(false);
        };
        let mut plan = match LinuxMappingMetadataPlan::try_clone_mapping_metadata(memory) {
            Ok(plan) => plan,
            Err(_) => return Ok(false),
        };
        if plan.try_reserve_attachment_slot().is_err() {
            return Ok(false);
        }
        let page_count = memory.mappings[mapping_index].pages.len();
        let mut originals = Vec::new();
        if originals.try_reserve_exact(page_count).is_err() {
            return Ok(false);
        }
        originals.extend_from_slice(&memory.mappings[mapping_index].pages);
        let mut shared = Vec::new();
        if shared.try_reserve_exact(page_count).is_err() {
            return Ok(false);
        }
        let mut acquired = Vec::new();
        if acquired.try_reserve_exact(page_count).is_err() {
            return Ok(false);
        }
        let pages = match memory.try_mapped_pages_overlapping(address, len) {
            Ok(pages) if !pages.is_empty() => pages,
            _ => return Ok(false),
        };
        for (page_index, original) in originals.iter().copied().enumerate() {
            let Some(pfn) = acquire_or_register_shared_page(object_id, page_index, original.pfn())
            else {
                SelfContainedSharedRollback::release(&acquired);
                return Ok(false);
            };
            acquired.push((object_id, page_index));
            shared.push(LinuxPageBacking::Shared {
                object_id,
                page_index,
                pfn,
            });
        }

        {
            let planned_mapping = &mut plan.mappings[mapping_index];
            planned_mapping.source = LinuxMappingSource::SharedMemory { id: object_id };
            planned_mapping.pages = shared;
        }
        plan.shared_attachments.push(LinuxSharedAttachmentRecord {
            object_id,
            addr: address,
            len,
        });
        if memory.unmap_pages_transactionally(&pages).is_err() {
            SelfContainedSharedRollback::release(&acquired);
            return Ok(false);
        }
        let planned_mapping = &plan.mappings[mapping_index];
        if memory
            .map_mapping_pages(
                address,
                &planned_mapping.pages,
                &planned_mapping.source,
                planned_mapping.prot,
                0,
            )
            .is_err()
        {
            memory.restore_mapped_pages(&pages);
            SelfContainedSharedRollback::release(&acquired);
            return Ok(false);
        }
        let _ = memory.commit_mapping_metadata(plan);

        for (page_index, backing) in originals.iter().copied().enumerate() {
            let canonical_pfn = shared_page(object_id, page_index).unwrap().pfn;
            match backing {
                LinuxPageBacking::Private { pfn } => {
                    if pfn != canonical_pfn {
                        PageFrameAllocator::free(pfn);
                    }
                }
                LinuxPageBacking::Shared {
                    object_id,
                    page_index,
                    ..
                } => {
                    if let Some(pfn) = release_shared_page(object_id, page_index) {
                        if pfn != canonical_pfn {
                            PageFrameAllocator::free(pfn);
                        }
                    }
                }
            }
        }
        Ok(true)
    })
    .unwrap_or(false)
}

struct SelfContainedSharedRollback;

impl SelfContainedSharedRollback {
    fn release(acquired: &[(u32, usize)]) {
        for (object_id, page_index) in acquired.iter().copied().rev() {
            let _ = release_shared_page(object_id, page_index);
        }
    }
}

pub(crate) fn reserve_shared_attachments(
    pid: usize,
) -> Result<Vec<LinuxSharedAttachmentClone>, SysError> {
    let attachments = with_pid(pid, |memory| {
        let attachment_count = memory
            .mappings
            .iter()
            .filter(|mapping| matches!(mapping.source, LinuxMappingSource::SharedMemory { .. }))
            .count();
        let mut attachments = Vec::new();
        attachments
            .try_reserve_exact(attachment_count)
            .map_err(|_| SysError::ENOMEM)?;
        for mapping in &memory.mappings {
            let LinuxMappingSource::SharedMemory { id } = mapping.source else {
                continue;
            };
            let Some(attachment) = memory.shared_attachments.iter().find(|attachment| {
                attachment.object_id == id
                    && linux_shared_attachment_has_mapping(
                        **attachment,
                        &[LinuxSharedMappingRange {
                            object_id: id,
                            addr: mapping.addr,
                            len: mapping.len,
                        }],
                    )
            }) else {
                continue;
            };
            let mut pages = Vec::new();
            pages
                .try_reserve_exact(mapping.pages.len())
                .map_err(|_| SysError::ENOMEM)?;
            pages.extend_from_slice(&mapping.pages);
            attachments.push(LinuxSharedAttachmentClone {
                object_id: id,
                attachment_addr: attachment.addr,
                attachment_len: attachment.len,
                addr: mapping.addr,
                len: mapping.len,
                pages,
                owns_attachment_reference: false,
            });
        }
        Ok(attachments)
    })?;

    let mut acquired = Vec::new();
    acquired
        .try_reserve_exact(attachments.len())
        .map_err(|_| SysError::ENOMEM)?;
    for mut attachment in attachments {
        let mut local_acquired = Vec::new();
        if local_acquired
            .try_reserve_exact(attachment.pages.len())
            .is_err()
        {
            release_shared_attachments(&acquired);
            return Err(SysError::ENOMEM);
        }
        let owns_attachment_reference =
            !acquired
                .iter()
                .any(|acquired: &LinuxSharedAttachmentClone| {
                    acquired.object_id == attachment.object_id
                        && acquired.attachment_addr == attachment.attachment_addr
                });
        if owns_attachment_reference
            && !super::acquire_shared_memory_attachment_reference(attachment.object_id)
        {
            release_shared_attachments(&acquired);
            return Err(SysError::ENOMEM);
        }
        if owns_attachment_reference
            && super::linux_process::fork_failpoint(LinuxForkFailurePoint::SharedReference)
        {
            release_shared_attachments(&acquired);
            let _ = super::release_shared_memory_attachment_reference(attachment.object_id);
            return Err(SysError::ENOMEM);
        }
        for backing in &attachment.pages {
            let LinuxPageBacking::Shared {
                object_id,
                page_index,
                ..
            } = *backing
            else {
                for (object_id, page_index) in local_acquired.into_iter().rev() {
                    let _ = release_shared_page(object_id, page_index);
                }
                release_shared_attachments(&acquired);
                if owns_attachment_reference {
                    let _ = super::release_shared_memory_attachment_reference(attachment.object_id);
                }
                return Err(SysError::EINVAL);
            };
            if !acquire_shared_page(object_id, page_index) {
                for (object_id, page_index) in local_acquired.into_iter().rev() {
                    let _ = release_shared_page(object_id, page_index);
                }
                release_shared_attachments(&acquired);
                if owns_attachment_reference {
                    let _ = super::release_shared_memory_attachment_reference(attachment.object_id);
                }
                return Err(SysError::ENOMEM);
            }
            local_acquired.push((object_id, page_index));
            if super::linux_process::fork_failpoint(LinuxForkFailurePoint::SharedReference) {
                for (object_id, page_index) in local_acquired.into_iter().rev() {
                    let _ = release_shared_page(object_id, page_index);
                }
                release_shared_attachments(&acquired);
                if owns_attachment_reference {
                    let _ = super::release_shared_memory_attachment_reference(attachment.object_id);
                }
                return Err(SysError::ENOMEM);
            }
        }
        attachment.owns_attachment_reference = owns_attachment_reference;
        acquired.push(attachment);
    }
    Ok(acquired)
}

pub(crate) fn release_shared_attachments(attachments: &[LinuxSharedAttachmentClone]) {
    for attachment in attachments.iter().rev() {
        for backing in attachment.pages.iter().rev() {
            if let LinuxPageBacking::Shared {
                object_id,
                page_index,
                ..
            } = *backing
            {
                if let Some(pfn) = release_shared_page(object_id, page_index) {
                    PageFrameAllocator::free(pfn);
                }
            }
        }
        if attachment.owns_attachment_reference {
            let _ = super::release_shared_memory_attachment_reference(attachment.object_id);
        }
    }
}

pub(crate) fn user_range_readable(address: usize, len: usize) -> bool {
    if in_process_kernel_copy_allowed(address, len, false) {
        return true;
    }
    with_current(|memory| Ok(memory.range_accessible(address, len, false))).unwrap_or(false)
}

pub(crate) fn user_range_writable(address: usize, len: usize) -> bool {
    if in_process_kernel_copy_allowed(address, len, true) {
        return true;
    }
    with_current(|memory| Ok(memory.range_accessible(address, len, true))).unwrap_or(false)
}

pub(crate) fn classify_current_memory_fault(
    address: usize,
    access: LinuxMemoryFaultAccess,
) -> LinuxMemoryFaultSignal {
    with_current(|memory| memory.classify_memory_fault(address, access))
        .unwrap_or(LinuxMemoryFaultSignal::SegvMaperr)
}

pub(crate) fn resolve_current_cow_fault(address: usize) -> Result<bool, SysError> {
    with_current(|memory| memory.resolve_cow_fault(address))
}

pub(crate) fn current_stats() -> Option<LinuxMemoryStats> {
    with_current(|memory| Ok(memory.stats())).ok()
}

pub(crate) fn current_snapshots() -> Vec<LinuxMemoryMappingSnapshot> {
    with_current(|memory| {
        Ok(memory
            .mappings
            .iter()
            .map(|mapping| LinuxMemoryMappingSnapshot {
                addr: mapping.addr,
                len: mapping.len,
                prot: mapping.prot,
                flags: mapping.flags,
                pfns: mapping.pages.iter().map(|page| page.pfn()).collect(),
                source: mapping.source.clone(),
            })
            .collect())
    })
    .unwrap_or_default()
}

pub(crate) fn current_shared_attachments() -> Vec<LinuxSharedAttachmentRecord> {
    with_current(|memory| Ok(memory.shared_attachments.clone())).unwrap_or_default()
}

pub(crate) fn total_mapping_count() -> usize {
    with_runtime(|runtime| {
        runtime
            .memories
            .iter()
            .map(|memory| memory.mappings.len())
            .sum()
    })
}

pub(crate) fn resource_counts() -> LinuxProcessMemoryResourceCounts {
    with_runtime(|runtime| {
        let mut counts = LinuxProcessMemoryResourceCounts::new();
        for memory in &runtime.memories {
            counts.process_pids[counts.process_count] = memory.pid;
            counts.process_count += 1;
            counts.page_table_pages += memory.address_space.table_page_count();
            for page in memory
                .mappings
                .iter()
                .flat_map(|mapping| mapping.pages.iter())
                .chain(memory.brk.pages.iter())
            {
                match page {
                    LinuxPageBacking::Private { .. } => counts.private_pages += 1,
                    LinuxPageBacking::Shared { .. } => counts.shared_pages += 1,
                }
            }
        }
        counts
    })
}

impl LinuxProcessMemory {
    fn futex_address_key(&self, address: usize) -> usize {
        let Some(mapping) = self.mappings.iter().find(|mapping| {
            address >= mapping.addr
                && mapping
                    .addr
                    .checked_add(mapping.len)
                    .is_some_and(|end| address < end)
        }) else {
            return address;
        };
        let page_index = (address - mapping.addr) / PAGE_SIZE;
        match mapping.pages.get(page_index).copied() {
            Some(LinuxPageBacking::Shared {
                object_id,
                page_index,
                pfn,
            }) => {
                let key = super::linux_futex::futex_shared_key(pfn, address);
                if (0x1222_0000..0x1223_2000).contains(&address) {
                    crate::kobj_debug!(
                        "fork",
                        "futex shared key pid={} addr={:#x} object={} page={} pfn={} key={:#x}",
                        self.pid,
                        address,
                        object_id,
                        page_index,
                        pfn,
                        key
                    );
                }
                key
            }
            Some(LinuxPageBacking::Private { .. }) | None => address,
        }
    }

    fn bump_generation(&mut self) {
        bump_memory_generation();
        self.generation = memory_generation();
    }

    fn classify_memory_fault(
        &self,
        address: usize,
        access: LinuxMemoryFaultAccess,
    ) -> Result<LinuxMemoryFaultSignal, SysError> {
        let include_brk = self.brk.current > self.brk.start;
        let capacity = self
            .mappings
            .len()
            .checked_add(usize::from(include_brk))
            .ok_or(SysError::ENOMEM)?;
        let mut regions = Vec::new();
        regions
            .try_reserve_exact(capacity)
            .map_err(|_| SysError::ENOMEM)?;
        for mapping in &self.mappings {
            let (file_offset, backing_len) = match &mapping.source {
                LinuxMappingSource::File {
                    offset,
                    backing_len,
                    ..
                } => (usize::try_from(*offset).ok(), Some(*backing_len)),
                LinuxMappingSource::Anonymous | LinuxMappingSource::SharedMemory { .. } => {
                    (None, None)
                }
            };
            regions.push(LinuxMemoryFaultRegion {
                addr: mapping.addr,
                len: mapping.len,
                prot: mapping.prot,
                file_offset,
                backing_len,
            });
        }
        if include_brk {
            regions.push(LinuxMemoryFaultRegion {
                addr: self.brk.start,
                len: self.brk.current - self.brk.start,
                prot: LINUX_PROT_READ | LINUX_PROT_WRITE,
                file_offset: None,
                backing_len: None,
            });
        }
        Ok(linux_memory_fault_signal(
            &regions, address, access, PAGE_SIZE,
        ))
    }

    fn mapping_page_prot(
        source: &LinuxMappingSource,
        requested_prot: usize,
        page_index: usize,
    ) -> usize {
        match source {
            LinuxMappingSource::File {
                offset,
                backing_len,
                ..
            } => {
                let Ok(offset) = usize::try_from(*offset) else {
                    return 0;
                };
                linux_effective_mapping_page_prot(
                    requested_prot,
                    Some(offset),
                    Some(*backing_len),
                    page_index,
                    PAGE_SIZE,
                )
            }
            LinuxMappingSource::Anonymous | LinuxMappingSource::SharedMemory { .. } => {
                linux_effective_mapping_page_prot(requested_prot, None, None, page_index, PAGE_SIZE)
            }
        }
    }

    fn page_permissions(prot: usize) -> (bool, bool, bool) {
        (
            prot & (LINUX_PROT_READ | LINUX_PROT_WRITE) != 0,
            prot & LINUX_PROT_WRITE != 0,
            prot & LINUX_PROT_EXEC != 0,
        )
    }

    fn map_page(&mut self, address: usize, pfn: u64, prot: usize) -> Result<(), SysError> {
        let (readable, writable, executable) = Self::page_permissions(prot);
        #[cfg(target_arch = "aarch64")]
        return self
            .address_space
            .map_user_page(address, pfn, readable, writable, executable)
            .map_err(map_address_error);
        #[cfg(not(target_arch = "aarch64"))]
        self.address_space
            .map_user_page(address, pfn, readable, writable, executable)
    }

    #[cfg(target_arch = "riscv64")]
    fn map_page_no_flush(&mut self, address: usize, pfn: u64, prot: usize) -> Result<(), SysError> {
        let (readable, writable, executable) = Self::page_permissions(prot);
        self.address_space
            .map_user_page_no_flush(address, pfn, readable, writable, executable)
    }

    fn protect_page(&mut self, address: usize, prot: usize) -> Result<(), SysError> {
        let (readable, writable, executable) = Self::page_permissions(prot);
        #[cfg(target_arch = "aarch64")]
        return self
            .address_space
            .protect_user_page(address, readable, writable, executable)
            .map_err(map_address_error);
        #[cfg(not(target_arch = "aarch64"))]
        self.address_space
            .protect_user_page(address, readable, writable, executable)
    }

    fn unmap_page(&mut self, address: usize) -> Result<u64, SysError> {
        #[cfg(target_arch = "aarch64")]
        return self
            .address_space
            .unmap_user_page(address)
            .map_err(map_address_error);
        #[cfg(not(target_arch = "aarch64"))]
        self.address_space.unmap_user_page(address)
    }

    fn replace_page(&mut self, address: usize, pfn: u64, prot: usize) -> Result<u64, SysError> {
        #[cfg(target_arch = "aarch64")]
        let (readable, writable, executable) = Self::page_permissions(prot);
        #[cfg(target_arch = "aarch64")]
        return self
            .address_space
            .replace_user_page(address, pfn, readable, writable, executable)
            .map_err(map_address_error);
        #[cfg(not(target_arch = "aarch64"))]
        {
            let old_pfn = self.unmap_page(address)?;
            if let Err(error) = self.map_page(address, pfn, prot) {
                let _ = self.map_page(address, old_pfn, prot);
                return Err(error);
            }
            Ok(old_pfn)
        }
    }

    fn materialize_cow_page(&mut self, address: usize) -> Result<bool, SysError> {
        let page_address = address & !(PAGE_SIZE - 1);
        let mut mapping_location = None;
        for (mapping_index, mapping) in self.mappings.iter().enumerate() {
            if page_address < mapping.addr
                || page_address >= mapping.addr.saturating_add(mapping.len)
            {
                continue;
            }
            let page_index = (page_address - mapping.addr) / PAGE_SIZE;
            let backing = mapping
                .pages
                .get(page_index)
                .copied()
                .ok_or(SysError::EFAULT)?;
            let prot = Self::mapping_page_prot(&mapping.source, mapping.prot, page_index);
            mapping_location = Some((mapping_index, page_index, backing, prot));
            break;
        }

        let Some((mapping_index, page_index, backing, prot)) = mapping_location else {
            if page_address < self.brk.start
                || page_address
                    >= self
                        .brk
                        .start
                        .saturating_add(self.brk.pages.len() * PAGE_SIZE)
            {
                return Ok(false);
            }
            let page_index = (page_address - self.brk.start) / PAGE_SIZE;
            let backing = self
                .brk
                .pages
                .get(page_index)
                .copied()
                .ok_or(SysError::EFAULT)?;
            let prot = LINUX_PROT_READ | LINUX_PROT_WRITE;
            if !linux_page_backing_is_cow(backing) || prot & LINUX_PROT_WRITE == 0 {
                return Ok(false);
            }
            if self.private_page_tracking_enabled {
                self.private_page_hints
                    .try_reserve(1)
                    .map_err(|_| SysError::ENOMEM)?;
            }
            let Some(new_pfn) = PageFrameAllocator::alloc() else {
                return Err(SysError::ENOMEM);
            };
            let Some(source) = PageFrameAllocator::pfn_address(backing.pfn()) else {
                PageFrameAllocator::free(new_pfn);
                return Err(SysError::ENOMEM);
            };
            let Some(destination) = PageFrameAllocator::pfn_address(new_pfn) else {
                PageFrameAllocator::free(new_pfn);
                return Err(SysError::ENOMEM);
            };
            unsafe {
                core::ptr::copy_nonoverlapping(
                    source as *const u8,
                    destination as *mut u8,
                    PAGE_SIZE,
                );
            }
            if let Err(error) = self.replace_page(page_address, new_pfn, prot) {
                PageFrameAllocator::free(new_pfn);
                return Err(error);
            }
            self.brk.pages[page_index] = LinuxPageBacking::Private { pfn: new_pfn };
            if self.private_page_tracking_enabled {
                self.private_page_hints.push(LinuxPrivatePageHint {
                    address: page_address,
                    pfn: new_pfn,
                });
            }
            LinuxProcessMemory::free_backings(core::slice::from_ref(&backing));
            self.bump_generation();
            return Ok(true);
        };

        if !linux_page_backing_is_cow(backing) || prot & LINUX_PROT_WRITE == 0 {
            return Ok(false);
        }
        if self.private_page_tracking_enabled {
            self.private_page_hints
                .try_reserve(1)
                .map_err(|_| SysError::ENOMEM)?;
        }
        let Some(new_pfn) = PageFrameAllocator::alloc() else {
            return Err(SysError::ENOMEM);
        };
        let Some(source) = PageFrameAllocator::pfn_address(backing.pfn()) else {
            PageFrameAllocator::free(new_pfn);
            return Err(SysError::ENOMEM);
        };
        let Some(destination) = PageFrameAllocator::pfn_address(new_pfn) else {
            PageFrameAllocator::free(new_pfn);
            return Err(SysError::ENOMEM);
        };
        unsafe {
            core::ptr::copy_nonoverlapping(source as *const u8, destination as *mut u8, PAGE_SIZE);
        }
        let page_prot = prot | LINUX_PROT_WRITE;
        if let Err(error) = self.replace_page(page_address, new_pfn, page_prot) {
            PageFrameAllocator::free(new_pfn);
            return Err(error);
        }
        self.mappings[mapping_index].pages[page_index] = LinuxPageBacking::Private { pfn: new_pfn };
        if self.private_page_tracking_enabled {
            self.private_page_hints.push(LinuxPrivatePageHint {
                address: page_address,
                pfn: new_pfn,
            });
        }
        LinuxProcessMemory::free_backings(core::slice::from_ref(&backing));
        self.bump_generation();
        Ok(true)
    }

    fn materialize_cow_range(&mut self, address: usize, len: usize) -> Result<(), SysError> {
        let end = address.checked_add(len).ok_or(SysError::EFAULT)?;
        let mut page = address & !(PAGE_SIZE - 1);
        while page < end {
            let _ = self.materialize_cow_page(page)?;
            page = page.checked_add(PAGE_SIZE).ok_or(SysError::EFAULT)?;
        }
        Ok(())
    }

    #[cfg(target_arch = "aarch64")]
    fn address_is_cow(&self, address: usize) -> bool {
        let page_address = address & !(PAGE_SIZE - 1);
        if let Some(mapping) = self.mappings.iter().find(|mapping| {
            page_address >= mapping.addr && page_address < mapping.addr.saturating_add(mapping.len)
        }) {
            let page_index = (page_address - mapping.addr) / PAGE_SIZE;
            return mapping
                .pages
                .get(page_index)
                .copied()
                .is_some_and(linux_page_backing_is_cow);
        }
        if page_address < self.brk.start
            || page_address
                >= self
                    .brk
                    .start
                    .saturating_add(self.brk.pages.len() * PAGE_SIZE)
        {
            return false;
        }
        self.brk
            .pages
            .get((page_address - self.brk.start) / PAGE_SIZE)
            .copied()
            .is_some_and(linux_page_backing_is_cow)
    }

    pub(crate) fn resolve_cow_fault(&mut self, address: usize) -> Result<bool, SysError> {
        self.materialize_cow_page(address)
    }

    fn copy_to_user(&mut self, address: usize, bytes: &[u8]) -> Result<(), SysError> {
        self.materialize_cow_range(address, bytes.len())?;
        if !self.range_accessible(address, bytes.len(), true) {
            return Err(SysError::EFAULT);
        }
        self.copy_to_mapped_pages(address, bytes)
    }

    #[allow(dead_code)]
    fn writable_contiguous_physical(
        &mut self,
        address: usize,
        len: usize,
    ) -> Result<usize, SysError> {
        let end = address.checked_add(len).ok_or(SysError::EFAULT)?;
        if end > (address | (PAGE_SIZE - 1)).saturating_add(1) {
            return Err(SysError::EFAULT);
        }
        self.materialize_cow_range(address, len)?;
        if !self.range_accessible(address, len, true) {
            return Err(SysError::EFAULT);
        }
        #[cfg(target_arch = "aarch64")]
        {
            return self
                .address_space
                .translate_user(address, true)
                .ok_or(SysError::EFAULT);
        }
        #[cfg(target_arch = "riscv64")]
        {
            return self
                .address_space
                .writable_physical(address)
                .ok_or(SysError::EFAULT);
        }
        #[cfg(target_arch = "x86_64")]
        {
            Ok(address)
        }
    }

    fn copy_to_mapped_pages(&self, address: usize, bytes: &[u8]) -> Result<(), SysError> {
        #[cfg(target_arch = "aarch64")]
        return self
            .address_space
            .copy_to_user(address, bytes)
            .map_err(map_copy_address_error);
        // x86_64's FallbackAddressSpace copy is a different function, compiled
        // only for that target. Removing the aarch64 return does not select it.
        #[cfg(any(target_arch = "riscv64", target_arch = "x86_64"))]
        self.address_space.copy_to_user(address, bytes)
    }

    fn copy_from_user(&self, address: usize, out: &mut [u8]) -> Result<(), SysError> {
        if !self.range_accessible(address, out.len(), false) {
            return Err(SysError::EFAULT);
        }
        #[cfg(target_arch = "aarch64")]
        return self
            .address_space
            .copy_from_user(address, out)
            .map_err(map_copy_address_error);
        #[cfg(any(target_arch = "riscv64", target_arch = "x86_64"))]
        self.address_space.copy_from_user(address, out)
    }

    fn range_accessible(&self, address: usize, len: usize, write: bool) -> bool {
        let Some(brk_len) = self.brk.pages.len().checked_mul(PAGE_SIZE) else {
            return false;
        };
        let access_ranges = self
            .mappings
            .iter()
            .map(|mapping| LinuxMappingAccessRange {
                addr: mapping.addr,
                len: mapping.len,
                prot: mapping.prot,
            })
            .chain(core::iter::once(LinuxMappingAccessRange {
                addr: self.brk.start,
                len: brk_len,
                prot: LINUX_PROT_READ | LINUX_PROT_WRITE,
            }));
        if !linux_mapping_access_range_covered(access_ranges, address, len, write) {
            return false;
        }
        let mut offset = 0usize;
        while offset < len {
            let current = match address.checked_add(offset) {
                Some(current) => current,
                None => return false,
            };
            #[cfg(target_arch = "aarch64")]
            if self.address_space.translate_user(current, write).is_none()
                && !(write && self.address_is_cow(current))
            {
                return false;
            }
            #[cfg(not(target_arch = "aarch64"))]
            if !super::syscall_logic::user_buffer_valid(current, 1) {
                return false;
            }
            let Some(chunk) = linux_user_copy_chunk(current, len - offset, PAGE_SIZE) else {
                return false;
            };
            offset += chunk;
        }
        true
    }

    fn copy_mapping_backings(pages: &[LinuxPageBacking], out: &mut [u8]) -> Result<(), SysError> {
        let capacity = pages.len().checked_mul(PAGE_SIZE).ok_or(SysError::ENOMEM)?;
        if out.len() > capacity {
            return Err(SysError::EFAULT);
        }
        let mut copied = 0usize;
        for page in pages {
            if copied == out.len() {
                break;
            }
            let physical = PageFrameAllocator::pfn_address(page.pfn()).ok_or(SysError::ENOMEM)?;
            let chunk = core::cmp::min(PAGE_SIZE, out.len() - copied);
            unsafe {
                core::ptr::copy_nonoverlapping(
                    physical as *const u8,
                    out[copied..copied + chunk].as_mut_ptr(),
                    chunk,
                );
            }
            copied += chunk;
        }
        Ok(())
    }

    fn range_is_mapped(&self, address: usize, len: usize) -> bool {
        let Some(end) = address.checked_add(len) else {
            return false;
        };
        if len == 0 {
            return false;
        }
        let mut cursor = address;
        for mapping in &self.mappings {
            let Some(mapping_end) = mapping.addr.checked_add(mapping.len) else {
                continue;
            };
            if mapping.addr > cursor {
                break;
            }
            if mapping.addr <= cursor && mapping_end > cursor {
                cursor = core::cmp::min(mapping_end, end);
                if cursor == end {
                    return true;
                }
            }
        }
        false
    }

    fn range_available(&self, address: usize, len: usize) -> bool {
        linux_user_page_range_valid(address, len)
            && address >= LINUX_MMAP_BASE
            && address.checked_add(len).unwrap_or(usize::MAX) <= LINUX_BRK_BASE
            && self.fixed_range_available(address, len)
    }

    fn fixed_range_available(&self, address: usize, len: usize) -> bool {
        linux_user_page_range_valid(address, len)
            && !ranges_overlap(
                address,
                len,
                self.brk.start,
                self.brk.limit - self.brk.start,
            )
            && !self
                .mappings
                .iter()
                .any(|mapping| ranges_overlap(address, len, mapping.addr, mapping.len))
    }

    fn find_free_region(&self, requested: Option<usize>, len: usize) -> Option<usize> {
        if let Some(address) = requested {
            if self.fixed_range_available(address, len) {
                return Some(address);
            }
        }
        let mut candidate = self.next_addr.max(LINUX_MMAP_BASE);
        let first_candidate = self.mappings.partition_point(|mapping| {
            mapping
                .addr
                .checked_add(mapping.len)
                .is_some_and(|end| end <= candidate)
        });
        for mapping in &self.mappings[first_candidate..] {
            if mapping.addr >= LINUX_BRK_BASE {
                break;
            }
            let candidate_end = candidate.checked_add(len)?;
            if candidate_end <= mapping.addr {
                return Some(candidate);
            }
            let mapping_end = mapping.addr.checked_add(mapping.len)?;
            if mapping_end > candidate {
                candidate = mapping_end;
            }
        }
        let end = candidate.checked_add(len)?;
        if end > LINUX_BRK_BASE {
            return None;
        }
        Some(candidate)
    }

    fn allocate_unmapped_pages(
        &mut self,
        len: usize,
        contents: &[u8],
    ) -> Result<Vec<LinuxPageBacking>, SysError> {
        if contents.len() > len {
            return Err(SysError::EINVAL);
        }
        let page_count = len / PAGE_SIZE;
        let mut pages = Vec::new();
        pages
            .try_reserve_exact(page_count)
            .map_err(|_| SysError::ENOMEM)?;
        for _ in 0..page_count {
            let Some(pfn) = PageFrameAllocator::alloc() else {
                Self::free_backings(&pages);
                return Err(SysError::ENOMEM);
            };
            let Some(physical) = PageFrameAllocator::pfn_address(pfn) else {
                PageFrameAllocator::free(pfn);
                Self::free_backings(&pages);
                return Err(SysError::ENOMEM);
            };
            unsafe { core::ptr::write_bytes(physical as *mut u8, 0, PAGE_SIZE) };
            pages.push(LinuxPageBacking::Private { pfn });
        }

        let mut copied = 0usize;
        for page in &pages {
            if copied == contents.len() {
                break;
            }
            let chunk = core::cmp::min(PAGE_SIZE, contents.len() - copied);
            let Some(physical) = PageFrameAllocator::pfn_address(page.pfn()) else {
                Self::free_backings(&pages);
                return Err(SysError::ENOMEM);
            };
            unsafe {
                core::ptr::copy_nonoverlapping(
                    contents[copied..copied + chunk].as_ptr(),
                    physical as *mut u8,
                    chunk,
                );
            }
            copied += chunk;
        }
        Ok(pages)
    }

    fn allocate_shared_mmap_pages(
        &self,
        len: usize,
        contents: &[u8],
        source: &LinuxMappingSource,
    ) -> Result<Vec<LinuxPageBacking>, SysError> {
        let (object_id, first_page) = match shared_mmap_object(source) {
            Ok(object) => object,
            Err(error) => return Err(error),
        };
        let page_count = len / PAGE_SIZE;
        let mut shared = Vec::new();
        if shared.try_reserve_exact(page_count).is_err() {
            remove_empty_shared_mmap_object(object_id);
            return Err(SysError::ENOMEM);
        }
        for index in 0..page_count {
            let Some(page_index) = linux_shared_page_index(first_page, index) else {
                Self::free_backings(&shared);
                remove_empty_shared_mmap_object(object_id);
                return Err(SysError::EINVAL);
            };
            if let Some(pfn) = acquire_cached_shared_page(object_id, page_index) {
                shared.push(LinuxPageBacking::Shared {
                    object_id,
                    page_index,
                    pfn,
                });
                continue;
            }

            let Some(candidate_pfn) = PageFrameAllocator::alloc() else {
                Self::free_backings(&shared);
                remove_empty_shared_mmap_object(object_id);
                return Err(SysError::ENOMEM);
            };
            let Some(physical) = PageFrameAllocator::pfn_address(candidate_pfn) else {
                PageFrameAllocator::free(candidate_pfn);
                Self::free_backings(&shared);
                remove_empty_shared_mmap_object(object_id);
                return Err(SysError::ENOMEM);
            };
            unsafe { core::ptr::write_bytes(physical as *mut u8, 0, PAGE_SIZE) };
            let content_offset = index * PAGE_SIZE;
            if content_offset < contents.len() {
                let chunk = core::cmp::min(PAGE_SIZE, contents.len() - content_offset);
                unsafe {
                    core::ptr::copy_nonoverlapping(
                        contents[content_offset..content_offset + chunk].as_ptr(),
                        physical as *mut u8,
                        chunk,
                    );
                }
            }

            let Some(pfn) = acquire_or_register_shared_page(object_id, page_index, candidate_pfn)
            else {
                PageFrameAllocator::free(candidate_pfn);
                Self::free_backings(&shared);
                remove_empty_shared_mmap_object(object_id);
                return Err(SysError::ENOMEM);
            };
            if pfn != candidate_pfn {
                PageFrameAllocator::free(candidate_pfn);
            }
            shared.push(LinuxPageBacking::Shared {
                object_id,
                page_index,
                pfn,
            });
        }
        Ok(shared)
    }

    fn free_backings(pages: &[LinuxPageBacking]) {
        for page in pages {
            match *page {
                LinuxPageBacking::Private { pfn } => PageFrameAllocator::free(pfn),
                LinuxPageBacking::Shared {
                    object_id,
                    page_index,
                    ..
                } => {
                    if let Some(pfn) = release_shared_page(object_id, page_index) {
                        PageFrameAllocator::free(pfn);
                    }
                }
            }
        }
    }

    fn map_unmapped_pages_with_protection(
        &mut self,
        address: usize,
        pages: &[LinuxPageBacking],
        mut protection: impl FnMut(usize) -> usize,
    ) -> Result<(), SysError> {
        for page in pages {
            if !shared_backing_installable(*page) {
                return Err(SysError::EFAULT);
            }
        }
        let private_count = if self.private_page_tracking_enabled {
            pages
                .iter()
                .filter(|page| matches!(page, LinuxPageBacking::Private { .. }))
                .count()
        } else {
            0
        };
        if private_count != 0 {
            self.private_page_hints
                .try_reserve(private_count)
                .map_err(|_| SysError::ENOMEM)?;
        }
        #[cfg(target_arch = "aarch64")]
        self.address_space
            .map_user_pages_with_protection(
                address,
                pages.len(),
                |page_index| pages[page_index].pfn(),
                |page_index| {
                    let page = pages[page_index];
                    let prot = linux_page_protection_for_backing(page, protection(page_index));
                    Self::page_permissions(prot)
                },
            )
            .map_err(map_address_error)?;
        #[cfg(not(target_arch = "aarch64"))]
        {
            let mut mapped = 0usize;
            for (page_index, page) in pages.iter().enumerate() {
                let page_address = address + page_index * PAGE_SIZE;
                let prot = linux_page_protection_for_backing(*page, protection(page_index));
                #[cfg(target_arch = "riscv64")]
                let result = self.map_page_no_flush(page_address, page.pfn(), prot);
                #[cfg(not(target_arch = "riscv64"))]
                let result = self.map_page(page_address, page.pfn(), prot);
                if let Err(error) = result {
                    for rollback in (0..mapped).rev() {
                        let _ = self.unmap_page(address + rollback * PAGE_SIZE);
                    }
                    return Err(error);
                }
                mapped += 1;
            }
            #[cfg(target_arch = "riscv64")]
            if mapped != 0 {
                crate::kernel_lowlevel::cpu::flush_tlb();
            }
        }
        if private_count != 0 {
            for (page_index, page) in pages.iter().copied().enumerate() {
                if let LinuxPageBacking::Private { pfn } = page {
                    self.private_page_hints.push(LinuxPrivatePageHint {
                        address: address + page_index * PAGE_SIZE,
                        pfn,
                    });
                }
            }
        }
        Ok(())
    }

    fn map_unmapped_pages(
        &mut self,
        address: usize,
        pages: &[LinuxPageBacking],
        prot: usize,
    ) -> Result<(), SysError> {
        self.map_unmapped_pages_with_protection(address, pages, |_| prot)
    }

    fn map_mapping_pages(
        &mut self,
        address: usize,
        pages: &[LinuxPageBacking],
        source: &LinuxMappingSource,
        requested_prot: usize,
        first_page_index: usize,
    ) -> Result<(), SysError> {
        self.map_unmapped_pages_with_protection(address, pages, |page_index| {
            Self::mapping_page_prot(
                source,
                requested_prot,
                first_page_index.saturating_add(page_index),
            )
        })
    }

    fn try_mapped_pages_overlapping(
        &self,
        address: usize,
        len: usize,
    ) -> Result<Vec<LinuxMappedPage>, SysError> {
        let end = address.checked_add(len).ok_or(SysError::EINVAL)?;
        let mut page_count = 0usize;
        for mapping in &self.mappings {
            if !ranges_overlap(address, len, mapping.addr, mapping.len) {
                continue;
            }
            let mapping_end = mapping.addr + mapping.len;
            let overlap_start = core::cmp::max(address, mapping.addr);
            let overlap_end = core::cmp::min(end, mapping_end);
            page_count = page_count
                .checked_add((overlap_end - overlap_start) / PAGE_SIZE)
                .ok_or(SysError::ENOMEM)?;
        }
        let mut pages = Vec::new();
        pages
            .try_reserve_exact(page_count)
            .map_err(|_| SysError::ENOMEM)?;
        for mapping in &self.mappings {
            if !ranges_overlap(address, len, mapping.addr, mapping.len) {
                continue;
            }
            let mapping_end = mapping.addr + mapping.len;
            let overlap_start = core::cmp::max(address, mapping.addr);
            let overlap_end = core::cmp::min(end, mapping_end);
            let start_page = (overlap_start - mapping.addr) / PAGE_SIZE;
            let end_page = (overlap_end - mapping.addr) / PAGE_SIZE;
            for page_index in start_page..end_page {
                pages.push(LinuxMappedPage {
                    address: mapping.addr + page_index * PAGE_SIZE,
                    backing: mapping.pages[page_index],
                    prot: linux_page_protection_for_backing(
                        mapping.pages[page_index],
                        Self::mapping_page_prot(&mapping.source, mapping.prot, page_index),
                    ),
                });
            }
        }
        pages.sort_by_key(|page| page.address);
        Ok(pages)
    }

    fn file_mapping_sync_ranges(
        &self,
        address: usize,
        len: usize,
    ) -> Result<Vec<LinuxFileMappingSyncRange>, SysError> {
        let end = address.checked_add(len).ok_or(SysError::EINVAL)?;
        if len == 0 {
            return Ok(Vec::new());
        }
        if !self.range_is_mapped(address, len) {
            return Err(SysError::ENOMEM);
        }

        let mut ranges = Vec::new();
        for mapping in &self.mappings {
            if mapping.flags & LINUX_MAP_SHARED == 0
                || !ranges_overlap(address, len, mapping.addr, mapping.len)
            {
                continue;
            }
            let LinuxMappingSource::File {
                fd,
                offset,
                backing_len,
                ..
            } = &mapping.source
            else {
                continue;
            };
            let mapping_end = mapping
                .addr
                .checked_add(mapping.len)
                .ok_or(SysError::EINVAL)?;
            let overlap_start = core::cmp::max(address, mapping.addr);
            let overlap_end = core::cmp::min(end, mapping_end);
            if overlap_start >= overlap_end {
                continue;
            }

            let source_start = usize::try_from(*offset).map_err(|_| SysError::EINVAL)?;
            let mapping_delta = overlap_start - mapping.addr;
            let file_offset = source_start
                .checked_add(mapping_delta)
                .ok_or(SysError::EOVERFLOW)?;
            if file_offset >= *backing_len {
                continue;
            }
            let sync_len = core::cmp::min(overlap_end - overlap_start, *backing_len - file_offset);
            if sync_len == 0 {
                continue;
            }
            ranges.try_reserve(1).map_err(|_| SysError::ENOMEM)?;
            ranges.push(LinuxFileMappingSyncRange {
                fd: *fd,
                address: overlap_start,
                file_offset,
                len: sync_len,
            });
        }
        Ok(ranges)
    }

    fn try_mapped_pages_from_backings(
        address: usize,
        pages: &[LinuxPageBacking],
        prot: usize,
    ) -> Result<Vec<LinuxMappedPage>, SysError> {
        Self::try_mapped_pages_for_mapping(address, pages, &LinuxMappingSource::Anonymous, prot, 0)
    }

    fn try_mapped_pages_for_mapping(
        address: usize,
        pages: &[LinuxPageBacking],
        source: &LinuxMappingSource,
        requested_prot: usize,
        first_page_index: usize,
    ) -> Result<Vec<LinuxMappedPage>, SysError> {
        let mut mapped = Vec::new();
        mapped
            .try_reserve_exact(pages.len())
            .map_err(|_| SysError::ENOMEM)?;
        for (index, backing) in pages.iter().copied().enumerate() {
            mapped.push(LinuxMappedPage {
                address: address
                    .checked_add(index.checked_mul(PAGE_SIZE).ok_or(SysError::ENOMEM)?)
                    .ok_or(SysError::ENOMEM)?,
                backing,
                prot: linux_page_protection_for_backing(
                    backing,
                    Self::mapping_page_prot(
                        source,
                        requested_prot,
                        first_page_index.saturating_add(index),
                    ),
                ),
            });
        }
        Ok(mapped)
    }

    fn commit_mapping_metadata(
        &mut self,
        plan: LinuxMappingMetadataPlan,
    ) -> (Vec<LinuxPageBacking>, Vec<(u32, usize)>) {
        let LinuxMappingMetadataPlan {
            mappings,
            removed,
            shared_attachments,
            detached,
        } = plan;
        self.mappings = mappings;
        self.shared_attachments = shared_attachments;
        self.bump_generation();
        (removed, detached)
    }

    fn restore_mapped_pages(&mut self, pages: &[LinuxMappedPage]) {
        for page in pages {
            let _ = self.map_page(page.address, page.backing.pfn(), page.prot);
        }
    }

    fn unmap_pages_transactionally(&mut self, pages: &[LinuxMappedPage]) -> Result<(), SysError> {
        let mut removed = 0usize;
        for page in pages {
            if let Err(error) = self.unmap_page(page.address) {
                self.restore_mapped_pages(&pages[..removed]);
                return Err(error);
            }
            removed += 1;
        }
        Ok(())
    }

    fn unmap_exact_mapping_pages_transactionally(
        &mut self,
        mapping_index: usize,
    ) -> Result<(), SysError> {
        let mapping_addr = self.mappings[mapping_index].addr;
        let page_count = self.mappings[mapping_index].pages.len();
        let mut removed = 0usize;
        for page_index in 0..page_count {
            let address = mapping_addr + page_index * PAGE_SIZE;
            if let Err(error) = self.unmap_page(address) {
                for rollback_index in (0..removed).rev() {
                    let rollback_address = mapping_addr + rollback_index * PAGE_SIZE;
                    let backing = self.mappings[mapping_index].pages[rollback_index];
                    let prot = linux_page_protection_for_backing(
                        backing,
                        Self::mapping_page_prot(
                            &self.mappings[mapping_index].source,
                            self.mappings[mapping_index].prot,
                            rollback_index,
                        ),
                    );
                    let _ = self.map_page(rollback_address, backing.pfn(), prot);
                }
                return Err(error);
            }
            removed += 1;
        }
        Ok(())
    }

    fn protect_pages_transactionally(
        &mut self,
        changes: &[LinuxPageProtectionChange],
    ) -> Result<(), SysError> {
        let mut changed = 0usize;
        for change in changes {
            if let Err(error) = self.protect_page(change.address, change.new_prot) {
                let _ = self.protect_page(change.address, change.old_prot);
                for rollback in changes[..changed].iter().rev() {
                    let _ = self.protect_page(rollback.address, rollback.old_prot);
                }
                return Err(error);
            }
            changed += 1;
        }
        Ok(())
    }

    fn protection_changes(
        pages: &[LinuxMappedPage],
        mappings: &[LinuxProcessMapping],
    ) -> Result<Vec<LinuxPageProtectionChange>, SysError> {
        let mut changes = Vec::new();
        changes
            .try_reserve_exact(pages.len())
            .map_err(|_| SysError::ENOMEM)?;
        for page in pages {
            let mapping = mappings
                .iter()
                .find(|mapping| {
                    page.address >= mapping.addr
                        && mapping
                            .addr
                            .checked_add(mapping.len)
                            .is_some_and(|end| page.address < end)
                })
                .ok_or(SysError::EINVAL)?;
            let page_index = (page.address - mapping.addr) / PAGE_SIZE;
            changes.push(LinuxPageProtectionChange {
                address: page.address,
                old_prot: page.prot,
                new_prot: linux_page_protection_for_backing(
                    page.backing,
                    Self::mapping_page_prot(&mapping.source, mapping.prot, page_index),
                ),
            });
        }
        Ok(changes)
    }

    fn map(
        &mut self,
        requested: Option<usize>,
        len: usize,
        prot: usize,
        flags: usize,
        source: LinuxMappingSource,
        replace: bool,
        contents: &[u8],
    ) -> Result<(usize, Vec<(u32, usize)>), SysError> {
        if len == 0 || len % PAGE_SIZE != 0 || contents.len() > len {
            return Err(SysError::EINVAL);
        }
        let address = if replace {
            let address = requested.ok_or(SysError::EINVAL)?;
            if !linux_user_page_range_valid(address, len)
                || ranges_overlap(
                    address,
                    len,
                    self.brk.start,
                    self.brk.limit - self.brk.start,
                )
            {
                return Err(SysError::EINVAL);
            }
            address
        } else {
            self.find_free_region(requested, len)
                .ok_or(SysError::ENOMEM)?
        };
        crate::kobj_debug!(
            "fork",
            "map selected addr={:#x} len={:#x} prot={:#x} flags={:#x} requested={:?} replace={}",
            address,
            len,
            prot,
            flags,
            requested,
            replace
        );
        let next_addr = if (LINUX_MMAP_BASE..LINUX_BRK_BASE).contains(&address) {
            Some(address.checked_add(len).ok_or(SysError::ENOMEM)?)
        } else {
            None
        };
        if replace {
            let pages = if flags & LINUX_MAP_SHARED != 0 {
                self.allocate_shared_mmap_pages(len, contents, &source)?
            } else {
                self.allocate_unmapped_pages(len, contents)?
            };
            let detached = match self
                .replace_mapping_transactionally(address, len, prot, flags, source, pages)
            {
                Ok(detached) => detached,
                Err((error, pages)) => {
                    Self::free_backings(&pages);
                    return Err(error);
                }
            };
            if let Some(next_addr) = next_addr {
                self.next_addr = next_addr;
            }
            return Ok((address, detached));
        }

        if self.mappings.len() >= LINUX_MAX_PROCESS_MAPPINGS {
            return Err(SysError::ENOMEM);
        }
        self.mappings.try_reserve(1).map_err(|_| SysError::ENOMEM)?;
        let index = self
            .mappings
            .partition_point(|candidate| candidate.addr <= address);
        let pages = if flags & LINUX_MAP_SHARED != 0 {
            self.allocate_shared_mmap_pages(len, contents, &source)?
        } else {
            self.allocate_unmapped_pages(len, contents)?
        };
        let mapping_cost = crate::kernel_lowlevel::kernel_budget::mmap_metadata_cost(pages.len())
            .ok_or(SysError::ENOMEM)?;
        if mapping_cost != 0
            && !crate::kernel_lowlevel::kernel_budget::try_account_process(self.pid, mapping_cost)
        {
            Self::free_backings(&pages);
            return Err(SysError::ENOMEM);
        }
        let mapping = LinuxProcessMapping {
            addr: address,
            len,
            prot,
            flags,
            pages,
            source,
        };
        if let Err(error) =
            self.map_mapping_pages(address, &mapping.pages, &mapping.source, mapping.prot, 0)
        {
            if mapping_cost != 0 {
                crate::kernel_lowlevel::kernel_budget::forget_process(self.pid, mapping_cost);
            }
            Self::free_backings(&mapping.pages);
            return Err(error);
        }
        self.mapping_accounted = self.mapping_accounted.saturating_add(mapping_cost);
        self.mappings.insert(index, mapping);
        if flags & LINUX_MAP_SHARED != 0 && (0x1222_0000..0x1222_2000).contains(&address) {
            let mapping = &self.mappings[index];
            crate::kobj_debug!(
                "fork",
                "shared map addr={:#x} len={:#x} pfn={} source_shared={}",
                address,
                len,
                mapping
                    .pages
                    .first()
                    .copied()
                    .map(LinuxPageBacking::pfn)
                    .unwrap_or(0),
                matches!(mapping.source, LinuxMappingSource::SharedMemory { .. })
            );
        }
        self.bump_generation();
        if let Some(next_addr) = next_addr {
            self.next_addr = next_addr;
        }
        Ok((address, Vec::new()))
    }

    fn replace_mapping_transactionally(
        &mut self,
        address: usize,
        len: usize,
        prot: usize,
        flags: usize,
        source: LinuxMappingSource,
        pages: Vec<LinuxPageBacking>,
    ) -> Result<Vec<(u32, usize)>, (SysError, Vec<LinuxPageBacking>)> {
        let old_pages = match self.try_mapped_pages_overlapping(address, len) {
            Ok(pages) => pages,
            Err(error) => return Err((error, pages)),
        };
        let mut plan = match LinuxMappingMetadataPlan::try_clone_mapping_metadata(self) {
            Ok(plan) => plan,
            Err(error) => return Err((error, pages)),
        };
        if let Err(error) = plan.try_transform_range(address, len, None) {
            return Err((error, pages));
        }
        if let Err(error) = plan.try_reserve_mapping_slot() {
            return Err((error, pages));
        }
        if let Err(error) = plan.try_prepare_attachment_reconciliation() {
            return Err((error, pages));
        }
        plan.insert_mapping(LinuxProcessMapping {
            addr: address,
            len,
            prot,
            flags,
            pages,
            source,
        });
        plan.reconcile_shared_attachments();
        let mapping = plan
            .mappings
            .iter()
            .find(|mapping| mapping.addr == address && mapping.len == len)
            .expect("replacement mapping was inserted");

        if let Err(error) = self.unmap_pages_transactionally(&old_pages) {
            let replacement = plan
                .take_mapping(address, len)
                .expect("failed replacement remains staged");
            return Err((error, replacement.pages));
        }
        if let Err(error) =
            self.map_mapping_pages(address, &mapping.pages, &mapping.source, mapping.prot, 0)
        {
            self.restore_mapped_pages(&old_pages);
            let replacement = plan
                .take_mapping(address, len)
                .expect("failed replacement remains staged");
            return Err((error, replacement.pages));
        }

        let (removed, detached) = self.commit_mapping_metadata(plan);
        Self::free_backings(&removed);
        Ok(detached)
    }

    fn protect(&mut self, address: usize, len: usize, prot: usize) -> Result<(), SysError> {
        if !self.range_is_mapped(address, len) {
            return Err(SysError::EINVAL);
        }
        if address <= 0x1203_00a0 && 0x1203_00a0 < address.saturating_add(len) {
            crate::kobj_debug!(
                "fork",
                "protect range addr={:#x} len={:#x} prot={:#x}",
                address,
                len,
                prot
            );
        }
        let mut plan = LinuxMappingMetadataPlan::try_clone_mapping_metadata(self)?;
        plan.try_transform_range(address, len, Some(prot))?;
        let pages = self.try_mapped_pages_overlapping(address, len)?;
        let changes = Self::protection_changes(&pages, &plan.mappings)?;
        self.protect_pages_transactionally(&changes)?;
        let _ = self.commit_mapping_metadata(plan);
        if let Some(mapping) = self.mappings.iter().find(|mapping| {
            mapping.addr <= 0x1203_00a0 && 0x1203_00a0 < mapping.addr.saturating_add(mapping.len)
        }) {
            crate::kobj_debug!(
                "fork",
                "protect result addr={:#x} len={:#x} prot={:#x}",
                mapping.addr,
                mapping.len,
                mapping.prot
            );
        }
        Ok(())
    }

    fn unmap(&mut self, address: usize, len: usize) -> Result<Vec<(u32, usize)>, SysError> {
        address.checked_add(len).ok_or(SysError::EINVAL)?;
        let exact_mapping_index = self.mappings.iter().position(|mapping| {
            mapping.addr == address
                && mapping.len == len
                && !matches!(mapping.source, LinuxMappingSource::SharedMemory { .. })
        });
        if let Some(index) = exact_mapping_index {
            self.unmap_exact_mapping_pages_transactionally(index)?;
            let mapping = self.mappings.remove(index);
            self.next_addr = core::cmp::min(self.next_addr, address);
            self.release_mapping_charge(mapping.pages.len());
            Self::free_backings(&mapping.pages);
            self.bump_generation();
            return Ok(Vec::new());
        }
        let pages = self.try_mapped_pages_overlapping(address, len)?;
        if pages.is_empty() {
            return Err(SysError::EINVAL);
        }
        let mut plan = LinuxMappingMetadataPlan::try_clone_mapping_metadata(self)?;
        plan.try_transform_range(address, len, None)?;
        plan.try_prepare_attachment_reconciliation()?;
        plan.reconcile_shared_attachments();
        self.unmap_pages_transactionally(&pages)?;
        let (removed, detached) = self.commit_mapping_metadata(plan);
        self.release_mapping_charge(removed.len());
        Self::free_backings(&removed);
        Ok(detached)
    }

    fn release_mapping_charge(&mut self, pages: usize) {
        let Some(cost) = crate::kernel_lowlevel::kernel_budget::mmap_metadata_cost(pages) else {
            return;
        };
        let cost = cost.min(self.mapping_accounted);
        self.mapping_accounted -= cost;
        crate::kernel_lowlevel::kernel_budget::forget_process(self.pid, cost);
    }

    fn update_brk(&mut self, new_brk: usize) -> Result<usize, SysError> {
        if new_brk == 0 {
            return Ok(self.brk.current);
        }
        if new_brk < self.brk.start || new_brk > self.brk.limit {
            return Ok(self.brk.current);
        }
        let old_brk = self.brk.current;
        let old_pages = page_count(old_brk - self.brk.start);
        let new_pages = page_count(new_brk - self.brk.start);
        if new_pages > old_pages {
            let start = self.brk.start + old_pages * PAGE_SIZE;
            let len = (new_pages - old_pages) * PAGE_SIZE;
            let planned_page_count = self
                .brk
                .pages
                .len()
                .checked_add(new_pages - old_pages)
                .ok_or(SysError::ENOMEM)?;
            let mut planned_pages = Vec::new();
            planned_pages
                .try_reserve_exact(planned_page_count)
                .map_err(|_| SysError::ENOMEM)?;
            planned_pages.extend_from_slice(&self.brk.pages);
            let pages = self.allocate_unmapped_pages(len, &[])?;
            let mapped = match Self::try_mapped_pages_from_backings(
                start,
                &pages,
                LINUX_PROT_READ | LINUX_PROT_WRITE,
            ) {
                Ok(mapped) => mapped,
                Err(error) => {
                    Self::free_backings(&pages);
                    return Err(error);
                }
            };
            planned_pages.extend_from_slice(&pages);
            if let Err(error) =
                self.map_unmapped_pages(start, &pages, LINUX_PROT_READ | LINUX_PROT_WRITE)
            {
                Self::free_backings(&pages);
                return Err(error);
            }
            if let Err(error) = self.zero_user_range(old_brk, new_brk - old_brk) {
                let _ = self.unmap_pages_transactionally(&mapped);
                Self::free_backings(&pages);
                return Err(error);
            }
            self.brk.pages = planned_pages;
            self.bump_generation();
        } else if new_pages < old_pages {
            let mut planned_pages = Vec::new();
            planned_pages
                .try_reserve_exact(new_pages)
                .map_err(|_| SysError::ENOMEM)?;
            planned_pages.extend_from_slice(&self.brk.pages[..new_pages]);
            let mut backings = Vec::new();
            backings
                .try_reserve_exact(old_pages - new_pages)
                .map_err(|_| SysError::ENOMEM)?;
            backings.extend_from_slice(&self.brk.pages[new_pages..old_pages]);
            let removed = Self::try_mapped_pages_from_backings(
                self.brk.start + new_pages * PAGE_SIZE,
                &backings,
                LINUX_PROT_READ | LINUX_PROT_WRITE,
            )?;
            self.unmap_pages_transactionally(&removed)?;
            self.brk.pages = planned_pages;
            Self::free_backings(&backings);
            self.bump_generation();
        } else if new_brk > old_brk {
            self.zero_user_range(old_brk, new_brk - old_brk)?;
        }
        self.brk.current = new_brk;
        Ok(self.brk.current)
    }

    fn zero_user_range(&self, address: usize, len: usize) -> Result<(), SysError> {
        let zeros = [0u8; 256];
        let mut offset = 0usize;
        while offset < len {
            let chunk = core::cmp::min(zeros.len(), len - offset);
            self.copy_to_mapped_pages(address + offset, &zeros[..chunk])?;
            offset += chunk;
        }
        Ok(())
    }

    fn rollback_remap_destination(
        &mut self,
        mapped: &[LinuxMappedPage],
        replaced: &[LinuxMappedPage],
    ) {
        let _ = self.unmap_pages_transactionally(mapped);
        self.restore_mapped_pages(replaced);
    }

    fn remap(
        &mut self,
        old_address: usize,
        old_len: usize,
        new_len: usize,
        may_move: bool,
        fixed: Option<usize>,
        dont_unmap: bool,
    ) -> Result<(usize, Vec<(u32, usize)>), SysError> {
        let index = self
            .mappings
            .iter()
            .position(|mapping| mapping.addr == old_address && mapping.len == old_len)
            .ok_or(SysError::EINVAL)?;
        let requires_move =
            linux_mremap_requires_move(old_address, old_len, new_len, fixed, dont_unmap);
        if linux_mmap_backing_is_shared(self.mappings[index].flags)
            && !linux_shared_mremap_supported(requires_move)
        {
            return Err(SysError::EINVAL);
        }
        if !requires_move {
            return Ok((old_address, Vec::new()));
        }
        if dont_unmap && old_len != new_len {
            return Err(SysError::EINVAL);
        }
        if fixed.is_none() && !dont_unmap && new_len < old_len {
            let detached = self.unmap(old_address + new_len, old_len - new_len)?;
            return Ok((old_address, detached));
        }
        let grow_start = old_address + old_len;
        let extra_len = new_len.saturating_sub(old_len);
        if fixed.is_none()
            && !dont_unmap
            && new_len > old_len
            && self.range_available(grow_start, extra_len)
        {
            let prot = self.mappings[index].prot;
            let source = self.mappings[index].source.try_clone_for_fork()?;
            let first_page_index = self.mappings[index].pages.len();
            let planned_page_count = self.mappings[index]
                .pages
                .len()
                .checked_add(extra_len / PAGE_SIZE)
                .ok_or(SysError::ENOMEM)?;
            let mut planned_pages = Vec::new();
            planned_pages
                .try_reserve_exact(planned_page_count)
                .map_err(|_| SysError::ENOMEM)?;
            planned_pages.extend_from_slice(&self.mappings[index].pages);
            let pages = self.allocate_unmapped_pages(extra_len, &[])?;
            planned_pages.extend_from_slice(&pages);
            if let Err(error) =
                self.map_mapping_pages(grow_start, &pages, &source, prot, first_page_index)
            {
                Self::free_backings(&pages);
                return Err(error);
            }
            self.mappings[index].len = new_len;
            self.mappings[index].pages = planned_pages;
            return Ok((old_address, Vec::new()));
        }
        if !may_move {
            return Err(SysError::ENOMEM);
        }
        let prot = self.mappings[index].prot;
        let flags = self.mappings[index].flags;
        let source = self.mappings[index].source.try_clone_for_fork()?;
        let new_address = if let Some(address) = fixed {
            if !linux_user_page_range_valid(address, new_len)
                || ranges_overlap(address, new_len, old_address, old_len)
                || ranges_overlap(
                    address,
                    new_len,
                    self.brk.start,
                    self.brk.limit - self.brk.start,
                )
            {
                return Err(SysError::EINVAL);
            }
            address
        } else {
            self.find_free_region(None, new_len)
                .ok_or(SysError::ENOMEM)?
        };
        let next_addr = if (LINUX_MMAP_BASE..LINUX_BRK_BASE).contains(&new_address) {
            Some(new_address.checked_add(new_len).ok_or(SysError::ENOMEM)?)
        } else {
            None
        };
        let replaced = self.try_mapped_pages_overlapping(new_address, new_len)?;
        let source_pages = if dont_unmap {
            Vec::new()
        } else {
            self.try_mapped_pages_overlapping(old_address, old_len)?
        };
        let mut plan = LinuxMappingMetadataPlan::try_clone_mapping_metadata(self)?;
        plan.try_transform_range(new_address, new_len, None)?;
        if !dont_unmap {
            plan.try_transform_range(old_address, old_len, None)?;
        }
        plan.try_reserve_mapping_slot()?;
        plan.try_prepare_attachment_reconciliation()?;

        let copy_len = core::cmp::min(old_len, new_len);
        let mut contents = Vec::new();
        contents
            .try_reserve_exact(copy_len)
            .map_err(|_| SysError::ENOMEM)?;
        contents.resize(copy_len, 0);
        Self::copy_mapping_backings(&self.mappings[index].pages, &mut contents)?;
        let pages = self.allocate_unmapped_pages(new_len, &contents)?;
        let mapped = match Self::try_mapped_pages_for_mapping(new_address, &pages, &source, prot, 0)
        {
            Ok(mapped) => mapped,
            Err(error) => {
                Self::free_backings(&pages);
                return Err(error);
            }
        };
        plan.insert_mapping(LinuxProcessMapping {
            addr: new_address,
            len: new_len,
            prot,
            flags,
            pages,
            source,
        });
        plan.reconcile_shared_attachments();
        let mapping = plan
            .mappings
            .iter()
            .find(|mapping| mapping.addr == new_address && mapping.len == new_len)
            .expect("remap destination was inserted");
        if let Err(error) = self.unmap_pages_transactionally(&replaced) {
            let replacement = plan
                .take_mapping(new_address, new_len)
                .expect("failed remap destination remains staged");
            Self::free_backings(&replacement.pages);
            return Err(error);
        }
        if let Err(error) = self.map_mapping_pages(
            new_address,
            &mapping.pages,
            &mapping.source,
            mapping.prot,
            0,
        ) {
            self.restore_mapped_pages(&replaced);
            let replacement = plan
                .take_mapping(new_address, new_len)
                .expect("failed remap destination remains staged");
            Self::free_backings(&replacement.pages);
            return Err(error);
        }
        if !dont_unmap {
            if let Err(error) = self.unmap_pages_transactionally(&source_pages) {
                self.rollback_remap_destination(&mapped, &replaced);
                let replacement = plan
                    .take_mapping(new_address, new_len)
                    .expect("failed remap destination remains staged");
                Self::free_backings(&replacement.pages);
                return Err(error);
            }
        }

        let (removed, detached) = self.commit_mapping_metadata(plan);
        Self::free_backings(&removed);
        if let Some(next_addr) = next_addr {
            self.next_addr = next_addr;
        }
        Ok((new_address, detached))
    }

    fn stats(&self) -> LinuxMemoryStats {
        LinuxMemoryStats {
            mapping_count: self.mappings.len(),
            mapped_bytes: self.mappings.iter().map(|mapping| mapping.len).sum(),
            committed_pages: self
                .mappings
                .iter()
                .map(|mapping| mapping.pages.len())
                .sum(),
            brk_start: self.brk.start,
            brk_current: self.brk.current,
            brk_limit: self.brk.limit,
            brk_committed_pages: self.brk.pages.len(),
        }
    }

    fn release_all_pages(&mut self) {
        let mappings = core::mem::take(&mut self.mappings);
        let mut shared_backings = Vec::new();
        let shared_capacity = mappings
            .iter()
            .flat_map(|mapping| mapping.pages.iter())
            .chain(self.brk.pages.iter())
            .filter(|backing| matches!(backing, LinuxPageBacking::Shared { .. }))
            .count();
        let batch_shared_release = shared_backings.try_reserve_exact(shared_capacity).is_ok();
        for mapping in mappings {
            for backing in mapping.pages {
                match backing {
                    LinuxPageBacking::Private { pfn } => PageFrameAllocator::free(pfn),
                    shared @ LinuxPageBacking::Shared { .. } if batch_shared_release => {
                        shared_backings.push(shared)
                    }
                    LinuxPageBacking::Shared {
                        object_id,
                        page_index,
                        ..
                    } => {
                        if let Some(pfn) = release_shared_page(object_id, page_index) {
                            PageFrameAllocator::free(pfn);
                        }
                    }
                }
            }
        }
        let brk_pages = core::mem::take(&mut self.brk.pages);
        for backing in brk_pages {
            match backing {
                LinuxPageBacking::Private { pfn } => PageFrameAllocator::free(pfn),
                shared @ LinuxPageBacking::Shared { .. } if batch_shared_release => {
                    shared_backings.push(shared)
                }
                LinuxPageBacking::Shared {
                    object_id,
                    page_index,
                    ..
                } => {
                    if let Some(pfn) = release_shared_page(object_id, page_index) {
                        PageFrameAllocator::free(pfn);
                    }
                }
            }
        }
        if batch_shared_release {
            release_shared_backings(&shared_backings);
        }
    }
}

impl Drop for LinuxProcessMemory {
    fn drop(&mut self) {
        let accounted = self
            .address_space_accounted
            .saturating_add(self.mapping_accounted);
        self.address_space_accounted = 0;
        self.mapping_accounted = 0;
        crate::kernel_lowlevel::kernel_budget::forget_process(self.pid, accounted);
        self.release_all_pages();
        for attachment in self.shared_attachments.drain(..).rev() {
            let _ = super::release_shared_memory_attachment_reference(attachment.object_id);
        }
    }
}

fn page_count(len: usize) -> usize {
    len.saturating_add(PAGE_SIZE - 1) / PAGE_SIZE
}

fn ranges_overlap(first: usize, first_len: usize, second: usize, second_len: usize) -> bool {
    match (first.checked_add(first_len), second.checked_add(second_len)) {
        (Some(first_end), Some(second_end)) => first < second_end && second < first_end,
        _ => false,
    }
}

#[cfg(target_arch = "aarch64")]
fn map_address_error(error: crate::kernel_lowlevel::mmu::AddressSpaceError) -> SysError {
    use crate::kernel_lowlevel::mmu::AddressSpaceError;
    match error {
        AddressSpaceError::OutOfMemory => SysError::ENOMEM,
        AddressSpaceError::PermissionDenied => SysError::EFAULT,
        AddressSpaceError::InvalidAddress
        | AddressSpaceError::InvalidPermissions
        | AddressSpaceError::AlreadyMapped
        | AddressSpaceError::NotMapped => SysError::EINVAL,
    }
}

#[cfg(target_arch = "aarch64")]
fn map_copy_address_error(error: crate::kernel_lowlevel::mmu::AddressSpaceError) -> SysError {
    use crate::kernel_lowlevel::mmu::AddressSpaceError;
    let error = match error {
        AddressSpaceError::OutOfMemory => LinuxAddressSpaceErrorKind::OutOfMemory,
        AddressSpaceError::InvalidAddress => LinuxAddressSpaceErrorKind::InvalidAddress,
        AddressSpaceError::InvalidPermissions => LinuxAddressSpaceErrorKind::InvalidPermissions,
        AddressSpaceError::AlreadyMapped => LinuxAddressSpaceErrorKind::AlreadyMapped,
        AddressSpaceError::NotMapped => LinuxAddressSpaceErrorKind::NotMapped,
        AddressSpaceError::PermissionDenied => LinuxAddressSpaceErrorKind::PermissionDenied,
    };
    match linux_copy_address_error_class(error) {
        LinuxCopyAddressErrorClass::Fault => SysError::EFAULT,
        LinuxCopyAddressErrorClass::OutOfMemory => SysError::ENOMEM,
    }
}
