# SMROS Boot Flow

This document describes the boot path implemented in the current source tree.

## High-Level Flow

```text
QEMU
  -> _start in src/kernel_lowlevel/{ARM64,RISCV64,X86_64}/boot.rs
  -> kernel_main()
  -> subsystem initialization
  -> user-level VirtIO driver init
  -> FxFS mount or block-image load
  -> logical SMP bring-up
  -> start_user_shell()
  -> start_first_thread()
  -> smros:/> prompt
```

Normal boot is intentionally short: it no longer creates demo process records,
starts bootstrap EL0 launcher threads, or runs the boot-time EL0 syscall smoke
test before the shell. Run `testsc` from the shell when you want the heavier
syscall and service validation.

## Architecture Selection

The Rust target selects the low-level backend in `src/kernel_lowlevel/mod.rs`:

- `aarch64-unknown-none` uses `src/kernel_lowlevel/ARM64/`
- `riscv64gc-unknown-none-elf` uses `src/kernel_lowlevel/RISCV64/`
- `x86_64-unknown-none` uses `src/kernel_lowlevel/X86_64/`

The shared kernel entry, allocator setup, user-level initialization, scheduler,
syscall model, FxFS, and shell live above that architecture split.

## 1. QEMU Handoff

SMROS is normally started with:

```bash
./scripts/setup-qemu-icmp.sh --ensure
```

```bash
make run
make run ARCH=riscv64gc-unknown-none-elf
make run ARCH=x86_64-unknown-none
```

The equivalent manual ARM64 command is:

```bash
qemu-system-aarch64 \
  -M virt,gic-version=4,virtualization=on \
  -cpu cortex-a710 \
  -smp "${SMROS_CPUS:-8}" \
  -m 2G \
  -nographic \
  -kernel kernel8.img \
  -drive file=smros-fxfs.img,if=none,format=raw,id=fxfs,cache=writethrough \
  -device virtio-blk-device,drive=fxfs \
  -netdev user,id=smrosnet \
  -device virtio-net-device,netdev=smrosnet
```

The equivalent manual RISC-V64 command is:

```bash
qemu-system-riscv64 \
  -M virt \
  -cpu rv64 \
  -smp "${SMROS_CPUS:-4}" \
  -m 2G \
  -nographic \
  -kernel target/riscv64gc-unknown-none-elf/release/smros \
  -drive file=smros-fxfs.img,if=none,format=raw,id=fxfs,cache=writethrough \
  -device virtio-blk-device,drive=fxfs \
  -netdev user,id=smrosnet \
  -device virtio-net-device,netdev=smrosnet
```

The equivalent manual x86_64 command is:

```bash
qemu-system-x86_64 \
  -M q35 \
  -cpu max \
  -smp "${SMROS_CPUS:-4}" \
  -m 2G \
  -nographic \
  -kernel target/x86_64-unknown-none/release/smros \
  -drive file=smros-fxfs.img,if=none,format=raw,id=fxfs,cache=writethrough \
  -device virtio-blk-pci,drive=fxfs \
  -netdev user,id=smrosnet \
  -device virtio-net-pci,netdev=smrosnet
```

The `make run`, `make debug`, and `make gdb` launch paths run the host ICMP
setup step automatically on Linux hosts so QEMU user networking can pass
external ICMP echo traffic. The legacy `scripts/run.sh` and
`scripts/run-simple.sh` helpers are still ARM64-only.

QEMU or firmware enters the kernel at `_start` in the selected architecture's
`boot.rs`. ARM64 uses the Linux Image header/raw `kernel8.img` path. RISC-V64
is loaded as an ELF payload and normally enters through OpenSBI in S-mode with
`a0=hartid` and `a1=FDT`. x86_64 is loaded as a PVH ELF payload; the PVH entry
runs a 32-bit trampoline that builds temporary identity page tables, enters long
mode, clears `.bss`, and then calls `kernel_main()`.

## 2. Early Assembly Path

The boot assembly in the selected architecture backend performs the early CPU
setup and then branches into the shared Rust `kernel_main()`.

### ARM64 CPU0 Path

CPU0:

1. Reads `MPIDR_EL1`.
2. Masks interrupts through `DAIF`.
3. Sets `SP` to `__stack_top`.
4. Clears the `.bss` range.
5. Loads `VBAR_EL1` with `exception_vectors`.
6. Branches to `kernel_main(fdt_pointer)`.

### ARM64 Secondary CPU Path

Non-zero CPUs:

1. Read `MPIDR_EL1`.
2. Reuse the stack pointer passed from PSCI context.
3. Load `VBAR_EL1`.
4. Branch to `secondary_cpu_entry`.

### RISC-V64 Boot Hart Path

The RISC-V64 `_start` path:

1. Receives the boot hart id in `a0` and the FDT pointer in `a1`.
2. Builds a per-hart stack from `__stack_top`.
3. Clears `.bss`.
4. Installs `trap_vector` in `stvec`.
5. Enables supervisor timer interrupts.
6. Records the boot hart id and calls `kernel_main(fdt_pointer)`.

Secondary RISC-V harts have a `secondary_entry` stub and logical scheduler
bookkeeping. Full SBI HSM hart startup is not wired yet.

### x86_64 Bootstrap Path

The x86_64 `_start` path:

1. Starts from the PVH physical entry in 32-bit mode.
2. Masks interrupts and sets a boot stack.
3. Builds temporary 2 MiB identity mappings for early long-mode execution.
4. Loads a minimal GDT and enables PAE, long mode, and paging.
5. Far-jumps into the 64-bit code segment.
6. Clears `.bss` without clearing the boot page tables.
7. Calls `kernel_main()`.

### Exception and Trap Vectors

The ARM64 backend defines:

- `exception_vectors`
- IRQ handlers for current EL and lower EL
- the synchronous exception handler

The IRQ handlers save caller-saved registers, call:

- `timer_interrupt_handler()`
- `check_preemption()`

and then return with `eret`.

The ARM64 synchronous exception handler:

1. Saves general-purpose registers.
2. Reads `ESR_EL1`.
3. Recognizes `EC = 0x15` as an AArch64 `svc`.
4. Loads the syscall number from saved `x8`.
5. Loads syscall arguments from saved `x0` through `x5`.
6. Calls `handle_syscall_simple()`.
7. Writes the result back to the saved `x0` slot.
8. Calls `syscall_should_advance_elr()`.
9. Returns with `eret`.

By default, `syscall_should_advance_elr()` returns `0`, so the handler does not add 4 to `ELR_EL1`. AArch64 already reports `ELR_EL1` after the `svc` instruction for this path. The hook remains so tests can opt into manual advancement if needed.

The RISC-V64 trap vector handles supervisor timer interrupts and user or
supervisor `ecall`. It reads the syscall number from `a7`, arguments from
`a0..a5`, calls `handle_syscall_simple()`, writes the result back to `a0`,
advances `sepc` by one instruction, and returns with `sret`.

The x86_64 backend installs an IDT with default exception stubs plus a timer
vector stub. The portable timer model uses the invariant TSC for tick
accounting; full LAPIC timer programming is still future work.

## 3. `kernel_main()` Initialization Order

`kernel_main()` in `src/main.rs` currently performs initialization in this order:

| Order | Call | Notes |
|------:|------|-------|
| 1 | `Serial::new().init()` | Enables the selected console: PL011 on ARM64, FDT-discovered NS16550-compatible UART on RISC-V64, or COM1 16550 on x86_64 |
| 2 | banner + version print | Kernel version is `1.2.0` |
| 3 | `print_system_info()` | Prints architecture-specific CPU/status registers |
| 4 | `kernel_lowlevel::interrupt::init()` | ARM64 GICv3/v4 setup, RISC-V64 supervisor timer-interrupt enable, or x86_64 IDT/PIC-mask setup |
| 5 | `kernel_lowlevel::timer::init()` | ARM generic timer, RISC-V64 SBI timer, or x86_64 invariant-TSC timer model |
| 6 | `kernel_lowlevel::smp::init()` | SMP bookkeeping and CPU0 registration |
| 7 | `kernel_lowlevel::memory::init()` | Process manager and page allocator setup |
| 8 | `crate::kernel_objects::init()` | Installs kernel object rights config |
| 9 | `crate::syscall::init()` | Logged as "syscall interface" |
| 10 | `kernel_lowlevel::mmu::init()` | MMU/page-table helper initialization |
| 11 | `crate::syscall::init()` | Called again, logged as "syscall handler" |
| 12 | `crate::kernel_objects::channel::init()` | Channel subsystem init log |
| 13 | `crate::user_level::init()` | user-process state, Linux user-space DDK, VirtIO/hello/dummy/edu driver demos, FxFS, build-time `/shared` snapshot, component topology, and `/svc` init |
| 14 | `scheduler().init()` | Creates idle thread and resets scheduler state |
| 15 | defer bootstrap component launchers | Keeps normal boot on the fast path |
| 16 | `interrupt::enable_timer_interrupt()` | Logical enable step |
| 17 | clear `DAIF.I` | Unmasks IRQs on CPU0 |

After this table, `kernel_main()` brings up logical SMP state, starts the shell
scheduler thread, and jumps into the scheduler. Demo process creation and the
boot-time EL0 syscall test are no longer part of normal boot.

## 4. Runtime Setup After Initialization

After the initial subsystem bring-up, `kernel_main()` continues with:

1. `boot_all_cpus()`
2. `smp_print_status()`
3. `start_user_shell()`
4. `start_first_thread()`

The shell reaches the prompt first. Broader syscall, component, FxFS, `/svc`,
Gemma, Hermes, Docker, LVGL UI, and QML cluster checks are explicit shell
commands, primarily through `testsc` and the service-specific `test` commands.

## 5. EL0 Transition

The active EL0 transition helper is `switch_to_el0()` in
`src/user_level/apps/user_process.rs`. It is still used by shell-launched ELF
programs and component launcher paths, but not by default boot.

On ARM64, it performs:

1. `TTBR0_EL1 = ttbr0`
2. TLB invalidation and barriers
3. `SP_EL0 = user_stack`
4. `ELR_EL1 = entry_point`
5. `SPSR_EL1 = 0`, selecting EL0t with interrupts enabled
6. `eret`

On RISC-V64, the same helper delegates to the RISC-V64 CPU backend, which writes
`satp` when a user page-table root is provided, fences address translation,
sets `sepc` and supervisor status for user return, moves to the user stack, and
returns with `sret`.

The old boot-time test passed `ttbr0 = 0`; keeping that validation out of the
default boot avoids paying its startup cost before the shell.

## 6. User-Level Drivers, FxFS, And Bootstrap ELF Loading

`user_level::init()` first initializes the user process table, then the Linux-shaped user-space DDK, then probes VirtIO, hello/dummy, and the Linux C EDU PCI driver. On the standard ARM64/RISC-V64 `make run` QEMU command this binds VirtIO-MMIO devices; on the x86_64 QEMU command this binds VirtIO-PCI devices:

- virtio-blk backed by `smros-fxfs.img`
- virtio-net backed by QEMU user networking

The FxFS-shaped store uses the block device when available. It loads the newest valid image slot from `smros-fxfs.img`; if the image is empty, it creates a fresh root tree. New run targets create a 128 MiB image, large enough for staged Docker archives and extracted rootfs metadata. `make clean` keeps that image, while `make clean-fxfs` removes it. ARM64/RISC-V64 use VirtIO-MMIO block, and x86_64 uses VirtIO-PCI block, so the same persisted root tree is visible across all three default QEMU targets.

During `user_level::init()`, the FxFS-shaped store is mounted and the component manager installs three boot package files:

- `/pkg/bin/component_manager`
- `/pkg/bin/fxfs`
- `/pkg/bin/user-init`

Those files are tiny ELF64 little-endian AArch64 images generated by `src/user_level/services/elf.rs`. The parser validates ELF magic, class/data/version, `ET_EXEC`/`ET_DYN`, `EM_AARCH64`, header size, program-header table bounds, entry address, and PT_LOAD segment bounds. Component start reads the ELF from FxFS, records the parsed entry and segment metadata in `UserProcess`, and exposes that metadata through the `components` shell command. This bootstrap ELF metadata path is still AArch64-specific even when the RISC-V64 or x86_64 kernel itself boots.

