# Verus Coverage Audit

This file classifies every `src/*.rs` and `src/*.S` file for verification.
`make verus-coverage` checks that this list stays in sync, that every
`*_logic_shared.rs` file plus `syscall_bridge_shared.rs` and
`linux_runtime_lock_shared.rs` is included by a Verus harness, that each
include is classified as inside or outside `verus!`, that every shared macro
is exercised by verification code except the one explicitly documented
unsupported case, that every inventory line has exactly one label, and that
every macro in a file labeled 已证明 expands inside a `func-details` function
with a non-empty spec in `verification/logs/verus-*.log`. Those JSON logs are gitignored local output, not a committed record.

## Labels

- 已证明: every macro in the file is expanded inside a `verus!` function that appears in that harness's `func-details` and has an `ensures` that constrains the result value. `out.is_some()` alone does not. The pattern scan rejects `true`, `x == x`, `x ==> x`, `x ==> true`, `x <= x`, `x >= x`, `x || !x` either way, a disjunction that contains one of those, a conjunction made only of them, an implication whose consequent is one of those or `x < x + 1`, and `!(x && !x)`. It is not a general decision procedure. `make verus-mutation` is the semantic gate: every function behind this label must have a body mutation that fails Verus. A line in `verification/verus-mutation-signoff.txt` does not count as proved: that function is 待证明 and must be listed under 「签署（待证明）」. A plain function in the same file is not covered by that label unless it too appears in func-details. Raw JSON is `verification/logs/verus-*.log`. `make verus-coverage` checks the pattern scan against the JSON; `make verus` also runs the mutation gate. A coverage pass is a proof gate only for files labeled 已证明.
- 待证明: in scope, but the file itself is not fully verified. A shared model may already cover part of it.
- 公理或可信计算基: assembly, exception entry, or a device register path that Verus does not compile.
- 规范假设: a stated assumption of the specification rather than an implementation proof.
- 超出范围: not part of the kernel TCB for this Verus audit.
- 未覆盖: present in the tree and not yet given one of the other labels. This inventory has none.

## Coverage Model

- Verified shared logic: pure helper macro bodies included from `src/` into a
  `verification/*/src/lib.rs` harness and tied to executable wrappers/specs.
- Modeled runtime: stateful kernel/runtime files whose pure obligations are
  mirrored in shared logic or modeled state machines under `verification/`.
  Those files stay 待证明 until the implementation itself is verified.
- Runtime-only: hardware, inline assembly, MMIO, global mutable kernel state,
  or the reset path. Those files are 公理或可信计算基.

## 签署（待证明）

签署不是已证明。`verification/verus-mutation-signoff.txt` 里的每个 `lib::` 函数都要在下面逐条写出。mutation 摘要把它们记为 signed-off，不计入 `functions` 和 `killed`。只要还有签署，`make verus-mutation` 的退出码就是 1。

当前没有签署函数。

## Explicit Exception

- `src/kernel_objects/object_logic_shared.rs::smros_ko_align_up_checked_body`
  - 待证明
  calls Rust `usize::is_power_of_two`; current Verus reports that library method
  as unsupported. Adjacent alignment and range obligations remain covered by
  `ko_page_aligned`, VMAR range predicates, host unit tests, and runtime build
  checks. Remove this exception when the Verus toolchain can specify that method
  cleanly. The file stays 待证明 because of that gap.


## Upstream POSIX suite

These trees are the pinned Open POSIX Test Suite and its generated checkout.
They are not kernel TCB, they are not modified by this repository's proof
work, and the 16 patches under `third_party/posixtest/patches/` stay as they are.

- `third_party/posixtest/**`
  - 超出范围
    Pinned upstream Open POSIX Test Suite sources and the existing patch series. Not kernel TCB. Do not modify or prove these files.
- `target/posix/**`
  - 超出范围
    Generated checkout of that pinned suite. Not kernel TCB. Do not modify or prove these files.

## Classified Source Files

- `src/kernel_lowlevel/ARM64/boot.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/ARM64/context_shared.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/ARM64/context_switch.S`
  - 公理或可信计算基
- `src/kernel_lowlevel/ARM64/cpu.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/ARM64/drivers.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/ARM64/interrupt.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/ARM64/mod.rs`
  - 待证明
