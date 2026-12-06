#!/usr/bin/env bash
# Build the perf-gate EL0 microbenchmark ELF into host_shared/perfgate.elf.
# Only aarch64-linux-gnu-gcc is needed (no libc, no libstdc++).
set -euo pipefail
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
src_dir="${repo_root}/benchmarks/perfgate_smros"
out="${PERFGATE_ELF_OUT:-${repo_root}/host_shared/perfgate.elf}"
"${GUEST_CC:-aarch64-linux-gnu-gcc}" \
  -std=c11 -O2 -ffreestanding -fno-stack-protector -fno-builtin -fPIE \
  -nostdlib -nodefaultlibs -pie -Wall -Wextra \
  -Wl,-e,_start \
  -Wl,-dynamic-linker,/lib/ld-linux-aarch64.so.1 \
  -Wl,-z,now -Wl,--build-id=none \
  -o "${out}" "${src_dir}/start.S" "${src_dir}/perfgate.c"
stat -c '%n %s bytes' "${out}"
