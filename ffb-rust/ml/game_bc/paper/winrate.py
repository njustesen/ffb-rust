"""Win rate of a checkpoint from its arena file, and the paired difference to another one.

    python paper/winrate.py <arena.jsonl> [other arena.jsonl]
"""
import json
import math
import sys


def load(path):
    out = {}
    for line in open(path):
        r = json.loads(line)
        if r.get("error") or not r.get("finished") or r.get("pairing") != "model" or r["game"] in out:
            continue
        me, other = (r["home"], r["away"]) if r["home"]["agent"] == "model" else (r["away"], r["home"])
        out[r["game"]] = (1.0 if me["score"] > other["score"] else 0.5 if me["score"] == other["score"] else 0.0,
                          me["score"], other["score"])
    return out


def stat(v):
    m = sum(v) / len(v)
    return m, 1.96 * math.sqrt(sum((x - m) ** 2 for x in v) / max(len(v) - 1, 1) / len(v))


a = load(sys.argv[1])
m, ci = stat([w for w, _, _ in a.values()])
print(f"{len(a)} games: win {m:.3f} +-{ci:.3f}  td for {sum(s for _, s, _ in a.values()) / len(a):.2f}  against {sum(o for _, _, o in a.values()) / len(a):.2f}")
if len(sys.argv) > 2:
    b = load(sys.argv[2])
    common = sorted(set(a) & set(b))
    mb, cib = stat([b[g][0] for g in common])
    ma, cia = stat([a[g][0] for g in common])
    d, cid = stat([a[g][0] - b[g][0] for g in common])
    print(f"paired on {len(common)} games: {ma:.3f} +-{cia:.3f} against {mb:.3f} +-{cib:.3f}, difference {d:+.3f} +-{cid:.3f}")
