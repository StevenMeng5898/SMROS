# Testing SMROS

SMROS uses layered tests because the kernel is a bare-metal multi-architecture
binary while much of its policy logic is pure Rust. The default production
target is ARM64/AArch64, and the same Makefile flow also builds and smokes the
RISC-V64 and x86_64 targets.

## Toolchain pins

The kernel nightly is `rust-toolchain.toml`. `.cargo/config.toml` turns on
`build-std`, so the pin is a nightly and includes `rust-src` plus
`aarch64-unknown-none`, `riscv64gc-unknown-none-elf`, and
`x86_64-unknown-none`. The channel is `nightly-2026-03-27`. That nightly's
compiler is `rustc 1.96.0-nightly (23903d01c 2026-03-26)`, LLVM 22.1.2, which
is the compiler recorded for the AArch64 EL0 fault results. The channel date
is the nightly release day, one day after the rustc commit date. `rustup show`
in the repository root installs it. `./scripts/setup-dev.sh` (or `make setup`)
does that, points the default toolchain at the same pin, and installs the
QEMU, cross-gcc, Verus, herd7, CBMC, and `cargo-llvm-cov` pieces below. That
file does not change Verus.

Verus is already pinned in `verification/verus-toolchain.env`:

```text
VERUS_RELEASE_TAG=release/0.2026.04.19.6f7d4de
VERUS_RELEASE_ID=0.2026.04.19.6f7d4de
VERUS_RUST_TOOLCHAIN=1.95.0-x86_64-unknown-linux-gnu
VSTD_CRATE_VERSION=0.0.0-2026-04-19-0121
```

`make verus` and `scripts/audit-verus-mutation.py` install that release through
`scripts/setup-verus.sh` and select it with `RUSTUP_TOOLCHAIN`. They do not
follow `rust-toolchain.toml`.

QEMU and the cross toolchains are the Ubuntu 24.04 packages. CI installs them
from that release's apt archive and does not build a private QEMU or a private
cross gcc. The packages that match the AArch64 EL0 fault results are:

```text
qemu-system-aarch64 8.2.2 (Debian 1:8.2.2+ds-0ubuntu1.18)
qemu-img 8.2.2 (Debian 1:8.2.2+ds-0ubuntu1.18)
aarch64-linux-gnu-gcc (Ubuntu 13.3.0-6ubuntu2~24.04.1) 13.3.0
GNU objcopy (GNU Binutils for Ubuntu) 2.42
```

Ubuntu 24.04 universe provides `cbmc 5.95.1`. That version is not pinned
in-tree.

```bash
sudo apt-get install qemu-system-arm qemu-system-misc qemu-system-x86 qemu-utils \
  gcc-aarch64-linux-gnu libc6-dev-arm64-cross binutils-aarch64-linux-gnu \
  gcc-riscv64-linux-gnu libc6-dev-riscv64-cross binutils-riscv64-linux-gnu
```

`qemu-system-arm` provides `qemu-system-aarch64`. `qemu-system-misc` provides
`qemu-system-riscv64`. `qemu-system-x86` provides `qemu-system-x86_64`.
`qemu-utils` provides `qemu-img`. AArch64 `make build` needs
`aarch64-linux-gnu-gcc` and `aarch64-linux-gnu-objcopy`. RISC-V64 POSIX and
guest builds need `riscv64-linux-gnu-gcc`. `make cbmc-futex` needs `cbmc` on
`PATH` (or `.tools/cbmc/current`) and a host `cc`. `make signal-wake-model`
needs `cbmc` and `herd7`. Missing `herd7` is a failure. Install a local copy
with `./scripts/setup-herd7.sh` (no root; builds herdtools7 7.58 into
`.tools/herd7/current` via a local opam switch).
`make futex-stress`
needs host `cc` with pthread. Neither C tool is pinned in-tree.