The current boot ELFs point at the existing SMROS EL0 trampoline. Segment bytes are not yet copied into process-owned TTBR0 mappings, so this is a minimal loader and launch-record stage rather than full external binary execution.

FxFS paths resolve through explicit directory entries backed by object ids. File and directory objects carry mode, uid/gid, size, timestamps, and link count. The shell smoke path also exercises append, truncate, seek/read, attribute lookup, and journal replay metadata.

The repository-local `host_shared/` directory is embedded at build time and installed under `/shared` during FxFS initialization. `share` lists the live `/shared` FxFS view, including both embedded seed files and user-created or modified overlay paths, and `mount share` refreshes missing embedded files while preserving the overlay. Neither command uses a live host mount. Persisted deletion tombstones in `/config/host-share-deleted` keep deleted seed files hidden across reboot with the same `smros-fxfs.img`.

The same initialization registers a minimal `/svc` directory with component-manager, ELF-runner, and FxFS services. Connections allocate Zircon channel pairs, and the first IPC layer uses fixed 32-byte request/reply structs rather than full FIDL encoding.

The shell `run` command is separate from the bootstrap component loader. It reads a dynamic PIE ELF from FxFS, resolves `PT_INTERP` and `DT_NEEDED` libraries from `/shared/lib` or `/lib`, maps the main executable and dynamic loader into the Linux mmap window, builds a Linux argv/env/auxv stack, and enters the loader at EL0. This is a working bring-up path for simple external AArch64 binaries, but it still uses the identity-mapped model rather than a process-owned address space. RISC-V64 and x86_64 external user ELF loading is not complete yet.

## 7. Explicit EL0 And Syscall Tests

The previous default boot path ran `user_test_process_entry()` at EL0 before
starting the shell. That test is now kept out of normal boot for latency. The
EL0 helper code remains in `src/user_level/apps/user_test.rs`, and the broader
developer validation path is the shell `testsc` command.

`testsc` exercises Linux and Zircon syscall helpers, memory objects, IPC
objects, component metadata, FxFS, `/svc`, compatibility apps, Docker/runc
surfaces, Gemma, Hermes, the SMROS LVGL UI port, and the Qt/QML vehicle cluster
service. The UI checks render bounded PPM previews sized for the current QEMU
heap profile rather than full-size host GUI surfaces.

## 8. SMP Behavior in the Current Tree

The current SMP code supports two layers:

- ARM64 PSCI `CPU_ON` of each secondary vCPU, RISC-V64 hart bookkeeping, or x86_64 APIC/logical CPU bookkeeping in the selected architecture `smp.rs`
- a compile-time CPU count from `SMROS_LOGICAL_CPUS` (defaults to `SMROS_CPUS`)

`make run SMROS_CPUS=8` is the ARM64 default: it builds the kernel for 8 CPUs and launches QEMU with `-smp 8`. ARM64 `boot_all_cpus()` then PSCI-starts CPU1..CPU7. A smaller count, for example `make run SMROS_CPUS=1`, stays single-core. QEMU `-smp` must be at least the kernel count or extra `CPU_ON` calls return NOT_PRESENT. RISC-V64 and x86_64 still use a logical scheduler model; their hardware secondary bring-up is not wired.

## 9. Scheduler Handoff

The scheduler handoff happens directly from `kernel_main()`:

1. `start_user_shell()` creates a thread whose entry point is `shell_thread_wrapper`.
2. `start_first_thread()` finds the first ready non-idle thread.
3. It marks that thread as running.
4. It jumps into the new thread with `context_switch_start`.

The context switch code lives in the selected architecture backend:
`src/kernel_lowlevel/ARM64/context_switch.S` or
`src/kernel_lowlevel/RISCV64/context_switch.S` or
`src/kernel_lowlevel/X86_64/context_switch.S`.

## 10. Timer and Preemption Hooks

The current timer IRQ path calls:

