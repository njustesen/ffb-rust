"""The games behind the paper's results for one run trained with --until-converged (resumable).

    python paper/run_games.py --run g12_dugout_norm [--jobs 8] [--stop-at 06:30] [--only-final]

The final model is the checkpoint best.pt was saved from (lowest validation loss). In order: the
final checkpoint against the scripted agent (1,000 games), on the eight-race match-up set (400)
and against the uniform-random agent (200); then checkpoints along training against the scripted
agent, coarse first, so that a run cut short still gives an even learning curve; the untrained
network; checkpoints against the uniform agent. Each step is arena.py, which appends per game and
resumes.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
import time

import torch

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)


def final_epoch(run: str) -> int:
    return int(torch.load(os.path.join(run, "best.pt"), map_location="cpu", weights_only=False)["epoch"])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--run", required=True)
    ap.add_argument("--exe", default="D:/ffb_game_bc/r4_exe/ffb-parity.exe")
    ap.add_argument("--jobs", type=int, default=8)
    ap.add_argument("--stop-at", default="23:59")
    ap.add_argument("--window-start", default="00:00")
    ap.add_argument("--only-final", action="store_true")
    args = ap.parse_args()
    run = os.path.join(ROOT, "runs", args.run)
    final = final_epoch(run)
    env = dict(os.environ, FFB_MODEL_JOINT="1")
    base = [sys.executable, os.path.join(ROOT, "arena.py"), "--quiet", "--jobs", str(args.jobs), "--exe", args.exe,
            "--pairings", "model", "--stop-at", args.stop_at, "--window-start", args.window_start]

    def play(epoch, games, extra, name):
        ckpt = os.path.join(run, f"epoch_{epoch:02d}.pt")
        if not os.path.exists(ckpt):
            print("no checkpoint", ckpt, flush=True)
            return False
        t = time.time()
        out = subprocess.run(base + ["--ckpt", ckpt, "--games", str(games)] + extra, cwd=ROOT, capture_output=True, text=True, env=env)
        tail = [line for line in out.stdout.splitlines() if "wins (draw" in line or "game sides" in line or "stopped" in line]
        print(time.strftime("%H:%M"), name, f"({time.time() - t:.0f} s)", " | ".join(" ".join(x.split()) for x in tail)
              or out.stderr.strip()[-300:], flush=True)
        return "stopped at" in out.stdout

    uniform = ["--opponent", "uniform"]
    steps = [(final, 1000, [], "final v scripted"),
             (final, 400, ["--matchups", "mixed", "--out", os.path.join(run, f"epoch_{final:02d}.mixed.arena.jsonl")],
              "final, eight races, v scripted"),
             (final, 200, uniform, "final v uniform")]
    if not args.only_final:
        # the learning curve: halves, quarters, eighths, sixteenths of the way to the final checkpoint
        curve = []
        for parts in (2, 4, 8, 16):
            for i in range(1, parts):
                e = max(1, round(final * i / parts))
                if e not in curve and e != final:
                    curve.append(e)
        steps += [(e, 200, [], f"epoch {e} v scripted") for e in curve[:7]]
        steps += [(0, 200, [], "untrained v scripted"), (0, 200, uniform, "untrained v uniform")]
        steps += [(e, 200, uniform, f"epoch {e} v uniform") for e in curve[:3]]
        steps += [(e, 200, [], f"epoch {e} v scripted") for e in curve[7:]]
    print("final checkpoint: epoch", final, flush=True)
    for epoch, games, extra, name in steps:
        if play(epoch, games, extra, name):
            return


if __name__ == "__main__":
    main()
