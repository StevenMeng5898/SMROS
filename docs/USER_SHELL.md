# User Shell: Current Integration

This document summarizes how the current shell is wired into the kernel.

For the `src/kernel_objects/` layout and object responsibilities, see `docs/KERNEL_OBJECTS_DIRECTORY.md`.

## Current Shell Status

The shell lives in `src/user_level/services/user_shell.rs`.

Important reality:

- the banner says `SMROS User-Mode Shell v0.5.0`
- the live shell currently runs as an EL1 scheduler thread
- it is not yet an isolated EL0 process

The `posixtest` command is the guest endpoint for the staged Open POSIX Test
Suite harness. The current milestone is infrastructure and a failure baseline,
not a POSIX certification. Host preparation, exact commands, evidence rules,
and limitations are in `docs/POSIX_CONFORMANCE.md`.

## Shell Startup Path

The current startup path is:

```text
kernel_main()
  -> start_user_shell()
  -> scheduler().create_thread_on_cpu(shell_thread_wrapper, "user_shell", Some(0))
  -> start_first_thread()
  -> UserShell::run()
```

`start_user_shell()` logs shell startup, creates the thread, and leaves the actual handoff to the scheduler.

## Shell Command Set

The shell currently registers these commands:

- `help`
- `version`
- `ps`
- `top`
- `meminfo`
- `components`
- `fxfs`
- `drivers`
- `ddk`
- `ifconfig`
- `dns`
- `dhcp`
- `ping`
- `curl`
- `ftp`
- `tls`
- `pwd`
- `ls`
- `cd`
- `cd..`
- `mkdir`
- `write`
- `cat`
- `cp`
- `mv`
- `rm`
- `run`
- `vi`
- `mount`
- `share`
- `svc`
- `docker`
- `hermes`
- `lvgl`
- `qml`
- `uptime`
- `dhrystone`
- `sched`
- `ipi`
- `smp`
- `sigstress`
- `vm`
- `loglevel`
- `kill`
- `testsc`
- `sectest`
- `posixtest`
- `fuzzsc`
- `echo`
- `clear`
- `reboot`
- `exit`

## How The Shell Talks To The Kernel

The current shell is tightly coupled to kernel internals.

### Direct Kernel Calls

The shell directly uses:

- `process_manager()` for `ps`, `top`, `kill`
- `scheduler::scheduler()` for `top` and `uptime`
- `PageFrameAllocator` for `meminfo`
- many `crate::syscall::sys_*()` helpers inside `testsc`
- in-process `sys_write()` for the first write smoke call

### Direct Serial Access

The shell:

- writes output through `Serial`
- reads input by polling PL011 MMIO registers directly

This is another reason it should be considered a kernel shell in the current tree.

## Command Behavior Notes

### `drivers` / `ddk`

`drivers` prints the user-space device tree, Linux DDK registry (modules, buses, char devices), and bound drivers. `ddk` summarizes the DDK; `ddk hello` reads the Linux misc hello demo; `ddk edu` shows the QEMU EDU PCI ident.

### `posixtest`

The current shell forms are:

```text
posixtest all
posixtest group <group>
posixtest api <api>
posixtest test <test-id>
posixtest status
```

The command reads the checksummed manifest staged at
`/shared/posixtest/manifest.tsv`, permits only one serialized run, launches
reviewed staged guest binaries, and emits versioned serial events for the host
controller. `status` reports the active/completed counts without starting a
campaign. It includes selected-test, API, and group completion/pass ratios with
two-decimal percentages. A missing/invalid manifest, empty selection, launch
error, or infrastructure error is reported explicitly. Direct `testsc`, Rust,
and model tests never count as POSIX passes; see `docs/POSIX_CONFORMANCE.md` for
the denominators and current execution limitations.

The runner prints live selection coverage as ordinary serial text alongside
the versioned events:

```text
posixtest: selection tests=1598 apis=185 groups=9 interval=25 scope=selected
posixtest: progress tests=25/1598 (1.56%) apis-complete=3/185 (1.62%) apis-pass=2/185 (1.08%) groups-complete=0/9 (0.00%) groups-pass=0/9 (0.00%) pass=23 fail=1 unresolved=1 unsupported=0 untested=0 launch-errors=0 scope=selected
```

Progress is printed after every 25 completed tests, whenever an API completes,
and at suite completion. `apis-complete` and `groups-complete` require terminal
results for every selected test in that unit. `apis-pass` and `groups-pass`
also require every selected result to pass. The `scope=selected` marker means
these ratios describe only the current filter. This selection coverage
does not prove POSIX compliance.

### `testsc`

`testsc` is a smoke test command, not a complete ABI validator.

It currently:

