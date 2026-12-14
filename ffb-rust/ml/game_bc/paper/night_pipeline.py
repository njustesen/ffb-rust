"""Everything the paper needs from a finished run, in order of importance (each step logged, a
failed step does not stop the rest; steps whose marker file exists are skipped on a rerun).

    python paper/night_pipeline.py --run g12_dugout_norm --tag g12 [--shards D:/ffb_game_bc/shards11]

Markers and the log: D:/ffb_game_bc/pipeline_<tag>/.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
from run_games import final_epoch  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--run", required=True)
    ap.add_argument("--tag", required=True)
    ap.add_argument("--shards", default="D:/ffb_game_bc/shards11")
    ap.add_argument("--exe", default="D:/ffb_game_bc/r4_exe/ffb-parity.exe")
    ap.add_argument("--only", default="")
    args = ap.parse_args()
    run = os.path.join(ROOT, "runs", args.run)
    final = final_epoch(run)
    ckpt = os.path.join(run, f"epoch_{final:02d}.pt")
    work = f"D:/ffb_game_bc/pipeline_{args.tag}"
    os.makedirs(work, exist_ok=True)
    env = dict(os.environ, FFB_MODEL_JOINT="1", FFB_BC_EXE=args.exe)
    py = sys.executable
    data = "D:/ffb_game_bc"
    argmax, sampled = f"{data}/{args.tag}_argmax", f"{data}/{args.tag}_sampled"
    forms, replays = f"{data}/formations_{args.tag}", f"{data}/replays_{args.tag}"
    video = f"{replays}/human_v_orc_{args.tag}.mp4"
    P = lambda name: os.path.join(HERE, name)        # noqa: E731
    R = lambda name: os.path.join(ROOT, name)        # noqa: E731
    arena = lambda suffix: os.path.join(run, f"epoch_{final:02d}{suffix}.arena.jsonl")   # noqa: E731
    steps = [
        ("eval_types", [py, P("eval_types.py"), ckpt, args.shards, "test", "train"]),
        ("formation_swap", [py, P("formation_swap.py"), ckpt]),
        ("formation_model", [py, P("formation_model.py"), "--ckpt", ckpt]),
        ("fig_defence", [py, P("fig_defence.py")]),
        ("games_final", [py, P("run_games.py"), "--run", args.run, "--exe", args.exe, "--only-final"]),
        ("wdl", [py, P("wdl.py"), arena(".human"), arena(".mixed"), arena(".human.vs_uniform")]),
        ("fig_results", [py, P("fig_results.py")]),
        ("actions_argmax", [py, R("verify_actions.py"), ckpt, argmax, "4", "0.0"]),
        ("actions_sampled", [py, R("verify_actions.py"), ckpt, sampled, "4", "1.0"]),
        ("table_tex", [py, P("table_tex.py"), argmax, sampled]),
        ("reroll_stats", [py, P("reroll_stats.py"), args.shards, argmax, sampled]),
        ("turn_ends", [py, R("turn_ends.py"), argmax]),
        ("record_formations", [py, P("record_formations.py"), ckpt, forms]),
        ("fig_formations", [py, P("fig_formations.py"), ckpt, forms]),
        ("video", [py, R("watch.py"), "--ckpt", ckpt, "--home", "human", "--away", "orc", "--seed", "1", "--out-dir", replays,
                   "--video", video, "--exe", args.exe]),
        ("fig_policy", [py, P("fig_policy.py"), video.replace(".mp4", ".plain.mp4"),
                        f"{replays}/human_model_v_orc_model_seed1.policy"]),
        ("fig_results_end", [py, P("fig_results.py")]),
    ]
    only = set(filter(None, args.only.split(",")))
    with open(os.path.join(work, "log.txt"), "a", encoding="utf-8") as log:
        def say(s):
            print(s, flush=True)
            log.write(s + "\n")
            log.flush()
        say(f"=== {time.strftime('%Y-%m-%d %H:%M')} final checkpoint {ckpt}")
        for name, cmd in steps:
            marker = os.path.join(work, name + ".done")
            if only and name not in only or not only and os.path.exists(marker):
                continue
            t = time.time()
            res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, env=env, encoding="utf-8", errors="replace")
            say(f"--- {time.strftime('%H:%M')} {name}: exit {res.returncode} in {time.time() - t:.0f} s")
            say(res.stdout[-6000:])
            if res.returncode != 0:
                say("STDERR " + res.stderr[-2000:])
            else:
                open(marker, "w").close()
        say(f"=== {time.strftime('%H:%M')} pipeline done")


if __name__ == "__main__":
    main()
