#!/usr/bin/env bash
# Collect perf-gate results for the current tree.
#   scripts/perf-gate/run.sh [OUT_DIR]
# Env: PERF_ICOUNT_BOOTS (3) PERF_MTTCG_BOOTS (3) PERF_SKIP_BUILD=1 PERF_SMP (4)
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../.." && pwd)"
cd "$root"
sha="$(git rev-parse --short=7 HEAD)"
dirty="$(git status --porcelain --untracked-files=no -- src build.rs Cargo.toml Cargo.lock | wc -l)"
out="${1:-$root/verification/logs/perf-gate/$sha}"
smp="${PERF_SMP:-4}"
icount_boots="${PERF_ICOUNT_BOOTS:-3}"
mttcg_boots="${PERF_MTTCG_BOOTS:-3}"
mkdir -p "$out/logs"
[ -f host_shared/perfgate.elf ] || benchmarks/perfgate_smros/build.sh

if [ "${PERF_SKIP_BUILD:-0}" != 1 ]; then
    make build QEMU_SMP="$smp" > "$out/logs/build.log" 2>&1
fi
elf=target/aarch64-unknown-none/release/smros
cp "$elf" "$out/smros.elf"
cp kernel8.img "$out/kernel8.img"

python3 "$here/static_report.py" --elf "$out/smros.elf" --label "$sha" --out "$out/static.json.tmp"

# Type sizes: rebuild only the kernel crate with -Zprint-type-sizes (same flags
# as `make build`, so dependencies are reused).
RUSTFLAGS='-D warnings' SMROS_LOGICAL_CPUS="$smp" CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4 \
    cargo rustc --release --target aarch64-unknown-none -j 4 -- -Zprint-type-sizes \
    > "$out/logs/type-sizes.txt" 2> "$out/logs/type-sizes.err"
python3 "$here/static_report.py" --elf "$out/smros.elf" --types "$out/logs/type-sizes.txt" \
    --label "$sha" --out "$out/static.json"
rm -f "$out/static.json.tmp"

for i in $(seq 1 "$icount_boots"); do
    python3 "$here/guest_run.py" --kernel "$out/kernel8.img" --mode icount --smp "$smp" \
        --log "$out/logs/guest-icount-$i.log"
done
for i in $(seq 1 "$mttcg_boots"); do
    python3 "$here/guest_run.py" --kernel "$out/kernel8.img" --mode mttcg --smp "$smp" \
        --log "$out/logs/guest-mttcg-$i.log"
done
python3 "$here/parse_guest.py" --mode icount --label "$sha" --out "$out/guest-icount.json" "$out"/logs/guest-icount-*.log || true
python3 "$here/parse_guest.py" --mode mttcg --label "$sha" --out "$out/guest-mttcg.json" "$out"/logs/guest-mttcg-*.log || true

python3 - "$out/meta.json" "$sha" "$dirty" "$smp" <<'PY'
import json, subprocess, sys, datetime
out, sha, dirty, smp = sys.argv[1:]
def cmd(c):
    try: return subprocess.run(c, capture_output=True, text=True, shell=True).stdout.strip()
    except Exception: return ""
json.dump({
    "commit": cmd("git rev-parse HEAD"), "short": sha,
    "commit_time": cmd("TZ=Asia/Tokyo git log -1 --date=iso-local --format=%cd"),
    "subject": cmd("git log -1 --format=%s"),
    "dirty_kernel_files": int(dirty),
    "collected_at": datetime.datetime.now(datetime.timezone(datetime.timedelta(hours=9))).isoformat(timespec="seconds"),
    "rustc": cmd("rustc --version"), "qemu": cmd("qemu-system-aarch64 --version | head -1"),
    "smp": int(smp), "cpu": "cortex-a710", "machine": "virt,gic-version=4,virtualization=on",
}, open(out, "w"), indent=1)
PY
# Restore a normal build artifact after the -Zprint-type-sizes rebuild.
if [ "${PERF_SKIP_BUILD:-0}" != 1 ]; then
    make build QEMU_SMP="$smp" >> "$out/logs/build.log" 2>&1
fi
echo "perf-gate results: $out"
