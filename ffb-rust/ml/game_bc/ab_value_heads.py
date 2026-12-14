"""Paired test: do the outcome heads (game / half / drive) help or hurt the policy?

    python ab_value_heads.py --start runs/g3/epoch_48.pt --shards D:/ffb_game_bc/shards3

Two runs from the same starting weights, the same seed, the same data and schedule:
    <out>_plain   policy and formation heads only
    <out>_value   the same plus the three outcome heads at --value-weight
then, for the start checkpoint and both final checkpoints, --games games against the scripted
agent on the same seeds (paired), and the test coaches scored once. Every step is resumable and
honours the compute window; rerun the same command to continue.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
import time

from night import must_stop

HERE = os.path.dirname(os.path.abspath(__file__))


def run(cmd: list[str]) -> int:
    print("\n$ " + " ".join(cmd), flush=True)
    return subprocess.run(cmd).returncode


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--start", required=True, help="checkpoint both runs start from (waited for if not there yet)")
    ap.add_argument("--shards", required=True)
    ap.add_argument("--out", default=os.path.join(HERE, "runs", "g4"))
    ap.add_argument("--epochs", type=int, default=60, help="sub-epochs of 8 shards: 6 = one pass over the data")
    ap.add_argument("--lr", type=float, default=5e-4)
    ap.add_argument("--seed", type=int, default=3)
    ap.add_argument("--value-weight", type=float, default=0.5)
    ap.add_argument("--games", type=int, default=1000)
    ap.add_argument("--jobs", type=int, default=6)
    ap.add_argument("--setup-data", default=os.path.join(HERE, "..", "setup_bc", "data", "setups_h.jsonl"))
    ap.add_argument("--stop-at", default="08:00")
    ap.add_argument("--window-start", default="20:00")
    args = ap.parse_args()
    window = ["--stop-at", args.stop_at, "--window-start", args.window_start]

    while not os.path.exists(args.start):                 # the run that produces it is still going
        if must_stop(args.stop_at, start=args.window_start):
            print("stopping (compute window) while waiting for " + args.start)
            return
        time.sleep(60)
    time.sleep(30)                                        # let the writer finish the file

    finals = {}
    for name, weight in (("plain", 0.0), ("value", args.value_weight)):
        out = f"{args.out}_{name}"
        finals[name] = os.path.join(out, f"epoch_{args.epochs:02d}.pt")
        if not os.path.exists(finals[name]):
            code = run([sys.executable, "-u", os.path.join(HERE, "gtrain.py"), "--shards", args.shards, "--out", out,
                        "--epochs", str(args.epochs), "--epoch-shards", "8", "--val-shards", "8", "--lr", str(args.lr),
                        "--seed", str(args.seed), "--setup-data", args.setup_data, "--setup-batch", "12",
                        "--setup-every", "5", "--init-from", args.start, "--value-weight", str(weight), "--resume"]
                       + window)
            if code or not os.path.exists(finals[name]):
                print(f"{name}: not finished (exit {code}); rerun to continue")
                return
    for path in [args.start, finals["plain"], finals["value"]]:
        run([sys.executable, "-u", os.path.join(HERE, "arena.py"), "--ckpt", path, "--games", str(args.games),
             "--pairings", "model", "--jobs", str(args.jobs), "--quiet"] + window)
    for name in ("plain", "value"):
        run([sys.executable, "-u", os.path.join(HERE, "eval_test.py"), "--shards", args.shards,
             "--run", f"{args.out}_{name}", "--stop-at", args.stop_at])


if __name__ == "__main__":
    main()
