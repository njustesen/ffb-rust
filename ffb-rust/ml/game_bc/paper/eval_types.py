"""Decisions and top-1 accuracy by decision type for one checkpoint, on the training and test sets.

    python paper/eval_types.py <ckpt> <shards dir> [splits ...]

A type is the kind of decision plus what the coach chose (decision_table.ROWS). Writes
paper/eval_types.json: per split, per row, the count and the share predicted correctly.
"""
from __future__ import annotations

import collections
import glob
import json
import os
import sys

import numpy as np
import torch
import torch.nn.functional as F

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(ROOT, "..", "setup_bc"))
from decision_table import KIND, ROWS, match, type_of  # noqa: E402
from gmodel import GamePolicy  # noqa: E402
from gtrain import play_batches, to_torch  # noqa: E402


@torch.no_grad()
def main():
    ckpt, shards = sys.argv[1], sys.argv[2]
    splits = sys.argv[3:] or ["test", "train"]
    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    ck = torch.load(ckpt, map_location=device, weights_only=False)
    model = GamePolicy(**ck["hp"]).to(device)
    model.load_state_dict(ck["model"])
    model.eval()
    files = sorted(glob.glob(os.path.join(shards, "shard_*.npz")))
    out = {"ckpt": ckpt, "shards": shards}
    path = os.path.join(HERE, "eval_types.json")
    if os.path.exists(path):
        with open(path) as f:
            old = json.load(f)
        if old.get("ckpt") == ckpt:
            out = old
    for split in splits:
        tot = collections.defaultdict(lambda: [0, 0, 0.0])          # (kind, type) -> n, hits, summed loss
        for b in play_batches(files, split, np.random.default_rng(0), 512, augment=False):
            t = to_torch(b, device)
            logits = model.forward_play(t)
            hit = (logits.argmax(-1) == t["label"]).cpu().numpy()
            loss = F.cross_entropy(logits, t["label"], reduction="none").cpu().numpy()
            for k, lab, h, lo in zip(b["kind"], b["label"], hit, loss):
                c = tot[(KIND[int(k)], type_of(int(lab)))]
                c[0] += 1
                c[1] += int(h)
                c[2] += float(lo)
        rows = []
        for g, name, kind, types in ROWS:
            sel = [v for (k, ty), v in tot.items() if match(k, ty, kind, types)]
            n, hits = sum(v[0] for v in sel), sum(v[1] for v in sel)
            rows.append({"group": g, "row": name, "n": n, "acc": hits / n if n else None})
        n = sum(v[0] for v in tot.values())
        out[split] = {"n": n, "acc": sum(v[1] for v in tot.values()) / n, "nll": sum(v[2] for v in tot.values()) / n, "rows": rows}
        with open(path, "w") as f:
            json.dump(out, f, indent=1)
        print(split, n, "acc %.4f nll %.4f" % (out[split]["acc"], out[split]["nll"]), flush=True)
        for r in rows:
            print("   %-18s %-22s %9d  %s" % (r["group"], r["row"], r["n"], "-" if r["acc"] is None else "%.3f" % r["acc"]), flush=True)


if __name__ == "__main__":
    main()
