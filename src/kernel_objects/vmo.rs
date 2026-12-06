//! Virtual Memory Object (VMO) Implementation
//!
//! VMOs are the basic building blocks for memory management in Zircon.

#![allow(dead_code)]

use super::{object_logic, types::*};
use crate::kernel_lowlevel::kernel_budget::KERNEL_BUDGET_PROCESS_LIMIT_BYTES;
use crate::kernel_lowlevel::memory::{PageFrameAllocator, PAGE_SIZE};
use alloc::vec::Vec;
use core::sync::atomic::AtomicU32;

include!("vmo_logic_shared.rs");

/// Hard cap on one VMO's committed byte size. Matches the per-process kernel
/// budget so a 64-bit guest size cannot exhaust the shared heap.
pub const ZX_VMO_MAX_SIZE: usize = KERNEL_BUDGET_PROCESS_LIMIT_BYTES;

/// Virtual Memory Object
pub struct Vmo {
    /// VMO handle
    pub handle: HandleValue,
    /// VMO type
    pub vmo_type: VmoType,
    /// Size in bytes
    pub size: usize,
    /// Number of pages
    pub page_count: usize,
    /// Physical page frame numbers for each page. `None` means decommitted.
    pub pfns: Option<Vec<Option<u64>>>,
    /// Software copy of the VMO contents used by read/write tests.
    pub data: Vec<u8>,
    /// Cache policy
    pub cache_policy: CachePolicy,
    /// Reference count
    pub ref_count: AtomicU32,
    /// Whether VMO is resizable
    pub resizable: bool,
}

impl Vmo {
    fn checked_byte_size(page_count: usize) -> Option<usize> {
        page_count.checked_mul(PAGE_SIZE).filter(|size| *size <= ZX_VMO_MAX_SIZE)
    }

    fn try_zeroed_bytes(size: usize) -> Option<Vec<u8>> {
        if size > ZX_VMO_MAX_SIZE {
            return None;
        }
        let mut data = Vec::new();
        data.try_reserve(size).ok()?;
        data.resize(size, 0);
        Some(data)
    }

    fn alloc_paged_pfns(page_count: usize) -> Option<Vec<Option<u64>>> {
        let mut pfns = Vec::new();
        pfns.try_reserve(page_count).ok()?;

        for _ in 0..page_count {
            if let Some(pfn) = PageFrameAllocator::alloc() {
                pfns.push(Some(pfn));
            } else {
                for pfn in pfns.into_iter().flatten() {
                    PageFrameAllocator::free(pfn);
                }
                return None;
            }
        }

        Some(pfns)
    }

    fn physical_range_allowed(paddr: u64, size: usize) -> bool {
        let Some(last) = (size as u64)
            .checked_sub(1)
            .and_then(|offset| paddr.checked_add(offset))
        else {
            return false;
        };
        if let Some(ram) = crate::kernel_lowlevel::drivers::memory_reg() {
            let ram_start = ram.base as u64;
            let ram_end = ram_start.saturating_add(ram.size as u64);
            if paddr < ram_end && ram_start <= last {
                return false;
            }
        }
        let window = |base: usize, len: usize| {
            if base == 0 || len == 0 {
                return false;
            }
            let start = base as u64;
            let end = start.saturating_add(len as u64);
            paddr >= start && last < end
        };
        if window(
            crate::kernel_lowlevel::drivers::uart_base(),
            crate::kernel_lowlevel::drivers::uart_size(),
        ) {
            return true;
        }
        #[cfg(target_arch = "aarch64")]
        {
            if window(
                crate::kernel_lowlevel::drivers::gicd_base(),
                crate::kernel_lowlevel::drivers::gicd_size(),
            ) || window(
                crate::kernel_lowlevel::drivers::gicr_base(),
                crate::kernel_lowlevel::drivers::gicr_size(),
            ) {
                return true;
            }
        }
        for index in 0..32 {
            if let Some(reg) = crate::kernel_lowlevel::drivers::virtio_mmio_reg(index) {
                if window(reg.base, reg.size) {
                    return true;
                }
            }
        }
        false
    }

