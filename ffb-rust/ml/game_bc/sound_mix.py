"""Add the client's sound effects to a recorded replay video.

    python sound_mix.py --video game.mp4 --sounds game.plain.mp4.sounds [--framemap game.mp4.framemap] --out game.sound.mp4

`--sounds` is written by ReplayVideo.java: one line per sound the client would have played, with its
time in the recorded video, its id and its file in the client's resources. `--framemap` (written by
policy_video.py) maps a frame of the recorded video to a frame of the video with the policy panel,
which holds some frames longer. The sound files are decoded with ffmpeg, summed at their times and
added as an audio track; the picture is copied, not encoded again.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import wave

import imageio_ffmpeg
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
SOUNDS = os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(HERE))), "ffb-java", "ffb", "ffb-resources", "src", "main",
                      "resources", "sounds")
RATE = 44100
GAIN = 0.5                                                # the client's global volume (SoundEngine.init)


def decode(ffmpeg: str, path: str) -> np.ndarray:
    raw = subprocess.run([ffmpeg, "-loglevel", "error", "-i", path, "-f", "s16le", "-ac", "2", "-ar", str(RATE), "-"],
                         capture_output=True, check=True).stdout
    return np.frombuffer(raw, dtype=np.int16).reshape(-1, 2).astype(np.float32)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--video", required=True)
    ap.add_argument("--sounds", required=True)
    ap.add_argument("--framemap", default=None)
    ap.add_argument("--out", required=True)
    ap.add_argument("--fps", type=float, default=10.0)
    args = ap.parse_args()
    ffmpeg = imageio_ffmpeg.get_ffmpeg_exe()
    frame_map = None
    if args.framemap:
        with open(args.framemap) as f:
            frame_map = [int(line) for line in f if line.strip()]

    events = []
    with open(args.sounds) as f:
        for line in f:
            t, name, file = line.rstrip("\n").split("\t")
            t = float(t)
            if frame_map:
                i = min(int(t * args.fps), len(frame_map) - 1)
                t = frame_map[i] / args.fps + (t - i / args.fps)
            events.append((t, name, file))
    clips = {file: decode(ffmpeg, os.path.join(SOUNDS, file)) for file in {e[2] for e in events}}
    n = imageio_ffmpeg.count_frames_and_secs(args.video)[0]
    length = int(n / args.fps * RATE)
    mix = np.zeros((max(length, 1), 2), dtype=np.float32)
    for t, _, file in events:
        start = int(t * RATE)
        clip = clips[file][: max(0, len(mix) - start)]
        mix[start:start + len(clip)] += clip * GAIN
    wav = args.out + ".wav"
    with wave.open(wav, "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(np.clip(mix, -32768, 32767).astype(np.int16).tobytes())
    subprocess.run([ffmpeg, "-y", "-loglevel", "error", "-i", args.video, "-i", wav, "-c:v", "copy", "-c:a", "aac",
                    "-b:a", "160k", "-shortest", args.out], check=True)
    os.remove(wav)
    counts = {}
    for _, name, _ in events:
        counts[name] = counts.get(name, 0) + 1
    print(f"{args.out}: {len(events)} sounds", dict(sorted(counts.items(), key=lambda kv: -kv[1])))


if __name__ == "__main__":
    main()
