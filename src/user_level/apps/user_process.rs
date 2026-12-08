#![allow(dead_code)]
#![allow(static_mut_refs)]
//! EL0 Process Management
//!
//! This module manages processes that run at EL0 (user mode).
//! It handles:
//! - Process creation with proper address space setup
//! - Privilege level transitions (EL1 → EL0)
//! - User-mode stack and memory setup
//! - Process context for exception handling

use crate::kernel_lowlevel::memory::{
    process_manager, PageFrameAllocator, ProcessControlBlock, PAGE_SIZE,
};
use crate::kernel_lowlevel::mmu::PageTableManager;
use crate::kernel_lowlevel::thread::{ThreadControlBlock, ThreadId, DEFAULT_STACK_SIZE};
use crate::kernel_objects::right::{self, ProcessRightProfile};
use crate::user_level::{elf::ElfImage, user_logic};

pub const USER_MAX_ELF_SEGMENTS: usize = 4;

#[derive(Clone, Copy, Debug)]
pub struct UserLoadedSegment {
    pub vaddr: u64,
    pub mem_size: u64,
    pub file_size: u64,
    pub file_offset: u64,
    pub flags: u32,
}

/// User process control block - extends PCB with EL0-specific data
#[repr(C)]
pub struct UserProcess {
    /// Base process control block
    pub pcb: ProcessControlBlock,
    /// Page table manager for this process
    pub page_table: Option<PageTableManager>,
    /// User stack virtual address
    pub user_stack_vaddr: usize,
    /// User stack size
    pub user_stack_size: usize,
    /// Entry point (user-mode code)
    pub entry_point: usize,
    /// Process handle (for Zircon compatibility)
    pub proc_handle: u32,
    /// VMAR handle (for Zircon compatibility)
    pub vmar_handle: u32,
    /// Capability profile assigned to this user-space process.
    pub right_profile: ProcessRightProfile,
    /// Primary scheduler thread for this process, when one exists
    pub primary_thread_id: Option<usize>,
    /// Entry parsed from the ELF image backing this process.
    pub loaded_entry_point: Option<u64>,
    /// PT_LOAD segment metadata parsed from the ELF image.
    pub loaded_segments: [Option<UserLoadedSegment>; USER_MAX_ELF_SEGMENTS],
    /// Number of parsed PT_LOAD segments.
    pub loaded_segment_count: usize,
    /// Whether this process is initialized
    pub initialized: bool,
}

impl UserProcess {
    /// Create a new user process
    pub fn new(
        pid: usize,
        parent_pid: usize,
        name: &'static str,
        entry_point: usize,
    ) -> Option<Self> {
        let mut pcb = ProcessControlBlock::new();
        if !pcb.init(pid, parent_pid, name) {
            return None;
        }
        let right_profile = right::process_right_profile_for_name_checked(name).ok()?;
        if !right_profile.rights_valid() {
            return None;
        }

        // Create page table manager for this process
        let page_table = PageTableManager::new()?;

        Some(Self {
            pcb,
            page_table: Some(page_table),
            user_stack_vaddr: 0,
            user_stack_size: 0,
            entry_point,
            proc_handle: 0,
            vmar_handle: 0,
            right_profile,
            primary_thread_id: None,
            loaded_entry_point: None,
            loaded_segments: [None, None, None, None],
            loaded_segment_count: 0,
            initialized: false,
        })
    }

