"""Play a checkpoint against the scripted agent and report score + behaviour probes.

    python arena.py --ckpt runs/g1/epoch_03.pt --games 20

Three pairings on the same match-ups and seeds, so the probe table has a floor and a ceiling:
    model     vs scripted (HeuristicAgent)
    uniform   vs scripted   (UniformAgent: uniform over legal actions -- the floor)
    scripted  vs scripted   (the ceiling for now)
Each game is one `ffb-parity --arena` process, run one at a time; results are appended to
<out>.jsonl per game, so a stopped run resumes where it was. Stops by itself at --stop-at.
"""
from __future__ import annotations

import argparse
import collections
import concurrent.futures
import json
import math
import os
import socket
import subprocess
import sys
import threading

from night import must_stop

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
# The evaluation match-up is human against human: the basic roster of data/teams, no extra skills,
# the tested agent alternating between home and away. "mixed" is the earlier eight-race set.
MATCHUP_SETS = {
    "human": [("human", "human")],
    "mixed": [("human", "orc"), ("orc", "human"), ("skaven", "dwarf"), ("dwarf", "skaven"), ("wood_elf", "chaos"),
              ("chaos", "wood_elf"), ("lizardman", "undead"), ("undead", "lizardman")],
}
MATCHUPS = MATCHUP_SETS["human"]
# probe -> (label, higher is better)
PROBES = [
    ("score", "touchdowns per game"),
    ("conceded", "touchdowns conceded per game"),
    ("win", "wins (draw = 0.5)"),
    ("pickup_rate", "loose ball picked up in the turn it could be"),
    ("carrier_advance", "squares the ball carrier gains per turn"),
    ("blocks_good_share", "blocks thrown at 2+ dice in its favour"),
    ("blocks_bad_share", "blocks thrown at dice against it"),
    ("die_knockdown_taken", "knock-down taken when rolled"),
    ("die_self_harm", "attacker-down chosen with a better die available"),
    ("activations_per_turn", "players activated per turn"),
    ("idle_end_share", "turns ended with standing players unused"),
    ("turnover_share", "turns ending in a turnover"),
    ("cage", "own players next to the carrier at end of turn"),
    ("fallback_share", "decisions handed to the scripted agent"),
    ("illegal", "illegal actions"),
]


def play(exe, home, away, edition, seed, home_agent, away_agent, model_cmd, timeout):
    cmd = [exe, "--arena", "--home", home, "--away", away, "--edition", edition, "--seed", str(seed),
           "--home-agent", home_agent, "--away-agent", away_agent]
    if model_cmd:
        cmd += ["--model-cmd", model_cmd]
    try:
        out = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return {"error": "timeout"}
    for line in reversed(out.stdout.splitlines()):
        if line.startswith("ARENA "):
            return json.loads(line[6:])
    return {"error": (out.stderr or out.stdout)[-400:]}