- `src/kernel_lowlevel/ARM64/serial.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/ARM64/smp.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/ARM64/thread.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/ARM64/timer.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/ARM64/user_address_space.rs`
  - 待证明
- `src/kernel_lowlevel/RISCV64/boot.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/RISCV64/context_switch.S`
  - 公理或可信计算基
- `src/kernel_lowlevel/RISCV64/cpu.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/RISCV64/drivers.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/RISCV64/interrupt.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/RISCV64/mod.rs`
  - 待证明
- `src/kernel_lowlevel/RISCV64/serial.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/RISCV64/smp.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/RISCV64/thread.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/RISCV64/timer.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/X86_64/boot.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/X86_64/context_switch.S`
  - 公理或可信计算基
- `src/kernel_lowlevel/X86_64/cpu.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/X86_64/drivers.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/X86_64/interrupt.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/X86_64/mod.rs`
  - 待证明
- `src/kernel_lowlevel/X86_64/serial.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/X86_64/smp.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/X86_64/thread.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/X86_64/timer.rs`
  - 公理或可信计算基
- `src/kernel_lowlevel/aarch64_exception_logic_shared.rs`
  - 待证明
    Plain functions `aarch64_saved_state_is_el0`, `aarch64_lower_el_sync`, `aarch64_lower_el_action`, and `el0_signal_handler_may_run` are absent from `verification/logs/verus-kernel-lowlevel.log` func-details. The include does not put them in the Verus AST.
- `src/kernel_lowlevel/aarch64_vm_logic_shared.rs`
  - 待证明
    Page-table helpers such as `aarch64_table_descriptor` and `allocate_table` are absent from func-details. The include does not put this file in the Verus AST.
- `src/kernel_lowlevel/kernel_budget.rs`
  - 待证明
    Global charge table and interrupt masking. Pure admission is proven in kernel_budget_logic_shared.rs; this file is not compiled by Verus.
- `src/kernel_lowlevel/kernel_budget_logic_shared.rs`
  - 已证明
    The four macros expand inside `verified_kernel_budget_*`, which are `lib::` func-details entries with postconditions. `scripts/audit-verus-proofs.py` lists `admit_heap`, `admit_process`, `mmap_metadata_bytes`, and `uncharge` in `UNVERIFIED_WRAPPERS`: those wrappers are not the proof. mmap metadata's specified success path is the checked multiply; overflow returns None from that macro.
- `src/kernel_lowlevel/lowlevel_logic.rs`
  - 待证明
- `src/kernel_lowlevel/lowlevel_logic_shared.rs`
  - 待证明
    The file stays 待证明. `ll_pfn_index` and `ll_pfn_address` expand `smros_ll_pfn_index_body` and `smros_ll_pfn_address_body`, which `pfn_index` and `pfn_address` also call. The address postcondition is `pfn_address_spec`, including `None` when `checked_mul` overflows, with no precondition that assumes the product fits. `smros_ll_bitmap_mask_body` is compiled for the kernel target and used by `alloc` and `free`. `verified_page_bit_free` and `verified_page_range_admitted` are the bit test and the `init_range` admission check. `verified_timer_rearm_decision` expands `smros_ll_timer_rearm_decision_body`.
- `src/kernel_lowlevel/cpu_local.rs`
  - 待证明
    Per-CPU current thread, MPIDR, and timer compare caches. ARM64 hangs the block on TPIDR_EL1.
- `src/kernel_lowlevel/memory.rs`
  - 待证明
- `src/kernel_lowlevel/mmu.rs`
  - 待证明
- `src/kernel_lowlevel/mod.rs`
  - 待证明
- `src/kernel_objects/campaign_watch.rs`
  - 待证明
    Deadline predicate is proven in the shared file. Serial printing and system_reset remain the trusted reset path and are not out of scope.
- `src/kernel_objects/campaign_watch_logic_shared.rs`
  - 已证明
    Armed deadline comparison. Serial output and system_reset are not in this file.
- `src/kernel_objects/cap.rs`
  - 待证明
    Allocator state and the panic on exhaustion. `smros_cap_koid_step_body` is the proved step. The arena is called from `cap_mint_root`, `cap_derive`, `cap_close`, `cap_set_owner`, `cap_set_owners`, `cap_close_many`, and `cap_audit`. Those wrappers also expand the shadow-model macros in `cap_shadow_model_shared.rs`. The arena loops and the CapArena-to-model refinement stay 待证明.