`make ut` and `make it` run `scripts/run-host-unit-tests.sh`, which `cd`s to
`/` before Cargo so the kernel `build-std` config is not applied. Those
targets therefore use the default `rustc`, not the directory pin. The CI jobs
set that default to the channel in `rust-toolchain.toml`.

## Generated files

`scripts/check-tracked-generated.sh` fails when a generated artifact is
tracked. Ignored run output is `verification/logs/**` except
`verification/logs/README.md`, `*.log` except `verification/evidence/**/*.log`,
`__pycache__/`, `*.py[cod]`, `*~`, `*.swp`, `*.swo`, `.DS_Store`, `Thumbs.db`,
`/target/`, `/kernel8.img`, `/kernel-riscv64.img`, and `/smros-fxfs.img`.
Published records already live under `verification/evidence/<commit>/`. No
test script writes that tree. `build.rs` stamps `SMROS_GIT_COMMIT` with
`git describe --always --dirty`, and the launcher preamble records
`git_dirty` plus `script_sha256` lines. Those look at tracked changes.
Ignored logs do not mark the tree dirty.

## POSIX Harness

The Open POSIX Test Suite workflow is documented in
`docs/POSIX_CONFORMANCE.md`. Its current milestone is infrastructure and a
failure baseline, not a POSIX certification or a claim of conformance
completion. Run the offline host-tool checks with:

```bash
make posix-tool-test
```

The network fetch, selected-target cross-build, qemu-user reference,
QEMU/SMROS run, and seven-artifact report are explicit `make posix-*` targets
and are not pulled into ordinary offline testing. The architecture order is
AArch64, then x86_64, then RISC-V64.

## Fast Unit Tests

Run:

```bash
make ut
```

This executes the host-side crate in `tests/host`. It tests pure shared logic
from the `*_logic_shared.rs` files on the Rust host target, including address
range validation, syscall guard logic, syscall bridge register/errno helpers,
kernel-object helpers, FIFO/socket/port/futex arithmetic, scheduler policy
helpers, low-level page-table helpers, hypervisor state helpers, log-level
helpers, and user-service/ELF metadata checks.

The host target is selected explicitly so the root `.cargo/config.toml` can keep
pointing normal builds at the bare-metal default target.

## Integration Tests

Run:

```bash
make it
```

This executes the Cargo integration tests in `tests/host/tests`. These tests
lock cross-module contracts that should agree across subsystems, such as
overflow-safe range arithmetic, FIFO/socket ring-buffer math, shared signal
updates, Linux/Zircon syscall-number routing boundaries, ELF mapping ranges
feeding fixed mmap checks, and Makefile/docs wiring for the test layers.

## Coverage Reports

Run:

```bash
make coverage-host
```

This runs `cargo llvm-cov --lib --fail-under-lines 87` for the host-side unit
tests (excluding `tests/host/src/lib.rs`) and writes the HTML report to:

```text
target/coverage/host/html/index.html
```

Use narrower reports when you want to inspect only one host layer:

```bash
make coverage-ut
make coverage-it
make coverage-st
```

Those write to `target/coverage/ut/html/index.html` and
`target/coverage/it/html/index.html`. `make coverage-st` writes the QEMU
serial smoke report to `target/coverage/st/index.html` and the raw serial log to
`target/coverage/st/smros-smoke-qemu.log`.

Run the full coverage/smoke view with:

```bash
make coverage
```

`make coverage` generates the host UT llvm-cov HTML report and the
QEMU `skt` smoke HTML/log report. The host report is hard-gated at 87% lines
(the 8fb5b9b floor; ratchet up, never down).
llvm-cov measures the Rust host tests; the QEMU `skt` layer is reported as
100% required-serial-milestone coverage when every boot milestone is found, not
guest line coverage. To get bare-metal guest line coverage, SMROS would need a
separate kernel/QEMU instrumentation path.

If `cargo-llvm-cov` is missing, install it with:

