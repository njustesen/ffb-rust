"""Run cargo and print only what matters: compiler errors, failed tests with their output, totals.

    python -I scripts/cargo_quiet.py test -p ffb-engine --lib -- step_prayer
    python -I scripts/cargo_quiet.py --target-dir ../target-fix test --workspace

The workspace prints several hundred warnings per build, which bury the result. Everything is kept
in `<target-dir>/cargo_quiet.log`. Extra environment: NAME=VALUE arguments before the cargo verb.
"""
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent  # ffb-rust/ (the workspace)
# A cp1252 console cannot print the arrows in test names and panic messages; without this the
# script died on `print` and hid the failures it was about to show.
sys.stdout.reconfigure(errors="replace")
args = sys.argv[1:]
target = None
env = dict(os.environ)
while args and (args[0] == "--target-dir" or re.match(r"^[A-Z_][A-Z0-9_]*=", args[0])):
    if args[0] == "--target-dir":
        target = args[1]
        args = args[2:]
    else:
        k, v = args[0].split("=", 1)
        env[k] = v
        args = args[1:]
if target:
    env["CARGO_TARGET_DIR"] = str((ROOT / target).resolve())
log_dir = Path(env.get("CARGO_TARGET_DIR", ROOT / "target"))
log_dir.mkdir(parents=True, exist_ok=True)
log = log_dir / "cargo_quiet.log"

proc = subprocess.Popen(["cargo"] + args, cwd=ROOT, env=env, stdout=subprocess.PIPE,
                        stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace")
keep, block, in_error, in_failures = [], [], False, False
with log.open("w", encoding="utf-8") as fh:
    for line in proc.stdout:
        fh.write(line)
        s = line.rstrip("\n")
        if re.match(r"^(error|warning)(\[|:)", s) or s.startswith("warning: `"):
            in_error = s.startswith("error")
            if in_error:
                keep.append(s)
            continue
        if in_error:
            if s.strip() == "" and block is not None:
                in_error = False
            keep.append(s)
            continue
        if s.startswith("failures:") or s.startswith("---- "):
            in_failures = True
        if in_failures:
            keep.append(s)
            if s.startswith("test result:"):
                in_failures = False
            continue
        if s.startswith("test result:") or " FAILED" in s or s.startswith("error: test failed") \
                or s.startswith("     Running") or "panicked at" in s:
            keep.append(s)
rc = proc.wait()
out = "\n".join(keep)
if len(out) > 12000:
    out = out[:6000] + "\n... (see " + str(log) + ") ...\n" + out[-6000:]
print(out)
print(f"[cargo exit {rc}] full log: {log}")
sys.exit(rc)
