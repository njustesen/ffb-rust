"""Record the first minutes of one game per match-up, for the kick-off formation figure.

    python paper/record_formations.py

Each game is played by the best checkpoint on both sides (watch.py), then the start of its replay is
recorded from the Java client without the probability panel. Output: D:/ffb_game_bc/formations.
Skips a match-up whose video already exists.
"""
from __future__ import annotations

import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
#   python paper/record_formations.py <ckpt> <out dir>
CKPT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "runs", "g9_scratch", "epoch_141.pt")
OUT = sys.argv[2] if len(sys.argv) > 2 else "D:/ffb_game_bc/formations_g9"
EXE = os.environ.get("FFB_BC_EXE", "D:/ffb_game_bc/r4_exe/ffb-parity.exe")   # the frozen engine of the current data
# the home team kicks first on these seeds, so each panel shows the home team's defence and the away
# team's offence; Orc at home gives the Orc defence against Humans that the expert review discusses
MATCHUPS = [("orc", "human", 1), ("skaven", "dwarf", 1), ("wood_elf", "chaos", 1), ("dark_elf", "orc", 1)]


def main():
    os.makedirs(OUT, exist_ok=True)
    for home, away, seed in MATCHUPS:
        video = f"{OUT}/{home}_v_{away}.mp4"
        if os.path.exists(video + ".frames"):
            print("have", video, flush=True)
            continue
        t = time.time()
        res = subprocess.run([sys.executable, os.path.join(ROOT, "watch.py"), "--ckpt", CKPT, "--home", home, "--away", away,
                              "--seed", str(seed), "--out-dir", OUT, "--video", video, "--no-policy", "--max-minutes", "2",
                              "--exe", EXE], capture_output=True, text=True, env=dict(os.environ, FFB_MODEL_JOINT="1"))
        print(time.strftime("%H:%M"), home, "v", away, f"({time.time() - t:.0f} s, exit {res.returncode})",
              (res.stdout.strip().splitlines() or ["-"])[-1], (res.stderr.strip().splitlines() or [""])[-1], flush=True)


if __name__ == "__main__":
    main()