    fn alloc_physical_pfns(paddr: u64, page_count: usize) -> Option<Vec<Option<u64>>> {
        let size = Self::checked_byte_size(page_count)?;
        if !Self::physical_range_allowed(paddr, size) {
            return None;
        }
        let mut pfns = Vec::new();
        pfns.try_reserve(page_count).ok()?;
        for i in 0..page_count {
            pfns.push(Some((paddr >> 12) + i as u64));
        }
        Some(pfns)
    }

    fn checked_end(&self, offset: usize, len: usize) -> ZxResult<usize> {
        object_logic::checked_end(offset, len)
            .filter(|end| *end <= self.size)
            .ok_or(ZxError::ErrOutOfRange)
    }

    fn ensure_range_committed(&mut self, offset: usize, len: usize) -> ZxResult {
        if len == 0 {
            return Ok(());
        }

        let end = self.checked_end(offset, len)?;
        let start_page = offset / PAGE_SIZE;
        let end_page = pages(end);

        if let Some(ref mut pfns) = self.pfns {
            for page in start_page..end_page {
                if page >= pfns.len() {
                    return Err(ZxError::ErrOutOfRange);
                }

                if pfns[page].is_none() {
                    pfns[page] = Some(PageFrameAllocator::alloc().ok_or(ZxError::ErrNoMemory)?);
                }
            }
        }

        Ok(())
    }

    /// Create a new paged VMO
    pub fn new_paged(page_count: usize) -> Option<Self> {
        let size = Self::checked_byte_size(page_count)?;
        let pfns = Self::alloc_paged_pfns(page_count)?;
        let data = match Self::try_zeroed_bytes(size) {
            Some(data) => data,
            None => {
                for pfn in pfns.into_iter().flatten() {
                    PageFrameAllocator::free(pfn);
                }
                return None;
            }
        };

        Some(Self {
            handle: HandleValue(INVALID_HANDLE),
            vmo_type: VmoType::Paged,
            size,
            page_count,
            pfns: Some(pfns),
            data,
            cache_policy: CachePolicy::Cached,
            ref_count: AtomicU32::new(1),
            resizable: false,
        })
    }

    /// Create a sparse paged VMO whose pages are committed on demand.
    pub fn new_sparse(size: usize) -> Option<Self> {
        let page_count = pages(size);
        let rounded_size = Self::checked_byte_size(page_count)?;
        let mut pfns = Vec::new();
        pfns.try_reserve(page_count).ok()?;
        pfns.resize(page_count, None);
        Some(Self {
            handle: HandleValue(INVALID_HANDLE),
            vmo_type: VmoType::Paged,
            size: rounded_size,
            page_count,
            pfns: Some(pfns),
            data: Vec::new(),
            cache_policy: CachePolicy::Cached,
            ref_count: AtomicU32::new(1),
            resizable: false,
        })
    }

    /// Create a resizable VMO
    pub fn new_paged_with_resizable(resizable: bool, page_count: usize) -> Option<Self> {
        let mut vmo = Self::new_paged(page_count)?;
        vmo.resizable = resizable;
        if resizable {
            vmo.vmo_type = VmoType::Resizable;
        }
        Some(vmo)
    }

    /// Create a physical VMO (backed by specific physical memory).
    /// Contents live in the named MMIO/device pages. The zeroed heap buffer is
    /// only a bounded shadow for read/write paths that never reach the device
    /// (SMROS-SEC A2). It is capped by ZX_VMO_MAX_SIZE and allocated fallibly.
    pub fn new_physical(paddr: u64, size: usize) -> Option<Self> {
        let page_count = pages(size);
        let rounded_size = Self::checked_byte_size(page_count)?;
        let pfns = Self::alloc_physical_pfns(paddr, page_count)?;
        let data = match Self::try_zeroed_bytes(rounded_size) {
            Some(data) => data,
            None => return None,
        };
        Some(Self {
            handle: HandleValue(INVALID_HANDLE),
            vmo_type: VmoType::Physical,
            size: rounded_size,
            page_count,
            pfns: Some(pfns),
            data,
            cache_policy: CachePolicy::Uncached,
            ref_count: AtomicU32::new(1),
            resizable: false,
        })
    }

