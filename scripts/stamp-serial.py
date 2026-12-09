#!/usr/bin/env python3
"""Prefix each stdin line with a JST timestamp. The guest text is unchanged."""

import sys
from datetime import datetime
from zoneinfo import ZoneInfo

JST = ZoneInfo("Asia/Tokyo")


def write_piece(piece: str) -> None:
    if not piece:
        return
    stamp = datetime.now(JST).isoformat(timespec="seconds")
    sys.stdout.write(f"[{stamp}] {piece}")
    sys.stdout.flush()


def main() -> int:
    # A line iterator hides `smros:/>` until the next newline. The runner
    # waits for that prompt, so flush it as soon as the characters arrive.
    pending = ""
    while True:
        char = sys.stdin.read(1)
        if not char:
            write_piece(pending)
            return 0
        pending += char
        if char == "\n" or pending.endswith("smros:/>"):
            write_piece(pending)
            pending = ""


if __name__ == "__main__":
    sys.exit(main())
