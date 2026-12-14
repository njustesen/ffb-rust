"""How long does one training step take? Forward + backward of the play head on real batches.

    python bench_step.py <shards dir>

Tries batch sizes and precisions (float32, float16 and bfloat16 autocast) and prints ms per step,
ms per decision and the peak GPU memory, so a run can be started with the fastest setting.
"""
from __future__ import annotations

import glob
import json
import os
import sys
import time

import numpy as np
import torch
import torch.nn.functional as F

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.join(HERE, "..", "setup_bc"))
from gmodel import GamePolicy  # noqa: E402
from gtrain import Shard, to_torch  # noqa: E402


def main():
    shards = sys.argv[1]
    with open(os.path.join(shards, "vocab.json")) as f:
        vocab = json.load(f)
    device = torch.device("cuda")
    shard = Shard(sorted(glob.glob(os.path.join(shards, "shard_*.npz")))[0])
    idx = np.random.default_rng(0).permutation(shard.indices("train"))
    for batch, amp in ((128, None), (256, None), (256, torch.float16), (256, torch.bfloat16), (128, torch.float16)):
        torch.cuda.empty_cache()
        torch.cuda.reset_peak_memory_stats()
        model = GamePolicy(n_skills=len(vocab) + 2, ch=96, blocks=10, drop=0.1).to(device)
        opt = torch.optim.AdamW(model.parameters(), lr=1e-4)
        scaler = torch.amp.GradScaler("cuda", enabled=amp is torch.float16)
        try:
            times = []
            for step in range(14):
                t = to_torch(shard.collate(idx[step * batch:(step + 1) * batch], flip=False), device)
                torch.cuda.synchronize()
                t0 = time.perf_counter()
                with torch.autocast("cuda", dtype=amp or torch.float16, enabled=amp is not None):
                    logits = model.forward_play(t)
                loss = F.cross_entropy(logits.float(), t["label"])
                opt.zero_grad(set_to_none=True)
                scaler.scale(loss).backward()
                scaler.step(opt)
                scaler.update()
                torch.cuda.synchronize()
                times.append(time.perf_counter() - t0)
            ms = 1000 * float(np.median(times[4:]))
            print(f"batch {batch:4d}  {str(amp).replace('torch.', ''):9s}  {ms:7.0f} ms/step  {ms / batch:5.2f} ms/decision  "
                  f"peak {torch.cuda.max_memory_allocated() / 2**30:.2f} GB  loss {loss.item():.3f}", flush=True)
        except Exception as ex:  # noqa: BLE001
            print(f"batch {batch:4d}  {amp}: {type(ex).__name__}: {str(ex)[:80]}", flush=True)
        del model, opt


if __name__ == "__main__":
    main()
