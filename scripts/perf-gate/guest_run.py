#!/usr/bin/env python3
"""Boot SMROS in QEMU and drive the perf-gate guest sequence.

Sequence (each command waits for its end marker and the next shell prompt):
  meminfo                      -> memory snapshot "boot"
  run /shared/perfgate.elf     -> EL0 microbenchmarks (PERFGATE lines)
  meminfo                      -> snapshot "after_bench"
  testsc                       -> in-kernel syscall/IT-style load
  meminfo                      -> snapshot "after_testsc"

Usage:
  guest_run.py --kernel kernel8.img --log out.log [--mode mttcg|icount]
               [--rounds N] [--timeout 900]

The serial log is written verbatim; parse it with parse_guest.py.
"""
import argparse
import os
import select
import subprocess
import sys
import tempfile
import time

PROMPT = b"smros:/>"


def qemu_cmd(args, disk):
    cmd = [
        args.qemu, "-M", args.machine, "-cpu", args.cpu,
        "-smp", str(args.smp), "-m", args.memory, "-nographic",
        "-kernel", args.kernel,
        "-drive", f"file={disk},if=none,format=raw,id=fxfs,cache=writethrough",
        "-device", "virtio-blk-device,drive=fxfs",
        "-netdev", "user,id=smrosnet", "-device", "virtio-net-device,netdev=smrosnet",
    ]
    if args.mode == "icount":
        # Deterministic virtual clock: guest time advances with retired
        # instructions (2^shift ns per insn), independent of host load.
        cmd += ["-icount", f"shift={args.icount_shift},align=off,sleep=off"]
    else:
        cmd += ["-accel", "tcg,thread=multi"]
    return cmd


class Guest:
    def __init__(self, proc, log):
        self.proc = proc
        self.log = log
        self.buf = b""

    def pump(self, timeout):
        r, _, _ = select.select([self.proc.stdout], [], [], timeout)
        if r:
            chunk = os.read(self.proc.stdout.fileno(), 65536)
            if not chunk:
                raise RuntimeError("QEMU closed its output")
            self.buf += chunk
            self.log.write(chunk)
            self.log.flush()

    def wait_for(self, needle, start, timeout):
        deadline = time.time() + timeout
        while time.time() < deadline:
            idx = self.buf.find(needle, start)
            if idx >= 0:
                return idx + len(needle)
            if self.proc.poll() is not None:
                raise RuntimeError("QEMU exited early")
            self.pump(0.5)
        raise TimeoutError(f"timeout waiting for {needle!r}")

    def send(self, line):
        # Type slowly: the PL011 RX FIFO is small and the shell polls it.
        for ch in (line + "\r").encode():
            self.proc.stdin.write(bytes([ch]))
            self.proc.stdin.flush()
            time.sleep(0.01)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--kernel", required=True)
    ap.add_argument("--log", required=True)
    ap.add_argument("--mode", choices=["mttcg", "icount"], default="mttcg")
    ap.add_argument("--icount-shift", default="0")
    ap.add_argument("--rounds", type=int, default=1, help="perfgate runs per boot")
    ap.add_argument("--timeout", type=int, default=900)
    ap.add_argument("--qemu", default=os.environ.get("QEMU_SYSTEM_AARCH64", "qemu-system-aarch64"))
    ap.add_argument("--machine", default="virt,gic-version=4,virtualization=on")
    ap.add_argument("--cpu", default="cortex-a710")
    ap.add_argument("--smp", type=int, default=4)
    ap.add_argument("--memory", default="2G")
    ap.add_argument("--skip-testsc", action="store_true")
    args = ap.parse_args()

    tmpdir = tempfile.mkdtemp(prefix="perfgate-")
    disk = os.path.join(tmpdir, "fxfs.img")
    subprocess.run(["qemu-img", "create", "-f", "raw", disk, "128M"], check=True,
                   stdout=subprocess.DEVNULL)
    os.makedirs(os.path.dirname(os.path.abspath(args.log)), exist_ok=True)
    with open(args.log, "wb") as log:
        log.write(f"# perfgate mode={args.mode} smp={args.smp} rounds={args.rounds}\n".encode())
        proc = subprocess.Popen(qemu_cmd(args, disk), stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        g = Guest(proc, log)
        t0 = time.time()
        try:
            pos = g.wait_for(PROMPT, 0, args.timeout)
            steps = [("meminfo", b"Kernel heap:", "boot")]
            for r in range(args.rounds):
                steps.append(("run /shared/perfgate.elf", b"PERFGATE end", f"bench{r}"))
            steps.append(("meminfo", b"Kernel heap:", "after_bench"))
            if not args.skip_testsc:
                steps.append(("testsc", b"=== Test Complete ===", "testsc"))
                steps.append(("meminfo", b"Kernel heap:", "after_testsc"))
            for cmd, marker, tag in steps:
                log.write(f"\n# PERFGATE-STEP {tag} cmd={cmd}\n".encode())
                g.send(cmd)
                if cmd.startswith("run "):
                    end = g.wait_for(b"run: process finished", pos, args.timeout)
                    if g.buf.find(marker, pos, end) < 0:
                        raise RuntimeError(f"step {tag}: bench exited without {marker!r}")
                    # `run` hands the program to a loader thread; the shell
                    # prompt may already have been printed during the run, so
                    # poke the shell for a fresh one after the exit summary.
                    pos = g.wait_for(b"elapsed:", end, args.timeout)
                    g.send("")
                else:
                    pos = g.wait_for(marker, pos, args.timeout)
                pos = g.wait_for(PROMPT, pos, args.timeout)
            log.write(f"\n# PERFGATE-DONE wall_s={time.time()-t0:.1f}\n".encode())
        finally:
            proc.kill()
            proc.wait()
    print(f"guest log: {args.log}")


if __name__ == "__main__":
    sys.exit(main())
