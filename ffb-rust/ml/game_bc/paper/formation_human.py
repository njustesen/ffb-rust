"""Do human coaches set up differently against different opponents?

    python paper/formation_human.py

For every human kick-off formation: four numbers that describe it (players on the line of
scrimmage, players in the wide zones, mean distance of the players from the line, players more than
three squares back). With the coach's own race held fixed, how much of the variance of each number
does the opponent's race explain (eta squared)? The chance level comes from shuffling the opponent
races between GAMES of the same own race (a game is shuffled as a whole, since the formations
within a game share coach and opponent). Writes paper/formation_human.json.
"""
from __future__ import annotations

import json
import os
from collections import defaultdict

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
SETUPS = os.path.join(HERE, "..", "..", "setup_bc", "data", "setups_h.jsonl")
NAMES = ("on the line of scrimmage", "in the wide zones", "mean distance from the line", "more than three squares back")


def describe(rec):
    me = "home" if rec["setting_home"] else "away"
    pos = [(p["x"], p["y"]) for p in rec["players"] if p["side"] == me and p["x"] is not None]
    if len(pos) < 7:
        return None
    depth = np.array([12 - x if me == "home" else x - 13 for x, _ in pos], float)
    wide = sum(1 for _, y in pos if y <= 3 or y >= 11)
    return [float((depth == 0).sum()), float(wide), float(depth.mean()), float((depth > 3).sum())]


def eta2(x, own, opp):
    """Variance of x explained by opp within own, over the variance within own. x [N, D]."""
    between = np.zeros(x.shape[1])
    total = np.zeros(x.shape[1])
    for o in np.unique(own):
        m = own == o
        xo = x[m]
        mu = xo.mean(0)
        total += ((xo - mu) ** 2).sum(0)
        for q in np.unique(opp[m]):
            xq = xo[opp[m] == q]
            between += len(xq) * (xq.mean(0) - mu) ** 2
    return between / total


def main():
    rows = defaultdict(list)                       # kind -> (game key, own race, opp race, descriptor)
    with open(SETUPS, encoding="utf-8") as f:
        for line in f:
            r = json.loads(line)
            if r["kind"] not in ("defense", "offense"):
                continue
            d = describe(r)
            if d is None:
                continue
            me, them = ("home", "away") if r["setting_home"] else ("away", "home")
            foes = [p for p in r["players"] if p["side"] == them and p["state"] != "MISSING"]
            if not foes:
                continue
            z = [float(np.mean([p[k] for p in foes])) for k in ("ma", "st", "av")]
            rows[r["kind"]].append(((r["replay_id"], me), r[me]["race"], r[them]["race"], d, z))
    out = {}
    rng = np.random.default_rng(3)
    for kind, rs in rows.items():
        games = sorted({g for g, *_ in rs})
        gi = {g: i for i, g in enumerate(games)}
        g_of = np.array([gi[g] for g, *_ in rs])
        races = sorted({r[1] for r in rs} | {r[2] for r in rs})
        ri = {r: i for i, r in enumerate(races)}
        own = np.array([ri[r[1]] for r in rs])
        opp = np.array([ri[r[2]] for r in rs])
        x = np.array([r[3] for r in rs])
        z = np.array([r[4] for r in rs])
        # correlation of each measure with the opponent's mean MA / ST / AV, own race held fixed
        xc, zc = x.copy(), z.copy()
        for o in np.unique(own):
            m = own == o
            xc[m] -= xc[m].mean(0)
            zc[m] -= zc[m].mean(0)
        g_z = np.zeros((len({g for g, *_ in rs}), 3))
        corr = lambda a, b: (a[:, :, None] * b[:, None, :]).sum(0) / np.sqrt(     # noqa: E731
            (a ** 2).sum(0)[:, None] * (b ** 2).sum(0)[None, :] + 1e-12)
        real_c = corr(xc, zc)
        g_own = np.zeros(len(games), int)
        g_opp = np.zeros(len(games), int)
        g_own[g_of], g_opp[g_of] = own, opp
        g_z[g_of] = zc
        real = eta2(x, own, opp)
        perm, perm_c = [], []
        for _ in range(2000):
            src = np.arange(len(games))
            for o in np.unique(g_own):
                idx = np.flatnonzero(g_own == o)
                src[idx] = rng.permutation(idx)
            perm.append(eta2(x, own, g_opp[src][g_of]))
            perm_c.append(corr(xc, g_z[src][g_of]))
        perm, perm_c = np.array(perm), np.array(perm_c)
        p = ((perm >= real).sum(0) + 1) / (len(perm) + 1)
        p_c = ((np.abs(perm_c) >= np.abs(real_c)).sum(0) + 1) / (len(perm_c) + 1)
        for i, n in enumerate(NAMES):
            print(f"   corr {n:32s} " + "  ".join(f"opp {k} {real_c[i, j]:+.3f} (p {p_c[i, j]:.4f})"
                                                   for j, k in enumerate(("MA", "ST", "AV"))))
        correlations = {n: {k: {"r": float(real_c[i, j]), "p": float(p_c[i, j])} for j, k in enumerate(("MA", "ST", "AV"))}
                        for i, n in enumerate(NAMES)}
        out[kind] = {"formations": len(rs), "games": len(games), "races": len(races), "correlations": correlations,
                     "measures": {n: {"eta2": float(real[i]), "chance": float(perm[:, i].mean()),
                                      "chance_hi": float(np.percentile(perm[:, i], 97.5)), "p": float(p[i])}
                                  for i, n in enumerate(NAMES)}}
        print(kind, "formations", len(rs), "games", len(games), "races", len(races))
        for i, n in enumerate(NAMES):
            print(f"   {n:32s} explained by the opponent's race {100 * real[i]:5.2f}%   chance {100 * perm[:, i].mean():5.2f}% "
                  f"(97.5th pct {100 * np.percentile(perm[:, i], 97.5):5.2f}%)   p {p[i]:.4f}")
    with open(os.path.join(HERE, "formation_human.json"), "w") as f:
        json.dump(out, f, indent=1)


if __name__ == "__main__":
    main()
