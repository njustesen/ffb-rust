"""Decision files -> training shards.

    python build.py --decisions D:/ffb_game_bc/decisions --out D:/ffb_game_bc/shards

Reads every `<id>.decisions.jsonl.gz` written by `ffb-replay decisions`, encodes the decisions
(gfeatures.encode) and writes `.npz` shards of --per-shard replays. Resumable: finished shards
are skipped. The split is the coach-level split of ml/setup_bc (train.split_of): a decision
belongs to the split of the coach who made it.
"""
from __future__ import annotations

import argparse
import collections
import glob
import gzip
import json
import os
import time

import numpy as np

from gfeatures import KINDS, Roster, encode
from night import must_stop

HERE = os.path.dirname(os.path.abspath(__file__))
SPLITS = {"train": 0, "val": 1, "test": 2}


def replay_lines(path: str):
    with gzip.open(path, "rt", encoding="utf-8") as f:
        for line in f:
            yield json.loads(line)


def clean(lines, dropped):
    """Drops select-then-deselect clicks: an activation immediately followed by "end the action"
    of that same player before it moved or did anything. They are interface noise, not decisions,
    and teach the policy to activate a player and stop."""
    held = None
    for rec in lines:
        if rec["t"] == "d" and rec["k"] == "move" and rec["y"].get("end") and not any(
                rec.get(k) for k in ("tr", "hr", "qs", "sd", "sw")):
            act = rec["s"]["acting"]
            if act and act["move"] == 0 and not act["has_moved"] and not act["has_blocked"]:
                dropped["move: ended before moving (deselect)"] += 1
                if held is not None and not held["y"].get("end") and held["y"].get("p") == act["p"]:
                    dropped["turn: deselected activation"] += 1
                    held = None
                continue
        if held is not None:
            yield held
            held = None
        if rec["t"] == "d" and rec["k"] == "turn":
            held = rec
        else:
            yield rec
    if held is not None:
        yield held


def final_scores(actions_dir: str | None) -> dict[str, tuple[int, int]]:
    """Replay id -> final (home, away) score, from the first line of each `<id>.actions.jsonl` of an
    `ffb-replay` actions run (the decision files end at the last decision, before a late touchdown)."""
    out = {}
    if actions_dir:
        for path in glob.glob(os.path.join(actions_dir, "**", "*.actions.jsonl"), recursive=True):
            with open(path, encoding="utf-8") as f:
                line = f.readline()
            if line.strip():
                r = json.loads(line)
                out[str(r["replay_id"])] = (int(r["final_score_home"]), int(r["final_score_away"]))
    return out


def sign3(own: int, opp: int) -> int:
    """0 = worse for the deciding team, 1 = level, 2 = better."""
    return 1 + (own > opp) - (own < opp)


def annotate_outcomes(lines: list[dict], final: tuple[int, int] | None) -> None:
    """Adds rec["_v"] = (game, half, drive) to every decision, each 0 / 1 / 2 from the deciding
    team's point of view:
      game   lose / draw / win the match (final score);
      half   score fewer / as many / more touchdowns than the opponent in the half being played;
      drive  the opponent scores next / nobody scores before the half ends / the team scores next.
    """
    ds = [r for r in lines if r["t"] == "d"]
    if not ds:
        return
    score = [tuple(r["s"]["score"]) for r in ds]
    half = [r["s"]["half"] for r in ds]
    final = final or score[-1]
    start, end = {}, {}
    for i, h in enumerate(half):
        start.setdefault(h, score[i])
    for h in start:
        later = [score[i] for i in range(len(ds)) if half[i] > h]
        end[h] = later[0] if later else final
    event = None                                          # (home delta, away delta) that ends the drive
    for i in range(len(ds) - 1, -1, -1):
        nxt_score, nxt_half = (score[i + 1], half[i + 1]) if i + 1 < len(ds) else (final, half[i])
        if nxt_score != score[i]:
            event = (nxt_score[0] - score[i][0], nxt_score[1] - score[i][1])
        elif nxt_half != half[i]:
            event = None
        me = 0 if ds[i]["home"] else 1
        h = half[i]
        in_half = (end[h][0] - start[h][0], end[h][1] - start[h][1])
        ds[i]["_v"] = (sign3(final[me], final[1 - me]), sign3(in_half[me], in_half[1 - me]),
                       1 if event is None else sign3(event[me], event[1 - me]))


