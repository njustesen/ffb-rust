"""The model against itself on the teams of the held-out replays (resumable).

    python paper/run_replay_teams.py --ckpt runs/g12_dugout_norm/epoch_141.pt --out D:/ffb_game_bc/replay_teams_g12
        [--games 4] [--jobs 8] [--temperature 0] [--stop-at 07:00] [--window-start 00:00] [--limit N]

A replay is held out when one of its two coaches is a test coach: none of its decisions were
trained on (the other coach's side of such a game is dropped from the data, build.py). For each
such replay the model plays both sides of the same match-up `--games` times with different dice:
the two teams as they stood at the replay's first kick-off, with the star players and mercenaries
the coaches hired, and the replay's game options (`ffb-replay behaviour` writes them). The model
buys its own inducements with what the coach had left after those hires.

Step 1 (once): `ffb-replay behaviour <out>/human.jsonl <out>/games D:/ffb_replays` -- the coaches'
behaviour features and the teams. Step 2: one engine process per replay, all sharing one model
server; one line per game in <out>/model_t<temperature>.jsonl.
"""
from __future__ import annotations

import argparse
import concurrent.futures
import json
import os
import socket
import subprocess
import sys
import threading

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.join(ROOT, "..", "setup_bc"))

from night import must_stop  # noqa: E402
from train import split_of  # noqa: E402  (ml/setup_bc)


def held_out(coaches_file):
    with open(coaches_file) as f:
        coaches = json.load(f)
    out = []
    for rid in coaches:
        sides = {split_of({"replay_id": rid, "setting_home": h}, coaches) for h in (True, False)}
        if "test" in sides:
            out.append(rid)
    return sorted(out, key=int)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ckpt", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--exe-dir", default="D:/ffb_game_bc/target_joint/release")
    ap.add_argument("--replays", nargs="+", default=[f"D:/ffb_replays/{d}" for d in (
        # the night folder first: D:/ffb_replays/partial holds truncated copies of some of its replays
        "fumbbl_night_20261122", "fumbbl_night_20261122/partial", "fumbbl", "window", "partial")])
    ap.add_argument("--coaches", default=os.path.join(ROOT, "..", "setup_bc", "data", "coaches.json"))
    ap.add_argument("--games", type=int, default=4)
    ap.add_argument("--jobs", type=int, default=8)
    ap.add_argument("--temperature", type=float, default=0.0)
    ap.add_argument("--timeout", type=float, default=1200, help="seconds per game")
    ap.add_argument("--stop-at", default="07:00")
    ap.add_argument("--window-start", default="00:00")
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--server", default="auto")
    args = ap.parse_args()
    os.makedirs(args.out, exist_ok=True)
    games_dir = os.path.join(args.out, "games")
    human = os.path.join(args.out, "human.jsonl")
    if not os.path.exists(human):
        res = subprocess.run([os.path.join(args.exe_dir, "ffb-replay.exe"), "behaviour", human + ".tmp", games_dir] + args.replays,
                             capture_output=True, text=True)
        print(res.stdout.strip()[-400:], flush=True)
        if res.returncode != 0 or "behaviour: 0 replays" in res.stdout:
            raise SystemExit("ffb-replay behaviour failed: " + res.stderr[-600:])
        os.replace(human + ".tmp", human)

    ids = [r for r in held_out(args.coaches) if os.path.exists(os.path.join(games_dir, f"{r}.json"))]
    if args.limit:
        ids = ids[:args.limit]
    out = os.path.join(args.out, f"model_t{args.temperature:g}.jsonl")
    done = set()
    if os.path.exists(out):
        with open(out) as f:
            for line in f:
                r = json.loads(line)
                done.add((r["replay"], r["game"]))
    print(f"{len(ids)} held-out replays with teams, {len(done)} games already played", flush=True)

    env = dict(os.environ, FFB_MODEL_JOINT="1")
    server = None
    # one batch server for all games, also when sampling (serve.py samples at --temperature)
    if True:
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0))
            port = s.getsockname()[1]
        server = subprocess.Popen([sys.executable, os.path.join(ROOT, "serve.py"), "--ckpt", os.path.abspath(args.ckpt),
                                   "--device", args.server, "--listen", str(port), "--temperature", str(args.temperature)],
                                  stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL, text=True)
        if "ready" not in server.stdout.readline():
            raise SystemExit("the model server did not start")
        model_cmd = f'"{sys.executable}" "{os.path.join(ROOT, "serve_client.py")}" {port}'
    else:
        model_cmd = (f'"{sys.executable}" "{os.path.join(ROOT, "serve.py")}" --ckpt "{os.path.abspath(args.ckpt)}" '
                     f'--temperature {args.temperature} --device cpu')
    lock = threading.Lock()
    stopped = False

    def play(rid):
        nonlocal stopped
        todo = [g for g in range(args.games) if (rid, g) not in done]
        if not todo:
            return
        if must_stop(args.stop_at, start=args.window_start):
            stopped = True
            return
        # the games still missing are a run at the end (a process plays first..first+count)
        first, count = todo[0], todo[-1] - todo[0] + 1
        cmd = [os.path.join(args.exe_dir, "ffb-parity.exe"), "--arena", "--replay-game", os.path.join(games_dir, f"{rid}.json"),
               "--seed", "1000", "--first-game", str(first), "--games", str(count), "--home-agent", "model",
               "--away-agent", "model", "--model-cmd", model_cmd]
        proc = subprocess.Popen(cmd, cwd=os.path.join(ROOT, "..", ".."), stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                                text=True, env=env)
        timer = threading.Timer(args.timeout * count, proc.kill)
        timer.start()
        got = 0
        try:
            for line in proc.stdout:
                if not line.startswith("ARENA "):
                    continue
                r = json.loads(line[6:])
                r["replay"] = rid
                r.setdefault("game", first)
                if (rid, r["game"]) in done:
                    continue
                got += 1
                with lock:
                    done.add((rid, r["game"]))
                    with open(out, "a") as f:
                        f.write(json.dumps(r) + "\n")
        finally:
            timer.cancel()
            proc.wait()
        if got < count:
            with lock:
                with open(out, "a") as f:
                    for g in range(first + got, first + count):
                        if (rid, g) not in done:
                            done.add((rid, g))
                            f.write(json.dumps({"replay": rid, "game": g, "error": "no result (crash or timeout)"}) + "\n")
        print(f"{rid}: {got}/{count}", flush=True)

    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        list(pool.map(play, ids))
    if server:
        server.kill()
    print("stopped at --stop-at; rerun to continue" if stopped else "done", flush=True)


if __name__ == "__main__":
    main()
