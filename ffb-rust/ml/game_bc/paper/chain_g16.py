"""g16: the g15 recipe on decisions14 (as decisions13, plus the block dice that only a skill can
re-roll -- Pro, Brawler -- as re-roll questions), on the engine frozen in r8_exe (those questions,
every re-roll offer and the Trickster square answered by the model: nothing left to the scripted
agent in bb2025 games). Everything the paper needs, in parallel where it can be, by 07:00:

  decisions14 -> shards15 -> train (stops at 04:15 at the latest; resume with the same command)
  -> night_pipeline in three parallel groups + replay teams at T=0 (2 games each) and T=1 (1 game)
  -> behaviour table, inducement table, top formations

Log: D:/ffb_game_bc/chain_g16.log.     python paper/chain_g16.py
"""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
SETUP = os.path.join(ROOT, "..", "setup_bc")
DATA = "D:/ffb_game_bc"
RUN = "g16_all"
EXE = f"{DATA}/r8_exe"
LOG = f"{DATA}/chain_g16.log"
TRAIN_STOP = os.environ.get("G16_TRAIN_STOP", "04:15")
EVAL_STOP = os.environ.get("G16_EVAL_STOP", "07:00")
TEAMS = f"{DATA}/replay_teams_g16"
REPLAYS = [f"D:/ffb_replays/{d}" for d in ("fumbbl_night_20261122", "fumbbl_night_20261122/partial", "fumbbl", "window", "partial")]

lock = threading.Lock()


def main():
    env = dict(os.environ, FFB_COACH_SPLIT=os.path.abspath(os.path.join(SETUP, "data", "coach_split_v2.json")), FFB_RUN=RUN,
               FFB_MODEL_JOINT="1", FFB_MODEL_HIRE="1", FFB_BC_EXE=f"{EXE}/ffb-parity.exe")
    py = sys.executable
    run = os.path.join(ROOT, "runs", RUN)
    log = open(LOG, "a", encoding="utf-8")

    def say(s):
        with lock:
            print(s, flush=True)
            log.write(s + "\n")
            log.flush()

    def step(name, cmd, cwd=ROOT):
        t = time.time()
        res = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, env=env, encoding="utf-8", errors="replace")
        say(f"--- {time.strftime('%H:%M')} {name}: exit {res.returncode} in {time.time() - t:.0f} s\n{res.stdout[-4000:]}")
        if res.returncode != 0:
            say("STDERR " + res.stderr[-3000:])
        return res.returncode == 0

    say(f"=== {time.strftime('%Y-%m-%d %H:%M')} chain g16 (train until {TRAIN_STOP}, evaluate until {EVAL_STOP})")
    # (resumable: replays whose decision file exists are skipped)
    if not step("decisions", [f"{EXE}/ffb-replay.exe", "decisions", f"{DATA}/decisions14"] + REPLAYS):
        say("stopping: no decisions")
        return
    os.makedirs(f"{DATA}/shards15", exist_ok=True)
    if not os.path.exists(f"{DATA}/shards15/vocab.json"):
        shutil.copy(f"{DATA}/shards14/vocab.json", f"{DATA}/shards15/vocab.json")   # the same skill indexes as g14, g15
    if not step("shards", [py, os.path.join(ROOT, "build.py"), "--decisions", f"{DATA}/decisions14", "--out", f"{DATA}/shards15",
                           "--stop-at", "23:59", "--window-start", "00:00"]):
        say("stopping: no shards")
        return

    # the coaches' behaviour and the replays' teams, measured by r7, while the model trains
    def human():
        os.makedirs(TEAMS, exist_ok=True)
        if not os.path.exists(f"{TEAMS}/human.jsonl"):
            ok = step("human behaviour", [f"{EXE}/ffb-replay.exe", "behaviour", f"{TEAMS}/human.jsonl.tmp", f"{TEAMS}/games"] + REPLAYS)
            if ok:
                os.replace(f"{TEAMS}/human.jsonl.tmp", f"{TEAMS}/human.jsonl")
    th = threading.Thread(target=human)
    th.start()
    step("train", [py, os.path.join(ROOT, "gtrain.py"), "--shards", f"{DATA}/shards15", "--out", run, "--epochs", "3000",
                   "--g15", "--dugout-norm", "--until-converged", "--patience", "8", "--epoch-shards", "4", "--val-shards", "4",
                   "--batch", "128", "--lr", "1e-3", "--amp", "--setup-data", os.path.join(SETUP, "data", "setups_h.jsonl"),
                   "--setup-batch", "12", "--setup-every", "5", "--resume", "--stop-at", TRAIN_STOP, "--window-start", "12:00"])
    th.join()
    if not os.path.exists(os.path.join(run, "best.pt")):
        say("stopping: no checkpoint")
        return
    import torch
    final = int(torch.load(os.path.join(run, "best.pt"), map_location="cpu", weights_only=False)["epoch"])
    ckpt = os.path.join(run, f"epoch_{final:02d}.pt")
    say(f"final checkpoint: epoch {final}")

    pipe = [py, os.path.join(HERE, "night_pipeline.py"), "--run", RUN, "--tag", "g16", "--shards", f"{DATA}/shards15",
            "--exe", f"{EXE}/ffb-parity.exe", "--only"]
    teams = [py, os.path.join(HERE, "run_replay_teams.py"), "--ckpt", ckpt, "--out", TEAMS, "--exe-dir", EXE,
             "--stop-at", EVAL_STOP, "--window-start", "12:00"]
    jobs = [
        ("pipeline: test set, formations, video", pipe + ["eval_types,formation_swap,formation_model,fig_defence,record_formations,fig_formations,video,fig_policy"]),
        ("pipeline: games", pipe + ["games_final,wdl,fig_results"]),
        ("pipeline: actions", pipe + ["actions_argmax,actions_sampled,table_tex,reroll_stats,turn_ends"]),
        ("replay teams T=0", teams + ["--games", "2", "--jobs", "5", "--temperature", "0"]),
        ("replay teams T=1", teams + ["--games", "1", "--jobs", "3", "--temperature", "1"]),
    ]
    threads = [threading.Thread(target=step, args=job) for job in jobs]
    for i, t in enumerate(threads):
        t.start()
        time.sleep(20 if i < 3 else 60)   # the first replay-team run writes its games folder before the second starts
    for t in threads:
        t.join()

    step("behaviour table", [py, os.path.join(HERE, "behaviour_table.py"), TEAMS, "model_t0.jsonl", "model_t1.jsonl"])
    step("inducement table", [py, os.path.join(HERE, "inducement_table.py"), TEAMS, "coaches=human.jsonl",
                              f"g14 (one at a time)={DATA}/replay_teams_g14/model_t0.jsonl", "g16 greedy=model_t0.jsonl",
                              "g16 sampled=model_t1.jsonl"])
    step("top formations", [py, os.path.join(HERE, "fig_top_formations.py")])
    say(f"=== {time.strftime('%H:%M')} chain g16 done")


if __name__ == "__main__":
    main()
