#!/usr/bin/env bash
# Install herd7 into .tools/herd7/current. No root required.
#
# Preferred path: a user-local opam switch under .tools/opam (glibc 2.39+).
# Fallback: extract a Debian/Ubuntu herdtools7 .deb (needs libc6 >= 2.44).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CURRENT="$ROOT/.tools/herd7/current"
OPAM_BIN="$ROOT/.tools/opam/bin/opam"
OPAMROOT="$ROOT/.tools/opam/root"
GMP_INC="$ROOT/.tools/gmp/usr/include/x86_64-linux-gnu"
GMP_LIB="$ROOT/.tools/gmp/usr/lib/x86_64-linux-gnu"
M4_BIN="$ROOT/.tools/m4/usr/bin"

link_herd7() {
    local bin="$1"
    mkdir -p "$ROOT/.tools/herd7"
    ln -sfn "$(dirname "$bin")" "$CURRENT"
    chmod +x "$bin"
    echo "herd7 -> $CURRENT/herd7"
    "$CURRENT/herd7" -version
}

if [ -x "$CURRENT/herd7" ]; then
    echo "herd7 already installed at $CURRENT/herd7"
    "$CURRENT/herd7" -version
    exit 0
fi

if command -v herd7 >/dev/null 2>&1; then
    link_herd7 "$(command -v herd7)"
    exit 0
fi

fetch_deb() {
    local url="$1" dest="$2"
    curl -fL --retry 8 --retry-all-errors --retry-delay 2 -C - -o "$dest" "$url"
}

ensure_gmp_headers() {
    if [ -f "$GMP_INC/gmp.h" ]; then
        return 0
    fi
    mkdir -p "$ROOT/.tools/gmp" /tmp/smros-gmp
    local deb=/tmp/smros-gmp/libgmp-dev.deb
    fetch_deb "http://archive.ubuntu.com/ubuntu/pool/main/g/gmp/libgmp-dev_6.3.0+dfsg-2ubuntu6.1_amd64.deb" "$deb" \
        || fetch_deb "http://archive.ubuntu.com/ubuntu/pool/main/g/gmp/libgmp-dev_6.3.0+dfsg-2ubuntu6_amd64.deb" "$deb"
    dpkg-deb -x "$deb" "$ROOT/.tools/gmp"
    local so="$GMP_LIB/libgmp.so"
    if [ -e "$so" ]; then
        ln -sfn /lib/x86_64-linux-gnu/libgmp.so.10 "$so"
    fi
    if [ -f "$GMP_LIB/libgmp.a" ]; then
        mv "$GMP_LIB/libgmp.a" "$GMP_LIB/libgmp.a.bak"
    fi
}

ensure_m4() {
    if command -v m4 >/dev/null 2>&1; then
        return 0
    fi
    mkdir -p "$ROOT/.tools/m4" /tmp/smros-m4
    fetch_deb "http://archive.ubuntu.com/ubuntu/pool/main/m/m4/m4_1.4.19-4build1_amd64.deb" /tmp/smros-m4/m4.deb
    dpkg-deb -x /tmp/smros-m4/m4.deb "$ROOT/.tools/m4"
}

ensure_opam() {
    if [ -x "$OPAM_BIN" ]; then
        return 0
    fi
    mkdir -p "$(dirname "$OPAM_BIN")"
    fetch_deb "https://github.com/ocaml/opam/releases/download/2.6.1/opam-2.6.1-x86_64-linux" "$OPAM_BIN"
    chmod +x "$OPAM_BIN"
}

install_via_opam() {
    ensure_gmp_headers
    ensure_m4
    ensure_opam
    export OPAMROOT
    export PATH="$M4_BIN:$(dirname "$OPAM_BIN"):$PATH"
    export C_INCLUDE_PATH="$GMP_INC"
    export CPATH="$GMP_INC"
    export LIBRARY_PATH="$GMP_LIB:/lib/x86_64-linux-gnu"
    export LD_LIBRARY_PATH="/lib/x86_64-linux-gnu${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
    export PKG_CONFIG_PATH="$GMP_LIB/pkgconfig"
    if [ ! -d "$OPAMROOT" ]; then
        "$OPAM_BIN" init --disable-sandboxing --bare -y --no-setup
    fi
    if ! "$OPAM_BIN" switch list --short | grep -qx 4.14.2; then
        "$OPAM_BIN" switch create 4.14.2 --yes
    fi
    eval "$("$OPAM_BIN" env --switch=4.14.2 --root="$OPAMROOT")"
    "$OPAM_BIN" option depext=false >/dev/null
    OPAMCONFIRMLEVEL=unsafe-yes "$OPAM_BIN" install -y herdtools7
    link_herd7 "$(command -v herd7)"
}

echo "Installing herd7 via a local opam switch (no root)..."
install_via_opam
