"""U0.1: a gate cannot pass on absent data. Doctored verdicts must tally red.

Run: python -I scripts/test_cert_tally.py   (exit 0 = every case behaves)
"""
import os
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from cert_tally import raw_clean, strict  # noqa: E402

GOOD = ("amazon bb2016 @1.0   0.7m  PARITY: 2/2 games match.  "
        "REPORTS: 2/2 games identical, 0 differ, 0 skipped.  "
        "EVENTS: 2/2 games consistent, 0 differ, 0 skipped.  "
        "STACK: 2/2 games identical, 0 differ, 0 skipped.  seeds=100-101")
RAW = ("PARITY: 2/2 games match.\nREPORTS: 2/2 games identical, 0 differ, 0 skipped.\n"
       "EVENTS: 2/2 games consistent, 0 differ, 0 skipped.\nSTACK: 2/2 games identical, 0 differ, 0 skipped.\n")

cases = [
    ("complete line", strict(GOOD, 2, False), True),
    ("EVENTS line removed", strict(GOOD.replace("EVENTS: 2/2 games consistent, 0 differ, 0 skipped.", ""), 2, False), False),
    ("STACK line removed", strict(GOOD.replace("STACK: 2/2 games identical, 0 differ, 0 skipped.", ""), 2, False), False),
    ("REPORTS line removed", strict(GOOD.replace("REPORTS: 2/2 games identical, 0 differ, 0 skipped.", ""), 2, False), False),
    # a game file on one side only: the engine counts it skipped and leaves it out of n/n
    ("game skipped (file on one side)", strict(GOOD.replace("REPORTS: 2/2 games identical, 0 differ, 0 skipped",
                                                            "REPORTS: 1/1 games identical, 0 differ, 1 skipped"), 2, False), False),
    ("log without stack digests", strict(GOOD.replace("STACK: 2/2 games identical, 0 differ, 0 skipped",
                                                      "STACK: 0/0 games identical, 0 differ, 2 skipped"), 2, False), False),
    ("fewer games than seeds", strict(GOOD.replace("seeds=100-101", "seeds=100-102"), None, False), False),
    ("cell below the suite size", strict(GOOD.replace("2/2", "1/1").replace("seeds=100-101", "seeds=100-100"), 2, False), False),
    # 2026-12-15 step 3: a cross cell is judged on 1 seed, or on 2 for a run started before
    ("cross cell on 1 seed", strict(GOOD.replace("2/2", "1/1").replace("seeds=100-101", "seeds=100-100"), (1, 2), False), True),
    ("cross cell on 2 seeds", strict(GOOD, (1, 2), False), True),
    ("cross cell on 3 seeds", strict(GOOD.replace("2/2", "3/3").replace("seeds=100-101", "seeds=100-102"), (1, 2), False), False),
    ("no seeds field", strict(GOOD.replace("  seeds=100-101", ""), 2, False), False),
    ("legacy line, raw outputs clean", strict(GOOD.split("  EVENTS")[0] + "  seeds=100-101", 2, True), True),
    ("legacy line, raw outputs not checked", strict(GOOD.split("  EVENTS")[0] + "  seeds=100-101", 2, False), False),
]

with tempfile.TemporaryDirectory() as d:
    files = []
    for i in range(3):
        p = os.path.join(d, "cell%d.log" % i)
        open(p, "w").write(RAW)
        files.append(p)
    cases.append(("raw outputs complete", raw_clean(files, 3), True))
    cases.append(("raw output file removed", raw_clean(files[:2], 3), False))
    open(files[1], "w").write(RAW.replace("EVENTS: 2/2 games consistent, 0 differ, 0 skipped.\n", ""))
    cases.append(("raw EVENTS line removed", raw_clean(files, 3), False))

bad = 0
for name, got, want in cases:
    flag = "ok " if got == want else "FAIL"
    bad += got != want
    print("%s %-38s got %-5s want %s" % (flag, name, got, want))
sys.exit(1 if bad else 0)
