"""A coach-level split whose validation and test sets have the race distribution of the corpus.

    python make_split.py [--teams D:/ffb_game_bc/replay_teams_g12/human.jsonl] [--share 0.08] [--out data/coach_split_v2.json]

The rule of train.split_of stays: every coach is in exactly one group, a held-out coach never
reaches training in any role (a training coach's team against a held-out coach is in no split),
and validation and test share no game. Only the assignment of coaches to groups changes: instead
of a hash of the coach, it is chosen to minimise

    TV(validation, corpus) + TV(test, corpus) + TV(train, corpus)
    + how far validation and test are from `--share` of the teams each
    + 3 x the share of teams that end up in no split

where TV is the total variation distance between race distributions (unit: a team in a game; races
with five or fewer teams count as one) over the teams actually in the split. No held-out coach may
hold more than `--cap` of its split's teams. Greedy start, then local search (move or swap coaches).
Use it with FFB_COACH_SPLIT=<file> (train.bucket); without that variable the old hash split holds.
"""
from __future__ import annotations

import argparse
import collections
import json
import os
import random

HERE = os.path.dirname(os.path.abspath(__file__))
GROUPS = ("train", "val", "test")


def load(teams_file, coaches_file):
    with open(coaches_file) as f:
        coaches = json.load(f)
    teams = []                                           # (coach, opponent's coach, race)
    with open(teams_file, encoding="utf-8") as f:
        for line in f:
            r = json.loads(line)
            if r["replay"] not in coaches or "pregame" not in r:
                continue
            c = coaches[r["replay"]]
            for me, them in (("home", "away"), ("away", "home")):
                teams.append((c[me]["coach"], c[them]["coach"], r["pregame"][me]["race"]))
    every = sorted({c[s]["coach"] for c in coaches.values() for s in ("home", "away")})
    return teams, every


def member(a, b):
    """train.split_of on the two coaches' groups."""
    if a == "train":
        return "train" if b == "train" else None
    return a if b in ("train", a) else None


class Split:
    def __init__(self, teams, names, share, cap):
        count = collections.Counter(r for _, _, r in teams)
        races = sorted(r for r, c in count.items() if c > 5)
        self.rid = {r: i for i, r in enumerate(races)}
        self.k = len(races) + 1                          # the last bucket: every rare race
        self.teams = [(a, b, self.rid.get(r, self.k - 1)) for a, b, r in teams]
        self.n = len(teams)
        self.corpus = [0.0] * self.k
        for _, _, r in self.teams:
            self.corpus[r] += 1 / self.n
        self.share, self.cap, self.lost_weight = share, cap, 3.0
        self.of = collections.defaultdict(list)          # coach -> indexes of the teams it touches
        for i, (a, b, _) in enumerate(self.teams):
            self.of[a].append(i)
            self.of[b].append(i)
        self.own = collections.Counter(a for a, _, _ in self.teams)
        self.group = {c: "train" for c in names}
        self.cnt = {g: [0] * self.k for g in GROUPS}
        self.size = {g: 0 for g in GROUPS}
        self.where = [None] * self.n
        for i in range(self.n):
            self._put(i)

    def _put(self, i):
        a, b, r = self.teams[i]
        s = member(self.group[a], self.group[b])
        self.where[i] = s
        if s:
            self.cnt[s][r] += 1
            self.size[s] += 1

    def _take(self, i):
        s = self.where[i]
        if s:
            self.cnt[s][self.teams[i][2]] -= 1
            self.size[s] -= 1

    def assign(self, coach, g):
        touched = set(self.of[coach])
        for i in touched:
            self._take(i)
        self.group[coach] = g
        for i in touched:
            self._put(i)

    def tv(self, g):
        n = self.size[g]
        if not n:
            return 1.0
        return 0.5 * sum(abs(c / n - p) for c, p in zip(self.cnt[g], self.corpus))

    def cost(self):
        target = self.share * self.n
        size = sum(abs(self.size[g] - target) / target for g in ("val", "test"))
        lost = 1 - sum(self.size.values()) / self.n
        return self.tv("val") + self.tv("test") + self.tv("train") + size + self.lost_weight * lost

    def allowed(self, coach, g):
        return g == "train" or self.own[coach] <= self.cap * self.share * self.n


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--teams", default="D:/ffb_game_bc/replay_teams_g12/human.jsonl")
    ap.add_argument("--coaches", default=os.path.join(HERE, "data", "coaches.json"))
    ap.add_argument("--out", default=os.path.join(HERE, "data", "coach_split_v2.json"))
    ap.add_argument("--share", type=float, default=0.08, help="teams in validation, and in test, as a share of all teams")
    ap.add_argument("--cap", type=float, default=0.03, help="largest share of a held-out split one coach may hold")
    ap.add_argument("--steps", type=int, default=60000)
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()
    teams, names = load(args.teams, args.coaches)
    rng = random.Random(args.seed)
    s = Split(teams, names, args.share, args.cap)
    playing = [c for c in names if s.own[c]]

    # greedy start: the coach that lowers the cost most, from a random handful, until both are full
    for g in ("val", "test"):
        while s.size[g] < args.share * s.n:
            pool = [c for c in rng.sample(playing, 80) if s.group[c] == "train" and s.allowed(c, g)]
            best, best_cost = None, None
            for c in pool:
                s.assign(c, g)
                v = s.tv(g)
                s.assign(c, "train")
                if best is None or v < best_cost:
                    best, best_cost = c, v
            if best is None:
                break
            s.assign(best, g)
    cost = s.cost()
    print(f"greedy: cost {cost:.4f}", {g: (s.size[g], round(s.tv(g), 3)) for g in GROUPS}, flush=True)

    # local search: move one coach to another group, or swap the groups of two coaches
    for step in range(args.steps):
        a = rng.choice(playing)
        if rng.random() < 0.5:
            moves = [(a, rng.choice([g for g in GROUPS if g != s.group[a]]))]
        else:
            b = rng.choice(playing)
            if s.group[a] == s.group[b]:
                continue
            moves = [(a, s.group[b]), (b, s.group[a])]
        if not all(s.allowed(c, g) for c, g in moves):
            continue
        before = [(c, s.group[c]) for c, _ in moves]
        for c, g in moves:
            s.assign(c, g)
        new = s.cost()
        if new < cost - 1e-12:
            cost = new
        else:
            for c, g in before:
                s.assign(c, g)
        if (step + 1) % 20000 == 0:
            print(f"step {step + 1}: cost {cost:.4f}", {g: (s.size[g], round(s.tv(g), 3)) for g in GROUPS}, flush=True)

    held = {g: sorted(c for c in names if s.group[c] == g) for g in ("val", "test")}
    lost = s.n - sum(s.size.values())
    print(f"teams {s.n}: " + ", ".join(f"{g} {s.size[g]} (TV {s.tv(g):.3f})" for g in GROUPS) + f", in no split {lost} ({100 * lost / s.n:.1f}%)")
    print("coaches:", {g: sum(1 for c in names if s.group[c] == g) for g in GROUPS},
          "| largest held-out coach:", {g: max((s.own[c] for c in held[g]), default=0) for g in held})
    with open(args.out, "w") as f:
        json.dump({"note": "coach -> group for the coaches held out; every other coach is train (make_split.py)",
                   "share": args.share, "cap": args.cap, "seed": args.seed, "val": held["val"], "test": held["test"]}, f, indent=0)
    print("wrote", args.out)


if __name__ == "__main__":
    main()