- `src/kernel_objects/cap_arena.rs`
  - 待证明
    Arena and capability derivation tree. The loops stay here; local decisions are the proved macros in `cap_arena_logic_shared.rs`. `cap.rs` calls `mint_root`, `derive`, `close`, `set_owner`, and `audit`. Global I1/I2/I3 for this Vec-and-sibling representation are not the model proof; refinement to `CapModelNode` is not done.
- `src/kernel_objects/cap_arena_logic_shared.rs`
  - 已证明
    小宏已证明；CDT 全局不变式 I1–I3 由 UT 性质测试与 `cap audit` 运行时检查覆盖，整棵 arena 的模型保持性在 `cap_shadow_model_shared.rs` 的 harness 里，CapArena 精化仍未完成。
- `src/kernel_objects/cap_lock.rs`
  - 公理或可信计算基
    Spinlock trusted computing base for capability globals. IRQs are masked and the acquire records LOCK_RANK_CAP. SMP replaces this module.
- `src/kernel_objects/cap_logic_shared.rs`
  - 待证明
    Included for `smros_cap_koid_step_body`. The harness function is `verified_koid_step`.
- `src/kernel_objects/cap_shadow_derive_call.rs`
  - 待证明
    Kernel expansion of `smros_cap_model_derive_body`. The harness proves the same macro. CapArena refinement is not done.
- `src/kernel_objects/cap_shadow_mint_call.rs`
  - 待证明
    Kernel expansion of `smros_cap_model_mint_body`. The harness proves the same macro. CapArena refinement is not done.
- `src/kernel_objects/cap_shadow_model_shared.rs`
  - 待证明
    Shared macros, one proof status each. The file stays 待证明. Non-EL0 `KernelHandleRecord` values stay `CAP_NONE` and are outside this shadow (规范假设, see syscall.rs).
    mint: harness `verified_cap_model_mint` / `verified_cap_refine_mint` keeps the invariant, including free-list reuse and the slot's existing generation.
    derive: harness `verified_cap_model_derive` / `verified_cap_refine_derive` keeps the invariant and rights attenuation. Allocation is the same free list as mint.
    transfer: harness `verified_cap_model_transfer` / `verified_cap_refine_transfer` keeps the invariant and moves the slot pid and the node owner together. `slot_refs != 1` is rejected.
    close: harness `verified_cap_model_close` / `verified_cap_refine_close` proves failure does not change the vectors, a success removes one slot, and the freeing path leaves that node absent with state 0. Generation step and retirement are `verified_cap_model_clear_freed`, which close calls. Cascade still walks zombie and revoked ancestors; that path is executed by the arena and covered by host tests, not by a separate `cm_inv` postcondition.
    fork: harness `verified_cap_model_fork` / `verified_cap_refine_fork` keeps the invariant and appends `CAP_NONE` child slots. It does not copy the parent cap.
    release: harness `verified_cap_model_release_pid` / `verified_cap_refine_release` runs the same close macro on every slot of one pid and stops on the first failure. It does not by itself re-establish `cm_inv`. The arena passes the real cap ids, not `CAP_NONE`.
- `src/kernel_objects/cap_shadow_model_types.rs`
  - 待证明
    Field layout of `CapModelNode` and `CapShadowSlot`. The harness repeats the same fields inside `verus!` because an `include!` type is external to Verus. Not a refinement of `CapArena`.
- `src/kernel_objects/cap_shadow_policy_logic_shared.rs`
  - 待证明
    `smros_cap_close_slot_policy_body` and `smros_cap_error_namespace_body` decide whether a failed arena close may drop the handle, and how `CapError` becomes a namespace error. Harness wrappers: `verified_cap_close_slot_policy`, `verified_cap_error_namespace`.
- `src/kernel_objects/cap_shadow_transfer_call.rs`
  - 待证明
    Kernel expansion of `smros_cap_model_transfer_body`. The harness proves the same macro. CapArena refinement is not done.
- `src/kernel_objects/channel.rs`
  - 待证明
- `src/kernel_objects/compat.rs`
  - 待证明
