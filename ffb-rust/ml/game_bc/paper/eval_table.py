"""Per-kind decision counts and top-1 accuracy of one checkpoint on the training, validation and
test coaches, for Table 1 of the report (night job: one forward pass over the whole dataset).

    python paper/eval_table.py

Writes paper/table_eval.json. The shard folder is the one whose validation split reproduces the
checkpoint's logged validation loss.
"""
from __future__ import annotations

import glob
import json
import os
import sys

import torch

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.join(ROOT, "..", "setup_bc"))
from gmodel import GamePolicy  # noqa: E402
from gtrain import evaluate  # noqa: E402

CKPT = os.path.join(ROOT, "runs", "g3", "epoch_48.pt")


def main():
    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    ck = torch.load(CKPT, map_location=device, weights_only=False)
    model = GamePolicy(**ck["hp"]).to(device)
    model.load_state_dict(ck["model"])
    out = {"ckpt": CKPT, "logged_val": {"nll": ck["val"]["nll"], "n": ck["val"]["n"]}}
    for shards in ("D:/ffb_game_bc/shards3", "D:/ffb_game_bc/shards2", "D:/ffb_game_bc/shards"):
        files = sorted(glob.glob(os.path.join(shards, "shard_*.npz")))
        if not files:
            continue
        val = evaluate(model, files, "val", device)
        print(shards, "val n", val["n"], "nll %.4f" % val["nll"], "logged", ck["val"]["n"], "%.4f" % ck["val"]["nll"], flush=True)
        # training validated on the first shards only (--val-shards), so the logged count is a
        # subset; the right folder scores close to the logged loss on the whole split
        if abs(val["nll"] - ck["val"]["nll"]) < 0.05:
            out["shards"], out["val"] = shards, val
            for split in ("test", "train"):
                out[split] = evaluate(model, files, split, device)
                print(split, "n", out[split]["n"], "nll %.4f acc %.4f" % (out[split]["nll"], out[split]["acc"]), flush=True)
                with open(os.path.join(HERE, "table_eval.json"), "w") as f:
                    json.dump(out, f, indent=1)
            return
    print("no shard folder reproduces the logged validation score")


if __name__ == "__main__":
    main()