def build_vocab(files: list[str]) -> dict[str, int]:
    """Skill name -> id over every roster and used-skill list (0 = padding, 1 = unknown)."""
    names = set()
    for path in files:
        for rec in replay_lines(path):
            if rec["t"] == "roster":
                names.update(s for p in rec["players"] for s in p["skills"])
            else:
                for used in rec["s"]["used_skills"].values():
                    names.update(used)
    return {n: i + 2 for i, n in enumerate(sorted(names))}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--decisions", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--coaches", default=os.path.join(HERE, "..", "setup_bc", "data", "coaches.json"))
    ap.add_argument("--vocab", default=None, help="reuse this vocab.json (default: <out>/vocab.json, built if missing)")
    ap.add_argument("--per-shard", type=int, default=48)
    ap.add_argument("--limit", type=int, default=0, help="only the first N replays")
    ap.add_argument("--stop-at", default="08:00", help="HH:MM: stop cleanly at this time (see night.py)")
    ap.add_argument("--window-start", default="20:00", help="HH:MM: when the compute window opens (night.py)")
    ap.add_argument("--actions-dir", default=None,
                    help="an `ffb-replay` actions output folder: the final score of each replay (outcome labels)")
    args = ap.parse_args()
    finals = final_scores(args.actions_dir)

    from train import split_of           # ml/setup_bc (on sys.path through gfeatures)
    with open(args.coaches) as f:
        coaches = json.load(f)
    files = sorted(glob.glob(os.path.join(args.decisions, "*.decisions.jsonl.gz")))
    if args.limit:
        files = files[:args.limit]
    os.makedirs(args.out, exist_ok=True)
    vpath = args.vocab or os.path.join(args.out, "vocab.json")
    if os.path.exists(vpath):
        with open(vpath) as f:
            vocab = json.load(f)
    else:
        vocab = build_vocab(files)
        with open(vpath, "w") as f:
            json.dump(vocab, f)
    print(f"{len(files)} replays, {len(vocab)} skills")

    written, dropped = collections.Counter(), collections.Counter()
    for lo in range(0, len(files), args.per_shard):
        if must_stop(args.stop_at, start=args.window_start):
            print(f"stopping at {time.strftime('%H:%M')} (--stop-at {args.stop_at}); rerun to continue")
            break
        out = os.path.join(args.out, f"shard_{lo // args.per_shard:04d}.npz")
        if os.path.exists(out):
            continue
        cols = collections.defaultdict(list)
        rosters, legal, prob, offsets = [], [], [], [0]
        for path in files[lo:lo + args.per_shard]:
            rid = os.path.basename(path).split(".")[0]
            if rid not in coaches:
                dropped["replay not in coaches.json"] += 1
                continue
            roster = None
            lines = list(replay_lines(path))
            annotate_outcomes(lines, finals.get(rid))
            if rid not in finals:
                dropped["(final score taken from the last decision)"] += 1
            for rec in clean(iter(lines), dropped):
                if rec["t"] == "roster":
                    roster = Roster(rec, vocab)
                    rosters.append(roster)
                    continue
                split = split_of({"replay_id": rid, "setting_home": rec["home"]}, coaches)
                if split is None:
                    dropped["straddles the split"] += 1
                    continue
                try:
                    e, why = encode(rec, roster, vocab)
                except (KeyError, IndexError, TypeError) as ex:      # a malformed record: count, go on
                    e, why = None, f"{rec['k']}: {type(ex).__name__}"
                if e is None:
                    dropped[why] += 1
                    continue
                written[(split, KINDS[e["kind"]])] += 1
                legal.append(e.pop("legal"))
                prob.append(e.pop("prob"))
                offsets.append(offsets[-1] + len(legal[-1]))
                e["roster"], e["split"], e["replay"] = len(rosters) - 1, SPLITS[split], int(rid)
                e["v_game"], e["v_half"], e["v_drive"] = (np.int8(v) for v in rec["_v"])
                for k, v in e.items():
                    cols[k].append(v)
        if not cols:
            continue
        arrays = {k: np.stack(v) if isinstance(v[0], np.ndarray) else np.asarray(v) for k, v in cols.items()}
        arrays.update(legal=np.concatenate(legal), prob=np.concatenate(prob), offsets=np.asarray(offsets, np.int64),
                      r_feats=np.stack([r.feats for r in rosters]), r_skills=np.stack([r.skills for r in rosters]))
        np.savez_compressed(out + ".tmp.npz", **arrays)
        os.replace(out + ".tmp.npz", out)
        print(f"{os.path.basename(out)}: {len(arrays['label'])} decisions", flush=True)

    print("written (this run):")
    for split in SPLITS:
        row = {k: written[(split, k)] for k in KINDS if written[(split, k)]}
        print(f"  {split:5s} {sum(row.values()):8d}  {row}")
    print("dropped (this run):")
    for why, n in dropped.most_common():
        print(f"  {n:8d}  {why}")


if __name__ == "__main__":
    main()