- `src/kernel_objects/fifo.rs`
  - 待证明
- `src/kernel_objects/fifo_logic.rs`
  - 待证明
- `src/kernel_objects/fifo_logic_shared.rs`
  - 已证明
- `src/kernel_objects/futex.rs`
  - 待证明
- `src/kernel_objects/futex_logic.rs`
  - 待证明
- `src/kernel_objects/futex_logic_shared.rs`
  - 已证明
- `src/kernel_objects/handle.rs`
  - 待证明
- `src/kernel_objects/hypervisor.rs`
  - 待证明
- `src/kernel_objects/hypervisor_logic_shared.rs`
  - 已证明
- `src/kernel_objects/job.rs`
  - 待证明
- `src/kernel_objects/kobj_lock.rs`
  - 公理或可信计算基
    IRQ-masking reentrant spinlock. Trusted, not proved: mutual exclusion and the reentrant `&'static mut` guard aliasing (N-6 F4). `lock` and `held` mask IRQs before `current_cpu_id` (A4); that source order is a contract test, not a Verus proof. The depth and owner decisions are `kobj_lock_logic_shared.rs`.
- `src/kernel_objects/kobj_lock_logic_shared.rs`
  - 已证明
    `smros_kobj_owned_by_body`, `smros_kobj_depth_enter_body`, and `smros_kobj_depth_exit_body` are `verified_kobj_owned_by`, `verified_kobj_depth_enter`, and `verified_kobj_depth_exit`. The migration lemmas state the A4 window. "A thread migrates only while IRQs are enabled" is a specification assumption of that model.
- `src/kernel_objects/log.rs`
  - 待证明
- `src/kernel_objects/log_logic_shared.rs`
  - 已证明
- `src/kernel_objects/mod.rs`
  - 待证明
- `src/kernel_objects/object_logic.rs`
  - 待证明
- `src/kernel_objects/object_logic_shared.rs`
  - 待证明
    Included by the kernel_objects harness except smros_ko_align_up_checked_body, which calls usize::is_power_of_two and is the documented unsupported exception.
- `src/kernel_objects/port.rs`
  - 待证明
- `src/kernel_objects/port_logic.rs`
  - 待证明
- `src/kernel_objects/port_logic_shared.rs`
  - 已证明
- `src/kernel_objects/process.rs`
  - 待证明
- `src/kernel_objects/right.rs`
  - 待证明
- `src/kernel_objects/scheduler.rs`
  - 待证明
- `src/kernel_objects/scheduler_logic_shared.rs`
  - 待证明
    Scheduler arithmetic macros expand inside specified harness functions.
    `verified_sched_block_step` and `verified_sched_wake_step` expand
    `smros_sched_block_step` and `smros_sched_wake_step`. PR-A5 I1/I2 are
    `signal_i1_holds` / `signal_i2_holds` with harness wrappers
    `verified_signal_i1_token_handshake`, `verified_signal_i1_holds`, and
    `verified_signal_i2_holds`. `verified_sched_pick_allowed` expands
    `smros_sched_pick_allowed_body` and ensures `on_cpu ==> !out`.
    `record_before_switch`,
    `confirm_after_switch`, `take_reclaimable`, and
    `scheduler_retired_slot_reuse_action` are absent from func-details.
- `src/kernel_objects/socket.rs`
  - 待证明
- `src/kernel_objects/socket_logic.rs`
  - 待证明
- `src/kernel_objects/socket_logic_shared.rs`
  - 已证明
- `src/kernel_objects/types.rs`
  - 待证明
- `src/kernel_objects/vmar.rs`
  - 待证明
- `src/kernel_objects/vmo.rs`
  - 待证明
- `src/kernel_objects/vmo_logic_shared.rs`
  - 待证明
    Grow-reservation helpers. Included beside the kernel-object harness, not inside `verus!`.
- `src/main.rs`
  - 待证明
- `src/main_logic.rs`
  - 待证明
- `src/main_logic_shared.rs`
  - 已证明
- `src/syscall/address_logic.rs`
  - 待证明
- `src/syscall/address_logic_shared.rs`
  - 待证明
    `checked_end`, overlap, window, alignment, and mmap-span macros expand inside specified syscall functions. `user_range_writable` and `user_range_readable` are invoked only outside `verus!` and have no spec.