- attempts a write-style smoke call through in-process `sys_write()`
- directly exercises Linux process/time calls
- directly exercises Linux memory calls and memory accounting
- directly exercises Zircon VMO/VMAR, handle/object, signal/wait, port, channel, socket, FIFO, futex, process/thread, time/debug/system/exception, and hypervisor helpers
- directly exercises Linux signal, IPC, networking, misc, file, directory, fd, poll, and stat helpers
- directly checks the minimal component framework, FxFS-shaped object-store paths, `/svc` fixed-message IPC, and the Linux DDK hello/dummy demos
- runs compatibility-app, Docker/runc, Gemma, Hermes, LVGL, and Qt/QML cluster smoke checks

So it mixes the future-facing syscall helper path with direct kernel function calls.

### `dhrystone`

`dhrystone [runs-per-core]` runs a native shell Dhrystone 2.1 port derived from
the BYTE UnixBench `dhry_1.c`, `dhry_2.c`, and `dhry.h` benchmark code. The
default is `50000` runs per core.

The command reports:

- measured per-core Dhrystones per second
- projected aggregate Dhrystones per second for the currently online logical CPUs
- per-core and aggregate DMIPS, using the usual Dhrystone divisor of `1757`

Current ARM64 boot PSCI-starts the configured hardware CPUs (`SMROS_CPUS`).
Dhrystone still runs one worker and projects the aggregate from the online
count; it is not yet a true parallel worker benchmark.

### `sched`

`sched` shows the active scheduler policy, active thread count, tick count, time
slice, and trace-buffer fill level. `sched stat` prints the PR-A1 secondary-CPU
probe: per-CPU `secondary_timer_irqs` and `secondary_schedule_on_cpu` counts
(CPU0 is omitted). `sched set <rr|edf|credit|fair>` switches
between round-robin, earliest-deadline-first, credit, and weighted fair
scheduling. `sched slice <thread_id> <ms>` sets the configured time slice in
milliseconds for one scheduler thread. Values are rounded up to the scheduler
tick, currently 10 ms. `sched credit <thread_id> <credit>` sets a thread's
credit scheduler budget. `sched cpu <thread_id> <cpu|any>` pins a thread to one
logical CPU or clears the pin. `sched priority <thread_id> <priority>` sets one
thread's scheduler priority; higher numeric priority preempts lower-priority
running work, while the selected scheduling policy orders threads within the
same priority class. `sched test` runs the scheduler policy self-test.

`sched sample [workers]` creates that many bounded scheduler worker threads,
capped by available thread slots. The sample workers are mapped across available
logical CPUs, so `sched perfetto [samples]` exports CPU tracks with distinct
worker thread slices to `/shared/trace.pftrace`, a native Perfetto protobuf
trace file.

### `ipi`

`ipi ping <cpu> [count]` sends resched SGIs to one CPU. The default count is
1000 and the maximum is 10000. The command prints `sent`, `recv`, and `lost`.
Hermes campaigns run `ipi ping 1` and require `lost=0`.

### `smp`

`smp [-cores <n>] [-round <n>]` creates `2 × cores` unpinned kernel threads that
each claim a shared owner word, spin, release, and `yield_now()`. `-cores 0`
or omitting `-cores` uses every online CPU. `-round` defaults to 1000. It prints
`smp cores=N round=M violations=0 result=PASS` when no thread ran on two CPUs.

### `sigstress`

`sigstress <case> [iterations]` runs cross-core wait/wake cases
(`wake_xcpu`, `sigwait`, `sigsuspend`, `timer`, `storm`, or `all`).
Each case prints one line:
`sigstress case=<case> cpus=<n> iters=<N> sent=<s> recv=<r> pending=<p> lost=<s-r-p> timeouts=<t> result=PASS|FAIL|SKIP`.
Single-CPU and gated-secondary builds print `result=SKIP`.

### `vm`

`vm -c <config.xml>` starts or refreshes a modeled VM from an FxFS XML config.
The parser recognizes `<name>`, `<cpu>`, `<memory>`, `<priority>` or
`<realtime_priority>`, and `<restart>` tags, plus simple attributes such as
`<vm name="plc-a">`, `<cpu time_slice_us="1000" priority="80">`,
`<memory bytes="67108864">`, and `<restart policy="on-crash" limit="3">`.
If the config also includes a `<linux kernel="...">` tag, `vm -c` asks the
host-side launcher daemon to open a separate QEMU window and boot that Linux
kernel. `make run`, `make debug`, and `make gdb` start the host daemon
automatically for the Makefile architecture targets. `make vm-launcher`
keeps a daemon that is already listening only when its PING fingerprint
matches `scripts/smros-vm-launcher.py` (script sha256, git HEAD, and dirty
flag). After `git pull`, run `make vm-launcher-restart` if a guest host-job
summary still looks like an older launcher. The legacy
`scripts/run.sh` and `scripts/run-simple.sh` helpers also start it, but those
helpers are ARM64-only. For a manual QEMU
boot, start it yourself first:

