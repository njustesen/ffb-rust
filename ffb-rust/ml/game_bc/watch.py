"""Play one game between two agents, save it as a replay and open it in the Java client.

    python watch.py --ckpt runs/g2/epoch_12.pt                       # model v model, then the GUI
    python watch.py --replay D:/ffb_game_bc/replays/x.json           # only open an existing replay
    python watch.py --ckpt ... --away-agent heuristic --no-gui       # only record

The game is played by `ffb-parity --arena --replay-out` (replay_record.rs). The Rust `ffb-server`
then serves that file to the unmodified Java client started in replay mode (FFB_REPLAY_FILE).
The server and the client keep running after this script ends; close the client window and stop
the server with `--stop`.
"""
from __future__ import annotations

import argparse
import glob
import json
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
JAVA = os.path.normpath(os.path.join(ROOT, "..", "ffb-java", "ffb"))
JAVA_SERVER = os.path.join(JAVA, "ffb-server")
JAR = os.path.join(JAVA, "ffb-ai", "target", "ffb-ai-jar-with-dependencies.jar")
# icons and sounds: the client finds them on the classpath (icons.ini maps the roster's URLs to them)
RESOURCES = os.path.join(JAVA, "ffb-resources", "target", "FantasyFootballClientResources.jar")
PORT = 22227


def policy_prefix(replay: str) -> str:
    """Where serve.py logs the model's distributions for a replay (one file per model side)."""
    return os.path.splitext(os.path.abspath(replay))[0].replace("\\", "/") + ".policy"


def record(args, out: str) -> dict:
    cmd = [args.exe, "--arena", "--home", args.home, "--away", args.away, "--edition", args.edition,
           "--seed", str(args.seed), "--home-agent", args.home_agent, "--away-agent", args.away_agent,
           "--replay-out", out]
    if "model" in (args.home_agent, args.away_agent):
        for old in glob.glob(policy_prefix(out) + ".*.jsonl"):
            os.remove(old)
        cmd += ["--model-cmd", f'"{sys.executable}" "{os.path.join(HERE, "serve.py")}" '
                               f'--ckpt "{os.path.abspath(args.ckpt)}" --temperature {args.temperature} --device cpu '
                               f'--log-prefix "{policy_prefix(out)}"']
    res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, timeout=1800)
    for line in res.stdout.splitlines():
        if line.startswith("ARENA "):
            return json.loads(line[6:])
    raise SystemExit(f"no result from the arena:\n{res.stdout[-2000:]}\n{res.stderr[-2000:]}")


def start_server(args, replay: str, flags: int = 0):
    log = os.path.splitext(replay)[0] + ".server.log"
    env = dict(os.environ, FFB_REPLAY_FILE=os.path.abspath(replay), RUST_LOG="info")
    with open(log, "w") as err:
        server = subprocess.Popen([args.server_exe, f"127.0.0.1:{PORT}"], cwd=JAVA_SERVER, stderr=err,
                                  stdout=subprocess.DEVNULL, env=env, creationflags=flags)
    for _ in range(120):
        with open(log, errors="replace") as f:
            if "listening" in f.read():
                break
        time.sleep(0.5)
    return server, log


def ffmpeg_exe() -> str:
    """The ffmpeg that comes with imageio-ffmpeg (the conda one on this machine does not start)."""
    try:
        import imageio_ffmpeg
        return imageio_ffmpeg.get_ffmpeg_exe()
    except ImportError:
        return "ffmpeg"