- `src/syscall/fuzz.rs`
  - 待证明
- `src/syscall/handle_namespace_logic_shared.rs`
  - 待证明
    The Vec slot table is not in the Verus AST. `verified_handle_next_generation` returns `None` exactly at `gen_max` and otherwise `generation + 1`. `handle_encode_decode_round_trip` checks the prefix `0x4000_0000`, the index, and the generation. `handle_encode_injective` is the injectivity lemma. `lookup` and `close` call `smros_handle_generation_matches_body` and do not scan by object id. Object-id scans moved to `handle_namespace.rs`.
- `src/syscall/handle_namespace_macros.rs`
  - 待证明
    句柄表的查找、关闭、插入和转移宏。M3-3 和 M3-4 把它们迁进共享文件后删除本文件。
- `src/syscall/handle_namespace.rs`
  - 待证明
    按对象 id 线性扫描、整表克隆和外部槽插入。内核与主机 UT 专用，不进 Verus；M5 统一入口后删除或改写。
- `src/syscall/handle_namespace_logic_shared.rs generation wrap`
  - 规范假设
    Reaching `PROCESS_HANDLE_GENERATION_MAX` retires the slot. The old wrap to 1 is gone. `el0_resolve_handle` still resolves a non-encoded kernel object id that is already in the caller's table; an encoded value never takes that path.
- `src/syscall/linux_fork_logic_shared.rs`
  - 待证明
    Included as ordinary Rust for the fork ledger. It is not a Verus proof.
- `src/syscall/linux_futex.rs`
  - 待证明
- `src/syscall/linux_futex_logic_shared.rs`
  - 待证明
    The file's plain futex helpers and waiter methods are absent from func-details. `futex_value_matches` is not counted: its spec is the same equality as the body.
- `src/syscall/linux_mqueue.rs`
  - 待证明
    Syscall wrapper around the queue state machine. Attribute and name predicates are proven in the shared file; the wrapper is not compiled by Verus.
- `src/syscall/linux_mqueue_logic_shared.rs`
  - 待证明
    Attribute bounds and name shape are proven. The Vec/String queue state machine is compiled beside the harness and is not a Verus proof.
- `src/syscall/linux_process.rs`
  - 待证明
- `src/syscall/linux_process_logic_shared.rs`
  - 待证明
    Process-table and wait functions in this file are absent from `verification/logs/verus-syscall.log` func-details.
- `src/syscall/linux_process_memory.rs`
  - 待证明
- `src/syscall/linux_process_memory_logic_shared.rs`
  - 待证明
    Mapping and shared-page functions in this file are absent from func-details.
- `src/syscall/linux_record_lock.rs`
  - 待证明
- `src/syscall/linux_record_lock_logic_shared.rs`
  - 待证明
    Included beside the syscall harness, not inside `verus!`. Only the overlap and conflict macros are smoked. `LinuxRecordLockTable`, waiters, and normalize are not in the Verus AST.
- `src/syscall/linux_riscv_syscall_context.rs`
  - 待证明
    Unsafe trap-frame read/write stays trusted. Alignment, return PC, and SSTATUS.SPP are proven in the shared predicate file.
- `src/syscall/linux_riscv_syscall_context_logic_shared.rs`
  - 已证明
    Frame alignment, sepc+4 with saturation, and SSTATUS.SPP. Unsafe trap-frame loads and stores are not in this file.
- `src/syscall/linux_runtime_lock_shared.rs`
  - 待证明
    Included beside the syscall harness, not inside `verus!`. The atomic spinlock and `UnsafeCell` guard are not in the Verus AST.
- `src/syscall/linux_shm_cache_logic_shared.rs`
  - 待证明
    Generic &str binary search stays ordinary Rust. The syscall harness proves the same insertion-point search for a strictly increasing u64 key vector.
- `src/syscall/linux_syscall_context.rs`
  - 待证明
- `src/syscall/linux_syscall_context_logic_shared.rs`
  - 待证明
    Included as ordinary Rust for the frame owner table. It is not a Verus proof.
- `src/syscall/linux_task.rs`
  - 待证明
- `src/syscall/lock_order.rs`
  - 待证明
    CPU-local rank tracker. Panic on inverted ranks is a runtime wrapper.
