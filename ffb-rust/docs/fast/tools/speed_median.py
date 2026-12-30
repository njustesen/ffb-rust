"""Medians over the rounds of speed_abc_m38s.sh (m38).

    python -I docs/fast/tools/speed_median.py LABEL [LABEL ...]

Reads D:/ffb_fast/runs_start/m38s_abc_<label>_*_<round>.log and prints, per label, the
median over rounds of: self-play ns/decision and us/game, the SELFPLAY-SPLIT parts, the
KINDS TOTAL legal_hot and hash ns, legal_hot of the main steps (star and k1), and --speed
copy+apply mean/min.
"""
import glob
import os
import re
import statistics
import sys

R = "D:/ffb_fast/runs_start"
STEPS = ["InitSelecting (select)", "InitThrowTeamMate", "Setup", "BlockRoll", "InitSelecting (declared)", "InitMoving", "InitBlocking"]


SPREAD = False


def med(xs):
    return statistics.median(xs) if xs else float("nan")


def cell(v):
    """A measure as printed: the median, with --spread also the range over the rounds."""
    xs = v[2]
    if not SPREAD or not xs:
        return f"{v[0]:.1f}"
    return f"{v[0]:.1f} [{min(xs):.1f}..{max(xs):.1f}]"


def selfplay(label, cfg):
    out = {}
    for path in glob.glob(f"{R}/m38s_abc_{label}_sp_{cfg}_*.log"):
        text = open(path, encoding="utf-8", errors="replace").read()
        m = re.search(r"ns/decision=(\d+) \(start", text)
        if m:
            out.setdefault("ns/decision", []).append(int(m.group(1)))
        m = re.search(r"us/game=([\d.]+)", text)
        if m:
            out.setdefault("us/game", []).append(float(m.group(1)))
        m = re.search(r"SELFPLAY-SPLIT .*?start=(\d+) status=\d+ legal=(\d+) pick=(\d+) apply=(\d+)", text)
        if m:
            for k, v in zip(["split start", "split legal", "split pick", "split apply"], m.groups()):
                out.setdefault(k, []).append(int(v))
        header = None
        for line in text.splitlines():
            if line.startswith("KINDS step"):
                header = line.split("\t")
            elif line.startswith("KINDS ") and header:
                f = line.split("\t")
                name = f[0][len("KINDS "):]
                row = dict(zip(header, f))
                if name == "TOTAL":
                    out.setdefault("legal_hot TOTAL", []).append(float(row["legal_hot_ns"]))
                    out.setdefault("hash_ns", []).append(float(row["hash_ns"]))
                    out.setdefault("trials/decision", []).append(float(row["avg_trials"]))
                elif name in STEPS:
                    out.setdefault(f"legal_hot {name}", []).append(float(row["legal_hot_ns"]))
                    out.setdefault(f"share {name}", []).append(float(row["legal_hot_share%"]))
    return {k: (med(v), len(v), v) for k, v in out.items()}


def speed(label, tag):
    out = {}
    for path in glob.glob(f"{R}/m38s_abc_{label}_speed_{tag}_*.log"):
        text = open(path, encoding="utf-8", errors="replace").read()
        m = re.search(r"copy\+apply_mean=([\d.]+) copy\+apply_min=([\d.]+)", text)
        if m:
            out.setdefault("copy+apply mean", []).append(float(m.group(1)))
            out.setdefault("copy+apply min", []).append(float(m.group(2)))
    return {k: (med(v), len(v), v) for k, v in out.items()}


def main(labels):
    for cfg in ["lin", "k1", "star"]:
        print(f"== self-play {cfg}")
        rows = {lab: selfplay(lab, cfg) for lab in labels}
        keys = sorted({k for r in rows.values() for k in r})
        print("measure\t" + "\t".join(labels))
        for k in keys:
            print(k + "\t" + "\t".join(cell(rows[lab][k]) if k in rows[lab] else "-" for lab in labels))
    for tag in ["lineman", "nurgle_sk", "human"]:
        print(f"== --speed {tag}")
        rows = {lab: speed(lab, tag) for lab in labels}
        for k in ["copy+apply mean", "copy+apply min"]:
            print(k + "\t" + "\t".join(cell(rows[lab][k]) if k in rows[lab] else "-" for lab in labels))


if __name__ == "__main__":
    args = sys.argv[1:]
    if args[:1] == ["--spread"]:
        SPREAD = True
        args = args[1:]
    main(args)