```text
scripts/smros-vm-launcher.py
```

The daemon listens on TCP port `7070` and resolves relative kernel/initrd/disk
paths from the repository root. The guest reaches it through QEMU user
networking at `10.0.2.2`. The autostart wrapper writes
`smros-vm-launcher.log`; if `vm -c` reports `launcher denied request`, check
that log for the missing kernel, initrd, disk path, or early nested-QEMU exit.
Successful launches also print a per-VM log such as
`target/vm-launcher/linux-demo.log`; the launcher waits through a short startup
stability window and retries transient early QEMU exits before returning
`host_qemu_pid=...`, so immediate QEMU startup failures are reported instead of
being mistaken for a booted VM.

If the guest network transport is not ready, `vm -c` still starts the modeled
VM and reports `host launch=unavailable`. The normal ARM64/RISC-V64 QEMU paths
use VirtIO-MMIO networking, and the x86_64 QEMU path uses VirtIO-PCI networking,
so that fallback should only appear when the selected NIC transport failed to
bind.

FxFS installs boot-time samples at `/config/vm-demo.xml` and
`/config/vm-demo2.xml`. VM names must be unique while running because the guest
model and host launcher use the `<vm name="...">` value as the lifecycle key.
The first sample is:

```xml
<vm name="plc-demo">
  <cpu time_slice_us="1000" priority="80"></cpu>
  <memory bytes="67108864"></memory>
  <restart policy="on-crash" limit="3"></restart>
  <linux kernel="host_shared/linux/Image"
         initrd="host_shared/linux/initrd.img"
         append="console=ttyAMA0 root=/dev/ram0 rw rdinit=/init"></linux>
  <qemu machine="virt" cpu="cortex-a57" smp="1"
        memory="512M" display="gtk" serial="vc"></qemu>
  <launcher port="7070"></launcher>
</vm>
```

Start it with:

```text
vm -c /config/vm-demo.xml
```

Start both samples with:

```text
vm -c /config/vm-demo.xml
vm -c /config/vm-demo2.xml
vm -s
```

`vm -k <VM-name>` force-stops the named VM and closes its modeled guest/VCPU
handles. This is a hard stop intended to keep a failing VM from consuming
critical real-time scheduler budget. If the VM was launched through the host
daemon, `vm -k` also asks that daemon to terminate the nested QEMU process.

Each started VM also creates a process-manager entry named `vm:<VM-name>`, so
`ps` and `top` show it alongside `init` and other user-space process records.
Force-stopping the VM terminates that visible process entry.

`vm -s` prints the hypervisor daemon monitor snapshot: VM states, fixed
memory allocation, CPU time-slice budget, real-time priority, restart policy,
fault-domain count, forced kill count, auto-restart count, and the modeled
monitoring latency target of less than 100 microseconds. The table includes
the SMROS process PID and the host QEMU PID when a real nested QEMU launch is
active.

### `fuzzsc`

`fuzzsc [seed] [iterations]` is a syzkaller-inspired syscall fuzzer wired into
the shell. It also accepts named parameters:

```text
fuzzsc seed=<n> iterations=<n> time=<seconds>
fuzzsc iter <n> ms=<milliseconds>
```

It runs at the dispatcher layer and mutates structured arguments for the modeled
Linux ARM64 and Zircon syscall tables, then a named POSIX API catalog (IEEE
1003.1 System Interfaces such as `mq_open`/`mq_send`, `pthread_cond_*` via
private futex, `sched_yield`, `clock_gettime`, `kill(pid, 0)`, `mmap`/`shm_open`,
and file `open`/`read`/`write`). POSIX cases use libc-shaped arguments, not the
generic syscall-number register blobs.

It is deliberately a safe interactive fuzzer:

- pointer arguments target kernel-owned scratch buffers instead of arbitrary
  invalid addresses
- non-returning and shell-destructive calls are skipped
- clone-style process creation is skipped in the default round
- reboot, `setitimer`, and posix `timer_*` arming are skipped so SIGALRM cannot
  terminate the kernel shell's fake Linux dispatch pid
- kernel-mode timer IRQ delivery and preemption are suppressed while dispatch is
  active, so a campaign `fuzzsc` cannot schedule away from or kill the shell
- each run closes tracked handles, fds, and mappings before returning

The command prints call, success, `ENOSYS`, unsupported, error, and object-count
totals, including completed/configured iterations and timeout status when a
time limit is used. The default sweep uses supported success-path syscalls. Fail-closed audited
stubs, unmodeled numbers, `seccomp`, and shell-destructive calls are skipped, so
a successful Linux sweep reports `err=0` and `enosys=0`. A nonzero error,
`ENOSYS`, or unsupported counter means the harness selected a bad argument shape
or walked a syscall that is not modeled yet. It also prints the
known Linux and Zircon interface syscall counts plus success-path cases per
iteration, so the interactive `calls` total is not treated as the full
compatibility surface. Explicit iteration values are not clamped; the time
limit, when present, is the early-stop condition. It is not a full external
syzkaller executor with coverage feedback yet; it is the in-kernel fuzzing entry
point for broad syscall-dispatch and POSIX API coverage. The report prints
separate Linux, Zircon, and POSIX totals.