- `src/syscall/lock_order_logic_shared.rs`
  - 待证明
    Rank bitmask predicates. Included inside the syscall `verus!` harness.
    Ranks are kobj=1, MEM=2, task=4, process=8, sched=16, cap=32. MEM is reserved and not acquired. `verified_lock_order_allows` requires power-of-two ranks, `held < next` for every rank; cap (`32u8`) is the innermost leaf: `held & CAP != 0 ==> !out`. A compile-time table ties the named constants to those literals. `after_acquire` / `after_release` call the const fns. The AtomicU8 tracker in `lock_order.rs` stays runtime-only.
- `src/syscall/memory_state_logic_shared.rs`
  - 已证明
    `smros_cpu0_only_gate_allows_body` and `smros_memory_state_access_allowed_body` are `verified_cpu0_only_gate_allows` and `verified_memory_state_access_allowed`. The predicates only. They do not prove every reader calls them, and they do not prove the `static mut` alias.
- `src/syscall/linux_task_logic_shared.rs`
  - 待证明
    Task, signal, and sleep functions in this file are absent from func-details. A few macros have harness wrappers; that is not the whole file. PR-A5 runtime steps are `smros_linux_runtime_block_body` / `linux_runtime_block_core` and `smros_linux_runtime_wake_body` / `linux_runtime_wake_core`. MUT_PRECHECK is `smros_signal_wake_precheck_allows_body` / `verified_signal_wake_precheck_allows` (`out == blocked`).
- `src/syscall/mod.rs`
  - 待证明
- `src/syscall/syscall.rs`
  - 待证明
    Process-handle shadow paths call `cap_mint_root`, `cap_derive`, `cap_close`, `cap_set_owners`, and `cap_close_many`. Non-EL0 `register_handle` writes `CAP_NONE` and is not an arena slot: the shadow relation covers EL0 process tables only (规范假设). `reset_linux_process_state` releases those tables through `release_table_caps` before dropping them.
- `src/syscall/syscall_bridge.rs`
  - 待证明
- `src/syscall/syscall_bridge_shared.rs`
  - 待证明
    Register and errno macros expand inside specified syscall functions. `smros_saved_regs_ptr_from_el0_sp_body` builds a raw pointer and is only smoked outside `verus!`.
- `src/syscall/syscall_dispatch.rs`
  - 待证明
- `src/syscall/syscall_handler.rs`
  - 待证明
- `src/syscall/syscall_logic.rs`
  - 待证明
- `src/syscall/syscall_logic_shared.rs`
  - 待证明
    Dozens of plain helpers (`linux_exit_status`, clock-id predicates, epoll reject, and others) are absent from func-details. Macro wrappers in the harness do not cover the file. `posix_timer_delivery_step` is proven by `verified_posix_timer_delivery_step` (`queued && !eagain ==> Consume`, failure without EAGAIN is Retry).
- `src/syscall/uaccess.rs`
  - 待证明
    Per-thread SPSR slot and EL0 detection. `install` does not call `current_pid`. `el0_cached_pid` uses the epoch memo in `uaccess_logic_shared.rs`. The atomics, nested restore, and "a thread only touches its own ENTRY slot" stay outside the proof. The range predicate is proven in uaccess_logic_shared.rs.
- `src/syscall/uaccess_logic_shared.rs`
  - 已证明
    `smros_uaccess_el0_range_body` expands inside `verified_el0_user_range`. That proof is only the numeric window: zero length is accepted, and a non-zero length must not overflow and must sit inside `[user_base, user_limit)`. It does not prove that the range is mapped or that the access is permitted. `el0_user_range_plausible` is in `UNVERIFIED_WRAPPERS` and is not the proof. `smros_el0_pid_memo_action_body` is `verified_el0_pid_memo_action`: action 1 requires a non-zero memo and a matching epoch. It does not prove that `PROCESS_EPOCH` is bumped at every pid-table edit.
- `src/user_level/apps/epoll_coro.rs`
  - 超出范围
    EL0 epoll demo. Kernel epoll proofs stay on the syscall side.
- `src/user_level/apps/mod.rs`
  - 待证明
- `src/user_level/apps/user_process.rs`
  - 待证明
- `src/user_level/apps/user_test.rs`
  - 待证明
- `src/user_level/drivers/block.rs`
  - 待证明