```bash
rustup component add llvm-tools-preview
cargo install --locked cargo-llvm-cov
```

## Hygiene Checks

Run:

```bash
make host-fmt-check
make script-check
```

`host-fmt-check` checks formatting for the host-side unit-test crate.
`script-check` runs `bash -n` over the shell scripts in `scripts/`.

## Kernel build parallelism

Kernel builds use `SMROS_BUILD_JOBS` for both Cargo's jobserver (`cargo -j`)
and the kernel crate's LLVM codegen units
(`CARGO_PROFILE_RELEASE_CODEGEN_UNITS` and `CARGO_PROFILE_DEV_CODEGEN_UNITS`).
The default is 4. `panic = "abort"`, `opt-level = "s"`, `lto = false`, and
incremental compilation stay as they are. Host tests in `tests/host` keep
their own Cargo profile; `make ut` and `make it` only pass `-j`.

`make build` prints the chosen value once:

```text
SMROS build jobs: 4 (cargo -j 4, codegen-units 4)
```

Override it for a build or a QEMU run:

```bash
make build SMROS_BUILD_JOBS=8
make run SMROS_BUILD_JOBS=8
```

`./scripts/build.sh` reads the same variable. `./scripts/run.sh` and
`./scripts/run-simple.sh` boot a kernel image that is already built.

## Build Test

Run:

```bash
make build-test
```

This checks that the production kernel still builds and emits `kernel8.img`.
By default that means `ARCH=aarch64-unknown-none`. To check the RISC-V64 or
x86_64 kernel build instead, run:

```bash
make build-test ARCH=riscv64gc-unknown-none-elf
make build-test ARCH=x86_64-unknown-none
```

The RISC-V64 build emits `target/riscv64gc-unknown-none-elf/release/smros`,
which QEMU loads directly as an ELF payload.
The x86_64 build emits `target/x86_64-unknown-none/release/smros`, which QEMU
loads as a PVH ELF payload.

## AArch64 Warning Gate

Run:

```bash
make aarch64-warning-check
```

This performs the optimized AArch64 kernel build and link-layout check with
Rust warnings promoted to errors. Normal AArch64 `make build` invocations use
the same policy. x86_64 and RISC-V64 warning policy is unchanged until their
separate cleanup milestones.

## Hermes smoke and SOP

`scripts/hermes-sop.sh --suite smoke` runs a full `hermes test-all` once each on
2 and then 4 vCPUs, with 10 random rounds and host `ut`/`it` every round.
Smoke always runs `posixtest all` (1600 tests) and does not run Verus.
The runner strips the serial CR before it compares `Hermes test-all result:`;
the regression test is `scripts/test-hermes-result-line.sh`.
`posixtest=skip` is rejected,
and the summary fails unless that phase is `selected=1600 pass=1600` with no
failures, unresolved results, timeouts, or launch errors.
`scripts/hermes-sop.sh --suite sop` runs 2, 4, and then 8 vCPUs with 10000
random rounds. Host `ut`/`it` run every 50 rounds. The 8-vCPU run refuses to
start unless `scripts/hermes-hostcheck.sh` says the machine is idle, and it
sets `vmc=off` so `vm -c` does not start another QEMU. After the last SOP
profile, `hermes-sop.sh` prints `SOP coverage` for Verus, CBMC, IT, UT, and
ST: one rate for the layer and one line per module. Verus uses the
已证明 share in `docs/VERUS_COVERAGE.md`. CBMC uses the futex cover count
and the signal-wake model. IT and UT are llvm-cov line coverage. ST is the
system-test serial milestones. `policy=rotate` cycles
`rr`, `edf`, `credit`, and `fair` only. `place=cpu0` is the default and is
temporary until EL0 placement is safe on more than one CPU; `place=rr` is
accepted but rotate does not switch half the rounds onto it. `--resume` keeps the
campaign FxFS image and asks the launcher to expect a guest reboot. The serial
log is copied into a gzip slice every 64 MiB. Neither suite was executed as
part of writing this section.

