"""Write the untrained model of a run as epoch_00.pt (same seed and sizes as gtrain.py), so the
"zero epochs" point can be played in the arena like any other checkpoint.

    python init_ckpt.py --run runs/g2
"""
from __future__ import annotations

import argparse
import os

import torch

from gmodel import GamePolicy


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--run", required=True)
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()
    ref = torch.load(os.path.join(args.run, "epoch_01.pt"), map_location="cpu", weights_only=False)
    torch.manual_seed(args.seed)
    model = GamePolicy(**ref["hp"])
    out = os.path.join(args.run, "epoch_00.pt")
    torch.save({"model": model.state_dict(), "hp": ref["hp"], "vocab": ref["vocab"], "epoch": 0, "split": "coach"}, out)
    print(out)


if __name__ == "__main__":
    main()