    /// Initialize user process with proper memory layout
    pub fn init_user_process(&mut self) -> bool {
        if self.initialized {
            return false;
        }

        // Setup user-space memory layout
        // Code segment at 0x0000_0000_0000_0000
        // Data segment at 0x0000_0000_0001_0000
        // Heap at 0x0000_0000_0002_0000
        // Stack at 0x0000_0000_FFFF_0000

        let pt = match &mut self.page_table {
            Some(pt) => pt,
            None => return false,
        };

        // Map code segment (read-execute, user-accessible)
        let code_pfn = match PageFrameAllocator::alloc() {
            Some(pfn) => pfn,
            None => return false,
        };
        let code_paddr = match user_logic::pfn_to_paddr(code_pfn, PAGE_SIZE) {
            Some(paddr) => paddr,
            None => return false,
        };
        let code_vaddr = user_logic::USER_CODE_VADDR;
        if !pt.map_user_region(
            code_vaddr, code_paddr, PAGE_SIZE, true,  // readable
            false, // not writable
            true,  // executable
        ) {
            return false;
        }
        if !install_el0_trampoline(code_pfn) {
            return false;
        }
        self.entry_point = code_vaddr;
        self.loaded_entry_point = Some(code_vaddr as u64);

        // Map data segment (read-write, user-accessible)
        let data_pfn = match PageFrameAllocator::alloc() {
            Some(pfn) => pfn,
            None => return false,
        };
        let data_paddr = match user_logic::pfn_to_paddr(data_pfn, PAGE_SIZE) {
            Some(paddr) => paddr,
            None => return false,
        };
        let data_vaddr = user_logic::USER_DATA_VADDR;
        if !pt.map_user_region(
            data_vaddr, data_paddr, PAGE_SIZE, true,  // readable
            true,  // writable
            false, // not executable
        ) {
            return false;
        }

        // Map heap (read-write, user-accessible, multiple pages)
        let heap_vaddr = user_logic::USER_HEAP_VADDR;
        let heap_pages = user_logic::USER_HEAP_PAGES;
        for i in 0..heap_pages {
            let heap_pfn = match PageFrameAllocator::alloc() {
                Some(pfn) => pfn,
                None => return false,
            };
            let page_vaddr = match user_logic::page_offset_vaddr(heap_vaddr, i, PAGE_SIZE) {
                Some(vaddr) => vaddr,
                None => return false,
            };
            let heap_paddr = match user_logic::pfn_to_paddr(heap_pfn, PAGE_SIZE) {
                Some(paddr) => paddr,
                None => return false,
            };
            if !pt.map_user_region(
                page_vaddr, heap_paddr, PAGE_SIZE, true,  // readable
                true,  // writable
                false, // not executable
            ) {
                return false;
            }
        }

        // Map user stack (read-write, user-accessible, grows downward)
        let stack_vaddr = user_logic::USER_STACK_VADDR;
        let stack_pages = user_logic::USER_STACK_PAGES;
        for i in 0..stack_pages {
            let stack_pfn = match PageFrameAllocator::alloc() {
                Some(pfn) => pfn,
                None => return false,
            };
            let page_vaddr = match user_logic::page_offset_vaddr(stack_vaddr, i, PAGE_SIZE) {
                Some(vaddr) => vaddr,
                None => return false,
            };
            let stack_paddr = match user_logic::pfn_to_paddr(stack_pfn, PAGE_SIZE) {
                Some(paddr) => paddr,
                None => return false,
            };
            if !pt.map_user_region(
                page_vaddr,
                stack_paddr,
                PAGE_SIZE,
                true,  // readable
                true,  // writable
                false, // not executable
            ) {
                return false;
            }
        }

        self.user_stack_vaddr =
            match user_logic::page_offset_vaddr(stack_vaddr, stack_pages, PAGE_SIZE) {
                Some(vaddr) => vaddr,
                None => return false,
            };
        self.user_stack_size = match user_logic::page_offset_vaddr(0, stack_pages, PAGE_SIZE) {
            Some(size) => size,
            None => return false,
        };

        // Initialize PCB address space
        self.pcb.address_space.init(self.pcb.pid);

        self.initialized = true;
        true
    }

    /// Create a thread for this user process
    pub fn create_user_thread(&self, thread_id: ThreadId) -> Option<ThreadControlBlock> {
        let mut tcb = ThreadControlBlock::new();

        // Allocate stack for the thread
        let layout = alloc::alloc::Layout::from_size_align(DEFAULT_STACK_SIZE, 16).ok()?;

        let stack = unsafe { alloc::alloc::alloc(layout) };

        if stack.is_null() {
            return None;
        }

        let stack_top = user_logic::stack_top_u64(stack as u64, DEFAULT_STACK_SIZE)?;

        // Initialize thread context for EL0 execution
        tcb.init(
            thread_id,
            // Entry point is the user process entry
            unsafe { core::mem::transmute(self.entry_point as usize) },
            self.pcb.name,
            stack,
            DEFAULT_STACK_SIZE,
            user_logic::USER_THREAD_TIME_SLICE, // time slice
            None,                               // no CPU affinity
        );

        tcb.context
            .set_entry_stack(self.entry_point as u64, stack_top);
        tcb.context.set_user_state(user_logic::el0_thread_state());

        Some(tcb)
    }
}