Before `hermes-sop.sh` starts QEMU (`boot-smp8-50.sh` for SOP, or
`run-hermes-campaign.sh` for either suite), it checks that
`host_shared/posixtest/manifest.tsv` has a `meta smros_commit` row equal to
`git rev-parse HEAD`, that `kernel8.img` exists, and that the kernel embeds
that same 40-character commit. When the plain manifest row is absent from
the kernel image, the check falls back to “kernel mtime is not older than
the manifest” plus `git rev-parse --short HEAD` inside the image. Success
prints `hermes-sop preflight OK stage=<7> head=<7> kernel_check=...` and
continues. Failure prints `hermes-sop preflight FAIL: ...` and
`hermes-sop preflight fix: make posix-build && make build` on stderr, exits
**3**, and does not start QEMU. Exit code 2 stays a usage error.
`sh scripts/hermes-sop.sh --preflight-only` runs only this check.
A non-empty `SMROS_POSIX_STAGE` is noted and is not otherwise handled.
`scripts/summarize-hermes-campaign.py` still rejects a disallowed POSIX
event with the bare token `posix-event-commit`. On that rejection it also
prints one stderr line,
`posix-event-commit detail: event=<7> head=<7> blocked-paths=<up to five non-allowlisted paths, then +N> fix="make posix-build && make build"`.

## System Smoke Test

Run:

```bash
make skt
```

This builds the kernel, starts QEMU in non-interactive mode, captures serial
output in `target/smros-smoke-qemu.log`, sends `testsc`, `fuzzsc seed=1
iterations=1`, `hermes random seed=1 iterations=1`, and `hermes exec kill`,
and passes when the syscall smoke and bounded fuzz complete, the safe campaign
completes, `kill` is denied, and the required boot milestones are seen.
Hermes owns the `reboot` skill (`hermes exec reboot`) and the `cmd` skill for
VM/Docker lifecycle commands; smoke does not execute them. When a Hermes campaign
does reboot, it persists `/data/hermes/tests/resume.cfg` and continues remaining
iterations after reset. The guest arms a host reboot cookie before PSCI reset;
boot consumes that cookie, so terminating QEMU and running `make run` again
drops the leftover checkpoint instead of continuing. Reboot-round host `ut`/`it`
jobs run after that resume once the guest network can reach the host launcher.
The ops catalog includes
`vm -c /shared/vm-demo.xml` so a nested GTK QEMU Linux window can appear during
`hermes test-all`. Campaign create waits until guest Linux boot OK, then
`vm -k linux-demo` recycles the nested QEMU process. If nested QEMU never
launched, the campaign skips the boot wait and still recycles. The Hermes skills
`ut`, `it`, `skt`, `fuzzing`, `reboot`, and `cmd` map onto this stack:
`make ut` and `make it` compile and run `tests/host`. `make posix-tool-test`
is the offline POSIX host-tool gate and does not replace those host tests.
`make skt` is the guest smoke test (SKT). `make st` is the system test: a
separate guest runs `testsc`, bounded `fuzzsc`, `hermes random seed=1
iterations=1`, and `hermes exec kill`, and it must see those four results.
Official POSIX remains host-controlled `make posix-run`.

`scripts/smoke-qemu.sh` (used by `make skt` and `make st`) also fails at once
on `[FAIL]`, `KERNEL PANIC`/`[PANIC]`, `fatal synchronous exception`, or
`[ERROR] System halted` anywhere in the serial log. When `testsc` is one of the
commands, its `=== Test Complete ===` only counts if the same section also has
the success-only `[MEM] after:` snapshot, because a Drop guard prints the banner
after an early `[FAIL]` return too. `make smoke-script-test` checks this with a
fake QEMU against the `make st` command list and patterns.

