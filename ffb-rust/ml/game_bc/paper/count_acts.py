"""Play a few games with the joint agent and count the declared and completed actions.

    python paper/count_acts.py <ckpt> <first seed> <games> <temperature> [exe]

Each game is model v model (human v orc) through watch.py with FFB_MODEL_JOINT set; the counts are
read from the policy logs. Prints one line per game and the totals.
"""
from __future__ import annotations

import collections
import glob
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
OUT = sys.argv[8] if len(sys.argv) > 8 else "D:/ffb_game_bc/jointfix"
HOME, AWAY = (sys.argv[6], sys.argv[7]) if len(sys.argv) > 7 else ("human", "orc")
DECL = ("ACT_BLITZ", "ACT_PASS", "ACT_HANDOFF", "ACT_FOUL")
DONE = ("BLOCK_TARGET", "PASS_TO", "HANDOFF_TO", "FOUL_TARGET")


def main():
    ckpt, first, games, temp = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
    exe = sys.argv[5] if len(sys.argv) > 5 else os.path.join(ROOT, "..", "..", "target_blitz", "release", "ffb-parity.exe")
    env = dict(os.environ, FFB_MODEL_JOINT="1")
    total = collections.Counter()
    for seed in range(first, first + games):
        res = subprocess.run([sys.executable, os.path.join(ROOT, "watch.py"), "--ckpt", ckpt, "--home", HOME, "--away", AWAY,
                              "--seed", str(seed), "--temperature", temp, "--no-gui", "--out-dir", OUT, "--exe", exe],
                             capture_output=True, text=True, env=env)
        rows = []
        for f in glob.glob(f"{OUT}/{HOME}_model_v_{AWAY}_model_seed{seed}.policy.*.jsonl"):
            with open(f) as fh:
                rows += [json.loads(line) for line in fh]
        c = collections.Counter()
        for d in rows:
            t = d["chosen"].get("type")
            if d["k"] == "turn" and t in DECL or d["k"] == "move" and t in DONE:
                c[t] += 1
            if d["k"] == "turn" and t == "END_TURN":
                c["END_TURN"] += 1
            if "error" in d["chosen"]:
                c["errors"] += 1
        total.update(c)
        total["games"] += 1
        print(f"seed {seed}: " + "  ".join(f"{a[4:].lower()} {c[a]}->{c[b]}" for a, b in zip(DECL, DONE)), "|",
              (res.stdout.strip().splitlines() or ["no result: " + res.stderr.strip()[-300:]])[-1][:360], flush=True)
    print("TOTAL over", total["games"], "games: " + "  ".join(f"{a[4:].lower()} declared {total[a]}, completed {total[b]}"
                                                               for a, b in zip(DECL, DONE)), "| errors", total["errors"])


if __name__ == "__main__":
    main()
