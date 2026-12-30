"""Run a built test binary N times and count the runs that fail (a flake hunt).

    python -I docs/fast/tools/repeat_tests.py EXE N OUT_DIR [test args...]

Each run's output goes to OUT_DIR/run_K.txt; the last line printed is
`REPEAT runs=N failed=F` and the failing tests of each failed run are listed. Exit code 1 when a
run failed. REPEAT_CWD sets the directory the binary runs in (cargo test runs a crate's tests
in the crate's directory).
"""
import os
import re
import subprocess
import sys


def main(argv):
    if len(argv) < 4:
        print(__doc__)
        return 2
    exe, n, out = argv[1], int(argv[2]), argv[3]
    extra = argv[4:]
    os.makedirs(out, exist_ok=True)
    failed = 0
    for k in range(1, n + 1):
        # The crate directory as cargo test gives it (REPEAT_CWD), else the current one.
        p = subprocess.run([exe, *extra], capture_output=True, text=True, errors="replace", cwd=os.environ.get("REPEAT_CWD") or None)
        text = p.stdout + p.stderr
        with open(os.path.join(out, f"run_{k}.txt"), "w", encoding="utf-8") as fh:
            fh.write(text)
        result = re.findall(r"test result: .*", text)
        if p.returncode != 0:
            failed += 1
            names = re.findall(r"^(\S+) --- FAILED", text, re.M)
            print(f"run {k}: FAILED {' '.join(names)}", flush=True)
        else:
            print(f"run {k}: ok {result[-1] if result else ''}", flush=True)
    print(f"REPEAT runs={n} failed={failed}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