- `src/user_level/drivers/ddk.rs`
  - 待证明
- `src/user_level/drivers/demos.rs`
  - 待证明
- `src/user_level/drivers/driver_logic.rs`
  - 待证明
- `src/user_level/drivers/driver_logic_shared.rs`
  - 已证明
    Each macro expands inside a user_level function that is in func-details and has a non-empty spec. `driver_mmio_slot_base_direct` has no overflow precondition. Its postcondition is `Some(base + slot * stride)` when that sum fits and `None` when the multiply or the add overflows. `smros_driver_block_capacity_bytes_body` and `smros_driver_block_range_valid_body` are specified by `driver_block_capacity_bytes_direct` and `driver_block_range_valid_direct`, whose postconditions restate the checked multiply and checked add, including the overflow results.
- `src/user_level/drivers/linux.rs`
  - 待证明
- `src/user_level/drivers/linux_logic.rs`
  - 待证明
- `src/user_level/drivers/linux_logic_shared.rs`
  - 已证明
- `src/user_level/drivers/linux_pci.rs`
  - 待证明
- `src/user_level/drivers/linuxcompat/mod.rs`
  - 待证明
- `src/user_level/drivers/mod.rs`
  - 待证明
- `src/user_level/drivers/net.rs`
  - 待证明
- `src/user_level/drivers/pci.rs`
  - 待证明
- `src/user_level/mod.rs`
  - 待证明
- `src/user_level/services/compat_apps.rs`
  - 待证明
- `src/user_level/services/component.rs`
  - 待证明
- `src/user_level/services/docker_compat.rs`
  - 待证明
- `src/user_level/services/elf.rs`
  - 待证明
- `src/user_level/services/elf_load_logic_shared.rs`
  - 待证明
    Page rounding and segment admission are exercised by Verus. The Vec mapping plan is not a Verus proof.
- `src/user_level/services/fxfs.rs`
  - 待证明
- `src/user_level/services/gemma.rs`
  - 待证明
- `src/user_level/services/hermes_agent.rs`
  - 待证明
- `src/user_level/services/hermes_shell_logic_shared.rs`
  - 待证明
    Included as ordinary Rust. Campaign iteration checks in the services harness are a separate model. `counted_phase_pass` expands `smros_hermes_stage_verdict_body`. `extra_stage_allows_unavailable` is false for every stage, including Verus.
- `src/user_level/services/hermes_stage_verdict_logic_shared.rs`
  - 已证明
    `smros_hermes_stage_verdict_body` is `verified_hermes_stage_verdict`. A non-zero fail fails. Unavailable passes only when `allow_unavailable` is true and pass is 0. The proof does not show that the verus stage passes false; the host unit test does.
- `src/user_level/services/host_share.rs`
  - 待证明
- `src/user_level/services/html_ui.rs`
  - 待证明
- `src/user_level/services/lvgl.rs`
  - 待证明
- `src/user_level/services/mod.rs`
  - 待证明
- `src/user_level/services/net.rs`
  - 待证明
- `src/user_level/services/perfetto.rs`
  - 待证明
- `src/user_level/services/posix_test.rs`
  - 待证明
- `src/user_level/services/posix_test_logic_shared.rs`
  - 待证明
    Numeric POSIX helpers are proven. The string suffix filter is compiled in the harness module and is not a Verus string proof.
- `src/user_level/services/qml_cluster.rs`
  - 待证明
- `src/user_level/services/run_elf.rs`
  - 待证明
- `src/user_level/services/security_case.rs`
  - 待证明
    Address-window, timeout, and trap-verdict predicates are proven in security_case_logic_shared.rs. The EL0 probe runner is not fully proven and is not out of scope.
- `src/user_level/services/security_case_logic_shared.rs`
  - 已证明
    Trap verdict priority, case timeout, and half-open address window.
- `src/user_level/services/svc.rs`
  - 待证明
- `src/user_level/services/user_logic.rs`
  - 待证明
- `src/user_level/services/user_logic_shared.rs`
  - 待证明
    FxFS and run_elf functions in this file are absent from func-details in both the user_level and services logs.
- `src/user_level/services/user_shell.rs`
  - 待证明
- `src/user_level/services/vm_host.rs`
  - 待证明