Run the constrained host-launcher protocol tests separately with:

```bash
make launcher-test
```

The protocol accepts a closed set of named jobs: per-iteration `ut` and `it`, plus once-per-campaign `el0`, `skt`, `st`, `posix-tool-test`, `posix-fetch`, `posix-audit`, `posix-build`, `posix-stage`, `launcher-test`, `verus`, `cbmc-futex`, `signal-wake-model`, `futex-stress`, and `sop-coverage`. `sop-coverage` takes no path and no command text; it reads `target/hermes-tests/sop-coverage-context.json` written by the host runner. `make posix-run`, `make posix-report`, and `make posix-baseline` stay host commands outside this set. It still rejects arbitrary command text. `SMROS_TEST_RUN` returns a token immediately and `SMROS_TEST_STATUS` is polled until the host job finishes, so a long `make ut` cannot stall the guest TCP stack. Guest `tcp_connect` always honors its deadline even when leftover virtio RX frames keep arriving, and it RSTs leftover IPv4 TCP frames (including unmatched SYN-ACKs) so ARM64 slirp delayed packets cannot hang a later host-job handshake. ARM64 `arm_at_nanoseconds` rewrites CNTP_CVAL when the cached compare is already behind CNTPCT, because GICv3/TCG will not raise a new edge from a stale past deadline. Lone-thread `yield_now()` programs a 1ms CNTP wakeup, restores IRQs with ISB, then DSB/ISB/WFI so ARM64 TCG can retire virtio completions and advance CNTPCT. Memory Syscall Test component launchers keep a live TTBR0 instead of installing 0, leftover exception VMARs are closed, leftover virtio RX is drained before host `ut`/`it`, leftover launchers ERET into a user-mapped SVC trampoline at `0x10000000` instead of kernel `.text` (ARM64 UXN/`ESR=8200000e`), and ARM64 `wait_for_event()` WFI so leftover EL0 threads cannot freeze CNTPCT after `testsc`. Failed `it` summaries ignore Make `Leaving directory` lines, including as the last fallback line, and read combined stdout/stderr. `hermes test-all` runs its
native check once, then mandatory `testsc` while the shell thread still owns a Linux brk, then `posixtest all` and `sectest all` (including `sectest undef`, one case id, and a check that every sectest id ran) once while `/dev/shm`
is mode `040755`, then the seven guest ELFs under `tests/guest/` (`f1_seccomp`, `f2_landlock`, `f3_pkey`, `f4_iouring`, `f5_ptrace`, `g1_stopcont`, `g1b_stop`) with exit code 0 required. It then runs one random operation and the `ut`/`it` host jobs in
every iteration. The full POSIX suite is not repeated inside the iteration loop
because it is about 127k scheduler ticks. After the iterations, host stages run once through the launcher: `tests/security/aarch64/run_el0_cases.py`, `make skt`, `make st`, `make posix-tool-test`, `posix-fetch`, `posix-audit`, `posix-build`, `posix-stage`, `make launcher-test`, and `make verus`. `skt` and `st` use `SMROS_HERMES_ISOLATED=1` and a private FxFS image so they do not rebuild over the kernel the live guest has mapped. `make posix-run` and `make posix-report` are not campaign stages: each boots another SMROS to execute the same manifest the opening `posixtest all` already ran, and that second guest's serial protocol cannot share the campaign VM. `make posix-baseline` is also a host command, not a campaign stage: it runs the staged ELF under qemu-user against host glibc. It copies `lib/libsmros-posix-compat.so` from the stage `posix-build` produced into its runtime snapshot; the toolchain sysroot is required for `ld-linux`, `libc`, and `libgcc`. The runner does not set `LD_PRELOAD`. The published `pthread_cond_init/1-3` `LD_DEBUG=bindings` log binds `pthread_cond_*` to `libc.so.6`, so this host baseline does not cover the compat library's `pthread_cond_*` and must not be cited as that coverage. `make posix-baseline` exits non-zero unless every reference test passes. Bounded `fuzzsc seed=1 iterations=1 time=1` then runs in the guest. The
`shm-mode` phase runs another bounded `fuzzsc seed=1 iterations=1 time=1` and requires
`/dev/shm` to still be mode `040755`. Setattr of `/`, `/dev`, and `/dev/shm`
rejects any other mode, so `fuzzsc` cannot persist mode `0777` and leave a
later `posixtest all` unresolved. `posixtest=skip`, `sectest=skip`, and `<stage>=skip` omit that stage; the default runs every stage. A missing guest ELF, a launcher that cannot run a host stage, or a missing Verus toolchain is a failure. A coverage audit that stops `make verus` is an ordinary Verus failure, not `UNAVAILABLE`. The host summary must contain `Host stage PASS VERUS-SUMMARY_..._status=PASS`. Phase counts are stored in the reboot checkpoint
and in `/data/hermes/tests/latest.log`. Any new test item must also be orchestrated into `hermes test-all` in the same change.
The default catalog already includes LVGL, QML, syscall
smoke, POSIX canaries, and ops APIs. Its positive `iterations=<n>` value therefore controls both
the guest operations and the number of `ut` and `it` requests. Reports keep
aggregate totals and no more than 64 round details. Host logs are bounded
under `target/hermes-tests/`.

