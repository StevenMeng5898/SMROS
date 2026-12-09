#!/usr/bin/env python3
"""Gzip a campaign serial log each time it grows by 64 MiB. The live log stays."""

import gzip
import shutil
import sys
import time
from pathlib import Path

CHUNK = 64 * 1024 * 1024


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: slice-serial.py LOG", file=sys.stderr)
        return 2
    log = Path(sys.argv[1])
    part = 0
    copied = 0
    while True:
        if not log.is_file():
            time.sleep(5)
            continue
        size = log.stat().st_size
        if size - copied >= CHUNK:
            part += 1
            destination = log.with_name(f"{log.name}.{part}.gz")
            with log.open("rb") as source, gzip.open(destination, "wb") as output:
                source.seek(copied)
                shutil.copyfileobj(source, output)
            copied = size
            print(f"serial slice {destination}", flush=True)
        time.sleep(5)


if __name__ == "__main__":
    sys.exit(main())
