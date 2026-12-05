"""FINISH_BACKLOG R5.4: compare the server game-state dumps of both engines.

Run a gate with FFB_GAMESTATE_DIR=<dir>; ParityRunner writes seed_<s>_java_gamestate.jsonl (lines
"act" at each activation and "dlg:<id>" at each dialog), the Rust runner seed_<s>_rust_gamestate.jsonl
("act" only). The "act" lines are paired by their step index `i`, and in each pair the current step
and the step stack (bottom first) are compared entry by entry:

  - a different stepId / label sequence is a STACK difference (counted, first one printed);
  - for each step id: the keys Java writes that Rust does not (MISSING), the keys Rust writes that
    Java does not (EXTRA), and the keys both write with different values (DIFFER).

Exit code 0 when every pair matches on every key Rust writes and no key is missing, else 1.

    python -I scripts/gamestate_check.py <dir> [--show N]
"""
import argparse
import collections
import glob
import json
import os
import sys


def load(path):
    out = {}
    with open(path, encoding="utf-8") as f:
        for line in f:
            d = json.loads(line)
            if d.get("at") == "act":
                out[d["i"]] = d["gameState"]
    return out


def id_map(java_gs, rust_gs):
    """Rust player id -> Java player id, paired by team and shirt number. The Rust harness names
    some rosters' players differently (bb2020 "home_07" for Java "teamHumanParity20Home7"); the
    state hash already compares them through the same pairing."""
    out = {}
    for team in ("teamHome", "teamAway"):
        jt = ((java_gs.get("game") or {}).get(team) or {}).get("teamId")
        rt = ((rust_gs.get("game") or {}).get(team) or {}).get("teamId")
        if jt and rt and jt != rt:
            out[rt] = jt
        jp = {p.get("playerNr"): p.get("playerId") for p in ((java_gs.get("game") or {}).get(team) or {}).get("playerArray", [])}
        for p in ((rust_gs.get("game") or {}).get(team) or {}).get("playerArray", []):
            j = jp.get(p.get("playerNr"))
            if j and p.get("playerId") != j:
                out[p["playerId"]] = j
    return out


def rename(value, ids):
    if isinstance(value, str):
        return ids.get(value, value)
    if isinstance(value, list):
        return [rename(v, ids) for v in value]
    if isinstance(value, dict):
        return {ids.get(k, k): rename(v, ids) for k, v in value.items()}
    return value


def steps_of(gs):
    steps = list((gs.get("stepStack") or {}).get("steps") or [])
    cur = gs.get("currentStep")
    return steps + ([cur] if cur else [])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dir")
    ap.add_argument("--show", type=int, default=3, help="examples printed per difference kind")
    args = ap.parse_args()

    missing = collections.defaultdict(collections.Counter)
    extra = collections.defaultdict(collections.Counter)
    differ = collections.defaultdict(collections.Counter)
    examples = collections.defaultdict(list)
    pairs = stack_diffs = 0
    first_stack = None
    for jpath in sorted(glob.glob(os.path.join(args.dir, "seed_*_java_gamestate.jsonl"))):
        rpath = jpath.replace("_java_gamestate", "_rust_gamestate")
        if not os.path.exists(rpath):
            print("no Rust twin:", rpath)
            continue
        java, rust = load(jpath), load(rpath)
        seed = os.path.basename(jpath).split("_")[1]
        for i in sorted(set(java) & set(rust)):
            pairs += 1
            ids = id_map(java[i], rust[i])
            js, rs = steps_of(java[i]), rename(steps_of(rust[i]), ids)
            jids = [(s.get("stepId"), s.get("label")) for s in js]
            rids = [(s.get("stepId"), s.get("label")) for s in rs]
            # The GameState's own keys, compared as pseudo steps "GameState.<key>".
            for key in ("gameStatus", "playerIds", "swarmingPlayerActual", "passState",
                        "blitzTurnState", "prayerState", "activeEffects"):
                jv, rv = java[i].get(key), rename(rust[i].get(key), ids)
                if jv is None and rv is None:
                    continue
                sid = "GameState." + key
                if jv is None or rv is None:
                    (missing if rv is None else extra)[sid][key] += 1
                elif isinstance(jv, dict) and isinstance(rv, dict):
                    for k in jv:
                        if k not in rv:
                            missing[sid][k] += 1
                        elif jv[k] != rv[k]:
                            differ[sid][k] += 1
                            if len(examples[(sid, k)]) < args.show:
                                examples[(sid, k)].append((seed, i, jv[k], rv[k]))
                    for k in rv:
                        if k not in jv:
                            extra[sid][k] += 1
                elif jv != rv:
                    differ[sid][key] += 1
                    if len(examples[(sid, key)]) < args.show:
                        examples[(sid, key)].append((seed, i, jv, rv))
            if jids != rids:
                stack_diffs += 1
                if first_stack is None:
                    first_stack = (seed, i, jids, rids)
                continue
            for j, r in zip(js, rs):
                sid = j["stepId"]
                for k in j:
                    if k not in r:
                        missing[sid][k] += 1
                    elif j[k] != r[k]:
                        differ[sid][k] += 1
                        if len(examples[(sid, k)]) < args.show:
                            examples[(sid, k)].append((seed, i, j[k], r[k]))
                for k in r:
                    if k not in j:
                        extra[sid][k] += 1
    print(f"pairs {pairs}, stack differences {stack_diffs}")
    if first_stack:
        seed, i, jids, rids = first_stack
        print(f"  first: seed {seed} i={i}\n    java {jids}\n    rust {rids}")
    ids = sorted(set(missing) | set(extra) | set(differ))
    print(f"step ids with a difference: {len(ids)}")
    for sid in ids:
        if missing[sid]:
            print(f"  {sid} MISSING {', '.join(sorted(missing[sid]))}")
        if extra[sid]:
            print(f"  {sid} EXTRA {', '.join(sorted(extra[sid]))}")
        for k in sorted(differ[sid]):
            print(f"  {sid} DIFFER {k} x{differ[sid][k]}")
            for seed, i, jv, rv in examples[(sid, k)]:
                print(f"      seed {seed} i={i} java={json.dumps(jv)[:200]} rust={json.dumps(rv)[:200]}")
    ok = pairs > 0 and stack_diffs == 0 and not ids
    print("OK" if ok else "DIFFERENT")
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
