"""g14, second part: the steps of chain_g14.py after the pipeline, reordered so the paper's numbers
come first. The final checkpoint's games (v scripted, eight races, v uniform), the replay-team
evaluation with the turnover and cage-dive counters (engine r6_exe: r5's engine, the new counters in
behaviour.rs), the behaviour table, then the rest of the learning curve. Arena runs resume, so the
curve's final games are not played twice. Log: D:/ffb_game_bc/chain_g14.log.

    python paper/chain_g14b.py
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
EXE = f"{DATA}/r6_exe"
LOG = f"{DATA}/chain_g14.log"


def main():
    env = dict(os.environ, FFB_COACH_SPLIT=os.path.abspath(os.path.join(SETUP, "data", "coach_split_v2.json")), FFB_RUN=RUN,
               FFB_MODEL_JOINT="1", FFB_MODEL_HIRE="1", FFB_BC_EXE=f"{EXE}/ffb-parity.exe")
    py = sys.executable
    run = os.path.join(ROOT, "runs", RUN)
    night = ["--stop-at", "06:45", "--window-start", "12:00"]
    import torch
    final = int(torch.load(os.path.join(run, "best.pt"), map_location="cpu", weights_only=False)["epoch"])
    steps = [
        ("final games", [py, os.path.join(HERE, "run_games.py"), "--run", RUN, "--exe", f"{EXE}/ffb-parity.exe", "--only-final"] + night),
        ("fig_results", [py, os.path.join(HERE, "fig_results.py")]),
        ("replay_teams", [py, os.path.join(HERE, "run_replay_teams.py"), "--ckpt", os.path.join(run, f"epoch_{final:02d}.pt"),
                          "--out", f"{DATA}/replay_teams_g14", "--games", "4", "--jobs", "6", "--exe-dir", EXE] + night),
        ("behaviour", [py, os.path.join(HERE, "behaviour_table.py"), f"{DATA}/replay_teams_g14"]),
        ("curve", [py, os.path.join(HERE, "run_games.py"), "--run", RUN, "--exe", f"{EXE}/ffb-parity.exe"] + night),
        ("fig_results again", [py, os.path.join(HERE, "fig_results.py")]),
    ]
    with open(LOG, "a", encoding="utf-8") as log:
        def say(s):
            print(s, flush=True)
            log.write(s + "\n")
            log.flush()
        say(f"=== {time.strftime('%Y-%m-%d %H:%M')} chain g14b (final checkpoint epoch {final}, engine {EXE})")
        for name, cmd in steps:
            t = time.time()
            res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, env=env, encoding="utf-8", errors="replace")
            say(f"--- {time.strftime('%H:%M')} {name}: exit {res.returncode} in {time.time() - t:.0f} s")
            say(res.stdout[-5000:])
            if res.returncode != 0:
                say("STDERR " + res.stderr[-3000:])
        say(f"=== {time.strftime('%H:%M')} chain g14b done")


if __name__ == "__main__":
    main()
