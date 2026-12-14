"""g14: the g12 recipe on the race-balanced coach split (ml/setup_bc/make_split.py) and on the
decisions with the star-player and mercenary hires as labels (decisions12), then every result the
paper needs, the model hiring for itself (FFB_MODEL_HIRE) on the engine frozen in r5_exe. Each step is resumable; rerun the chain to continue. Log:
D:/ffb_game_bc/chain_g14.log.

    python paper/chain_g14.py
"""
from __future__ import annotations

import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
SETUP = os.path.join(ROOT, "..", "setup_bc")
DATA = "D:/ffb_game_bc"
RUN = "g14_hire"
EXE = f"{DATA}/r5_exe"
LOG = f"{DATA}/chain_g14.log"


def main():
    env = dict(os.environ, FFB_COACH_SPLIT=os.path.abspath(os.path.join(SETUP, "data", "coach_split_v2.json")), FFB_RUN=RUN,
               FFB_MODEL_JOINT="1", FFB_MODEL_HIRE="1", FFB_BC_EXE=f"{EXE}/ffb-parity.exe")
    py = sys.executable
    run = os.path.join(ROOT, "runs", RUN)
    day = ["--stop-at", "23:59", "--window-start", "00:00"]
    steps = [
        ("shards", [py, os.path.join(ROOT, "build.py"), "--decisions", f"{DATA}/decisions12", "--out", f"{DATA}/shards13"] + day),
        ("train", [py, os.path.join(ROOT, "gtrain.py"), "--shards", f"{DATA}/shards13", "--out", run, "--epochs", "3000",
                   "--dugout-norm", "--until-converged", "--patience", "8", "--epoch-shards", "4", "--val-shards", "4",
                   "--batch", "128", "--lr", "1e-3", "--amp", "--setup-data", os.path.join(SETUP, "data", "setups_h.jsonl"),
                   "--setup-batch", "12", "--setup-every", "5", "--resume"] + day),
        ("pipeline", [py, os.path.join(HERE, "night_pipeline.py"), "--run", RUN, "--tag", "g14", "--shards", f"{DATA}/shards13",
                      "--exe", f"{EXE}/ffb-parity.exe"]),
        ("curve", [py, os.path.join(HERE, "run_games.py"), "--run", RUN, "--exe", f"{EXE}/ffb-parity.exe",
                   "--stop-at", "06:45", "--window-start", "12:00"]),
        ("fig_results", [py, os.path.join(HERE, "fig_results.py")]),
        ("replay_teams", None),                          # needs the final checkpoint: built below
        ("behaviour", [py, os.path.join(HERE, "behaviour_table.py"), f"{DATA}/replay_teams_g14"]),
    ]
    with open(LOG, "a", encoding="utf-8") as log:
        def say(s):
            print(s, flush=True)
            log.write(s + "\n")
            log.flush()
        say(f"=== {time.strftime('%Y-%m-%d %H:%M')} chain g14, split {env['FFB_COACH_SPLIT']}")
        for name, cmd in steps:
            if name == "replay_teams":
                import torch
                final = int(torch.load(os.path.join(run, "best.pt"), map_location="cpu", weights_only=False)["epoch"])
                cmd = [py, os.path.join(HERE, "run_replay_teams.py"), "--ckpt", os.path.join(run, f"epoch_{final:02d}.pt"),
                       "--out", f"{DATA}/replay_teams_g14", "--games", "4", "--jobs", "6", "--stop-at", "06:45", "--window-start", "12:00", "--exe-dir", EXE]
            t = time.time()
            res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, env=env, encoding="utf-8", errors="replace")
            say(f"--- {time.strftime('%H:%M')} {name}: exit {res.returncode} in {time.time() - t:.0f} s")
            say(res.stdout[-5000:])
            if res.returncode != 0:
                say("STDERR " + res.stderr[-3000:])
                if name in ("shards", "train"):
                    say("stopping: the later steps need this one")
                    return
        say(f"=== {time.strftime('%H:%M')} chain done")


if __name__ == "__main__":
    main()
