"""The model's defensive formations in the situations of the human setups of formation_stats.py.

    python paper/formation_model.py [--ckpt runs/g10_dugout/epoch_141.pt]

For every human setup that formation_stats.py counts (first kick-off, nice weather, BB2025, eleven
placed, every player available) the model sets up the same team against the same opponent, once by
sampling every placement from its distribution and once by taking the most likely placement. The
formations are counted like the human ones: on occupied squares only, a formation and its mirror
image as one. Writes paper/formation_model.json: per race, the number of setups and every sampled
formation with its count and most common variant ([x, y, position id], own end zone at x = 0), the
same for the most likely formations (`greedy`), and how often the model's formation is exactly the
coach's (`same_sampled`, `same_greedy`).
"""
from __future__ import annotations

import argparse
import collections
import json
import os
import sys

import torch

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)
sys.path.insert(0, HERE)

import gfeatures  # noqa: E402,F401  (puts ml/setup_bc on the path)
from features import A_SKIP, build_proto, xy  # noqa: E402  (ml/setup_bc)
from formation_stats import canon, common_variant, qualifying  # noqa: E402
from gmodel import GamePolicy  # noqa: E402
from rollout import rollout  # noqa: E402  (ml/setup_bc)
from serve import SetupView  # noqa: E402


def tally(forms):
    top = []
    for key, insts in sorted(forms.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        i, c = common_variant(insts)
        top.append({"squares": list(key), "count": len(insts), "example": insts[i], "variant_count": c})
    return top


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ckpt", default=os.path.join(ROOT, "runs", "g10_dugout", "epoch_141.pt"))
    ap.add_argument("--min-setups", type=int, default=20)
    ap.add_argument("--kind", default="defense", choices=["defense", "offense"])
    args = ap.parse_args()
    device = torch.device("cuda" if torch.cuda.is_available() else "cpu")
    ck = torch.load(args.ckpt, map_location=device, weights_only=False)
    model = GamePolicy(**ck["hp"]).to(device)
    model.load_state_dict(ck["model"])
    model.eval()
    view = SetupView(model)

    races, protos, human, positions = [], [], [], []
    for race, rec, me, placed in qualifying(args.kind):
        proto, _ = build_proto(rec, ck["vocab"], check=False)
        proto.z = 0.5
        positions.append({p["id"]: p["position_id"] for p in rec["players"]})
        races.append(race)
        protos.append(proto)
        human.append(canon(placed)[0])
    with torch.no_grad():
        _, sampled = rollout(view, protos, device, 1.0, 0, keep_probs=True, batch=256)
        _, greedy = rollout(view, protos, device, 0.0, 0, keep_probs=True, batch=256)

    def placements(i, trace):
        return [(xy(a)[0], xy(a)[1], positions[i][protos[i].ids[row]]) for row, a, _ in trace if a != A_SKIP]

    out = {"epoch": ck["epoch"]}
    for race in sorted(set(races), key=lambda r: -races.count(r)):
        idx = [i for i, r in enumerate(races) if r == race]
        if len(idx) < args.min_setups:
            continue
        res = {"n": len(idx)}
        for name, traces in (("sampled", sampled), ("greedy", greedy)):
            forms = collections.defaultdict(list)
            same = short = 0
            for i in idx:
                pl = placements(i, traces[i])
                short += len(pl) != 11
                key, inst = canon(pl)
                forms[key].append(inst)
                same += key == human[i]
            res[name] = {"distinct": len(forms), "top": tally(forms), "same_as_coach": same, "not_eleven": short}
        res["top"], res["distinct"] = res["sampled"]["top"], res["sampled"]["distinct"]
        out[race] = res
        print(f"{race.encode('ascii', 'replace').decode():20s} {len(idx):3d} setups | sampled: {res['distinct']:3d} distinct, top "
              f"{[t['count'] for t in res['top'][:3]]}, same as the coach {res['sampled']['same_as_coach']} | greedy: "
              f"{res['greedy']['distinct']:3d} distinct, top {[t['count'] for t in res['greedy']['top'][:3]]}, same as the coach "
              f"{res['greedy']['same_as_coach']} | not eleven {res['sampled']['not_eleven']}/{res['greedy']['not_eleven']}", flush=True)
    with open(os.path.join(HERE, "formation_model.json" if args.kind == "defense" else f"formation_model_{args.kind}.json"), "w") as f:
        json.dump(out, f)


if __name__ == "__main__":
    main()
