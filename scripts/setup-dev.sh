#!/usr/bin/env bash
# First-clone setup for a SMROS checkout.
#
# Installs the pinned nightly, host packages, and the local Verus/herd7/CBMC
# tools used by make build, ut, it, verus, cbmc-futex, and signal-wake-model.
# Re-running skips anything already present.
#
#   ./scripts/setup-dev.sh              # core + verus + herd7 + cbmc + llvm-cov
#   ./scripts/setup-dev.sh --core       # nightly and host packages only
#   ./scripts/setup-dev.sh --no-sudo    # refuse apt/pacman/brew; tools only
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

core=1
verus=1
herd7=1
cbmc=1
llvm_cov=1
use_sudo=1

usage() {
    echo "usage: $0 [--core] [--no-verus] [--no-herd7] [--no-cbmc] [--no-llvm-cov] [--no-sudo]" >&2
    exit 2
}

while [ "$#" -gt 0 ]; do
    case "$1" in
        --core) verus=0; herd7=0; cbmc=0; llvm_cov=0; shift ;;
        --no-verus) verus=0; shift ;;
        --no-herd7) herd7=0; shift ;;
        --no-cbmc) cbmc=0; shift ;;
        --no-llvm-cov) llvm_cov=0; shift ;;
        --no-sudo) use_sudo=0; shift ;;
        -h|--help) usage ;;
        *) echo "unknown argument: $1" >&2; usage ;;
    esac
done

note() { printf 'setup-dev: %s\n' "$*"; }
have() { command -v "$1" >/dev/null 2>&1; }

if ! have rustup; then
    echo "setup-dev: rustup is not installed. Install it from https://rustup.rs/ then re-run." >&2
    exit 1
fi
if ! have curl; then
    echo "setup-dev: curl is required." >&2
    exit 1
fi

host_os="$(uname -s)"
host_packages_debian="
    build-essential
    python3
    pkg-config
    qemu-system-arm
    qemu-system-misc
    qemu-system-x86
    qemu-utils
    qemu-user
    gcc-aarch64-linux-gnu
    libc6-dev-arm64-cross
    binutils-aarch64-linux-gnu
    gcc-riscv64-linux-gnu
    libc6-dev-riscv64-cross
    binutils-riscv64-linux-gnu
    cbmc
"

install_host_packages() {
    case "$host_os" in
        Linux)
            if have apt-get; then
                if [ "$use_sudo" -eq 0 ]; then
                    note "skipping apt packages (--no-sudo)"
                    return 0
                fi
                note "installing Debian/Ubuntu packages"
                # shellcheck disable=SC2086
                sudo apt-get update
                # shellcheck disable=SC2086
                sudo apt-get install -y $host_packages_debian
            elif have pacman; then
                if [ "$use_sudo" -eq 0 ]; then
                    note "skipping pacman packages (--no-sudo)"
                    return 0
                fi
                note "installing Arch packages"
                sudo pacman -S --needed --noconfirm qemu-full aarch64-linux-gnu-gcc riscv64-linux-gnu-gcc python python-pip base-devel pkgconf cbmc || \
                    sudo pacman -S --needed --noconfirm qemu-full aarch64-linux-gnu-gcc riscv64-linux-gnu-gcc python base-devel pkgconf
            else
                note "no apt-get or pacman; install QEMU, aarch64/riscv64 gcc, python3, and cbmc yourself"
            fi
            ;;
        Darwin)
            if [ "$use_sudo" -eq 0 ] || ! have brew; then
                note "skipping Homebrew packages"
                return 0
            fi
            note "installing Homebrew packages"
            brew install qemu python3
            ;;
        *)
            note "unsupported OS $host_os; skipping host packages"
            ;;
    esac
}

install_nightly() {
    note "installing the pinned nightly from rust-toolchain.toml"
    rustup show
    local pin
    pin="$(rustup show active-toolchain | awk '{print $1}')"
    if [ -z "$pin" ]; then
        echo "setup-dev: rustup did not report an active toolchain" >&2
        exit 1
    fi
    note "pointing the default toolchain at $pin (make ut/it leave this directory)"
    rustup default "$pin"
}

install_llvm_cov() {
    export PATH="${HOME}/.cargo/bin:${PATH}"
    if cargo llvm-cov --version >/dev/null 2>&1; then
        note "cargo-llvm-cov already installed"
        return 0
    fi
    note "installing cargo-llvm-cov"
    cargo install --locked cargo-llvm-cov
}

install_cbmc_local() {
    if have cbmc || [ -x "$ROOT/.tools/cbmc/current/cbmc" ]; then
        note "cbmc already available"
        return 0
    fi
    note "cbmc is not on PATH. Ubuntu 24.04 installs it as the cbmc package;"
    note "otherwise put a binary at .tools/cbmc/current/cbmc. make cbmc-futex needs it."
}

if [ "$core" -eq 1 ]; then
    install_host_packages
    install_nightly
    if [ -x "$ROOT/scripts/setup-qemu-icmp.sh" ] && [ "$host_os" = "Linux" ] && [ "$use_sudo" -eq 1 ]; then
        note "enabling QEMU ICMP echo sockets"
        "$ROOT/scripts/setup-qemu-icmp.sh" --ensure || note "ICMP setup skipped (needs root sysctl)"
    fi
fi

if [ "$verus" -eq 1 ]; then
    note "installing the pinned Verus release"
    "$ROOT/scripts/setup-verus.sh"
fi

if [ "$herd7" -eq 1 ]; then
    note "installing herd7"
    "$ROOT/scripts/setup-herd7.sh"
fi

if [ "$cbmc" -eq 1 ]; then
    install_cbmc_local
fi

if [ "$llvm_cov" -eq 1 ]; then
    install_llvm_cov
fi

note "checking the tools a first build needs"
missing=0
for tool in rustc cargo make python3 qemu-img; do
    if have "$tool"; then
        note "ok $tool ($("$tool" --version 2>&1 | head -n 1))"
    else
        note "MISSING $tool"
        missing=1
    fi
done
if have qemu-system-aarch64; then
    note "ok qemu-system-aarch64 ($(qemu-system-aarch64 --version | head -n 1))"
else
    note "MISSING qemu-system-aarch64"
    missing=1
fi
if have aarch64-linux-gnu-objcopy; then
    note "ok aarch64-linux-gnu-objcopy"
else
    note "MISSING aarch64-linux-gnu-objcopy (needed for kernel8.img)"
    missing=1
fi
if [ -x "$ROOT/.tools/verus/current/verus" ]; then
    note "ok verus ($ROOT/.tools/verus/current/verus)"
elif [ "$verus" -eq 1 ]; then
    note "MISSING verus"
    missing=1
fi

if [ "$missing" -ne 0 ]; then
    echo "setup-dev: some required tools are still missing" >&2
    exit 1
fi

note "ready. next: make build"