Useful overrides:

```bash
SMROS_ST_TIMEOUT=180 make skt
SMOKE_QEMU_SMP=1 SMOKE_QEMU_MEMORY=2G make skt
SMROS_ST_LOG=/tmp/smros.log make skt
SMROS_ST_REQUIRED_PATTERNS='[OK] Kernel initialized successfully!|smros:/>' make skt
make skt ARCH=riscv64gc-unknown-none-elf
make skt ARCH=x86_64-unknown-none
make skt ARCH=aarch64-unknown-none QEMU_CPU_AARCH64=cortex-a57
```

`make skt` requires `qemu-img` plus the QEMU system binary for the selected
architecture: `qemu-system-aarch64` for ARM64 or `qemu-system-riscv64` for
RISC-V64, or `qemu-system-x86_64` for x86_64.

## SOP coverage (UT, IT, ST, formal)

`make sop-coverage` prints four class lines and one final machine line:

```text
SOP-COVERAGE-UT ut=<line%>% ut_lines=<covered>/<total> ...
SOP-COVERAGE-IT it=<line%>% ...
SOP-COVERAGE-ST st=<case%>% st_cases=<passed>/<registered> st_syscalls=<hit>/<registered> note=not-guest-kernel-line-coverage ...
SOP-COVERAGE-FORMAL formal=<%>% formal_cov=proved:..,pending:..,tcb:..,assumed:..,oos:..,uncovered:.. ...
SOP-COVERAGE ut=<%>% it=<%>% st=<%>% formal=<%>% status=PASS|FAIL log=<coverage.log> report=<coverage.md>
```

Any missing class is the literal `missing`, `status=FAIL`, and the make target exits non-zero. `formal=FAIL` is used when `VERUS-SUMMARY` is not `status=PASS`. UT keeps the existing 87% host-lib line floor. IT, ST, and formal have no floor yet.

