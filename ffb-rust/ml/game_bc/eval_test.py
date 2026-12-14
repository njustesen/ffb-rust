"""Score every checkpoint of a run on the test coaches (never used for training or model choice).

    python eval_test.py --shards D:/ffb_game_bc/shards2 --run runs/g2

Writes <run>/test.json: one row per checkpoint, same shape as the "val" entry of log.json.
Resumable (checkpoints already scored are skipped) and it stops at --stop-at (compute window).
"""
from __future__ import annotations

import argparse
import glob
import json
import os
import re

import torch

from gmodel import GamePolicy
from gtrain import evaluate
from night import must_stop


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--shards", required=True)
    ap.add_argument("--run", required=True)
    ap.add_argument("--split", default="test")
    ap.add_argument("--stop-at", default="08:00")
    args = ap.parse_args()

    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    files = sorted(glob.glob(os.path.join(args.shards, "shard_*.npz")))
    out = os.path.join(args.run, f"{args.split}.json")
    rows = {}
    if os.path.exists(out):
        with open(out) as f:
            rows = {r["epoch"]: r for r in json.load(f)}
    for path in sorted(glob.glob(os.path.join(args.run, "epoch_*.pt"))):
        epoch = int(re.fullmatch(r"epoch_(\d+)\.pt", os.path.basename(path)).group(1))
        if epoch in rows:
            continue
        if must_stop(args.stop_at):
            print("stopping (compute window); rerun to continue")
            return
        ck = torch.load(path, map_location=device, weights_only=False)
        model = GamePolicy(**ck["hp"]).to(device)
        model.load_state_dict(ck["model"])
        res = evaluate(model, files, args.split, device)
        rows[epoch] = {"epoch": epoch, args.split: res}
        with open(out, "w") as f:
            json.dump([rows[e] for e in sorted(rows)], f, indent=1)
        print(f"checkpoint {epoch:2d}  {args.split} nll {res['nll']:.4f}  acc {res['acc']:.3f}  n {res['n']}", flush=True)


if __name__ == "__main__":
    main()