def play_batch(exe, race, edition, first, count, agent, model_cmd, timeout, on_result, opponent="heuristic"):
    """`count` games of one match-up in one engine process (and one model server): game g on seed
    1000 + g, `agent` at home in even games and away in odd ones. Calls on_result(g, row) as the
    games finish; games the process did not get to are left for the next run."""
    cmd = [exe, "--arena", "--home", race, "--away", race, "--edition", edition, "--seed", "1000",
           "--first-game", str(first), "--games", str(count), "--alternate",
           "--home-agent", agent, "--away-agent", opponent]
    if model_cmd:
        cmd += ["--model-cmd", model_cmd]
    proc = subprocess.Popen(cmd, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    timer = threading.Timer(timeout * count, proc.kill)
    timer.start()
    try:
        for line in proc.stdout:
            if line.startswith("ARENA "):
                r = json.loads(line[6:])
                if "game" in r:
                    on_result(int(r.pop("game")), r)
                elif r.get("error"):                       # the agents could not be started
                    on_result(first, r)
    finally:
        timer.cancel()
        proc.wait()


def table(rows: list[dict]) -> str:
    """Mean and 2 standard errors per probe, one column per agent kind (its own side only)."""
    by = collections.defaultdict(lambda: collections.defaultdict(list))
    for r in rows:
        if r.get("error") or not r.get("finished") or "home" not in r:
            continue
        for side, other in (("home", "away"), ("away", "home")):
            a = r[side]
            # the scripted agent's own numbers come from scripted-vs-scripted games only
            if a["agent"] == "heuristic" and r[other]["agent"] != "heuristic":
                continue
            vals = dict(a["probes"])
            vals.update(score=a["score"], conceded=r[other]["score"],
                        win=1.0 if a["score"] > r[other]["score"] else 0.5 if a["score"] == r[other]["score"] else 0.0)
            for k, v in vals.items():
                if v is not None:
                    by[a["agent"]][k].append(float(v))
    agents = [a for a in ("model", "uniform", "heuristic") if a in by]
    names = {"model": "model", "uniform": "uniform (floor)", "heuristic": "scripted (ceiling)"}
    lines = [f"{'':52s}" + "".join(f"{names[a]:>22s}" for a in agents)]
    for key, label in PROBES:
        cells = []
        for a in agents:
            v = by[a].get(key, [])
            if not v:
                cells.append(f"{'-':>22s}")
                continue
            m = sum(v) / len(v)
            se = math.sqrt(sum((x - m) ** 2 for x in v) / max(len(v) - 1, 1) / len(v))
            cells.append(f"{m:13.3f} +-{2 * se:5.3f}")     # ASCII: the Windows console garbles "±"
        lines.append(f"{label:52s}" + "".join(cells))
    n = {a: len(by[a].get("score", [])) for a in agents}
    lines.append(f"{'game sides counted':52s}" + "".join(f"{n[a]:>22d}" for a in agents))
    return "\n".join(lines)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ckpt", default=None, help="checkpoint to play; without it only the reference pairings run")
    ap.add_argument("--games", type=int, default=20, help="games per pairing")
    ap.add_argument("--edition", default="bb2025")
    ap.add_argument("--out", default=None, help="results file (default: next to the checkpoint)")
    ap.add_argument("--exe", default=os.path.join(ROOT, "target", "release", "ffb-parity.exe"))
    ap.add_argument("--temperature", type=float, default=0.0)
    ap.add_argument("--pairings", default="model,uniform,heuristic")
    ap.add_argument("--timeout", type=float, default=900)
    ap.add_argument("--stop-at", default="08:00")
    ap.add_argument("--window-start", default="20:00", help="HH:MM: when the compute window opens (night.py)")
    ap.add_argument("--matchups", default="human", choices=sorted(MATCHUP_SETS))
    ap.add_argument("--jobs", type=int, default=1, help="games played at the same time")
    ap.add_argument("--server", default="auto", choices=["auto", "cuda", "cpu", ""],
                    help="device of the shared batching model server; '' = one model per engine process instead")
    ap.add_argument("--batch", type=int, default=25, help="games per engine process (one match-up only)")
    ap.add_argument("--quiet", action="store_true", help="no line per game")
    ap.add_argument("--device", default="cpu", help="where the model runs while it plays (serve.py --device)")
    ap.add_argument("--opponent", default="heuristic", choices=["heuristic", "uniform"],
                    help="the agent every pairing plays against (single match-up runs only); "
                         "results go to their own file, <ckpt>.<matchups>.vs_<opponent>.arena.jsonl")
    args = ap.parse_args()

    global MATCHUPS
    MATCHUPS = MATCHUP_SETS[args.matchups]
    tag = "" if args.matchups == "mixed" else f".{args.matchups}"      # mixed keeps the first file names
    if args.opponent != "heuristic":
        if args.matchups == "mixed":
            raise SystemExit("--opponent needs a single match-up (--matchups human)")
        tag += f".vs_{args.opponent}"
    out = args.out or (os.path.splitext(args.ckpt)[0] + f"{tag}.arena.jsonl" if args.ckpt
                       else os.path.join(HERE, "runs", f"reference{tag}.arena.jsonl"))
    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    rows = []
    if os.path.exists(out):
        with open(out) as f:
            rows = [json.loads(line) for line in f]
    done = {(r["pairing"], r["game"]) for r in rows}
    model_cmd, server = None, None
    if args.ckpt and args.server and args.temperature == 0 and "model" in args.pairings.split(",") \
            and any(("model", g) not in done for g in range(args.games)):
        # one model server for all the games of this run, batching their decisions (serve.py --listen)
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
        server = subprocess.Popen([sys.executable, os.path.join(HERE, "serve.py"), "--ckpt", os.path.abspath(args.ckpt),
                                   "--device", args.server, "--listen", str(port)],
                                  stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
        if "ready" not in server.stdout.readline():
            raise SystemExit("the model server did not start")
        model_cmd = f'"{sys.executable}" "{os.path.join(HERE, "serve_client.py")}" {port}'
    elif args.ckpt:
        model_cmd = f'"{sys.executable}" "{os.path.join(HERE, "serve.py")}" --ckpt "{os.path.abspath(args.ckpt)}" ' \
                    f'--temperature {args.temperature} --device {args.device}'
    pairings = [p for p in args.pairings.split(",") if p != "model" or args.ckpt]
    stopped = False
    lock = threading.Lock()

    def one(pairing, g):
        nonlocal stopped
        if must_stop(args.stop_at, start=args.window_start):
            stopped = True
            return
        home, away = MATCHUPS[g % len(MATCHUPS)]
        flip = (g // len(MATCHUPS)) % 2 == 1              # the tested agent plays both sides
        agents = ("heuristic", pairing) if flip else (pairing, "heuristic")
        r = play(args.exe, home, away, args.edition, 1000 + g, agents[0], agents[1],
                 model_cmd if pairing == "model" else None, args.timeout)
        r.update(pairing=pairing, game=g, teams=[home, away])
        with lock:
            rows.append(r)
            with open(out, "a") as f:
                f.write(json.dumps(r) + "\n")
            if "home" not in r and not r.get("error"):
                r["error"] = "no result"
            score = "error: " + str(r["error"])[:80] if r.get("error") else f"{r['home']['score']}-{r['away']['score']}"
            print(f"{pairing:9s} game {g:3d}  {home} ({agents[0]}) v {away} ({agents[1]})  {score}", flush=True)

    def batch(pairing, first, count):
        nonlocal stopped
        if must_stop(args.stop_at, start=args.window_start):
            stopped = True
            return

        def keep(g, r):
            agents = (args.opponent, pairing) if g % 2 else (pairing, args.opponent)
            r.update(pairing=pairing, game=g, teams=[MATCHUPS[0][0], MATCHUPS[0][1]])
            with lock:
                rows.append(r)
                with open(out, "a") as f:
                    f.write(json.dumps(r) + "\n")
                score = "error: " + str(r["error"])[:80] if r.get("error") else f"{r['home']['score']}-{r['away']['score']}"
                if not args.quiet:
                    print(f"{pairing:9s} game {g:4d}  ({agents[0]}) v ({agents[1]})  {score}", flush=True)

        play_batch(args.exe, MATCHUPS[0][0], args.edition, first, count, pairing,
                   model_cmd if pairing == "model" else None, args.timeout, keep, args.opponent)

    for pairing in pairings:
        todo = [g for g in range(args.games) if (pairing, g) not in done]
        with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
            if len(MATCHUPS) == 1 and MATCHUPS[0][0] == MATCHUPS[0][1]:
                # one match-up: runs of consecutive games, each run one engine process that keeps
                # its model server (starting those per game costs more than the game itself)
                runs, size = [], max(1, args.batch)
                for g in todo:
                    if runs and runs[-1][0] + runs[-1][1] == g and runs[-1][1] < size:
                        runs[-1][1] += 1
                    else:
                        runs.append([g, 1])
                list(pool.map(lambda run, p=pairing: batch(p, run[0], run[1]), runs))
            else:
                # each game is its own process (and its own seed), so games can run side by side
                list(pool.map(lambda g, p=pairing: one(p, g), todo))
        if stopped:
            print(f"stopped at --stop-at {args.stop_at}; rerun to continue")
            break
    if server:
        server.kill()
    errors = sum(1 for r in rows if r.get("error"))
    print(f"\n{len(rows)} games in {out}, {errors} failed\n")
    print(table(rows))


if __name__ == "__main__":
    main()
