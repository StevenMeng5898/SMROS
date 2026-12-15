# SMROS multi-architecture kernel Makefile

comma := ,
# This tree never uses GNU make builtin suffix rules (.w.c, Fortran, TeX).
# `make -d` otherwise dumps thousands of zh_CN implicit-rule lines after QEMU
# returns from Ctrl+A X. `make -p` then prints "Finished Make data base".
MAKEFLAGS += -rR
# GNU make -d/-p is not `make debug`. Refuse those flags on QEMU front ends.
QEMU_FRONT_GOALS := run debug gdb
ifneq ($(filter $(QEMU_FRONT_GOALS),$(MAKECMDGOALS)),)
MAKE_LETTER_FLAGS := $(firstword $(MAKEFLAGS))
ifneq ($(findstring --debug,$(MAKEFLAGS))$(findstring --print-data-base,$(MAKEFLAGS))$(findstring d,$(MAKE_LETTER_FLAGS))$(findstring p,$(MAKE_LETTER_FLAGS)),)
$(error GNU make -d/-p prints make's rule database, not QEMU logs. Use `make debug` to start QEMU. Quit QEMU with Ctrl+A then X)
endif
endif

ARCH ?= aarch64-unknown-none
TARGET = $(ARCH)
KERNEL_AARCH64 = kernel8.img
KERNEL_RISCV64_ELF = $(BUILD_DIR)/smros
KERNEL_RISCV64_IMG = kernel-riscv64.img
KERNEL_RISCV64 = $(KERNEL_RISCV64_ELF)
KERNEL_X86_64 = $(BUILD_DIR)/smros
KERNEL = $(if $(filter riscv64gc-unknown-none-elf,$(TARGET)),$(KERNEL_RISCV64),$(if $(filter x86_64-unknown-none,$(TARGET)),$(KERNEL_X86_64),$(KERNEL_AARCH64)))
FXFS_DISK = smros-fxfs.img
FXFS_DISK_SIZE = 128M
BUILD_DIR = target/$(TARGET)/release
SHELL_SCRIPTS = $(sort $(wildcard scripts/*.sh))
QEMU_SYSTEM_AARCH64 ?= qemu-system-aarch64
QEMU_SYSTEM_RISCV64 ?= qemu-system-riscv64
QEMU_SYSTEM_X86_64 ?= qemu-system-x86_64
QEMU_SYSTEM = $(if $(filter riscv64gc-unknown-none-elf,$(TARGET)),$(QEMU_SYSTEM_RISCV64),$(if $(filter x86_64-unknown-none,$(TARGET)),$(QEMU_SYSTEM_X86_64),$(QEMU_SYSTEM_AARCH64)))
QEMU_MACHINE_AARCH64 ?= virt,gic-version=4,virtualization=on
QEMU_MACHINE_RISCV64 ?= virt
QEMU_MACHINE_X86_64 ?= q35
QEMU_MACHINE ?= $(if $(filter riscv64gc-unknown-none-elf,$(TARGET)),$(QEMU_MACHINE_RISCV64),$(if $(filter x86_64-unknown-none,$(TARGET)),$(QEMU_MACHINE_X86_64),$(QEMU_MACHINE_AARCH64)))
QEMU_CPU_AARCH64 ?= cortex-a710
QEMU_CPU_RISCV64 ?= rv64
QEMU_CPU_X86_64 ?= max
QEMU_CPU ?= $(if $(filter riscv64gc-unknown-none-elf,$(TARGET)),$(QEMU_CPU_RISCV64),$(if $(filter x86_64-unknown-none,$(TARGET)),$(QEMU_CPU_X86_64),$(QEMU_CPU_AARCH64)))
QEMU_BLOCK_DEVICE ?= $(if $(filter x86_64-unknown-none,$(TARGET)),virtio-blk-pci$(comma)drive=fxfs,virtio-blk-device$(comma)drive=fxfs)
QEMU_NET_DEVICE ?= $(if $(filter x86_64-unknown-none,$(TARGET)),virtio-net-pci$(comma)netdev=smrosnet,virtio-net-device$(comma)netdev=smrosnet)
OBJCOPY_AARCH64 ?= aarch64-linux-gnu-objcopy
OBJCOPY_RISCV64 ?= riscv64-linux-gnu-objcopy
OBJCOPY = $(if $(filter riscv64gc-unknown-none-elf,$(TARGET)),$(OBJCOPY_RISCV64),$(OBJCOPY_AARCH64))
# Top-level CPU knob. QEMU_SMP controls QEMU vCPUs; SMROS_LOGICAL_CPUS controls
# the kernel's logical scheduler model. By default they move together.
SMROS_CPUS ?= 8
QEMU_SMP ?= $(SMROS_CPUS)
SMROS_LOGICAL_CPUS ?= $(QEMU_SMP)
# Cargo jobserver slots and LLVM codegen units for the kernel crate.
# Host tests receive only -j; their Cargo profile stays untouched.
SMROS_BUILD_JOBS ?= 4
export SMROS_BUILD_JOBS
# Optional kernel crate features, e.g. `make build SMROS_FEATURES=secondary_sched_bringup`.
SMROS_FEATURES ?=
CARGO_FEATURES := $(if $(strip $(SMROS_FEATURES)),--features '$(SMROS_FEATURES)',)
QEMU_MEMORY ?= 2G
SMOKE_QEMU_SMP ?= 4
SMOKE_QEMU_MEMORY ?= 2G
SMROS_ST_LOG ?= target/smros-smoke-qemu.log
ST_COVERAGE_DIR ?= target/coverage/st
POSIX_QEMU_MEMORY ?= 1024M
POSIX_ARCH = $(if $(filter riscv64gc-unknown-none-elf,$(TARGET)),riscv64,$(if $(filter x86_64-unknown-none,$(TARGET)),x86_64,aarch64))
POSIX_DISK = target/posix/$(POSIX_ARCH)/smros-fxfs.img
POSIX_SYSROOT ?=
POSIX_QUALITY_EVIDENCE ?=
AARCH64_RUSTFLAGS = $(strip $(RUSTFLAGS) -D warnings)
override POSIX_QEMU_MEMORY := $(value POSIX_QEMU_MEMORY)
override POSIX_SYSROOT := $(value POSIX_SYSROOT)
override POSIX_QUALITY_EVIDENCE := $(value POSIX_QUALITY_EVIDENCE)
export POSIX_QEMU_MEMORY
export POSIX_SYSROOT
export POSIX_QUALITY_EVIDENCE

GUEST_CC ?= aarch64-linux-gnu-gcc
GUEST_CFLAGS ?= -O2 -Wall -Wextra -fPIE
GUEST_LDFLAGS ?= -pie -Wl,-dynamic-linker,/lib/ld-linux-aarch64.so.1 -Wl,-z,now
# N-6 skt gate: freestanding EL0 Zircon object-syscall smoke (no libc).
GUEST_ZX_CFLAGS ?= -std=c11 -O2 -Wall -Wextra -ffreestanding -fno-stack-protector -fno-builtin -fPIE -nostdlib -nodefaultlibs -pie -Wl,-e,_start -Wl,-dynamic-linker,/lib/ld-linux-aarch64.so.1 -Wl,-z,now -Wl,--build-id=none
GUEST_CASE_SRCS := tests/guest/f1_seccomp.c tests/guest/f2_landlock.c tests/guest/f3_pkey.c tests/guest/f4_iouring.c tests/guest/f5_ptrace.c tests/guest/g1_stopcont.c tests/guest/g1b_stop.c

.PHONY: setup smoke-script-test perf-gate perf-gate-collect perf-gate-baseline perf-gate-bench perf-gate-self-test all apps build build-test aarch64-warning-check host-fmt-check script-check sop-coverage-test launcher-test linker-layout-test ut it posix-tool-test posix-fetch posix-audit posix-build posix-stage posix-baseline posix-run posix-report coverage-ut coverage-it coverage-host coverage-st coverage sop-coverage skt st test verify run clean clean-fxfs debug gdb qemu-icmp vm-launcher vm-launcher-restart help verus verus-mutation verus-coverage verus-final-summary verus-setup verus-syscall verus-kernel-objects verus-kernel-lowlevel verus-user-level verus-services campaign-summary-self-test guest-cases signal-wake-model signal-wake-broken-check

all: build

# First clone: nightly, QEMU, cross gcc, Verus, herd7, cbmc, cargo-llvm-cov.
setup:
	@./scripts/setup-dev.sh

# Build the kernel
build: guest-cases
	@case '$(SMROS_BUILD_JOBS)' in \
		''|*[!0-9]*|0*) echo "SMROS_BUILD_JOBS must be a positive integer" >&2; exit 1 ;; \
	esac
	@echo "SMROS build jobs: $(SMROS_BUILD_JOBS) (cargo -j $(SMROS_BUILD_JOBS), codegen-units $(SMROS_BUILD_JOBS))"
	@echo "Building SMROS kernel for $(TARGET)..."
	@if [ "$(TARGET)" = "aarch64-unknown-none" ]; then \
		RUSTFLAGS='$(AARCH64_RUSTFLAGS)' SMROS_LOGICAL_CPUS='$(SMROS_LOGICAL_CPUS)' CARGO_PROFILE_RELEASE_CODEGEN_UNITS='$(SMROS_BUILD_JOBS)' CARGO_PROFILE_DEV_CODEGEN_UNITS='$(SMROS_BUILD_JOBS)' cargo build --release --target $(TARGET) -j $(SMROS_BUILD_JOBS) $(CARGO_FEATURES); \
	else \
		SMROS_LOGICAL_CPUS='$(SMROS_LOGICAL_CPUS)' CARGO_PROFILE_RELEASE_CODEGEN_UNITS='$(SMROS_BUILD_JOBS)' CARGO_PROFILE_DEV_CODEGEN_UNITS='$(SMROS_BUILD_JOBS)' cargo build --release --target $(TARGET) -j $(SMROS_BUILD_JOBS) $(CARGO_FEATURES); \
	fi
	@if [ "$(TARGET)" = "riscv64gc-unknown-none-elf" ]; then \
		echo "Using RISC-V ELF payload directly for QEMU: $(KERNEL)"; \
	elif [ "$(TARGET)" = "x86_64-unknown-none" ]; then \
		echo "Using x86_64 PVH ELF payload directly for QEMU: $(KERNEL)"; \
	else \
		$(OBJCOPY) -O binary $(BUILD_DIR)/smros $(KERNEL); \
	fi
	@echo "Build complete: $(KERNEL)"

# Production build check used by the local test suite
build-test: build
	@if [ "$(TARGET)" = "aarch64-unknown-none" ]; then \
		python3 scripts/check-aarch64-link-layout.py '$(BUILD_DIR)/smros'; \
	fi

# AArch64 release build with every Rust warning promoted to an error
aarch64-warning-check:
	@$(MAKE) build-test ARCH=aarch64-unknown-none

# Formatting check for the host-side unit-test crate
host-fmt-check:
	@cargo fmt --manifest-path tests/host/Cargo.toml --check

# Shell syntax check for project scripts
script-check:
	@bash -n $(SHELL_SCRIPTS)

# Fixed-protocol host launcher tests
launcher-test:
	@PYTHONDONTWRITEBYTECODE=1 python3 scripts/test-smros-vm-launcher.py

# SOP four-way coverage fixtures. No llvm-cov and no QEMU.
sop-coverage-test:
	@PYTHONDONTWRITEBYTECODE=1 python3 scripts/test-sop-coverage.py
	@python3 scripts/sop-coverage.py --self-test

# Fake-QEMU tests for scripts/smoke-qemu.sh with the `make st` contract
smoke-script-test:
	@PYTHONDONTWRITEBYTECODE=1 python3 scripts/test-smoke-qemu.py

# Structured AArch64 ELF layout checker tests
linker-layout-test:
	@python3 scripts/test-check-aarch64-link-layout.py

# Host-side unit tests for pure helper logic
ut:
	@./scripts/run-host-unit-tests.sh --lib

# Host-side integration tests for cross-module test contracts
it:
	@./scripts/run-host-unit-tests.sh --test '*'

# Offline unit tests for the POSIX host tooling
posix-tool-test:
	@PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s scripts/posix/tests -v

# Fetch and validate the pinned Open POSIX Test Suite checkout
posix-fetch:
	@PYTHONDONTWRITEBYTECODE=1 python3 -m scripts.posix.cli fetch

# Audit the pinned source inventory and reviewed exclusions
posix-audit: posix-fetch
	@PYTHONDONTWRITEBYTECODE=1 python3 -m scripts.posix.cli audit --check

# Cross-build the reviewed test inventory for ARCH and publish its stage
posix-build: posix-audit
	@LC_ALL=C LANG=C PYTHONDONTWRITEBYTECODE=1 python3 -m scripts.posix.cli build --arch $(POSIX_ARCH)

# Verify the published guest stage against current pinned inputs
posix-stage: posix-build
	@PYTHONDONTWRITEBYTECODE=1 python3 -m scripts.posix.cli build --arch $(POSIX_ARCH) --verify-only

# Run the staged target's Linux reference under qemu-user
posix-baseline: posix-stage
	@sysroot="$${POSIX_SYSROOT:-/usr/$(POSIX_ARCH)-linux-gnu}"; \
	PATH="$(CURDIR)/.tools/qemu-user/current:$$PATH" \
	PYTHONDONTWRITEBYTECODE=1 python3 -m scripts.posix.cli baseline --arch $(POSIX_ARCH) --sysroot "$$sysroot"

# Isolated per-architecture POSIX disks keep FxFS overlays from mixing ABIs
target/posix/%/smros-fxfs.img:
	@mkdir -p "$(dir $@)"
	@echo "Creating POSIX FxFS disk image: $@"
	@qemu-img create -f raw "$@" $(FXFS_DISK_SIZE) >/dev/null

# Run the staged suite in SMROS under QEMU system emulation.
# Isolated Hermes host stages reuse the kernel the live guest already booted.
posix-run: posix-stage $(POSIX_DISK)
ifneq ($(SMROS_HERMES_ISOLATED),1)
	@$(MAKE) build ARCH=$(TARGET)
else
	@test -f '$(KERNEL)' || { echo "kernel image missing: $(KERNEL)" >&2; exit 1; }
endif
	@PYTHONDONTWRITEBYTECODE=1 python3 -m scripts.posix.cli run-smros --arch $(POSIX_ARCH) --qemu-memory "$${POSIX_QEMU_MEMORY}"

# Publish all seven report artifacts; quality evidence is optional and separate
posix-report:
	@manifest="$$(PYTHONDONTWRITEBYTECODE=1 python3 -c 'from scripts.posix.cli import posix_stage_path; print(posix_stage_path("$(POSIX_ARCH)") / "manifest.json")')"; \
	set -- --manifest "$$manifest" \
		--smros-results target/posix/$(POSIX_ARCH)/smros-run/results.ndjson; \
	if [ -f target/posix/$(POSIX_ARCH)/linux-reference/results.ndjson ]; then \
		set -- "$${@}" --linux-results target/posix/$(POSIX_ARCH)/linux-reference/results.ndjson; \
	fi; \
	if [ -n "$${POSIX_QUALITY_EVIDENCE}" ]; then \
		set -- "$${@}" --quality-evidence "$${POSIX_QUALITY_EVIDENCE}"; \
	fi; \
	set -- "$${@}" --out target/posix/$(POSIX_ARCH)/report; \
	PYTHONDONTWRITEBYTECODE=1 python3 -m scripts.posix.cli report "$${@}"

# cargo-llvm-cov HTML coverage for host unit tests
coverage-ut:
	@./scripts/run-host-coverage.sh ut

# cargo-llvm-cov HTML coverage for host integration tests
coverage-it:
	@./scripts/run-host-coverage.sh it

# cargo-llvm-cov HTML coverage for host unit tests (unique line-coverage gate)
coverage-host:
	@./scripts/run-host-coverage.sh host

# HTML report for the QEMU system smoke layer
coverage-st:
	@mkdir -p '$(ST_COVERAGE_DIR)'
	@$(MAKE) skt SMROS_ST_LOG='$(ST_COVERAGE_DIR)/smros-smoke-qemu.log'
	@./scripts/write-smoke-html-report.sh '$(ST_COVERAGE_DIR)/smros-smoke-qemu.log' '$(ST_COVERAGE_DIR)/index.html'

# Coverage and smoke summary for UT/IT/SKT layers. llvm-cov measures host UT;
# SKT remains a QEMU milestone smoke because guest line coverage is not wired.
coverage: coverage-host coverage-st

# UT/IT/ST/formal coverage for one SOP. SOP_RUN_DIR is the hermes run directory
# produced by typing `hermes test-all sop` in the guest. There is no QEMU
# fallback. FORMAL_LOG must be a make verus log from this HEAD with
# git_dirty=false; a different commit is formal=missing.
sop-coverage:
	@set -eu; \
	if [ -z "$(SOP_RUN_DIR)" ]; then \
		echo "sop-coverage: SOP_RUN_DIR is required. Type \`hermes test-all sop\` in the guest shell, then rerun with SOP_RUN_DIR=<that run directory>." >&2; \
		exit 2; \
	fi; \
	args="--run-dir $(SOP_RUN_DIR)"; \
	if [ -n "$(FORMAL_LOG)" ]; then \
		args="$$args --formal-log $(FORMAL_LOG)"; \
	fi; \
	python3 scripts/sop-coverage.py $$args

# QEMU smoke test (SKT): boot until the shell prompt and the smoke milestones.
# Hermes host stages set SMROS_HERMES_ISOLATED=1 so a second QEMU uses its own
# disk and does not rebuild over the kernel the live guest already mapped.
skt: $(FXFS_DISK)
ifneq ($(SMROS_HERMES_ISOLATED),1)
	@$(MAKE) build ARCH='$(TARGET)' QEMU_SMP='$(SMOKE_QEMU_SMP)' SMROS_FEATURES='$(SMROS_FEATURES)'
else
	@test -f '$(KERNEL)' || { echo "kernel image missing: $(KERNEL)" >&2; exit 1; }
endif
	@ARCH='$(TARGET)' QEMU_SYSTEM='$(QEMU_SYSTEM)' KERNEL_IMAGE='$(KERNEL)' QEMU_MACHINE='$(QEMU_MACHINE)' QEMU_CPU='$(QEMU_CPU)' QEMU_SMP='$(SMOKE_QEMU_SMP)' QEMU_MEMORY='$(SMOKE_QEMU_MEMORY)' QEMU_BLOCK_DEVICE='$(QEMU_BLOCK_DEVICE)' QEMU_NET_DEVICE='$(QEMU_NET_DEVICE)' FXFS_DISK='$(FXFS_DISK)' SMROS_ST_LOG='$(SMROS_ST_LOG)' ./scripts/smoke-qemu.sh

# System test (ST). Not the smoke test: its own guest runs testsc, bounded
# fuzzsc, one hermes random round, and the denied-kill probe.
st: $(FXFS_DISK)
ifneq ($(SMROS_HERMES_ISOLATED),1)
	@$(MAKE) build ARCH='$(TARGET)' QEMU_SMP='$(SMOKE_QEMU_SMP)' SMROS_FEATURES='$(SMROS_FEATURES)'
else
	@test -f '$(KERNEL)' || { echo "kernel image missing: $(KERNEL)" >&2; exit 1; }
endif
	@ARCH='$(TARGET)' QEMU_SYSTEM='$(QEMU_SYSTEM)' KERNEL_IMAGE='$(KERNEL)' QEMU_MACHINE='$(QEMU_MACHINE)' QEMU_CPU='$(QEMU_CPU)' QEMU_SMP='$(SMOKE_QEMU_SMP)' QEMU_MEMORY='$(SMOKE_QEMU_MEMORY)' QEMU_BLOCK_DEVICE='$(QEMU_BLOCK_DEVICE)' QEMU_NET_DEVICE='$(QEMU_NET_DEVICE)' FXFS_DISK='$(FXFS_DISK)' SMROS_ST_LOG='$(SMROS_ST_LOG)' \
		SMROS_ST_COMMANDS="$$(printf '%s\n' testsc 'fuzzsc seed=1 iterations=1' 'hermes random seed=1 iterations=1' 'hermes exec kill')" \
		SMROS_ST_REQUIRED_PATTERNS='=== Test Complete ===|[OK] syscall and POSIX fuzz completed|Hermes random campaign complete seed=1 iterations=1|Hermes denied forbidden command: kill|smros:/>' \
		./scripts/smoke-qemu.sh

# Fast local confidence suite; intentionally does not boot QEMU
test: host-fmt-check script-check sop-coverage-test launcher-test smoke-script-test linker-layout-test ut it posix-tool-test build-test

$(FXFS_DISK):
	@mkdir -p "$(dir $(FXFS_DISK))"
	@echo "Creating persistent FxFS disk image: $(FXFS_DISK)"
	@qemu-img create -f raw $(FXFS_DISK) $(FXFS_DISK_SIZE) >/dev/null

qemu-icmp:
	@./scripts/setup-qemu-icmp.sh --ensure

vm-launcher:
	@./scripts/start-smros-vm-launcher.sh

# Stop whatever is on port 7070 and start the on-disk launcher. `make run`
# keeps a reachable daemon, including one started before the current script.
vm-launcher-restart:
	@SMROS_VM_LAUNCHER_RESTART=1 ./scripts/start-smros-vm-launcher.sh

# Build SMROS guest ELF demos into host_shared/ (then rebuild the kernel).
apps: guest-cases
	@$(MAKE) -C src/user_level/apps smros

# Fail-closed guest cases. They land in host_shared/ and are embedded at /shared.
guest-cases:
	@mkdir -p host_shared
	@set -e; for src in $(GUEST_CASE_SRCS); do \
		base=$$(basename "$$src" .c); \
		echo "guest-cases: $$base.elf"; \
		$(GUEST_CC) $(GUEST_CFLAGS) -I tests/guest $(GUEST_LDFLAGS) -o "host_shared/$$base.elf" "$$src"; \
	done
	@echo "guest-cases: n6_pipe_smoke.elf"
	@$(GUEST_CC) $(GUEST_CFLAGS) -pthread $(GUEST_LDFLAGS) -o host_shared/n6_pipe_smoke.elf tests/guest/n6_pipe_smoke.c
	@echo "guest-cases: n6_smp_stress.elf"
	@$(GUEST_CC) $(GUEST_CFLAGS) -pthread $(GUEST_LDFLAGS) -o host_shared/n6_smp_stress.elf tests/guest/n6_smp_stress.c
	@echo "guest-cases: n6_zx_smoke.elf"
	@$(GUEST_CC) $(GUEST_ZX_CFLAGS) -o host_shared/n6_zx_smoke.elf tests/guest/n6_zx_smoke.c
	@set -e; for src in tests/guest/s7_*.c; do \
		base=$$(basename "$$src" .c); \
		echo "guest-cases: $$base.elf"; \
		$(GUEST_CC) $(GUEST_CFLAGS) -pthread $(GUEST_LDFLAGS) -lc -o "host_shared/$$base.elf" "$$src"; \
	done

# Run with QEMU (simple mode)
run: build $(FXFS_DISK) qemu-icmp vm-launcher
	@echo "Starting QEMU..."
	@$(QEMU_SYSTEM) \
		-M $(QEMU_MACHINE) \
		-cpu $(QEMU_CPU) \
		-smp $(QEMU_SMP) \
		-m $(QEMU_MEMORY) \
		-nographic \
		-kernel $(KERNEL) \
		-drive file=$(FXFS_DISK),if=none,format=raw,id=fxfs,cache=writethrough \
		-device $(QEMU_BLOCK_DEVICE) \
		-netdev user,id=smrosnet \
		-device $(QEMU_NET_DEVICE)
	@if [ "$${SMROS_SYNC_HOST_SHARED:-1}" != "0" ]; then ./scripts/sync-host-shared.py $(FXFS_DISK) host_shared || true; fi

# Run with QEMU (debug mode with logging)
debug: build $(FXFS_DISK) qemu-icmp vm-launcher
	@echo "Starting QEMU in debug mode..."
	@$(QEMU_SYSTEM) \
		-M $(QEMU_MACHINE) \
		-cpu $(QEMU_CPU) \
		-smp $(QEMU_SMP) \
		-m $(QEMU_MEMORY) \
		-nographic \
		-kernel $(KERNEL) \
		-drive file=$(FXFS_DISK),if=none,format=raw,id=fxfs,cache=writethrough \
		-device $(QEMU_BLOCK_DEVICE) \
		-netdev user,id=smrosnet \
		-device $(QEMU_NET_DEVICE) \
		-serial mon:stdio \
		-d int,cpu_reset \
		-D qemu.log
	@if [ "$${SMROS_SYNC_HOST_SHARED:-1}" != "0" ]; then ./scripts/sync-host-shared.py $(FXFS_DISK) host_shared || true; fi

# Run with GDB server
gdb: build $(FXFS_DISK) qemu-icmp vm-launcher
	@echo "Starting QEMU with GDB server on port 1234..."
	@$(QEMU_SYSTEM) \
		-M $(QEMU_MACHINE) \
		-cpu $(QEMU_CPU) \
		-smp $(QEMU_SMP) \
		-m $(QEMU_MEMORY) \
		-nographic \
		-kernel $(KERNEL) \
		-drive file=$(FXFS_DISK),if=none,format=raw,id=fxfs,cache=writethrough \
		-device $(QEMU_BLOCK_DEVICE) \
		-netdev user,id=smrosnet \
		-device $(QEMU_NET_DEVICE) \
		-S -s
	@if [ "$${SMROS_SYNC_HOST_SHARED:-1}" != "0" ]; then ./scripts/sync-host-shared.py $(FXFS_DISK) host_shared || true; fi

# Clean build artifacts
clean:
	@echo "Cleaning..."
	@cargo clean
	@rm -f $(KERNEL_AARCH64) $(KERNEL_RISCV64_IMG)
	@rm -f qemu.log
	@echo "Clean complete (kept $(FXFS_DISK))"

# Reset persistent FxFS disk image
clean-fxfs:
	@echo "Removing persistent FxFS disk image: $(FXFS_DISK)"
	@rm -f $(FXFS_DISK)

install-target:
	@echo "Installing Rust target $(TARGET)..."
	@rustup target add $(TARGET)

# Install local Verus toolchain used by the verification harness
verus-setup:
	@./scripts/setup-verus.sh

# Verify the first syscall proof harness with Verus
verus-syscall:
	@./scripts/verify-syscall-verus.sh

# Verify the kernel object proof harness with Verus
verus-kernel-objects:
	@./scripts/verify-kernel-objects-verus.sh

# Verify the kernel low-level proof harness with Verus
verus-kernel-lowlevel:
	@./scripts/verify-kernel-lowlevel-verus.sh

# Verify main.rs and user-level proof harness with Verus
verus-user-level:
	@./scripts/verify-user-level-verus.sh

# Verify the user-level services proof harness with Verus
verus-services:
	@./scripts/verify-services-verus.sh

# Audit src-to-Verus coverage classification and shared logic wiring
verus-coverage:
	@./scripts/audit-verus-coverage.sh

# Verify all currently wired Verus proof harnesses, then the mutation gate.
# `hermes test-all` runs this target as its verus stage.
verus: verus-syscall verus-kernel-objects verus-kernel-lowlevel verus-user-level verus-services verus-coverage verus-mutation campaign-summary-self-test verus-final-summary

# Last line of `make verus`. Fails closed on harness errors, a stale log,
# a missing label, any 未覆盖 file, or a mutation that survived.
verus-final-summary:
	@python3 scripts/verus-final-summary.py --self-test
	@python3 scripts/verus-final-summary.py

# Host check used by `hermes test-all`: missing finals, failures, and extra
# notify-gate lates must exit 1. A passing serial exits 0.
campaign-summary-self-test:
	@python3 scripts/summarize-hermes-campaign.py --self-test
	@bash scripts/test-hermes-result-line.sh
	@PYTHONDONTWRITEBYTECODE=1 python3 scripts/test-hermes-campaign-gate.py

# Negative: MUT_PRECHECK must drop a wake. The guest SKT of that kernel must fail.
# Isolated disk: never lock the live QEMU image. Isolated SKT must not rebuild
# the just-built broken kernel back to the default feature set.
signal-wake-broken-check:
	@./scripts/run-host-unit-tests.sh --lib --features signal_wake_broken
	@$(MAKE) build SMROS_FEATURES="signal_wake_broken secondary_sched_bringup"
	@set +e; \
	SMROS_ST_TIMEOUT=600 $(MAKE) skt \
		SMROS_HERMES_ISOLATED=1 \
		FXFS_DISK=target/smoke/signal-wake-broken-fxfs.img \
		SMROS_ST_LOG=target/smoke/signal-wake-broken.log; \
	status=$$?; $(MAKE) build; test $$status -ne 0

# Semantic check: each 已证明 function must have a body mutation Verus rejects.
verus-mutation:
	@python3 scripts/audit-verus-mutation.py

# Bounded check of the futex-word transitions, three-thread interleaving, and a
# negative run of the lost-wakeup slow path.
cbmc-futex:
	@mkdir -p verification/logs
	@{ \
		CBMC="$(CURDIR)/.tools/cbmc/current/cbmc"; \
		if [ ! -x "$$CBMC" ]; then echo "pinned CBMC missing: $$CBMC" >&2; exit 1; fi; \
		export PATH="$(CURDIR)/.tools/cbmc/current:$$PATH"; \
		command -v cbmc >/dev/null; \
		echo "utc=$$(date -u +%Y-%m-%dT%H:%M:%SZ)"; \
		echo "git_head=$$(git rev-parse HEAD)"; \
		echo "git_dirty=$$(if git status --porcelain --untracked-files=no -- . ':(exclude)verification/logs' | grep -q .; then echo true; else echo false; fi)"; \
		echo "This log stays in verification/logs/ and is not committed. A published copy is placed by hand under verification/evidence/<commit>/."; \
		echo "command=cbmc --cover cover src/user_level/apps/pthread_mutex_futex.c --function cbmc_futex_word -DCBMC -DCBMC_COVER --unwind 1 --bounds-check --pointer-check --signed-overflow-check --unsigned-overflow-check"; \
		"$$CBMC" --cover cover src/user_level/apps/pthread_mutex_futex.c \
			--function cbmc_futex_word \
			-DCBMC \
			-DCBMC_COVER \
			--unwind 1 \
			--bounds-check \
			--pointer-check \
			--signed-overflow-check \
			--unsigned-overflow-check; \
		rc=$$?; \
		echo "cbmc_exit=$$rc"; \
		echo "----- cbmc assertions -----"; \
		echo "command=cbmc src/user_level/apps/pthread_mutex_futex.c --function cbmc_futex_word -DCBMC --unwind 1 --unwinding-assertions --bounds-check --pointer-check --signed-overflow-check --unsigned-overflow-check"; \
		"$$CBMC" src/user_level/apps/pthread_mutex_futex.c \
			--function cbmc_futex_word \
			-DCBMC \
			--unwind 1 \
			--unwinding-assertions \
			--bounds-check \
			--pointer-check \
			--signed-overflow-check \
			--unsigned-overflow-check; \
		arc=$$?; \
		echo "cbmc_assert_exit=$$arc"; \
		cc -O2 -o /tmp/smros-mutex-model verification/futex/mutex_interleave.c; \
		echo "model_fixed:"; \
		/tmp/smros-mutex-model; \
		fixed=$$?; \
		echo "model_fixed_exit=$$fixed"; \
		cc -O2 -DBROKEN_SLOW_PATH -o /tmp/smros-mutex-model-bad verification/futex/mutex_interleave.c; \
		echo "model_broken:"; \
		/tmp/smros-mutex-model-bad; \
		broken=$$?; \
		echo "model_broken_exit=$$broken"; \
		if [ "$$rc" -ne 0 ] || [ "$$arc" -ne 0 ] || [ "$$fixed" -ne 0 ] || [ "$$broken" -eq 0 ]; then \
			echo "futex model gate failed"; \
			exit 1; \
		fi; \
	} > verification/logs/cbmc-futex.log 2>&1; \
	status=$$?; \
	tail -n 20 verification/logs/cbmc-futex.log; \
	python3 -c 'import pathlib,re,sys; t=pathlib.Path("verification/logs/cbmc-futex.log").read_text(); covered=re.findall(r"\*\* (\d+) of (\d+) covered", t); failed=re.findall(r"\*\* (0) of (\d+) failed", t); sys.exit(0 if ("3","3") in covered and failed and "cbmc_exit=0" in t and "cbmc_assert_exit=0" in t and "model_fixed_exit=0" in t and "model_broken_exit=1" in t else 1)' || exit 1; \
	exit $$status

# CBMC + herd7 gate for the SignalWait/SignalSuspend wakeup protocol.
# Mutant variants must be VERIFICATION FAILED; FIXED SUCCESSFUL.
# Missing herd7 is a failure.
signal-wake-model:
	@mkdir -p verification/logs
	@{ \
		export PATH="$(CURDIR)/.tools/herd7/current:$(CURDIR)/.tools/cbmc/current:$$PATH"; \
		echo "utc=$$(date -u +%Y-%m-%dT%H:%M:%SZ)"; \
		echo "git_head=$$(git rev-parse HEAD)"; \
		echo "git_dirty=$$(if git status --porcelain --untracked-files=no -- . ':(exclude)verification/logs' | grep -q .; then echo true; else echo false; fi)"; \
		echo "This log stays in verification/logs/ and is not committed."; \
		./scripts/run-signal-wake-model.sh; \
	} > verification/logs/signal-wake-model.log 2>&1; \
	status=$$?; \
	tail -n 40 verification/logs/signal-wake-model.log; \
	exit $$status

# Host stress of the contended futex mutex. Each run must finish and count exactly.
futex-stress:
	@mkdir -p verification/logs
	@cc -O2 -pthread -o /tmp/smros-pthread-mutex-futex src/user_level/apps/pthread_mutex_futex.c
	@{ \
		echo "utc=$$(date -u +%Y-%m-%dT%H:%M:%SZ)"; \
		echo "git_head=$$(git rev-parse HEAD)"; \
		echo "git_dirty=$$(if git status --porcelain --untracked-files=no -- . ':(exclude)verification/logs' | grep -q .; then echo true; else echo false; fi)"; \
		echo "This log stays in verification/logs/ and is not committed. A published copy is placed by hand under verification/evidence/<commit>/."; \
		fail=0; \
		for threads in 3 4 6 8; do \
			for run in $$(seq 1 20); do \
				out=$$(timeout 10s /tmp/smros-pthread-mutex-futex contended $$threads 100 2>/dev/null | tail -n 1); \
				expect=$$((threads * 100)); \
				got=$$(printf '%s\n' "$$out" | sed -n 's/.*counter=\([0-9]*\).*/\1/p'); \
				if [ "$$got" != "$$expect" ]; then \
					echo "FAIL threads=$$threads run=$$run line=$$out"; \
					echo "futex-stress failed"; \
					exit 1; \
				fi; \
				echo "PASS threads=$$threads run=$$run counter=$$got"; \
			done; \
		done; \
		if [ "$$fail" -ne 0 ]; then echo "futex-stress failed"; exit 1; fi; \
		echo "futex-stress passed runs=80"; \
	} > verification/logs/futex-stress.log 2>&1; \
	status=$$?; \
	tail -n 5 verification/logs/futex-stress.log; \
	exit $$status

# Full local confidence suite, including QEMU smoke and Verus
verify: test skt verus cbmc-futex signal-wake-model

# Show help

# ---------------------------------------------------------------------------
# perf-gate: performance + memory gate, parallel to `make verus` (docs/PERF_GATE.md).
# It never changes proof classification; it only compares measurements.
# Two profiles: smp1 (icount path length, hard timing rules) and smp4 (the
# skt configuration; icount timing advisory because vCPUs share the clock).
PERF_BASELINE ?= $(shell cat docs/perf-gate/baseline/CURRENT 2>/dev/null)
PERF_OUT ?= verification/logs/perf-gate/$(shell git rev-parse --short=7 HEAD)
PERF_PROFILES ?= smp1 smp4

perf-gate-bench:
	@benchmarks/perfgate_smros/build.sh

perf-gate-collect:
	@for p in $(PERF_PROFILES); do \
		PERF_SMP=$${p#smp} scripts/perf-gate/run.sh '$(PERF_OUT)'/$$p || exit $$?; \
	done

perf-gate: perf-gate-collect
	@test -n '$(PERF_BASELINE)' || { echo "perf-gate: no baseline (docs/perf-gate/baseline/CURRENT); run make perf-gate-baseline on master first" >&2; exit 2; }
	@rc=0; for p in $(PERF_PROFILES); do \
		python3 scripts/perf-gate/gate.py --profile $$p --baseline 'docs/perf-gate/baseline/$(PERF_BASELINE)'/$$p \
			--candidate '$(PERF_OUT)'/$$p --out '$(PERF_OUT)'/gate-$$p || rc=1; \
	done; exit $$rc

# Absolute limits only (stack budget, zero errors, capacity registry) on collected results.
perf-gate-self-test:
	@rc=0; for p in $(PERF_PROFILES); do \
		python3 scripts/perf-gate/gate.py --profile $$p --candidate '$(PERF_OUT)'/$$p --out '$(PERF_OUT)'/gate-self-$$p || rc=1; \
	done; exit $$rc

perf-gate-baseline: perf-gate-collect
	@sha=$$(git rev-parse --short=7 HEAD); for p in $(PERF_PROFILES); do \
		mkdir -p docs/perf-gate/baseline/$$sha/$$p; \
		cp '$(PERF_OUT)'/$$p/static.json '$(PERF_OUT)'/$$p/guest-icount.json '$(PERF_OUT)'/$$p/guest-mttcg.json '$(PERF_OUT)'/$$p/meta.json docs/perf-gate/baseline/$$sha/$$p/; \
	done; echo $$sha > docs/perf-gate/baseline/CURRENT; echo "perf-gate baseline -> docs/perf-gate/baseline/$$sha"

help:
	@echo "SMROS multi-architecture Kernel Makefile"
	@echo ""
	@echo "Targets:"
	@echo "  all       - Build the kernel (default)"
	@echo "  build     - Build the kernel (SMROS_FEATURES=... optional kernel crate features)"
	@echo "  build-test - Build the production kernel image as a test"
	@echo "  aarch64-warning-check - Build and link-check AArch64 with Rust warnings denied"
	@echo "  host-fmt-check - Check formatting for the host unit-test crate"
	@echo "  script-check - Check shell script syntax"
	@echo "  ut        - Run host-side unit tests for pure shared logic"
	@echo "  it        - Run host-side integration contract tests"
	@echo "  posix-tool-test - Run offline POSIX host-tool unit tests"
	@echo "  posix-fetch - Fetch and validate the pinned POSIX source (network)"
	@echo "  posix-audit - Audit pinned POSIX inventory and review ledgers"
	@echo "  posix-build - Cross-build and publish the POSIX stage for ARCH"
	@echo "  posix-stage - Build and verify the generated POSIX stage for ARCH"
	@echo "  posix-baseline - Run the target's Linux reference under qemu-user"
	@echo "  posix-run - Run the staged POSIX suite under QEMU/SMROS"
	@echo "  posix-report - Render seven POSIX report artifacts (optional POSIX_QUALITY_EVIDENCE=path)"
	@echo "  coverage-ut - Generate cargo-llvm-cov HTML for unit tests"
	@echo "  coverage-it - Generate cargo-llvm-cov HTML for integration tests"
	@echo "  coverage-host - Generate cargo-llvm-cov HTML for host unit tests"
	@echo "  coverage-st - Generate QEMU smoke HTML/log report"
	@echo "  coverage  - Generate host HTML coverage and run QEMU smoke"
	@echo "  sop-coverage - UT/IT/ST/formal SOP coverage (SOP_RUN_DIR= FORMAL_LOG=)"
	@echo "  skt       - Build and boot QEMU smoke test until required milestones and the smros:/> prompt appear"
	@echo "  st        - System test: testsc, fuzzsc, hermes random, denied kill"
	@echo "  test      - Run fast local tests (format + scripts + ut + it + offline POSIX tools + build-test)"
	@echo "  verify    - Run test + skt + all Verus proof harnesses"
	@echo "  apps      - Build guest ELF demos into host_shared/"
	@echo "  guest-cases - Build tests/guest fail-closed ELFs into host_shared/"
	@echo "  run       - Build and run with QEMU"
	@echo "  debug     - Run with QEMU in debug mode"
	@echo "  gdb       - Run with QEMU GDB server"
	@echo "  qemu-icmp - Persist/apply Linux host ICMP setup for QEMU user networking"
	@echo "  vm-launcher - Start the host daemon used by shell vm -c Linux launches"
	@echo "  vm-launcher-restart - Replace a running host daemon with this checkout"
	@echo "  clean     - Clean build artifacts, keeping $(FXFS_DISK)"
	@echo "  clean-fxfs - Remove the persistent FxFS disk image"
	@echo "  setup         - First-clone install: nightly, QEMU, cross gcc, Verus, herd7, cbmc"
	@echo "  verus-setup   - Install the pinned Verus toolchain locally"
	@echo "  verus-syscall - Verify the syscall proof harness with Verus"
	@echo "  verus-kernel-objects - Verify the kernel object proof harness with Verus"
	@echo "  verus-kernel-lowlevel - Verify the kernel low-level proof harness with Verus"
	@echo "  verus-user-level - Verify main.rs and user-level proof harness with Verus"
	@echo "  verus-services - Verify src/user_level/services proof slices with Verus"
	@echo "  verus-coverage - Audit src-to-Verus coverage classification"
	@echo "  verus-mutation - Require a failing Verus mutation for each 已证明 function"
	@echo "  verus     - Run all Verus harnesses, the coverage audit, and the mutation gate"
	@echo "  signal-wake-model - CBMC+herd7 gate for SignalWait/SignalSuspend wakeup"
	@echo "  perf-gate - Perf + memory gate vs docs/perf-gate/baseline/CURRENT (docs/PERF_GATE.md)"
	@echo "  perf-gate-baseline - Collect and record a perf-gate baseline for HEAD"
	@echo "  help      - Show this help message"
	@echo ""
	@echo "Usage:"
	@echo "  make          - Build the kernel"
	@echo "  make test     - Run unit tests and production build test"
	@echo "  make skt      - Run QEMU boot smoke test"
	@echo "  make st       - System test (not the skt smoke test)"
	@echo "  make verify   - Run unit, integration, build, QEMU smoke (skt), and Verus checks"
	@echo "  make run      - Build and run in QEMU"
	@echo "  make run SMROS_CPUS=8 - Boot 8 hardware CPUs (default); SMROS_CPUS=1 is single-core"
	@echo "  make run SMROS_BUILD_JOBS=8 - Build with 8 cargo jobs and codegen units"
	@echo "  make run ARCH=riscv64gc-unknown-none-elf - Run RISC-V64"
	@echo "  make run ARCH=x86_64-unknown-none - Run x86_64"
	@echo "  make debug    - Run QEMU with -d int,cpu_reset writing qemu.log"
	@echo "                  GNU make -d is not this target; it dumps implicit rules"
	@echo "  Quit QEMU with Ctrl+A then X"
	@echo "  make gdb      - Run with GDB server"
	@echo "  make clean    - Clean build outputs, keeping $(FXFS_DISK)"
	@echo "  make clean-fxfs - Remove $(FXFS_DISK)"
