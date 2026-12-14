"""Play every Nth checkpoint of one or more runs against the scripted agent (arena.py per
checkpoint, one game at a time). Resumable: arena.py skips the games it already has.

    python arena_sweep.py --runs runs/g2 runs/g3 --every 3 --games 32
"""
from __future__ import annotations

import argparse
import glob
import os
import re
import subprocess
import sys
import time

from night import must_stop

HERE = os.path.dirname(os.path.abspath(__file__))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--runs", nargs="+", required=True)
    ap.add_argument("--every", type=int, default=3)
    ap.add_argument("--games", type=int, default=32)
    ap.add_argument("--matchups", default="human")
    ap.add_argument("--jobs", type=int, default=1)
    ap.add_argument("--server", default="auto",
                    help="arena.py --server: 'auto'/'cuda' = one batching model server, '' = a CPU model per process")
    ap.add_argument("--timeout", type=float, default=300)
    ap.add_argument("--stop-at", default="08:00")
    ap.add_argument("--window-start", default="20:00")
    ap.add_argument("--max-minutes", type=float, default=0, help="start no new checkpoint after this long")
    args = ap.parse_args()
    started = time.time()
    for run in args.runs:
        for path in sorted(glob.glob(os.path.join(run, "epoch_*.pt"))):
            epoch = int(re.fullmatch(r"epoch_(\d+)\.pt", os.path.basename(path)).group(1))
            if epoch % args.every:
                continue
            if args.max_minutes and (time.time() - started) / 60 > args.max_minutes:
                print(f"time budget of {args.max_minutes:g} minutes used; rerun to continue")
                return
            if must_stop(args.stop_at, start=args.window_start):
                print("stopping (compute window); rerun to continue")
                return
            res = subprocess.run(
                [sys.executable, "-u", os.path.join(HERE, "arena.py"), "--ckpt", path, "--games", str(args.games),
                 "--pairings", "model", "--matchups", args.matchups, "--timeout", str(args.timeout),
                 "--jobs", str(args.jobs), "--quiet", "--server", args.server,
                 "--stop-at", args.stop_at, "--window-start", args.window_start],
                capture_output=True, text=True)
            wins = [line for line in res.stdout.splitlines() if line.startswith("wins")]
            print(f"{time.strftime('%H:%M')} {os.path.basename(run)} checkpoint {epoch:2d}: "
                  f"{wins[0] if wins else res.stdout[-300:]}", flush=True)


if __name__ == "__main__":
    main()