Successful current runs include markers such as:

```text
[OK] time/debug/system/exception tests completed
[OK] hypervisor tests completed
[OK] Linux signal, IPC, misc, and net tests completed
[OK] Linux file, dir, fd, poll, and stat tests completed
[OK] component framework, FxFS, and /svc IPC returned
```

The file/fd section creates modeled `LinuxFile` and `LinuxDir` compatibility objects, tests fd duplication and `fcntl`, moves bytes through the file object's queue, checks directory-only `getdents64`, validates stat/statx buffers, checks `writev`, `poll`, `lseek`, `ftruncate`, and sync-style calls, then closes the fds.

The component/FxFS/`/svc` section verifies that the boot topology is installed, `/bootstrap/fxfs` has a modeled process and launcher thread, `/pkg/bin` entries exist, a small `/data` file can be written, appended, truncated, seek-read, checked for attributes, and replayed through the journal model, and fixed component-manager, runner, and filesystem service messages round-trip over Zircon channels.

The `components` command also shows the minimal ELF loader state. A successful boot currently reports three loaded ELF images, zero load errors, one PT_LOAD segment per bootstrap image, and an entry address for `/`, `/bootstrap/fxfs`, and `/bootstrap/user-init`.

The `fxfs` command shows object-store statistics, directory-entry count, journal replay count, and the generated boot ELF files in `/pkg/bin`. The listing includes object id, size, mode, link count, uid/gid owner, and name; the current trampoline images are 120 bytes each.

### Host Shared Snapshot

Files placed in the repository's `host_shared/` directory are embedded at build time and exposed inside the shell as `/shared`.

Useful commands:

```text
mount
mount share
share
ls /shared
cd /shared
vi /shared/test
rm /shared/test
run hello.elf
run /shared/hello.elf
run pthread_mutex_futex.elf uncontended
run pthread_mutex_futex.elf contended
run tensor_neon_mul.elf
run epoll_coro.elf
docker images
docker pull smros/hello
docker pull http://10.0.2.2:8000/my-image.tar
docker load /shared/my-image.tar
docker run my/image:latest
hermes info
hermes test
hermes exec meminfo
hermes exec reboot
hermes exec vm -c /shared/vm-demo.xml
hermes exec vm -k
hermes exec vm -s
hermes exec docker load -i /shared/ubuntu-alpineamr64.tar
hermes exec docker run ubuntu-alpineamr64:latest
hermes exec docker stop
hermes exec docker rm
hermes random seed=1234 iterations=8
hermes test-all seed=1234 iterations=8
hermes test-all mode=syscall seed=1 iterations=1
hermes test-all seed=1 iterations=1 posixtest=skip sectest=skip
hermes skills
hermes ui
hermes web
hermes web text
hermes ask test hermes on smros
lvgl info
lvgl render
lvgl sched
lvgl test
qml info
qml render
qml test
```

FxFS installs `/shared` from the snapshot compiled into the current kernel image during boot, then layers persistent local `/shared` changes from `smros-fxfs.img` on top. `share` lists the live FxFS view, so copied or edited `/shared` files appear there even when they were not part of the embedded `host_shared/` seed. `mount share` refreshes missing embedded seed files while preserving that local overlay. These commands do not read or write the host directory live while QEMU is already running. To see files added to the host `host_shared/` directory after boot, rebuild and restart with `make run`; then use `share` or `ls /shared`.

The current implementation is a build-time FxFS snapshot because the guest has virtio block and net drivers, but no 9p or virtio-fs filesystem driver yet. Files larger than 64 MiB are skipped by the build script and reported in the `share` command's skipped list. Shell-created files and edits under `/shared` are persisted as an FxFS overlay, so copied or edited files remain visible across reboot while the same `smros-fxfs.img` is used. Deleting a snapshot file such as `/shared/test` records a persisted tombstone in `/config/host-share-deleted`, so the file stays deleted across reboot too. Remove `smros-fxfs.img` with `make clean-fxfs` to reset those tombstones and local `/shared` overlay files.

### Hermes Agent Port

The native SMROS Gemma model service installs model
metadata, prompt formatting, bounded generation, and generation logs under
`/data/gemma`. Full Google Gemma weights are still too large for the default
512 MiB SMROS/QEMU profile, so this is the SMROS-native backend boundary that a
future full-weight runner can replace.

