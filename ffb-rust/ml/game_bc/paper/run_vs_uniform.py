"""Games against the uniform-random agent for the paper's win-rate panel (night job, resumable).

    python paper/run_vs_uniform.py [--games 200] [--jobs 8]

1. scripted agent v uniform agent  -> runs/reference.human.vs_uniform.arena.jsonl
2. every plotted checkpoint v uniform agent -> <ckpt>.human.vs_uniform.arena.jsonl
Each step is arena.py, which appends per game, resumes, and stops itself at 08:00.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
CKPTS = ([("g2", e) for e in range(0, 19, 3)] + [("g3", e) for e in range(3, 25, 3)] + [("g3", 48)]
         + [("g4_plain", 60), ("g4_value", 60)])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--games", type=int, default=200)
    ap.add_argument("--reference-games", type=int, default=1000)
    ap.add_argument("--jobs", type=int, default=8)
    args = ap.parse_args()
    arena = [sys.executable, os.path.join(ROOT, "arena.py"), "--quiet", "--opponent", "uniform", "--jobs", str(args.jobs)]

    def run(extra, name):
        t = time.time()
        out = subprocess.run(arena + extra, cwd=ROOT, capture_output=True, text=True)
        tail = [line for line in out.stdout.splitlines() if "wins (draw" in line or "game sides" in line or "stopped" in line]
        print(time.strftime("%H:%M"), name, f"({time.time() - t:.0f} s)", " | ".join(" ".join(x.split()) for x in tail), flush=True)
        return "stopped at" in out.stdout

    if run(["--pairings", "heuristic", "--games", str(args.reference_games)], "scripted v uniform"):
        return
    for name, epoch in CKPTS:
        ckpt = os.path.join(ROOT, "runs", name, f"epoch_{epoch:02d}.pt")
        if not os.path.exists(ckpt):
            print("missing", ckpt, flush=True)
            continue
        if run(["--ckpt", ckpt, "--pairings", "model", "--games", str(args.games)], f"{name} epoch {epoch}"):
            return


if __name__ == "__main__":
    main()