    /// Create a contiguous VMO (physically contiguous memory)
    pub fn new_contiguous(size: usize) -> Option<Self> {
        let page_count = pages(size);
        let rounded_size = Self::checked_byte_size(page_count)?;
        let pfns = Self::alloc_paged_pfns(page_count)?;
        let data = match Self::try_zeroed_bytes(rounded_size) {
            Some(data) => data,
            None => {
                for pfn in pfns.into_iter().flatten() {
                    PageFrameAllocator::free(pfn);
                }
                return None;
            }
        };

        Some(Self {
            handle: HandleValue(INVALID_HANDLE),
            vmo_type: VmoType::Contiguous,
            size: rounded_size,
            page_count,
            pfns: Some(pfns),
            data,
            cache_policy: CachePolicy::Cached,
            ref_count: AtomicU32::new(1),
            resizable: false,
        })
    }

    /// Get physical addresses for this VMO
    pub fn get_physical_addresses(&self) -> Option<Vec<u64>> {
        self.pfns.as_ref().map(|pfns| {
            pfns.iter()
                .filter_map(|pfn| pfn.map(|val| val << 12))
                .collect()
        })
    }

    /// Get VMO type
    pub fn get_type(&self) -> VmoType {
        self.vmo_type
    }

    /// Get VMO size
    pub fn len(&self) -> usize {
        self.size
    }

    /// Get the number of committed pages.
    pub fn committed_pages(&self) -> usize {
        self.pfns
            .as_ref()
            .map(|pfns| pfns.iter().filter(|pfn| pfn.is_some()).count())
            .unwrap_or(0)
    }

    /// Check if VMO is empty
    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    /// Check if VMO is resizable
    pub fn is_resizable(&self) -> bool {
        self.resizable
    }

    /// Set VMO size (for resizable VMOs)
    pub fn set_len(&mut self, new_size: usize) -> ZxResult {
        if !self.resizable {
            return Err(ZxError::ErrNotSupported);
        }

        let new_page_count = pages(new_size);
        let rounded_size = Self::checked_byte_size(new_page_count).ok_or(ZxError::ErrOutOfRange)?;

        if new_page_count > self.page_count {
            let additional = new_page_count - self.page_count;
            let extra_bytes = rounded_size.saturating_sub(self.data.len());
            {
                let pfns = &mut self.pfns;
                let data = &mut self.data;
                vmo_reserve_grow(
                    additional,
                    extra_bytes,
                    |n| match pfns {
                        Some(vec) => vec.try_reserve(n).map_err(|_| ZxError::ErrNoMemory),
                        None => Ok(()),
                    },
                    |n| {
                        if n == 0 {
                            Ok(())
                        } else {
                            data.try_reserve(n).map_err(|_| ZxError::ErrNoMemory)
                        }
                    },
                )?;
            }
            if let Some(ref mut pfns) = self.pfns {
                vmo_push_grown_frames(
                    pfns,
                    additional,
                    || PageFrameAllocator::alloc(),
                    |pfn| PageFrameAllocator::free(pfn),
                    ZxError::ErrNoMemory,
                )?;
            }
        } else if new_page_count < self.page_count {
            let remove = self.page_count - new_page_count;
            if let Some(ref mut pfns) = self.pfns {
                for _ in 0..remove {
                    if let Some(Some(pfn)) = pfns.pop() {
                        PageFrameAllocator::free(pfn);
                    }
                }
            }
        }

        self.page_count = new_page_count;
        self.size = rounded_size;
        self.data.resize(rounded_size, 0);
        Ok(())
    }

