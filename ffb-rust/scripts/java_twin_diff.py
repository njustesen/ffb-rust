"""Show what an open dispatch row needs (FINISH_BACKLOG §R4.2).

    python -I scripts/java_twin_diff.py INIT_FOULING bb2020 [MORE_STEP bb2020 ...]

For each step + edition: the Java class of that edition, the Java class whose Rust port serves it
today, the diff of the two (package / imports / annotation left out), the Rust file that serves it
with every line that branches on the edition, and the Rust twin path the edition's class belongs in.
"""
import difflib
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent.parent
JSTEP = REPO / "ffb-java/ffb/ffb-server/src/main/java/com/fumbbl/ffb/server/step"
RSTEP = REPO / "ffb-rust/crates/ffb-engine/src/step"
WORK = REPO / "ffb-rust/docs/DISPATCH_WORKLIST.md"


def body(path):
    out = []
    for line in path.read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if not s or s.startswith(("package ", "import ", "@RulesCollection")):
            continue
        out.append(line.rstrip())
    return out


def snake(name):
    s1 = re.sub('(.)([A-Z][a-z]+)', r'\1_\2', name)
    return re.sub('([a-z0-9])([A-Z])', r'\1_\2', s1).lower()


rows = {}
for line in WORK.read_text(encoding="utf-8").splitlines():
    c = [x.strip().strip("`*") for x in line.split("|")]
    if len(c) > 7 and c[3] in ("bb2016", "bb2020", "bb2025"):
        rows[(c[2], c[3])] = (c[4], c[5], c[6])

args = sys.argv[1:]
for sid, ed in zip(args[0::2], args[1::2]):
    if (sid, ed) not in rows:
        print(f"== {sid} {ed}: not an open row (regenerate docs/DISPATCH_WORKLIST.md?)")
        continue
    jpath, served, twin = rows[(sid, ed)]
    print(f"== {sid} {ed}")
    print(f"   java (edition): {jpath}")
    print(f"   java (served):  {served}")
    rdir = Path(served).parent.as_posix().replace("/move", "/move_")
    rserved = RSTEP / rdir / (snake(Path(served).stem) + ".rs")
    print(f"   rust (served):  {rserved.relative_to(RSTEP).as_posix()}  exists={rserved.exists()}")
    print(f"   rust (twin):    {twin}")
    if served != "?":
        a, b = body(JSTEP / served), body(JSTEP / jpath)
        for d in difflib.unified_diff(a, b, "served", "edition", lineterm="", n=2):
            print("   " + d)
    if rserved.exists():
        for i, line in enumerate(rserved.read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            if line.strip().startswith("#[cfg(test)]"):
                break
            if re.search(r"Rules::Bb20|\.rules\b", line) and not line.strip().startswith("//"):
                print(f"   gate {i}: {line.strip()[:150]}")
