#!/usr/bin/env python3
"""Correct the "translation of <Java class>" header of the edition twins (R4.2).

    python -I scripts/fix_twin_headers.py [--write]

A twin rebuilt from the serving file (scripts/resolve_edition_gates.py) keeps the serving
file's header: `step/bb2020/..` files that say "1:1 translation of com.fumbbl..step.bb2025.X".
For every file under step/bb2016 and step/bb2020 this looks up the StepId the file's step
returns, takes the class Java dispatches for that edition from
`step/java_step_dispatch.tsv`, and rewrites a header line naming another package's class to
name that one, adding a note where the text came from. Without --write it only lists.
"""
import io
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent.parent
STEP = REPO / "ffb-rust/crates/ffb-engine/src/step"
FQCN = re.compile(r"com\.fumbbl\.ffb\.server\.step\.((?:\w+\.)*)(Step\w+)")
ID = re.compile(r"fn id\(&self\)\s*->\s*StepId\s*\{\s*StepId::(\w+)\s*\}")


def screaming(name):
    out = re.sub(r"(?<=[A-Z])([A-Z][a-z])", r"_\1", name)
    return re.sub(r"(?<=[a-z0-9])([A-Z])", r"_\1", out).upper()


def main():
    sys.stdout.reconfigure(errors="replace")
    write = "--write" in sys.argv
    table = {}
    for line in io.open(STEP / "java_step_dispatch.tsv", encoding="utf-8"):
        if line.startswith("#") or not line.strip():
            continue
        sid, _java, ed, path = line.rstrip("\n").split("\t")
        table[(sid, ed)] = path
    changed = 0
    for ed in ("bb2016", "bb2020"):
        for f in sorted((STEP / ed).rglob("*.rs")):
            src = io.open(f, encoding="utf-8", newline="").read()
            m = ID.search(src)
            if not m:
                continue
            java = table.get((screaming(m.group(1)), ed))
            if not java:
                continue
            right = "com.fumbbl.ffb.server.step." + java[:-5].replace("/", ".")
            lines = src.split("\n")
            hit = False
            for i, line in enumerate(lines[:140]):
                if not line.lstrip().startswith("///"):
                    continue
                fm = FQCN.search(line)
                if not fm or fm.group(0) == right or fm.group(2) != right.rsplit(".", 1)[1]:
                    continue
                if not re.search(r"translation of|Mirrors Java", line):
                    continue
                old = fm.group(0)
                indent = line[:len(line) - len(line.lstrip())]
                nl = "\r" if line.endswith("\r") else ""
                lines[i] = line.replace(old, right)
                lines.insert(i + 1, indent + "/// (R4.2: this file was rebuilt from the port of `" + old
                             + "` with its" + nl)
                lines.insert(i + 2, indent + "/// edition gates resolved for " + ed.upper()
                             + "; docs/FINISH_BACKLOG.md says which twins were then read against Java.)" + nl)
                hit = True
                print("%s: %s -> %s" % (f.relative_to(STEP).as_posix(), old.split("step.")[1], java))
                break
            if hit:
                changed += 1
                if write:
                    io.open(f, "w", encoding="utf-8", newline="").write("\n".join(lines))
    print("%d file(s) %s" % (changed, "rewritten" if write else "would change (--write)"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