    /// Read from VMO
    pub fn read(&self, offset: usize, buf: &mut [u8]) -> ZxResult {
        let end = self.checked_end(offset, buf.len())?;
        buf.fill(0);
        if offset < self.data.len() {
            let data_end = core::cmp::min(end, self.data.len());
            let copied = data_end.saturating_sub(offset);
            buf[..copied].copy_from_slice(&self.data[offset..data_end]);
        }

        Ok(())
    }

    /// Write to VMO
    pub fn write(&mut self, offset: usize, buf: &[u8]) -> ZxResult {
        let end = self.checked_end(offset, buf.len())?;
        self.ensure_range_committed(offset, buf.len())?;
        if self.data.len() < end {
            self.data
                .try_reserve(end - self.data.len())
                .map_err(|_| ZxError::ErrNoMemory)?;
            self.data.resize(end, 0);
        }
        self.data[offset..end].copy_from_slice(buf);

        Ok(())
    }

    /// Commit pages for a range
    pub fn commit(&mut self, offset: usize, len: usize) -> ZxResult {
        self.ensure_range_committed(offset, len)?;
        Ok(())
    }

    /// Decommit pages for a range
    pub fn decommit(&mut self, offset: usize, len: usize) -> ZxResult {
        self.checked_end(offset, len)?;
        let start_page = offset / PAGE_SIZE;
        let end_page = offset
            .checked_add(len)
            .ok_or(ZxError::ErrOutOfRange)?
            / PAGE_SIZE;

        if let Some(ref mut pfns) = self.pfns {
            for i in start_page..end_page.min(pfns.len()) {
                if let Some(pfn) = pfns[i].take() {
                    PageFrameAllocator::free(pfn);
                }
            }
        }

        if offset < self.data.len() {
            let end = core::cmp::min(offset + len, self.data.len());
            for byte in &mut self.data[offset..end] {
                *byte = 0;
            }
        }

        Ok(())
    }

    /// Zero a range
    pub fn zero(&mut self, offset: usize, len: usize) -> ZxResult {
        self.checked_end(offset, len)?;

        if offset < self.data.len() {
            let end = core::cmp::min(offset + len, self.data.len());
            for byte in &mut self.data[offset..end] {
                *byte = 0;
            }
        }

        Ok(())
    }

    /// Release all committed page frames held by this VMO.
    pub fn release_pages(&mut self) {
        if let Some(ref mut pfns) = self.pfns {
            for pfn in pfns.iter_mut() {
                if let Some(frame) = pfn.take() {
                    PageFrameAllocator::free(frame);
                }
            }
        }
    }

    /// Create a child VMO
    pub fn create_child(&self, resizable: bool, _offset: usize, size: usize) -> ZxResult<Self> {
        let page_count = pages(size);
        let _ = Self::checked_byte_size(page_count).ok_or(ZxError::ErrOutOfRange)?;
        if let Some(mut child) = Self::new_paged(page_count) {
            child.resizable = resizable;
            if resizable {
                child.vmo_type = VmoType::Resizable;
            }
            Ok(child)
        } else {
            Err(ZxError::ErrNoMemory)
        }
    }

    /// Create a slice of this VMO
    pub fn create_slice(&self, _offset: usize, size: usize) -> ZxResult<Self> {
        let page_count = pages(size);
        let _ = Self::checked_byte_size(page_count).ok_or(ZxError::ErrOutOfRange)?;
        if let Some(mut child) = Self::new_paged(page_count) {
            child.vmo_type = VmoType::Paged;
            Ok(child)
        } else {
            Err(ZxError::ErrNoMemory)
        }
    }

    /// Set cache policy
    pub fn set_cache_policy(&mut self, policy: CachePolicy) -> ZxResult {
        self.cache_policy = policy;
        Ok(())
    }
}
