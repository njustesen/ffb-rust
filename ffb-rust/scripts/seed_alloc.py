"""Fresh parity seeds: no two runs play the same seeds (user, 2026-12-05: "Make sure that the
order of seeds are not the same over and over in the parity matches. One unique seed per run.").

    python -I scripts/seed_alloc.py N        -> prints "a-b": N consecutive seeds no run got before
    from seed_alloc import allocate          -> allocate(N) == "a-b"

The counter lives in D:/ffb_scratch/parity_seed_counter.txt (FFB_SEED_COUNTER overrides) and
starts above every fixed range the suites used before (1-100, the seed hunts). Parallel workers
take turns through a lock file, so two cells never share a seed. A failing game is reproduced by
passing its seed explicitly (`--seeds <a-b>` / `-seeds <a-b>`); the verdict lines print it.
"""
import os
import sys
import time

COUNTER = os.environ.get("FFB_SEED_COUNTER", "D:/ffb_scratch/parity_seed_counter.txt")
FIRST = 1_000_001
LAST = 1_000_000_000  # scripts/seed_map.py SOAK_FIRST - 1: the soak's seeds start above (test_seed_map.py)


def allocate(n: int) -> str:
    if n < 1:
        raise ValueError("need at least one seed")
    lock = COUNTER + ".lock"
    os.makedirs(os.path.dirname(COUNTER) or ".", exist_ok=True)
    deadline = time.time() + 60
    while True:
        try:
            fd = os.open(lock, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
            break
        except (FileExistsError, PermissionError):
            # Windows answers PermissionError while another worker is deleting the lock file;
            # unretried, that killed the allocation and a cert23 cross cell ran with the literal
            # "fresh:2" (no verdict).
            # A lock older than 30 s belongs to a killed process.
            try:
                if time.time() - os.path.getmtime(lock) > 30:
                    os.remove(lock)
                    continue
            except OSError:
                pass
            if time.time() > deadline:
                raise SystemExit(f"seed_alloc: {lock} held for a minute")
            time.sleep(0.05)
    try:
        try:
            with open(COUNTER, encoding="utf-8") as f:
                start = max(int(f.read().strip() or FIRST), FIRST)
        except FileNotFoundError:
            start = FIRST
        if start + n > LAST + 1:
            raise SystemExit(f"seed_alloc: the fresh range {FIRST}-{LAST} is used up (the soak block starts above it)")
        with open(COUNTER, "w", encoding="utf-8") as f:
            f.write(str(start + n))
    finally:
        os.close(fd)
        os.remove(lock)
    return f"{start}-{start + n - 1}"


if __name__ == "__main__":
    print(allocate(int(sys.argv[1]) if len(sys.argv) > 1 else 1))