/// Global user process table
static mut USER_PROCESSES: [Option<UserProcess>; 16] = [
    None, None, None, None, None, None, None, None, None, None, None, None, None, None, None, None,
];

/// Drop every EL0 process created by a kernel test and return its frames.
pub fn reclaim_user_processes() {
    for slot in unsafe { &mut USER_PROCESSES } {
        let Some(mut process) = slot.take() else {
            continue;
        };
        if let Some(page_table) = process.page_table.as_mut() {
            page_table.release_user_frames();
        }
        process.page_table = None;
        for page_index in 0..process.pcb.address_space.valid_page_count {
            let page = process.pcb.address_space.pages[page_index];
            if page.valid {
                PageFrameAllocator::free(page.pfn);
            }
        }
        let pid = process.pcb.pid;
        if pid > 1 {
            let _ = process_manager().terminate_process(pid);
        }
    }
}

/// Create a new user process
pub fn create_user_process(name: &'static str, entry_point: extern "C" fn() -> !) -> Option<usize> {
    let pm = process_manager();

    // Create PCB first
    let pid = pm.create_process(name)?;

    // Find empty slot in user process table
    unsafe {
        for i in 0..USER_PROCESSES.len() {
            if USER_PROCESSES[i].is_none() {
                let mut user_proc = UserProcess::new(
                    pid,
                    user_logic::USER_INIT_PARENT_PID, // parent is init
                    name,
                    entry_point as usize,
                )?;

                if user_proc.init_user_process() {
                    USER_PROCESSES[i] = Some(user_proc);
                    return Some(pid);
                }
            }
        }
    }

    None
}

