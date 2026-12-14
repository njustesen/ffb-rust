"""Do the formation heads use the teams they are shown?

    python paper/formation_swap.py <ckpt> [splits, default val,test] [tag]

Every placement of the human kick-off formations of held-out coaches is scored three times: with
the real teams, with the opposing team replaced by the opposing team of another formation (its
players take the table rows, and on the pitch the squares, of the real ones), and with the
team-mates of the player being placed replaced in the same way. A head that ignores a team loses
nothing when it is replaced. Reported per head (0 = defence, the kicking side; 1 = offence, the
receiving side): the loss with the real teams, the rise in loss for each replacement with a 95%
interval (formations are resampled in groups of 16), and how far the predicted distribution moves
(mean total variation distance). Writes paper/formation_swap[_tag].json and, without a tag,
paper/swap_body.tex.
"""
from __future__ import annotations

import json
import math
import os
import sys

import numpy as np
import torch

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path[:0] = [ROOT, os.path.join(ROOT, "..", "setup_bc")]
from gmodel import GamePolicy  # noqa: E402
from gtrain import to_torch  # noqa: E402
from model import set_loss  # noqa: E402  (ml/setup_bc)
from train import batches, load_protos  # noqa: E402  (ml/setup_bc)

TEAM_MAX = 24
SETUPS = os.path.join(ROOT, "..", "setup_bc", "data", "setups_h.jsonl")


def replaced(t, lo, hi, g, keep_cur):
    """Table rows lo..hi of every step take the players of the same rows of a step of ANOTHER
    formation (one whose rows lo..hi differ); the k-th player present takes the donor's k-th."""
    f, s = t["feats"].clone(), t["skills"].clone()
    B = f.shape[0]
    valid = (t["feats"].abs().sum(-1) > 0).cpu().numpy()
    team = t["feats"][:, lo:hi].flatten(1)
    other = (team[:, None] != team[None]).any(-1).cpu().numpy()        # [B, B] a different team
    done = np.zeros(B, bool)
    for i in range(B):
        cand = np.flatnonzero(other[i] & valid[:, lo:hi].any(1))
        if not len(cand):
            continue
        j = int(cand[g.integers(len(cand))])
        src = [r for r in range(lo, hi) if valid[j, r]]
        cur = int(t["cur"][i]) - 1
        k = 0
        for r in range(lo, hi):
            if valid[i, r] and not (keep_cur and r == cur):
                q = src[k % len(src)]
                f[i, r], s[i, r] = t["feats"][j, q], t["skills"][j, q]
                k += 1
        done[i] = True
    return dict(t, feats=f, skills=s), done


@torch.no_grad()
def main():
    ckpt = sys.argv[1]
    splits = (sys.argv[2] if len(sys.argv) > 2 else "val,test").split(",")
    tag = sys.argv[3] if len(sys.argv) > 3 else ""
    ck = torch.load(ckpt, map_location="cuda", weights_only=False)
    model = GamePolicy(**ck["hp"]).cuda()
    model.load_state_dict(ck["model"])
    model.eval()
    _, data, _ = load_protos(SETUPS, vocab=ck["vocab"])
    protos = [p for s in splits for p in data[s]]
    g = np.random.default_rng(7)
    groups = []                                              # per group of 16 formations, per head: sums
    for b in batches(protos, np.random.default_rng(123), 16, augment=False):
        t = to_torch(b, "cuda")
        head = t["head"].long().cpu().numpy()
        logits = model.forward_setup(t)
        base = set_loss(logits, t["target"]).cpu().numpy()
        p0 = torch.softmax(logits, -1)
        row = {}
        for name, (lo, hi, keep) in (("opp", (TEAM_MAX, 2 * TEAM_MAX, False)), ("own", (0, TEAM_MAX, True))):
            v, done = replaced(t, lo, hi, g, keep)
            lg = model.forward_setup(v)
            loss = set_loss(lg, t["target"]).cpu().numpy()
            tv = (0.5 * (torch.softmax(lg, -1) - p0).abs().sum(-1)).cpu().numpy()
            for h in (0, 1):
                m = (head == h) & done
                row[(name, h)] = (float(base[m].sum()), float(loss[m].sum()), float(tv[m].sum()), int(m.sum()))
        groups.append(row)

    out = {"ckpt": ckpt, "epoch": ck["epoch"], "splits": splits, "formations": len(protos), "heads": {}}
    tex = []
    for h, label in ((0, "Defence (kicking)"), (1, "Offence (receiving)")):
        res = {}
        for name in ("opp", "own"):
            a = np.array([gr[(name, h)] for gr in groups])           # [G, 4]
            n = a[:, 3].sum()
            real, swapped, tv = a[:, 0].sum() / n, a[:, 1].sum() / n, a[:, 2].sum() / n
            boot = np.random.default_rng(1)
            deltas = []
            for _ in range(2000):
                s = a[boot.integers(len(a), size=len(a))]
                deltas.append((s[:, 1].sum() - s[:, 0].sum()) / s[:, 3].sum())
            lo_, hi_ = np.percentile(deltas, [2.5, 97.5])
            res[name] = {"n": int(n), "real": real, "swapped": swapped, "delta": swapped - real, "lo": float(lo_),
                         "hi": float(hi_), "tv": tv}
        out["heads"][h] = res
        o, w = res["opp"], res["own"]
        print(f"{label:20s} placements {o['n']:6d}  real {o['real']:.3f} | other opponent {o['delta']:+.3f} "
              f"[{o['lo']:+.3f}, {o['hi']:+.3f}] moves {100 * o['tv']:.1f}% | other team-mates {w['delta']:+.3f} "
              f"[{w['lo']:+.3f}, {w['hi']:+.3f}] moves {100 * w['tv']:.1f}%")
        ci = lambda r: f"${r['delta']:+.3f}$ {{\\scriptsize[${r['lo']:+.3f}$, ${r['hi']:+.3f}$]}}"   # noqa: E731
        tex.append(" & ".join([label, f"{o['n']:,}", f"{o['real']:.3f}", ci(w), f"{100 * w['tv']:.1f}\\%", ci(o),
                               f"{100 * o['tv']:.1f}\\%"]) + " \\\\")
    assert not math.isnan(out["heads"][0]["opp"]["real"])
    with open(os.path.join(HERE, f"formation_swap{'_' + tag if tag else ''}.json"), "w") as f:
        json.dump(out, f, indent=1)
    if not tag:
        with open(os.path.join(HERE, "swap_body.tex"), "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(tex) + "\n")


if __name__ == "__main__":
    main()
