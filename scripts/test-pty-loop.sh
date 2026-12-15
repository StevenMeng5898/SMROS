#!/usr/bin/env bash
# Offline self-test for the PTY recorder, replay, bundle, and loop.
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
for file in scripts/*.sh; do
  bash -n "$file"
done
python3 -m unittest discover -s tests/pty -v
bash scripts/sop-loop.sh --self-test
