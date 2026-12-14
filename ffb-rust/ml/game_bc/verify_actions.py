"""Do the actions the model was taught actually happen when it plays?

    python verify_actions.py <ckpt> <out dir> [games per match-up] [temperature]

Plays model v model games on match-ups chosen for their special actions (watch.py, joint agent,
policy logs) and counts what the model chose, per match-up and in total: every activation type,
what was done during the move, and the answers to the game's questions. Errors of the model
server and games that did not finish are listed.
"""
from __future__ import annotations

import collections
import glob
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
EXE = os.environ.get("FFB_BC_EXE", "D:/ffb_game_bc/r4_exe/ffb-parity.exe")   # the frozen engine of the current data
MATCHUPS = [("human", "orc"), ("vampire", "dark_elf"), ("nurgle", "goblin"), ("skaven", "lizardman"),
            ("underworld", "renegades"), ("ogre", "snotling")]


def main():
    ckpt, out = sys.argv[1], sys.argv[2]
    games = int(sys.argv[3]) if len(sys.argv) > 3 else 2
    temp = sys.argv[4] if len(sys.argv) > 4 else "1.0"
    env = dict(os.environ, FFB_MODEL_JOINT="1")
    total = collections.Counter()
    for home, away in MATCHUPS:
        c = collections.Counter()
        for seed in range(1, games + 1):
            res = subprocess.run([sys.executable, os.path.join(HERE, "watch.py"), "--ckpt", ckpt, "--home", home, "--away", away,
                                  "--seed", str(seed), "--temperature", temp, "--no-gui", "--out-dir", out, "--exe", EXE],
                                 capture_output=True, text=True, env=env)
            last = (res.stdout.strip().splitlines() or ["no result: " + res.stderr.strip()[-300:]])[-1]
            if "finished True" not in last:
                print(f"  {home} v {away} seed {seed}: {last[:300]}", flush=True)
            for f in glob.glob(f"{out}/{home}_model_v_{away}_model_seed{seed}.policy.*.jsonl"):
                with open(f) as fh:
                    for line in fh:
                        d = json.loads(line)
                        if d["k"] == "setup":
                            continue
                        t = d["chosen"].get("type") or "ERROR " + str(d["chosen"].get("error"))[:60]
                        c[(d["k"], t)] += 1
        total.update(c)
        special = {f"{k}:{t}": v for (k, t), v in sorted(c.items())
                   if t.startswith(("ACT_", "SPECIAL", "ERROR")) and t not in ("ACT_MOVE", "ACT_BLOCK") or k in ("reroll", "skill", "apothecary", "argue", "receive", "kick")}
        print(f"{home} v {away} ({games} games, {sum(c.values())} decisions): {special}", flush=True)
    n = sum(total.values())
    print(f"\nall match-ups: {n} decisions")
    for (k, t), v in sorted(total.items()):
        print(f"  {k:13s} {t:16s} {v:6d}  {100 * v / n:6.2f}%")


if __name__ == "__main__":
    main()
