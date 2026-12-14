"""The compute window: long jobs run between 20:00 and 08:00 only.

Every long job takes `--stop-at HH:MM` (default 08:00) and calls `must_stop` between units of work
(a shard, an epoch, a game); it then ends cleanly and is resumed the next night.
"""
from __future__ import annotations

import time

NIGHT_START = "20:00"


def must_stop(stop_at: str | None, now: str | None = None, start: str = NIGHT_START) -> bool:
    """True from `stop_at` until the window opens again at `start` (the night, unless the user
    opened it earlier for one day)."""
    if not stop_at:
        return False
    now = now or time.strftime("%H:%M")
    return stop_at <= now < start


def in_window(now: str | None = None, stop_at: str = "08:00") -> bool:
    return not must_stop(stop_at, now)