| Class | Figure | Source |
| --- | --- | --- |
| UT | llvm-cov lines of `src/` from `cargo llvm-cov --lib`, ignoring `tests/host/src/lib.rs`. Regions and functions are printed beside the line rate. | `SOP_RUN_DIR` is not used. |
| IT | Same line rate from `cargo llvm-cov --test '*'`. That selects integration-test targets only, matching `make it`. It does not include the lib unit tests. | Same ignore rule. No floor; the number is a baseline. |
| ST | Case coverage: posixtest pass/selected + sectest pass/registered + guest pass/registered + post-guest el0/skt/st. This is not guest kernel line coverage. The serial `git_head` must match `HEAD` with `git_dirty=false`, the banner must be `suite=sop` at the SOP default iteration count, and posixtest/sectest counts must match the registrations read from source. A mismatch is `st=missing reason=...`. `st_syscalls` is `unmeasured reason=no-syscall-trace` unless the serial contains `PosixCoverageTracker` output. | `SOP_RUN_DIR=<hermes run dir>` (`serial.log` + `post-guest.log`). Without `SOP_RUN_DIR` the target exits 2 and tells you to type `hermes test-all sop` first. There is no QEMU fallback. |
| Formal | `proved / (proved+pending+tcb+assumed+uncovered)`. `oos` is not in the denominator. File-level 已证明 ratio counts `src/` and `verification/` only. CBMC (`formal_cbmc`) is printed beside the main number, and as its own `formal_cbmc=missing reason=...` line when the log is absent. It does not change `status`. | `FORMAL_LOG=<make verus log>`. The log must contain `git_head` matching `HEAD`, `git_dirty=false`, `errors=0`, and `status=PASS`. |

Artifacts: `target/coverage/sop/<UTC>-<short sha>/{coverage.log,coverage.json,coverage.md}`. Paste `coverage.md` into the SOP report and attach `coverage.log`. The report template is `docs/SOP_REPORT_TEMPLATE.md`. Coverage checks are the cases in `scripts/test-sop-coverage.py` and `scripts/test-smros-vm-launcher.py`.

`suite=sop` (guest `hermes test-all sop`, after post-guest el0/skt/st) runs the closed launcher job `sop-coverage` and the summarizer prints `Hermes test-all coverage ut=… it=… st=… formal=… status=…`. A missing or failing line means the SOP summary cannot be PASS (`coverage-missing`). `suite=smoke` does not consult the line. `scripts/hermes-sop.sh --suite sop` calls `make sop-coverage` instead of booting another QEMU for the old milestone dump.

```bash
make sop-coverage-test
make sop-coverage SOP_RUN_DIR=target/hermes-sop/smp8 FORMAL_LOG=target/hermes-tests/verus.log
```

## Verification Harnesses

Run all currently wired Verus proof harnesses, the coverage audit, and the
mutation gate. The gate is also `make verus-mutation`. `hermes test-all` runs
it as the existing `verus` stage.

```bash
make verus
```

Run logs are local and gitignored. `make futex-stress`, `make cbmc-futex`,
`make signal-wake-model`, and `make verus` write under `verification/logs/`. `make ut`, `make it`, and
`make skt` write under `target/` (`target/host-tests/`,
`target/smros-smoke-qemu.log`). `scripts/run-hermes-campaign.sh` writes
`target/hermes-campaign-serial.log`. POSIX fetch, stage, build, and baseline
write under `target/posix/`. None of those paths are committed. A published
record of one commit lives under `verification/evidence/<commit>/`, and no
run writes that tree. See `verification/logs/README.md` and
`verification/evidence/README.md`.

Run the fast local confidence suite:

```bash
make test
```

`make test` runs scoped formatting checks, script syntax checks, the fake-QEMU `smoke-script-test`, unit tests,
integration tests, the offline `posix-tool-test`, and the kernel build test. It
intentionally does not fetch sources, cross-build the POSIX suite, run
qemu-user, or boot QEMU, so it stays suitable for quick local and CI checks.
Use `make skt` for the boot-level smoke test, or `make verify` for unit tests,
integration tests, build, system smoke, and Verus verification.

## Test Layers

- Hygiene: host-test formatting and shell syntax checks.
- UT: host unit tests for deterministic pure logic.
- IT: host integration tests for cross-module contracts and test-layer wiring.
- POSIX tool tests: offline Python tests for source, audit, build, runner, and
  report contracts. See `docs/POSIX_CONFORMANCE.md` for the full workflow.
