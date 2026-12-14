"""Which decisions does the scripted agent still take for the model?

    python survey_delegated.py <ckpt> <games per match-up> [exe]

Plays model v model games over several match-ups and sums, per prompt kind, how often the model
agent handed the prompt to the scripted agent (the `delegated` counts of the arena result), next
to the number of prompts the model answered itself.
"""
from __future__ import annotations

import collections
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
MATCHUPS = [("human", "orc"), ("skaven", "dwarf"), ("wood_elf", "chaos"), ("dark_elf", "undead"), ("lizardman", "norse"),
            ("goblin", "halfling"), ("nurgle", "high_elf"), ("ogre", "vampire")]


def main():
    ckpt, games = os.path.abspath(sys.argv[1]), int(sys.argv[2])
    exe = sys.argv[3] if len(sys.argv) > 3 else "D:/ffb_game_bc/target_joint/release/ffb-parity.exe"
    env = dict(os.environ, FFB_MODEL_JOINT="1")
    total, asked, played = collections.Counter(), 0, 0
    for home, away in MATCHUPS:
        for seed in range(1, games + 1):
            cmd = [exe, "--arena", "--home", home, "--away", away, "--edition", "bb2025", "--seed", str(seed),
                   "--home-agent", "model", "--away-agent", "model",
                   "--model-cmd", f'"{sys.executable}" "{os.path.join(HERE, "serve.py")}" --ckpt "{ckpt}" --temperature 0 --device cpu']
            res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, env=env, timeout=1800)
            line = next((l for l in res.stdout.splitlines() if l.startswith("ARENA ")), None)
            if not line:
                print(home, away, seed, "no result", res.stderr[-200:], flush=True)
                continue
            r = json.loads(line[6:])
            played += 1
            for side in ("home", "away"):
                total.update(r[side].get("delegated", {}))
                asked += r[side].get("asked", 0)
            print(home, away, seed, r["home"]["score"], r["away"]["score"], "finished", r["finished"], r["error"], flush=True)
    print(f"{played} games, {asked} decisions by the model, {sum(total.values())} by the scripted agent")
    for k, v in total.most_common():
        print(f"  {k:28s} {v:6d}  {v / max(played, 1):7.1f} per game")


if __name__ == "__main__":
    main()