def video(args, replay: str) -> int:
    """Play the replay in the client and record it (ReplayVideo.java); no human input."""
    final = os.path.abspath(args.video)
    os.makedirs(os.path.dirname(final), exist_ok=True)
    policy = bool(glob.glob(policy_prefix(replay) + ".*.jsonl")) and not args.no_policy
    out = os.path.splitext(final)[0] + ".plain.mp4" if policy else final
    # the recorder writes no sound cues: serve a copy that has them (replay_sounds.py)
    served = os.path.splitext(replay)[0] + ".sound.json"
    if subprocess.run([sys.executable, os.path.join(HERE, "replay_sounds.py"), replay, served]).returncode != 0:
        served = replay
    server, _ = start_server(args, served)
    try:
        cmd = ["java", "-cp", os.pathsep.join([args.video_classes, args.jar, RESOURCES]),
               "com.fumbbl.ffb.ai.replay.ReplayVideo", "-out", out, "-port", str(PORT), "-fps", str(args.fps),
               "-speed", str(args.speed), "-maxMinutes", str(args.max_minutes), "-ffmpeg", ffmpeg_exe()]
        with open(os.path.splitext(replay)[0] + ".video.log", "w") as log:
            res = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=log, text=True,
                                 timeout=args.max_minutes * 60 + 120)
        print(res.stdout.strip() or f"no output from the recorder (exit {res.returncode})")
    finally:
        server.kill()
    code = res.returncode
    if code == 0 and policy:
        # the model's probabilities, drawn on the pitch and in a panel below (policy_video.py)
        code = subprocess.run([sys.executable, os.path.join(HERE, "policy_video.py"), "--video", out,
                               "--log-prefix", policy_prefix(replay), "--out", final]).returncode
    sounds = out + ".sounds"
    if code == 0 and os.path.exists(sounds) and os.path.getsize(sounds):
        # the client's sound effects, logged by the recorder, as the audio track (sound_mix.py)
        silent = os.path.splitext(final)[0] + ".silent.mp4"
        os.replace(final, silent)
        cmd = [sys.executable, os.path.join(HERE, "sound_mix.py"), "--video", silent, "--sounds", sounds, "--out", final,
               "--fps", str(args.fps)]
        if policy:
            cmd += ["--framemap", final + ".framemap"]
        code = subprocess.run(cmd).returncode
        if code == 0 and not policy:
            os.remove(silent)
    return code


def serve_and_open(args, replay: str):
    flags = getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0) | getattr(subprocess, "DETACHED_PROCESS", 0)
    server, log = start_server(args, replay, flags)
    client_log = os.path.splitext(replay)[0] + ".client.log"
    with open(client_log, "w") as out:
        client = subprocess.Popen(
            ["java", "-cp", os.pathsep.join([args.jar, RESOURCES]), "com.fumbbl.ffb.client.FantasyFootballClientAwt", "-replay",
             "-server", "localhost", "-port", str(PORT), "-coach", "viewer", "-gameId", "1"],
            stdout=out, stderr=subprocess.STDOUT, creationflags=flags)
    print(f"server pid {server.pid} (log {log}), client pid {client.pid} (log {client_log})")
    with open(os.path.join(os.path.dirname(replay), "watch.pids"), "w") as f:
        f.write(f"{server.pid} {client.pid}\n")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ckpt", default=None)
    ap.add_argument("--replay", default=None, help="open this replay instead of playing a game")
    ap.add_argument("--out-dir", default="D:/ffb_game_bc/replays")
    ap.add_argument("--home", default="human")
    ap.add_argument("--away", default="orc")
    ap.add_argument("--edition", default="bb2025")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--home-agent", default="model")
    ap.add_argument("--away-agent", default="model")
    ap.add_argument("--temperature", type=float, default=0.0)
    ap.add_argument("--exe", default=os.path.join(ROOT, "target", "release", "ffb-parity.exe"))
    ap.add_argument("--server-exe", default=os.path.join(ROOT, "target", "debug", "ffb-server.exe"))
    ap.add_argument("--jar", default=JAR)
    ap.add_argument("--no-gui", action="store_true")
    ap.add_argument("--video", default=None, help="record the replay to this .mp4 instead of opening the client")
    ap.add_argument("--video-classes", default="D:/ffb_game_bc/replay_classes",
                    help="where ReplayVideo.class was compiled to (see README)")
    ap.add_argument("--no-policy", action="store_true", help="plain video, without the probability panel")
    ap.add_argument("--fps", type=int, default=10)
    ap.add_argument("--speed", type=int, default=1, help="the client's replay speed: 1 = 400 ms per step, 2 = 200 ms")
    ap.add_argument("--max-minutes", type=int, default=60)
    ap.add_argument("--stop", action="store_true", help="stop the server and client started last time")
    args = ap.parse_args()

    if args.stop:
        with open(os.path.join(args.out_dir, "watch.pids")) as f:
            for pid in f.read().split():
                subprocess.run(["taskkill", "/F", "/PID", pid], capture_output=True)
        return
    replay = args.replay
    if not replay:
        os.makedirs(args.out_dir, exist_ok=True)
        replay = os.path.join(args.out_dir, f"{args.home}_{args.home_agent}_v_{args.away}_{args.away_agent}"
                                            f"_seed{args.seed}.json")
        r = record(args, replay)
        print(f"{args.home} ({args.home_agent}) {r['home']['score']}-{r['away']['score']} {args.away} "
              f"({args.away_agent}), finished {r['finished']}, error {r['error']}, replay {r['replay']}")
    if args.video:
        sys.exit(video(args, replay))
    if not args.no_gui:
        serve_and_open(args, replay)


if __name__ == "__main__":
    main()
