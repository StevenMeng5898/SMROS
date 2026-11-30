#!/usr/bin/env bash
# Fail if a generated artifact is still tracked.
#
# Local run output stays untracked: verification/logs/ except
# verification/logs/README.md, *.log, Python bytecode, editor swap files, and
# build images. Published records under verification/evidence/ are the
# committed copy and are allowed, including *.log.gz. This script does not
# write verification/evidence/.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

generated=0
while IFS= read -r path; do
    [ -n "$path" ] || continue
    case "$path" in
        verification/logs/README.md)
            continue
            ;;
        verification/evidence/*)
            continue
            ;;
        verification/logs/* | target/* | */target/*)
            printf 'tracked generated file: %s\n' "$path" >&2
            generated=1
            ;;
        kernel8.img | smros-fxfs.img | kernel-riscv64.img | qemu.log)
            printf 'tracked generated file: %s\n' "$path" >&2
            generated=1
            ;;
        *__pycache__/* | *.pyc | *.pyo | *.pyd | *.log | *.swp | *.swo | *~)
            printf 'tracked generated file: %s\n' "$path" >&2
            generated=1
            ;;
        .DS_Store | */.DS_Store | Thumbs.db | */Thumbs.db)
            printf 'tracked generated file: %s\n' "$path" >&2
            generated=1
            ;;
    esac
done < <(git ls-files)

if [ "$generated" -ne 0 ]; then
    echo "remove tracked generated files with git rm --cached and cover them in .gitignore" >&2
    exit 1
fi

echo "tracked generated artifacts: none"