- `timer_interrupt_handler()`
- `scheduler().on_timer_tick()`
- `scheduler().record_trace_sample(current_cpu_id())`
- `check_preemption()`

`check_preemption()` asks the scheduler whether the current thread should yield and then uses `schedule_on_cpu()` when needed.

## 11. Active Syscall Entry Point

There are multiple syscall helper files under `src/syscall/`, but the path used by the live exception vectors is:

```text
architecture exception/trap vector
  -> handle_syscall_simple()
  -> dispatch_linux_syscall() or dispatch_zircon_syscall()
  -> concrete sys_* implementation
```

Important consequences:

- syscall numbers below `1000` use the Linux dispatch table
- syscall numbers from `1000` through `1000 + u32::MAX` use the Zircon dispatch table after subtracting `1000`
- `handle_svc_exception_from_el0()` exists, but is not the handler used by the current assembly
- `sys_exit()` still has an EL0 test hook through `prepare_el0_test_kernel_return()`, but normal boot does not activate it

## 12. Current User/Kernel Reality

Normal boot starts the shell without running the EL0 syscall test. The shell itself still does not run in EL0.

Today:

- `start_user_shell()` creates a normal kernel scheduler thread.
- `UserShell` still interacts with serial and kernel data structures directly.
- `UserProcess` records minimal ELF load metadata for bootstrap components, but mapped user text still uses the lightweight trampoline path.
- `run_elf` can run a dynamic PIE ELF through the dynamic loader, but it is still not a fully isolated process model.

## 13. Observable Boot Milestones

A normal QEMU boot currently prints these milestones before reaching the prompt:

1. Kernel banner
2. Architecture interrupt and timer initialization
3. SMP initialization
4. Memory, syscall, MMU, channel, user-level, and scheduler initialization
5. VirtIO block/net probe and FxFS mount status
6. Shell startup messages
7. `smros:/>` prompt

After the prompt, the shell `testsc` command runs the broader developer smoke suite. Current successful runs cover Linux memory/process/time, signal, IPC, networking, misc, file, directory, fd, poll, and stat paths; Zircon VMO/VMAR, handle/object, signal/wait, port, channel, socket, FIFO, futex, process/thread, time/debug/system/exception, and hypervisor paths; the minimal component framework, ELF loader, FxFS-shaped object-store scaffold, and `/svc` fixed-message IPC layer; and the Docker, Gemma, Hermes, LVGL, and Qt/QML cluster service ports. The shell also exposes `vm -c <config.xml>`, `vm -k <VM-name>`, and `vm -s` for the modeled hypervisor object, fixed-memory VM records, CPU time-slice metadata, restart policy, process-monitor visibility, low-overhead status reporting, and optional host-assisted nested QEMU Linux launches through `scripts/smros-vm-launcher.py`.

## Known Gaps

- The shell is still an EL1 scheduler thread despite the "User-Mode Shell" banner.
- The EL0 syscall smoke helpers validate transition mechanics when run explicitly, but they are not part of the normal fast boot and do not provide a fully isolated user address space.
- The active exception path bypasses the more elaborate `handle_svc_exception_from_el0()` helper.
- Zircon calls are routed through the live SVC path, but process/thread ownership and handle rights are still simplified kernel-side models.
- Linux file and directory syscalls are modeled through compatibility objects; FxFS-backed file descriptors now support open/read/write/stat and file-backed `mmap`, but this is not a complete VFS.
- `/shared` is a build-time host snapshot, not live 9p or virtio-fs sharing.
- The Fuchsia-inspired userspace layer parses boot component ELF images and can create scheduler launcher threads that enter EL0 for bootstrap component payloads when requested; it has a fixed-message `/svc` IPC layer, but it is still not a full component-manager/FIDL/package-resolver/FxFS port.
- RISC-V64 boots the kernel and shell, but external RISC-V64 user ELF loading, RISC-V Linux syscall numbering, and SBI HSM secondary-hart startup are still incomplete.
- x86_64 boots the kernel and shell with VirtIO-PCI block/networking, but external x86_64 user ELF loading, Linux x86_64 syscall numbering, and LAPIC timer programming are still incomplete.
