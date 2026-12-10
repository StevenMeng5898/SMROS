#!/usr/bin/env python3
"""Prefix each stdin line with a JST timestamp. The guest text is unchanged."""

import codecs
import sys
from datetime import datetime
from zoneinfo import ZoneInfo

JST = ZoneInfo("Asia/Tokyo")


def write_piece(piece: str) -> None:
    if not piece:
        return
    # The guest serial emits CRLF. A trailing CR makes `PASS\r` fail a
    # shell `*"PASS"` match, so the log stores LF only.
    piece = piece.replace("\r\n", "\n").replace("\r", "")
    stamp = datetime.now(JST).isoformat(timespec="seconds")
    sys.stdout.write(f"[{stamp}] {piece}")
    sys.stdout.flush()


def main() -> int:
    # A line iterator hides `smros:/>` until the next newline. The runner
    # waits for that prompt, so flush it as soon as the characters arrive.
    # Guest serial is bytes. A non-UTF-8 byte must not kill the logger,
    # or the stall watchdog treats the silent log as a hang.
    decoder = codecs.getincrementaldecoder("utf-8")(errors="replace")
    pending = ""
    while True:
        raw = sys.stdin.buffer.read(1)
        if not raw:
            write_piece(pending + decoder.decode(b"", final=True))
            return 0
        pending += decoder.decode(raw)
        if pending.endswith("\n") or pending.endswith("smros:/>"):
            write_piece(pending)
            pending = ""


if __name__ == "__main__":
    sys.exit(main())