`hermes` exposes a native SMROS compatibility port of `NousResearch/hermes-agent`.
The upstream Hermes project is a Python 3.11 application, while SMROS does not
yet host a Python runtime. Hermes now routes `ask` through the SMROS Gemma
provider (`gemma/gemma-3n-e2b-smros`) and validates provider/model routing,
skill lookup, memory updates, tool calls, subagent delegation, cron metadata,
`/svc`, Gemma generation, the generated web UI, and transcript persistence
under `/data/hermes`.

Hermes installs native SMROS skills under `/data/hermes/skills`:
`smros-kernel`, `hermes-web-ui`, `smros-ops`, `hermes-memory`, `smros-ui`, plus the
syscall/POSIX control-plane skills `ut`, `it`, `skt`, and `fuzzing`, and the
owned lifecycle skills `reboot` and `cmd`. Prompt
routing reports the matched skills in the shell response. `ut` is the
host job `make ut`. `make posix-tool-test` remains the offline POSIX tool
gate and does not replace `make ut`. `it` is the host job `make it` and
adds launcher identity checks. `skt` is `make skt`. Hermes test-all runs it once as an isolated host stage
on a private disk, because the guest cannot boot another SMROS on the live image. `fuzzing` is bounded `fuzzsc`. The `reboot` skill
owns `hermes exec reboot` and keeps an active `hermes test-all` or `hermes random`
campaign resumable: the guest writes `/data/hermes/tests/resume.cfg`, flushes FxFS,
resets, then continues remaining iterations to resume after reboot. Host `ut`/`it`
jobs for a reboot round wait up to 60s for virtio-net and the host launcher after reset, PING the launcher, retry the handshake, and retry failed `ut`/`it` jobs so a slow reconnect or a transient cargo lock after nested QEMU is not reported as FAIL. Host `ut`/`it` jobs are accepted immediately by the launcher and polled over short TCP sessions so a long `make ut` cannot pin a guest slirp connection through TIME_WAIT reuse on ARM64. Guest `tcp_connect` always honors its deadline even when leftover virtio RX frames keep arriving, and it RSTs leftover IPv4 TCP frames (including unmatched SYN-ACKs) so ARM64 slirp delayed packets cannot hang a later host-job handshake. ARM64 `arm_at_nanoseconds` rewrites CNTP_CVAL when the cached compare is already behind CNTPCT, because GICv3/TCG will not raise a new timer edge from a stale past deadline. Lone-thread `yield_now()` WFI after restoring IRQs so ARM64 TCG can retire virtio completions and advance CNTPCT; RISC-V SBI timers still tick during a busy yield, which is why the hang is ARM64-only. Memory Syscall Test component launchers keep a live TTBR0, close leftover exception VMARs, drain leftover virtio RX before host `ut`/`it`, and ERET leftover component threads into a user-mapped SVC trampoline at `0x10000000` so ARM64 UXN cannot halt on kernel `.text` after `testsc`. Failed host `it` summaries ignore Make `Leaving directory` lines and combine stdout with stderr so the panic, not the Makefile footer, is reported. The ops campaign catalog includes
`vm -c /shared/vm-demo.xml` so `hermes test-all` can open a nested GTK QEMU
window running guest Linux (`linux-demo`). That create is coupled with a wait
until guest Linux boot OK, then `vm -k linux-demo`, so nested QEMU/GTK is
recycled instead of leaking. If host QEMU is not launched (`launcher denied
request` or networking unavailable), the campaign skips the nested Linux boot
wait and still runs `vm -k linux-demo`. The host launcher retries early QEMU
startup exits. `vm -k` is not an independent random catalog case.
The `cmd` skill owns `vm -c /shared/vm-demo.xml`,
`vm -k`, `vm -s`, `docker load -i /shared/ubuntu-alpineamr64.tar`, `docker run`,
`docker stop`, and `docker rm`. The web UI renderer
writes a static HTML model to `/data/hermes/web/index.html`. By default,
`hermes web` parses that HTML and renders a richer CPU-drawn native UI surface:
panels, status tiles, buttons, text, and skill rows are rasterized into
`/data/hermes/web/hermes-ui.ppm`, with an ANSI color preview printed in the
serial shell. Use `hermes web text` for the older text-only shell view, and
`hermes web source` only when you explicitly want to inspect the HTML source.
For interaction, use `hermes ui`. That opens a LVGL-styled full-screen Hermes UI
on the serial terminal with a focused prompt textarea, action buttons, response
panel, keyboard navigation, xterm mouse tracking, runtime status chips, and
buffer meters. Type in the prompt field, press Enter or click Send to submit,
Tab between controls, use arrow keys or the mouse wheel to move through the
response panel, click Clear to reset the prompt, and press Esc or click Exit to
return to the normal `smros:/>` shell.

### LVGL UI Port