- Coverage: `cargo-llvm-cov` HTML heatmaps for host UT coverage plus an
  optional QEMU smoke run through `make coverage`.
- Build test: production `aarch64-unknown-none` release build plus raw image by
  default; use `ARCH=riscv64gc-unknown-none-elf` for the RISC-V64 ELF payload or
  `ARCH=x86_64-unknown-none` for the x86_64 PVH ELF payload.
- SKT: QEMU boot smoke test that validates the selected architecture's serial
  boot path reaches required milestones and the shell.
- Verus: proof harnesses for selected syscall, kernel-object, low-level,
  user-level, and service logic.

`make skt` sends `testsc`, bounded `fuzzsc`, `hermes random seed=1
iterations=1`, and `hermes exec kill`.

## GitHub Actions

`.github/workflows/ci.yml` runs on push, pull request, a nightly schedule, and
`workflow_dispatch`. Each job ends with `git status --porcelain` empty.

| Job | Command | When |
| --- | --- | --- |
| `clean-tree` | `bash scripts/check-tracked-generated.sh` | every run |
| `build` | `make build` | every run |
| `make ut` | `make ut` | every run |
| `make it` | `make it` | every run |
| `make skt` | `make skt` | nightly schedule and `workflow_dispatch` |
| `Verus and mutation gate` | `make verus` | every run |

`make verus` is the Verus job. It runs the wired harnesses, the coverage
audit, `scripts/audit-verus-mutation.py`, and
`scripts/summarize-hermes-campaign.py --self-test`.

## Outside GitHub Actions

These need a guest, a long QEMU run, or a tool the workflow does not install.
They are not given a passing stub in CI. Run them on a host that already has
the pins above. After each command, `git status --porcelain` must be empty.

Futex model:

```bash
make futex-stress
make cbmc-futex
```

`make futex-stress` passes when the log ends with `futex-stress passed runs=80`.
`make cbmc-futex` passes when the log contains `** 3 of 3 covered`, a
`** 0 of N failed` line, `cbmc_exit=0`, `cbmc_assert_exit=0`,
`model_fixed_exit=0`, and `model_broken_exit=1`.

```bash
make signal-wake-model
```

`make signal-wake-model` needs `cbmc` and `herd7`. Missing `herd7` fails the
target. CURRENT, TIMER, MUTANT_A, and MUTANT_C must print `VERIFICATION FAILED`;
FIXED must print `VERIFICATION SUCCESSFUL`. The current litmus is `Sometimes`
and the fixed litmus is `Never`.

In-guest POSIX, sectest, and the Hermes campaign share one boot. Start the
host launcher first. The campaign default is 100 iterations. The guest runs
`posixtest all` and `sectest all` once, then the iteration loop. The launcher
must stay up so the per-iteration `ut` and `it` jobs have a host to call.

```bash
make build
./scripts/start-smros-vm-launcher.sh
./scripts/run-hermes-campaign.sh
```

The campaign script prints the summary lines it found. A passing run prints
both of these, and the POSIX progress line in the serial log has
`pass=1600 fail=0 unresolved=0` and `timeout=0`:

```text
Hermes test-all summary posixtest=1600/1600 fail=0 sectest=106/0/0/0 overall=PASS
Hermes test-all result: PASS
```

`sectest` has no host Make target. `hermes test-all` runs `sectest all`,
`sectest undef`, and one case id. The required guest line is:

```text
SECTEST SUMMARY pass=106 fail=0 xfail=0 xpass=0
```

At the `smros:/>` prompt the same probe is `sectest all`.
`cap audit` is in the Hermes campaign catalog; `cap-arena-audit` is the deterministic audit.

`make posix-run` is the separate host-controlled QEMU campaign for the staged
Open POSIX suite. It is not a Hermes stage. `docs/POSIX_CONFORMANCE.md` has
the fetch, stage, and report commands. The in-guest gate remains
`posixtest all` at 1600/1600.
