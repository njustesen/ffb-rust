"""Profile-guided build of fast-bench (F15 item 5, docs/fast/SPEED.md round 5).

Optional and not the default build. It does not change the slow cache key's files; the PGO
executable's RUSTFLAGS are part of that key, so it runs the checks that need no cache (engine
self-play, --verify-fastpath, --selfplay) or uses a cache of its own.

Steps:
  1. build fast-bench instrumented (-Cprofile-generate) into <work>/target_gen;
  2. run the training set (below) with it, writing .profraw files into <work>/raw;
  3. merge them with llvm-profdata (any installed toolchain's llvm-tools; the windows-gnu
     toolchain's works for the msvc build when both are the same rustc / LLVM version);
  4. build fast-bench with -Cprofile-use into <work>/target_use and copy the executable to
     <work>/fast-bench-pgo.exe.

Usage (from anywhere; python -I):
  python -I docs/fast/tools/pgo_build.py --work D:/ffb_fast/pgo35 [--jobs 10] [--k1 FILE]

The training set: lineman self-play 1-20 (reps 3), the k1_scope self-play (--k1, the
matchup file of docs/fast/COVERAGE_STATUS.md, its team directory in FFB_TEAMS_DIR), lineman
--speed (reps 3). Self-play and --speed run only the fast core and the standalone start.
"""

import argparse
import glob
import os
import shutil
import subprocess
import sys

def manifest():
    here = os.path.dirname(os.path.abspath(__file__))
    m = os.path.normpath(os.path.join(here, "..", "..", "..", "Cargo.toml"))
    if not os.path.isfile(m):
        sys.exit(f"no Cargo.toml at {m}")
    return m


def run(cmd, env=None):
    print("+", " ".join(cmd), flush=True)
    r = subprocess.run(cmd, env=env)
    if r.returncode != 0:
        sys.exit(f"failed ({r.returncode}): {' '.join(cmd)}")


def profdata_tool():
    home = os.environ.get("RUSTUP_HOME") or os.path.join(os.path.expanduser("~"), ".rustup")
    hits = sorted(glob.glob(os.path.join(home, "toolchains", "*", "lib", "rustlib", "*", "bin", "llvm-profdata*")))
    if not hits:
        sys.exit("llvm-profdata not found: rustup component add llvm-tools (on any toolchain of the same LLVM)")
    return hits[0]


def build(cargo_env, target_dir, jobs):
    run(["cargo", "build", "--manifest-path", manifest(), "--target-dir", target_dir, "-j", str(jobs),
         "--profile", "fast", "-p", "ffb-fast-bridge", "--bin", "fast-bench"], env=cargo_env)
    exe = os.path.join(target_dir, "fast", "fast-bench.exe" if os.name == "nt" else "fast-bench")
    if not os.path.isfile(exe):
        sys.exit(f"no executable at {exe}")
    return exe


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--work", required=True, help="work directory (targets, profiles, the executable)")
    ap.add_argument("--jobs", type=int, default=10)
    ap.add_argument("--k1", default="D:/ffb_fast/runs_legal/k1_scope.txt", help="k1_scope matchup file ('' to skip)")
    ap.add_argument("--k1-teams", default="D:/ffb_fast/runs_legal/k1_teams", help="its team directory")
    a = ap.parse_args()
    work = os.path.abspath(a.work)
    raw = os.path.join(work, "raw")
    shutil.rmtree(raw, ignore_errors=True)
    os.makedirs(raw, exist_ok=True)
    base = dict(os.environ)
    for k in ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS"):
        base.pop(k, None)

    # 1. Instrumented build.
    gen_env = dict(base, RUSTFLAGS=f"-Cprofile-generate={raw}")
    gen = build(gen_env, os.path.join(work, "target_gen"), a.jobs)
    # (The build's own scripts and proc macros ran instrumented too: their profiles go.)
    shutil.rmtree(raw, ignore_errors=True)
    os.makedirs(raw, exist_ok=True)

    # 2. Training set.
    train_env = dict(base, LLVM_PROFILE_FILE=os.path.join(raw, "fb-%p-%m.profraw"))
    out = os.path.join(work, "train")
    run([gen, "--selfplay", "--matchups", "lineman:lineman", "--seeds", "1-20", "--reps", "3", "--out", out + "_lin"], env=train_env)
    if a.k1:
        k1_env = dict(train_env, FFB_TEAMS_DIR=a.k1_teams)
        run([gen, "--selfplay", "--matchups", a.k1, "--reps", "1", "--out", out + "_k1"], env=k1_env)
    run([gen, "--speed", "--reps", "3", "--seeds", "1-20"], env=train_env)

    # 3. Merge.
    prof = os.path.join(work, "merged.profdata")
    files = sorted(glob.glob(os.path.join(raw, "*.profraw")))
    if not files:
        sys.exit("the training wrote no .profraw file")
    run([profdata_tool(), "merge", "-o", prof] + files)

    # 4. Optimised build.
    use_env = dict(base, RUSTFLAGS=f"-Cprofile-use={prof} -Cllvm-args=-pgo-warn-missing-function")
    exe = build(use_env, os.path.join(work, "target_use"), a.jobs)
    final = os.path.join(work, "fast-bench-pgo.exe" if os.name == "nt" else "fast-bench-pgo")
    shutil.copy2(exe, final)
    print(f"PGO executable: {final}")


if __name__ == "__main__":
    main()