`lvgl` exposes the SMROS-native LVGL-style porting layer. Upstream LVGL expects
an OS port to provide a tick source, display flush callback, input callbacks,
and periodic handler execution. SMROS maps those seams to scheduler ticks,
serial pointer/keypad input, CPU widget rendering, and FxFS-backed PPM display
flushes until a framebuffer device is available. `lvgl render` writes
`/data/lvgl/workbench.ppm` and prints an ANSI preview of the same widget scene.
`lvgl sched` renders the scheduler CPU time-slice trace to
`/data/lvgl/sched-trace.ppm`. The generated images are bounded previews sized
for the current kernel heap. `lvgl test` validates the port, display flush,
input mapping, widget scene, and FxFS output.

`qml` exposes the Qt/QML vehicle cluster on the same LVGL widget layer.
`qml info` reports cluster properties, `qml render` writes
`/data/qml-cluster/cluster.ppm`, and `qml test` runs the full QML/LVGL cluster
smoke.

### Perfetto Trace Export

`sched perfetto [samples]` writes `/shared/trace.pftrace` in native Perfetto
protobuf format.
The export models SMROS scheduling as one process named `SMROS Scheduler`, one
track per sampled logical CPU, and duration slices named after the scheduled
SMROS thread. Open the `.pftrace` file in `https://ui.perfetto.dev` to inspect
the timeline.

Useful commands:

```text
hermes info
hermes test
hermes skills
hermes ui
hermes web
hermes web text
hermes web source
hermes ask test hermes agent on SMROS
lvgl info
lvgl render
lvgl test
qml info
qml render
qml test
sched sample 8
sched perfetto 128
```

`hermes exec <command> [args...]` passes a structured request through a strict
positive allowlist before invoking the existing shell handler. Unknown forms
default to denial. Hermes owns the `reboot` skill (`hermes exec reboot`) and the
`cmd` skill (`vm -c /shared/vm-demo.xml`, `vm -k`, `vm -s`,
`docker load -i /shared/ubuntu-alpineamr64.tar`, `docker run`, `docker stop`,
`docker rm`). These commands are permanently forbidden to Hermes: `rm`,
`kill`, `exit`, `clear`, `vi`,
`run`, `write`, `mkdir`, `mv`, `cp`, and `mount`. Ops campaigns may select `reboot`; syscall campaigns do not. Interactive
`docker run` stays out of random catalogs. Campaign `vm -c /shared/vm-demo.xml`
waits for guest Linux boot OK and then runs `vm -k linux-demo` to recycle the
nested QEMU window.
After a Hermes reboot the shell resumes the checkpointed campaign so the test
can continue. The guest arms a host reboot cookie before PSCI reset; boot then
consumes that cookie. Terminating QEMU from the host and starting `make run`
again bumps the launcher guest session and leaves the cookie unset, so the
leftover checkpoint is cleared instead of continuing. Gemma-generated text is
never executed directly.

