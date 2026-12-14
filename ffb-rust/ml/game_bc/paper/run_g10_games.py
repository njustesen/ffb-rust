"""The games behind the paper's results for runs/g10_dugout (resumable).

    python paper/run_g10_games.py [--jobs 8]

In order: the final checkpoint against the uniform-random agent; checkpoints along training against
the scripted agent; the final checkpoint on the eight-race match-up set; checkpoints against the
uniform agent; the untrained network. Each step is arena.py, which appends per game, resumes, and
stops itself at 08:00.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
RUN = os.path.join(ROOT, "runs", "g10_dugout")
EXE = "D:/ffb_game_bc/r3_exe/ffb-parity.exe"
FINAL = 141


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--jobs", type=int, default=8)
    args = ap.parse_args()
    env = dict(os.environ, FFB_MODEL_JOINT="1")
    base = [sys.executable, os.path.join(ROOT, "arena.py"), "--quiet", "--jobs", str(args.jobs), "--exe", EXE, "--pairings", "model",
            # the weekend of 2026-11-28: compute is allowed all day (back to the night window after it)
            "--stop-at", "23:59", "--window-start", "00:00"]

    def run(epoch, games, extra, name):
        ckpt = os.path.join(RUN, f"epoch_{epoch:02d}.pt")
        t = time.time()
        out = subprocess.run(base + ["--ckpt", ckpt, "--games", str(games)] + extra, cwd=ROOT, capture_output=True, text=True, env=env)
        tail = [line for line in out.stdout.splitlines() if "wins (draw" in line or "game sides" in line or "stopped" in line]
        print(time.strftime("%H:%M"), name, f"({time.time() - t:.0f} s)", " | ".join(" ".join(x.split()) for x in tail), flush=True)
        return "stopped at" in out.stdout

    uniform = ["--opponent", "uniform"]
    steps = [(FINAL, 1000, [], "final v scripted"), (FINAL, 200, uniform, "final v uniform")]
    steps += [(e, 200, [], f"epoch {e} v scripted") for e in (12, 36, 60, 84, 108, 132, 24, 48, 72, 96, 120)]
    steps += [(FINAL, 400, ["--matchups", "mixed", "--out", os.path.join(RUN, f"epoch_{FINAL}.mixed.arena.jsonl")], "final, eight races, v scripted")]
    steps += [(e, 200, uniform, f"epoch {e} v uniform") for e in (12, 36, 72, 108)]
    steps += [(0, 200, [], "untrained v scripted"), (0, 200, uniform, "untrained v uniform")]
    for epoch, games, extra, name in steps:
        if run(epoch, games, extra, name):
            return


if __name__ == "__main__":
    main()