/// Get user process by PID
pub fn get_user_process(pid: usize) -> Option<&'static UserProcess> {
    unsafe {
        for proc in USER_PROCESSES.iter() {
            if let Some(p) = proc {
                if p.pcb.pid == pid {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Get mutable user process by PID
pub fn get_user_process_mut(pid: usize) -> Option<&'static mut UserProcess> {
    unsafe {
        for proc in USER_PROCESSES.iter_mut() {
            if let Some(p) = proc {
                if p.pcb.pid == pid {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// Return the initialized EL0 stack top for a user process.
pub fn user_stack_top(pid: usize) -> Option<u64> {
    let process = get_user_process(pid)?;
    if !process.initialized || process.user_stack_vaddr == 0 {
        return None;
    }
    Some(process.user_stack_vaddr as u64)
}

/// Physical TTBR0/SATP root for a user process. ARM64 must keep a live
/// translation table across EL0; installing 0 unmaps the kernel.
pub fn user_root_paddr(pid: usize) -> Option<u64> {
    let process = get_user_process(pid)?;
    if !process.initialized {
        return None;
    }
    process
        .page_table
        .as_ref()
        .map(PageTableManager::root_paddr)
}

/// Bind a scheduler thread to a user process record.
pub fn bind_primary_thread(pid: usize, thread_id: ThreadId) -> bool {
    let Some(process) = get_user_process_mut(pid) else {
        return false;
    };
    process.primary_thread_id = Some(thread_id.as_usize());
    let _ = crate::kernel_objects::scheduler::scheduler().bind_thread_process(thread_id, pid);
    if let Some(pcb) = process_manager().get_process_by_pid_mut(pid) {
        pcb.thread_count = pcb.thread_count.saturating_add(1);
    }
    true
}

pub fn set_loaded_elf(pid: usize, image: &ElfImage) -> bool {
    if image.segments.is_empty() || image.segments.len() > USER_MAX_ELF_SEGMENTS {
        return false;
    }
    let Some(process) = get_user_process_mut(pid) else {
        return false;
    };

    let entry = canonical_user_entry(image.entry);
    process.entry_point = entry as usize;
    process.loaded_entry_point = Some(entry);
    process.loaded_segments = [None, None, None, None];
    process.loaded_segment_count = image.segments.len();

    for (index, segment) in image.segments.iter().enumerate() {
        if index >= USER_MAX_ELF_SEGMENTS {
            return false;
        }
        process.loaded_segments[index] = Some(UserLoadedSegment {
            vaddr: segment.vaddr,
            mem_size: segment.mem_size,
            file_size: segment.file_size,
            file_offset: segment.file_offset,
            flags: segment.flags,
        });
    }

    true
}

pub fn loaded_entry_point(pid: usize) -> Option<u64> {
    get_user_process(pid)?.loaded_entry_point
}

/// Canonical EL0 entry. Kernel `.text` is UXN for EL0 on ARM64, so leftover
/// component launchers must never ERET into `component_el0_entry`.
pub fn canonical_user_entry(entry: u64) -> u64 {
    if entry_in_user_window(entry) {
        entry
    } else {
        user_logic::USER_CODE_VADDR as u64
    }
}

fn entry_in_user_window(entry: u64) -> bool {
    let start = user_logic::USER_CODE_VADDR as u64;
    let end = match (user_logic::USER_STACK_VADDR as u64)
        .checked_add((user_logic::USER_STACK_PAGES * PAGE_SIZE) as u64)
    {
        Some(end) => end,
        None => return false,
    };
    entry >= start && entry < end
}

fn install_el0_trampoline(code_pfn: u64) -> bool {
    let Some(dest) = PageFrameAllocator::pfn_address(code_pfn) else {
        return false;
    };
    let trampoline = el0_syscall_trampoline();
    if trampoline.len() > PAGE_SIZE {
        return false;
    }
    unsafe {
        core::ptr::write_bytes(dest as *mut u8, 0, PAGE_SIZE);
        core::ptr::copy_nonoverlapping(trampoline.as_ptr(), dest as *mut u8, trampoline.len());
    }
    crate::kernel_lowlevel::cpu::sync_instruction_cache();
    true
}

fn el0_syscall_trampoline() -> &'static [u8] {
    #[cfg(target_arch = "aarch64")]
    {
        // getpid (172) then exit(0). A later WFI keeps leftover EL0 idle
        // without executing kernel text marked UXN.
        &[
            0x88, 0x15, 0x80, 0xd2, // mov x8, #172
            0x01, 0x00, 0x00, 0xd4, // svc #0
            0xa8, 0x0b, 0x80, 0xd2, // mov x8, #93
            0x00, 0x00, 0x80, 0xd2, // mov x0, #0
            0x01, 0x00, 0x00, 0xd4, // svc #0
            0x7f, 0x20, 0x03, 0xd5, // wfi
            0xff, 0xff, 0xff, 0x17, // b wfi
        ]
    }
    #[cfg(target_arch = "riscv64")]
    {
        &[
            0x93, 0x08, 0xc0, 0x0a, // addi a7, zero, 172
            0x73, 0x00, 0x00, 0x00, // ecall
            0x93, 0x08, 0xd0, 0x05, // addi a7, zero, 93
            0x13, 0x05, 0x00, 0x00, // addi a0, zero, 0
            0x73, 0x00, 0x00, 0x00, // ecall
            0x73, 0x00, 0x50, 0x10, // wfi
            0x6f, 0xf0, 0xdf, 0xff, // jal zero, -4
        ]
    }
    #[cfg(target_arch = "x86_64")]
    {
        &[0xf4, 0xeb, 0xfd]
    }
}

pub fn loaded_segment_count(pid: usize) -> Option<usize> {
    Some(get_user_process(pid)?.loaded_segment_count)
}

pub fn right_profile(pid: usize) -> Option<ProcessRightProfile> {
    Some(get_user_process(pid)?.right_profile)
}

pub fn process_rights(pid: usize) -> Option<u32> {
    Some(get_user_process(pid)?.right_profile.process_rights)
}

/// Switch to user mode (EL0)
///
/// This function prepares the CPU state for switching to EL0 and executes
/// the user process entry point.
///
/// # Safety
/// This function performs low-level CPU operations and should only be called
/// from kernel code with proper setup.
#[no_mangle]
pub unsafe extern "C" fn switch_to_el0(entry_point: u64, user_stack: u64, ttbr0: u64) -> ! {
    let spsr: u64 = user_logic::el0_spsr(); // EL0t, all interrupts enabled
    crate::kernel_lowlevel::cpu::switch_to_user(entry_point, user_stack, ttbr0, spsr);
}

/// Initialize EL0 process management
pub fn init() {
    let mut serial = crate::kernel_lowlevel::serial::Serial::new();
    serial.init();
    serial.write_str("[EL0] User process manager initialized\n");
}