`hermes random [seed=<n>] [iterations=<positive-n>] [mode=ops|syscall]` selects
bounded safe test and status operations deterministically. The default ops
catalog used by `hermes test-all` includes product APIs across layers: `lvgl`
info/render/sched/test, `qml` info/render/test, `hermes` info/test/skills/web,
`testsc`, POSIX canaries, DDK hello, Docker status, `ipi ping`, `smp -cores 0 -round 64`,
`sigstress all`, `sched sample 8`, `sectest vmo-koid-collision`, `sectest handle-gen-wrap`, and the
existing ops/status commands. `mode=syscall` keeps a focused syscall/POSIX
catalog (`testsc`, `fuzzsc` with the campaign seed, `iterations=50`, and `time=5`,
`hermes test`, and the POSIX canary).
Hermes may also `exec posixtest status` or
`exec posixtest test getpid/1-1.c`; `posixtest all` stays forbidden.
The finite iteration count has no
policy maximum but must fit the platform `usize`. Each iteration prints
`Hermes test-all iteration N/M op=<name>` before the guest operation runs, so a
stall names the operation. The guest op has a 120s deadline. If it is still
running, the kernel prints `FAIL iteration=N op=<name> reason=timeout` plus the
timer compare, resets, and the resumed campaign counts that op as a timeout and
continues with the remaining iterations and their host jobs. Reboot rounds
still flush FxFS and resume rather than counting as timeouts. The command prints the
effective seed for replay and persists a bounded report at
`/data/hermes/tests/latest.log`. Reports retain aggregate totals and the first
64 round details, then record how many details were omitted. `hermes test-all`
runs the native Hermes check once, then `posixtest all` and `sectest all` once
(`sectest undef`, one case id, and a full case-id coverage check are part of that phase),
then the guest ELFs `f1_seccomp`, `f2_landlock`, `f3_pkey`, `f4_iouring`, `f5_ptrace`, `g1_stopcont`, and `g1b_stop` (each must exit 0),
then executes one deterministic random guest
operation and each host job once per iteration (`make ut` and `make it`). Optional `mode=syscall` keeps
the same per-iteration host jobs but selects the focused syscall/POSIX guest catalog.
Default `hermes test-all` already includes LVGL, QML, syscall smoke, and POSIX
canaries, so it does not take a UI mode. `posixtest=skip`, `sectest=skip`, and
`<stage>=skip` (`guest`, `el0`, `skt`, `st`, `posix-tool-test`, `posix-fetch`,
`posix-audit`, `posix-build`, `posix-stage`,
`launcher-test`, `verus`, `cbmc-futex`, `signal-wake-model`, `testsc`, `fuzzsc`)
omit that stage for a short debug run; the default is to run every stage.
`posixtest all` is on the order of 127k scheduler ticks, so it is not repeated
on every iteration. It has to run while `/dev/shm` is still mode `040755`.
`fuzzsc` used to setattr that directory to `0777` with `fxfs::set_attrs`. The
directory is not an ephemeral `/dev/shm/` object, so the new mode stayed on the
live inode and was written by the next full-image persist. `sync` during the
fuzzer force-persists even while ordinary persists are suspended, which is why
the mode survived onto the disk. `shm_unlink/8-1.c` and `shm_unlink/9-1.c` then
stay unresolved, because a non-root unlink succeeds when the directory is
world-writable. Setattr of `/`, `/dev`, and `/dev/shm` now rejects any mode
other than `040755`, and `fuzzsc` no longer issues that setattr. Mandatory `testsc` runs once before `posixtest all`, while the shell thread still
owns a Linux brk. After the
iteration loop, `hermes test-all` runs the once-per-campaign host stages
(`el0`, `make skt`, `make st`, `posix-tool-test` through `posix-stage`, `make launcher-test`,
and `make verus`), then bounded `fuzzsc seed=1 iterations=1 time=1`,
then another bounded `fuzzsc seed=1 iterations=1 time=1`
and fails unless `/dev/shm` is still mode `040755`. `skt` and `st` are isolated from the live guest disk. `make posix-run` and `make posix-report` are not part of this campaign: they boot a second SMROS for the same 1600-test manifest the opening `posixtest all` already executed. `make posix-baseline` is the host qemu-user reference and is also outside this campaign.
The opening phases are checkpointed
in `/data/hermes/tests/resume.cfg` before the iteration loop. A reboot after
they finish restores pass/fail/unresolved/timeout, sectest
pass/fail/xfail/xpass plus id/undef/one counts, guest ELF counts, and the pending host-stage dispositions, and does not run the phases again. `hermes exec posixtest all`
stays denied; only the test-all opening phase invokes that shell command.
Any new test item must also be orchestrated into `hermes test-all` in the same change.
The persisted report and the final `Hermes test-all summary` line record every stage with counts.
Overall `PASS` requires the
native check, zero op timeouts, every random iteration, every host `ut`/`it`,
`posixtest` at 1600/1600 with fail/unresolved/timeout/launch-errors all zero,
`sectest` with fail and xpass both zero, every sectest id ran, `sectest undef` and the single-id path passed,
every guest ELF passed, every other mandatory stage passed with `unavailable=0`,
and `shm-mode` at `040755`. A missing Verus toolchain, or a coverage audit that stops `make verus` before any harness runs, is reported as `verus=0/0/1` (`pass/fail/unavailable`) and does not by itself fail the campaign; a Verus proof failure does. Any other `UNAVAILABLE` fails the campaign. Thus `iterations=1000`
requests `ut` and `it` 1000 times each through
`scripts/smros-vm-launcher.py`. The launcher maps each accepted job name to
fixed argv, accepts the job immediately, runs one job at a time with a timeout, and does not accept
arbitrary command strings. The guest polls `SMROS_TEST_STATUS` until the job finishes.

### Qt/QML Vehicle Cluster Port

The Qt/QML vehicle cluster port stores an embeddable component at
`/data/qml-cluster/InstrumentCluster.qml`, a direct Qt window wrapper at
`/data/qml-cluster/ClusterWindow.qml`, parses dashboard properties, and renders
the cluster through the SMROS LVGL widget layer into
`/data/qml-cluster/cluster.ppm`. The generated image is a bounded preview sized
for the current kernel heap. The default cluster shows speed, rpm, gear, drive
mode, battery, range, turn indicators, lane/vehicle visualization, and warning
text with LVGL-style arc meters, panels, and progress bars. On a Qt host, the
same component opens directly with
`qmlscene host_shared/qml-cluster/ClusterWindow.qml`.

The shell `testsc` suite includes the Gemma, Hermes, LVGL, and Qt/QML cluster
full smoke tests.

