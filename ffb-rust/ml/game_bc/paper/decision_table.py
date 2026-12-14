"""Decisions by type: the human training set against games the model plays against itself.

    python paper/decision_table.py <shards dir> <policy log dir>

Training set: every decision of the training split in the shards, typed by its kind and label.
Model games: every decision in the policy logs written by serve.py --log-prefix. Prints counts,
shares, and a LaTeX table body; writes paper/decision_table.json.
"""
from __future__ import annotations

import collections
import glob
import json
import os
import sys

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.join(ROOT, "..", "setup_bc"))
from gfeatures import KINDS, N_SQ, NS, T  # noqa: E402

TYPE = {v: k for k, v in T.items()}
NONSQ = {v: k for k, v in NS.items()}
KIND = {v: k for k, v in KINDS.items()} if isinstance(KINDS, dict) else dict(enumerate(KINDS))
ROWS = [  # (group, row name, kind, action types)
    ("Player activation", "Move", "turn", ("ACT_MOVE",)),
    ("Player activation", "Block", "turn", ("ACT_BLOCK",)),
    ("Player activation", "Blitz", "turn", ("ACT_BLITZ",)),
    ("Player activation", "Pass", "turn", ("ACT_PASS",)),
    ("Player activation", "Hand-off", "turn", ("ACT_HANDOFF",)),
    ("Player activation", "Foul", "turn", ("ACT_FOUL",)),
    ("Player activation", "Special attack", "turn", ("ACT_ATTACK",)),
    ("Player activation", "Secure the Ball", "turn", ("ACT_SECURE",)),
    ("Player activation", "Throw or Kick Team-Mate", "turn", ("ACT_TTM", "ACT_KTM")),
    ("Player activation", "Other special actions", "turn",
     ("ACT_BOMB", "ACT_CONFUSION", "ACT_FORGO", "ACT_MULTI", "ACT_PUNT", "ACT_CHOMP")),
    ("Player activation", "End turn", "turn", ("END_TURN",)),
    ("During the action", "Move to a square", "move", ("MOVE_TO", "MOVE_SHORT")),
    ("During the action", "End the action", "move", ("END_ACTION",)),
    ("During the action", "Throw the block (blitz)", "move", ("BLOCK_TARGET",)),
    ("During the action", "Pass", "move", ("PASS_TO",)),
    ("During the action", "Hand-off", "move", ("HANDOFF_TO",)),
    ("During the action", "Foul", "move", ("FOUL_TARGET",)),
    ("During the action", "Gaze", "move", ("SPECIAL_TARGET",)),
    ("Other", "Target of a block or blitz", "block_target", ("BLOCK_TARGET",)),
    ("Other", "Block die", "block_die", None),
    ("Other", "Push target", "push", None),
    ("Other", "Follow-up", "follow_up", None),
    ("Questions from the game", "Re-roll the block dice or a failed roll", "reroll", None),
    ("Questions from the game", "Use a skill", "skill", None),
    ("Questions from the game", "Use the apothecary", "apothecary", None),
    ("Questions from the game", "Argue the call", "argue", None),
    ("Questions from the game", "Kick or receive", "receive", None),
    ("Questions from the game", "Kick-off target", "kick", None),
    ("Questions from the game", "A player or a square", ("choose_player", "throw_target", "touchback"), None),
    ("Questions from the game", "Other yes or no questions",
     ("coin", "bribe", "use_inducement", "intercept", "bloodlust", "apo_choice"), None),
    ("Questions from the game", "One of a list", "pick", None),
    ("Questions from the game", "Inducement purchase", "buy", None),
]


def match(k: str, t: str, kind, types) -> bool:
    """Is a decision of kind `k` with chosen type `t` counted in the row (kind, types)?"""
    return (k == kind if isinstance(kind, str) else k in kind) and (types is None or t in types)


def type_of(label: int) -> str:
    return TYPE[label // N_SQ] if label < len(T) * N_SQ else NONSQ[label]


def main():
    shards, logs = sys.argv[1], sys.argv[2]
    train = collections.Counter()
    sizes = collections.Counter()
    for f in sorted(glob.glob(os.path.join(shards, "shard_*.npz"))):
        d = np.load(f)
        for s in np.unique(d["split"]):
            sizes[int(s)] += int((d["split"] == s).sum())
        m = d["split"] == 0
        for k, lab in zip(d["kind"][m], d["label"][m]):
            train[(KIND[int(k)], type_of(int(lab)))] += 1
    print("split sizes", dict(sizes))
    model = collections.Counter()
    games = set()
    for f in glob.glob(os.path.join(logs, "*.policy.*.jsonl")):
        games.add(os.path.basename(f).split(".policy.")[0])
        with open(f) as fh:
            for line in fh:
                r = json.loads(line)
                t = r["chosen"].get("type")
                if r["k"] != "setup" and t:
                    model[(r["k"], t)] += 1

    def count(c, kind, types):
        return sum(v for (k, t), v in c.items() if match(k, t, kind, types))

    nt, nm = sum(train.values()), sum(model.values())
    out, tex, group = [], [], None
    for g, name, kind, types in ROWS:
        a, b = count(train, kind, types), count(model, kind, types)
        out.append({"group": g, "row": name, "train": a, "train_share": a / nt, "model": b, "model_share": b / max(nm, 1)})
        if g != group:
            tex.append(f"\\multicolumn{{5}}{{@{{}}l}}{{\\emph{{{g}}}}} \\\\")
            group = g
        tex.append(f"\\quad {name} & {a:,} & {100 * a / nt:.2f}\\% & {b:,} & {100 * b / max(nm, 1):.2f}\\% \\\\")
        print(f"{g:18s} {name:22s} {a:9,d} {100 * a / nt:6.2f}%   {b:7,d} {100 * b / max(nm, 1):6.2f}%")
    covered_t, covered_m = sum(r["train"] for r in out), sum(r["model"] for r in out)
    print(f"{'All':41s} {nt:9,d} (rows cover {covered_t:,})   {nm:7,d} (rows cover {covered_m:,})  games {len(games)}")
    print("\n".join(tex))
    with open(os.path.join(HERE, "decision_table.json"), "w") as f:
        json.dump({"rows": out, "train_total": nt, "model_total": nm, "games": len(games), "shards": shards, "logs": logs}, f, indent=1)


if __name__ == "__main__":
    main()
