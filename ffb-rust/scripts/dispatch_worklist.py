"""Rank the open dispatch rows (FINISH_BACKLOG §R4.2) by how much the Java classes differ.

    python -I scripts/dispatch_worklist.py            # writes docs/DISPATCH_WORKLIST.md

For every row of `crates/ffb-engine/src/step/java_step_dispatch_open.txt` (an edition where the
driver builds another class than Java does):

* `java diff`: changed lines between the Java class of that edition and the Java class whose Rust
  port the driver builds today (normally the bb2025 class of the same StepId), ignoring the package
  line, imports and the annotation. 0 means the two Java classes are the same code: routing is a
  matter of having the twin file, and behaviour cannot change.
* `rust twin`: the Rust file for the edition's class, with its non-test line count next to the
  Java class's line count. A twin far below the Java size was never finished.
"""
import difflib
import re
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent.parent
JSTEP = REPO / "ffb-java/ffb/ffb-server/src/main/java/com/fumbbl/ffb/server/step"
RSTEP = REPO / "ffb-rust/crates/ffb-engine/src/step"
OPEN = RSTEP / "java_step_dispatch_open.txt"
TABLE = RSTEP / "java_step_dispatch.tsv"
OUT = REPO / "ffb-rust/docs/DISPATCH_WORKLIST.md"
KEYWORDS = {"move"}


def snake(name):
    s1 = re.sub('(.)([A-Z][a-z]+)', r'\1_\2', name)
    return re.sub('([a-z0-9])([A-Z])', r'\1_\2', s1).lower()


def body(path):
    out = []
    for line in path.read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if not s or s.startswith(("package ", "import ", "@RulesCollection", "//", "*", "/*")):
            continue
        out.append(s)
    return out


def code_lines(path):
    """Non-blank, non-comment lines before the test module."""
    n = 0
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        s = line.strip()
        if s.startswith("#[cfg(test)]"):
            break
        if s and not s.startswith("//"):
            n += 1
    return n


java_by_row = {}   # (STEP_ID, edition) -> java path
java_by_dir = {}   # (STEP_ID, top folder) -> java path
for line in TABLE.read_text(encoding="utf-8").splitlines():
    if line.startswith("#") or not line.strip():
        continue
    sid, _name, ed, path = line.split("\t")
    java_by_row[(sid, ed)] = path
    java_by_dir[(sid, path.split("/")[0] if "/" in path else "")] = path
# a class Java only uses for other editions is still on disk (the `mixed`/`action` twin of a bb2025 class)
all_java = {}
for f in JSTEP.rglob("Step*.java"):
    rel = f.relative_to(JSTEP).as_posix()
    all_java.setdefault((f.stem, rel.split("/")[0] if "/" in rel else ""), rel)

rust_files = {}
for f in RSTEP.rglob("*.rs"):
    rel = f.relative_to(RSTEP).as_posix()
    rust_files.setdefault((f.stem, rel.split("/")[0] if "/" in rel else ""), []).append(rel)

rows = []
for line in OPEN.read_text(encoding="utf-8").splitlines():
    if not line.strip():
        continue
    sid, ed, java, rust = line.split("\t")
    jdir, jclass = java[len("java="):].split("/")
    rdir, rtype = rust[len("rust="):].split("/")
    jpath = java_by_row[(sid, ed)]
    served = java_by_dir.get((sid, rdir)) or all_java.get((rtype, rdir))
    jlines = body(JSTEP / jpath)
    if served:
        slines = body(JSTEP / served)
        diff = sum(1 for d in difflib.unified_diff(slines, jlines, lineterm="", n=0)
                   if d[:1] in "+-" and not d.startswith(("+++", "---")))
    else:
        diff = -1
    stem = snake(jclass)
    twins = rust_files.get((stem, jdir), [])
    twin = twins[0] if twins else ""
    tl = code_lines(RSTEP / twin) if twin else 0
    rows.append((diff, sid, ed, jpath, served or "?", twin, tl, len(jlines)))

rows.sort(key=lambda r: (r[0] < 0, r[0], r[1], r[2]))
zero = sum(1 for r in rows if r[0] == 0)
small = sum(1 for r in rows if 0 < r[0] <= 20)
no_twin = sum(1 for r in rows if not r[5])
out = [
    "# Dispatch worklist (generated)\n\n",
    "<!-- python -I scripts/dispatch_worklist.py ; source: crates/ffb-engine/src/step/java_step_dispatch_open.txt -->\n\n",
    "Every step and edition where `make_step_for` builds another class than Java's `StepFactory`\n",
    "(FINISH_BACKLOG §R4.2), cheapest first. `java diff` = changed code lines between the Java class of\n",
    "that edition and the Java class whose port serves it today; `twin` = the Rust file of the edition's\n",
    "class with its code lines against the Java class's.\n\n",
    f"**{len(rows)} open rows: {zero} with identical Java code, {small} that differ by 1-20 lines, "
    f"{len(rows) - zero - small} larger; {no_twin} have no Rust twin file.**\n\n",
    "| java diff | step | edition | Java class | served today by the port of | Rust twin | twin / Java lines |\n",
    "|---:|---|---|---|---|---|---:|\n",
]
for diff, sid, ed, jpath, served, twin, tl, jl in rows:
    d = "?" if diff < 0 else str(diff)
    out.append(f"| {d} | {sid} | {ed} | `{jpath}` | `{served}` | {('`' + twin + '`') if twin else '**none**'} | {tl} / {jl} |\n")
OUT.write_text("".join(out), encoding="utf-8", newline="\n")
print(f"{len(rows)} rows ({zero} identical, {small} small, {no_twin} without twin) -> {OUT}")