The `run` command loads a dynamic PIE ELF from FxFS, parses `PT_INTERP` and `DT_NEEDED`, resolves the dynamic loader and C library from `/shared/lib` or `/lib`, builds an argv/env/auxv stack, and enters the loader from an EL0 launcher thread. For example, `run hello.elf` from `/shared` uses `hello.elf`, `/shared/lib/ld-linux-aarch64.so.1`, and `/shared/lib/libc.so.6` and returns to the shell after the program calls `exit`.

This shell command is still an AArch64 external-user-binary path. The RISC-V64
kernel can boot to the shell, but RISC-V64 dynamic PIE loading and RISC-V Linux
syscall numbering are not complete yet.

Guest samples in `src/user_level/apps` install as `/shared/pthread_mutex_futex.elf`, `/shared/tensor_neon_mul.elf`, and `/shared/epoll_coro.elf`. Rebuild the kernel after `make apps` so the `/shared` snapshot contains them. The futex demo prints `FUTEX_WAIT_PRIVATE` / `FUTEX_WAKE_PRIVATE` itself because SMROS has no `strace`. The tensor demo uses ARM NEON FMLA on AArch64 QEMU. `epoll_coro.elf` runs two Rust async tasks over Linux epoll (pipe writer/reader).

The launcher currently supports dynamic PIE binaries (`ET_DYN`) with a dynamic interpreter. Static `ET_EXEC` execution is still reported as unsupported. The implementation maps PT_LOAD bytes for the main executable and interpreter into the Linux mmap window and uses the current identity-mapped EL0 bring-up model, not a process-owned TTBR0 address space.

### Docker Image Pull And Load

The `docker` command now has a persistent local image table under `/docker/images`.
`docker images` lists all image metadata records, not only the built-in sample.

`docker load <archive.tar>` reads a SMROS-loadable Docker archive from FxFS,
parses `manifest.json`, stores the config and layer tar files, extracts regular
files and directories from uncompressed layers into the image rootfs, and writes
an `image.meta` record. The loaded image can be used by `docker run`,
`docker create`, and `docker start` through the existing modeled runc path. Use
`scripts/pull-docker-image.sh` to convert a registry image into this archive
shape on the host.

`docker pull <image-or-http-url>` supports two current paths: built-in aliases
such as `smros/hello`, and plain HTTP URLs that point directly at an
uncompressed image archive, for example a tar served from the host to QEMU user
networking. Full Docker Registry pulls remain intentionally unsupported because
this kernel stack does not yet implement TLS or registry bearer-token auth.

Use `scripts/pull-docker-image.sh <image> host_shared/<name>.tar` on the host
for HTTPS registries such as `docker.1ms.run`. The helper defaults to
`DOCKER_PLATFORM=linux/arm64`, matching the current AArch64 compatibility
payloads. Rebuild afterward so the new host_shared snapshot is embedded, and
run `make clean-fxfs` once if an older small `smros-fxfs.img` already exists.
Then run `docker load /shared/<name>.tar` inside SMROS. Override
`DOCKER_PLATFORM` on the host only when the guest-side loader for that payload
architecture exists.
For `docker.1ms.run/library/alpine:latest`, `docker pull` also checks the staged
fallback path `/shared/alpine.tar`.

### Block-Backed FxFS

The default ARM64, RISC-V64, and x86_64 QEMU targets attach `smros-fxfs.img` through virtio-blk. ARM64/RISC-V64 use VirtIO-MMIO block, and x86_64 uses VirtIO-PCI block. FxFS loads from that image when it exists and writes metadata/data changes back to it after mutating persistent paths, including local `/shared` overlay entries. `make clean` keeps the image; use `make clean-fxfs` to reset it.

The `mount` command shows whether FxFS is block-backed and whether the last sync succeeded.

### `svc`

The `svc` command shows registered services, connection count, request/reply counters, and the last fixed-message status. A clean boot starts with three services and zero connections; after `testsc`, the smoke path has three connections, three requests, and three replies.

### `clear`

`clear` is currently a stub. The ANSI clear-sequence call is commented out.

### `exit`

`exit` does not tear down the shell process. It simply parks the current thread in a `wfi()` loop.

## Practical Interpretation

The current shell should be treated as:

- a diagnostic shell
- a scheduler/demo workload
- a convenient place to inspect process and memory state

It should not yet be treated as:

- a protected user shell
- a proof of complete EL0 support
- a proof of complete Linux or Zircon syscall compatibility

## Known Limitations

- Shell execution is still EL1-only.
- Shell input/output bypasses any future user-space I/O abstraction.
- `/shared` combines the build-time `host_shared/` seed with a persistent FxFS overlay; it is not a live two-way host mount.
- FxFS is persistent only when the virtio-blk-backed `smros-fxfs.img` is present.
- `clear` and `exit` are placeholders.
- The "user-mode" label reflects the intended direction, not the current runtime mode.
