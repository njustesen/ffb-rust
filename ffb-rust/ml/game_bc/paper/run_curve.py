"""The learning-curve games of a run, played while it still trains (resumable).

    python paper/run_curve.py --run g12_dugout_norm --epochs 5,10,20,40,80,120,160 [--until 03:30]

For each listed checkpoint, as soon as it exists: 200 games against the scripted agent (two Human
teams), and for every other one 200 against the uniform-random agent; first of all the untrained
network (init_ckpt.py). The model plays on the CPU (--server cpu) so that training keeps the GPU.
Stops at --until, or when the run has ended (last.pt older than 20 minutes) and no listed
checkpoint is left.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--run", required=True)
    ap.add_argument("--epochs", required=True)
    ap.add_argument("--exe", default="D:/ffb_game_bc/r4_exe/ffb-parity.exe")
    ap.add_argument("--jobs", type=int, default=6)
    ap.add_argument("--server", default="cpu")
    ap.add_argument("--until", default="03:30")
    args = ap.parse_args()
    run = os.path.join(ROOT, "runs", args.run)
    env = dict(os.environ, FFB_MODEL_JOINT="1")
    hh, mm = map(int, args.until.split(":"))
    now = time.localtime()
    end = time.mktime(now[:3] + (hh, mm, 0) + now[6:])
    if end <= time.time():
        end += 86400
    base = [sys.executable, os.path.join(ROOT, "arena.py"), "--quiet", "--jobs", str(args.jobs), "--exe", args.exe,
            "--pairings", "model", "--server", args.server, "--stop-at", args.until, "--window-start", "08:00", "--games", "200"]

    def play(epoch, extra, name):
        t = time.time()
        out = subprocess.run(base + ["--ckpt", os.path.join(run, f"epoch_{epoch:02d}.pt")] + extra, cwd=ROOT,
                             capture_output=True, text=True, env=env)
        tail = [line for line in out.stdout.splitlines() if "wins (draw" in line or "game sides" in line or "stopped" in line]
        print(time.strftime("%H:%M"), name, f"({time.time() - t:.0f} s)", " | ".join(" ".join(x.split()) for x in tail)
              or out.stderr.strip()[-300:], flush=True)

    if not os.path.exists(os.path.join(run, "epoch_00.pt")):
        subprocess.run([sys.executable, os.path.join(ROOT, "init_ckpt.py"), "--run", run], cwd=ROOT)
    todo = [(0, [], "untrained v scripted"), (0, ["--opponent", "uniform"], "untrained v uniform")]
    for i, e in enumerate(int(x) for x in args.epochs.split(",")):
        todo.append((e, [], f"checkpoint {e} v scripted"))
        if i % 2 == 0:
            todo.append((e, ["--opponent", "uniform"], f"checkpoint {e} v uniform"))
    while todo and time.time() < end:
        ready = [t for t in todo if os.path.exists(os.path.join(run, f"epoch_{t[0]:02d}.pt"))]
        if not ready:
            if time.time() - os.path.getmtime(os.path.join(run, "last.pt")) > 1200:
                print("the run has ended; not reached:", [t[2] for t in todo], flush=True)
                return
            time.sleep(60)
            continue
        todo.remove(ready[0])
        play(*ready[0])


if __name__ == "__main__":
    main()
