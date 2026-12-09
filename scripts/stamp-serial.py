#!/usr/bin/env python3
"""Prefix each stdin line with a JST timestamp. The guest text is unchanged."""

import sys
from datetime import datetime
from zoneinfo import ZoneInfo

JST = ZoneInfo("Asia/Tokyo")


def main() -> int:
    for line in sys.stdin:
        stamp = datetime.now(JST).isoformat(timespec="seconds")
        sys.stdout.write(f"[{stamp}] {line}")
        sys.stdout.flush()
    return 0


if __name__ == "__main__":
    sys.exit(main())
