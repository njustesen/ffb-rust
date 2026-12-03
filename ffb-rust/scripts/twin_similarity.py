"""Which bb2016 / bb2020 step twins are still the bb2025 file in disguise?

    python -I scripts/twin_similarity.py [--min-gap 0.25] [--all]

The edition twins were routed in one night (FINISH_BACKLOG R4.2); some are a re-port of their
Java class, others are the shared bb2025 step with its edition gates resolved. The second kind
can still carry bb2025-only code that no bb2016 / bb2020 roster triggers (Getting Even in the
apothecary steps was found that way).

For every Rust step file under `step/bb2016` or `step/bb2020` that has a bb2025 file of the
same name, this prints
  rust  = how similar the twin is to the Rust bb2025 file   (non-test code, line based)
  java  = how similar the edition's Java class is to the bb2025 Java class
and lists the files where rust - java >= --min-gap: Rust twins far closer to bb2025 than their
Java classes are. A worklist for the method-by-method read, not a verdict.
"""
import argparse
import difflib
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
STEP = ROOT / "crates/ffb-engine/src/step"
JAVA = ROOT.parent / "ffb-java/ffb/ffb-server/src/main/java/com/fumbbl/ffb/server/step"


def rust_lines(path):
    text = path.read_text(encoding="utf-8", errors="replace")
    cut = text.find("#[cfg(test)]")
    if cut >= 0:
        text = text[:cut]
    out = []
    for line in text.splitlines():
        s = line.strip()
        if s and not s.startswith("//"):
            out.append(s)
    return out


def java_lines(path):
    text = re.sub(r"/\*.*?\*/", "", path.read_text(encoding="utf-8", errors="replace"), flags=re.S)
    out = []
    for line in text.splitlines():
        s = line.strip()
        if s and not s.startswith("//") and not s.startswith("import ") and not s.startswith("package "):
            out.append(s)
    return out


def camel(stem):
    return "".join(p.capitalize() for p in stem.split("_"))


def ratio(a, b):
    return difflib.SequenceMatcher(None, a, b, autojunk=False).ratio()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--min-gap", type=float, default=0.25)
    ap.add_argument("--all", action="store_true")
    a = ap.parse_args()
    rust25 = {}
    for f in (STEP / "bb2025").rglob("step_*.rs"):
        rust25.setdefault(f.name, f)
    for d in ("mixed", "action", "phase"):
        for f in (STEP / d).rglob("step_*.rs"):
            rust25.setdefault(f.name, f)
    java = {}
    for f in JAVA.rglob("Step*.java"):
        rel = f.relative_to(JAVA).as_posix()
        ed = rel.split("/")[0]
        java.setdefault((f.stem, ed if ed in ("bb2016", "bb2020", "bb2025") else "other"), f)
    rows = []
    for ed in ("bb2016", "bb2020"):
        for f in sorted((STEP / ed).rglob("step_*.rs")):
            other = rust25.get(f.name)
            cls = camel(f.stem)
            jt = java.get((cls, ed))
            j25 = java.get((cls, "bb2025")) or java.get((cls, "other"))
            if not other or not jt or not j25 or jt == j25:
                continue
            r = ratio(rust_lines(f), rust_lines(other))
            j = ratio(java_lines(jt), java_lines(j25))
            rows.append((r - j, r, j, f.relative_to(STEP).as_posix(), len(rust_lines(f)), len(java_lines(jt))))
    rows.sort(reverse=True)
    shown = 0
    print(" gap   rust  java  rust-lines java-lines  file")
    for gap, r, j, rel, rl, jl in rows:
        if a.all or gap >= a.min_gap:
            shown += 1
            print(f"{gap:5.2f}  {r:4.2f}  {j:4.2f}  {rl:10d} {jl:10d}  {rel}")
    print(f"\n{len(rows)} twins with a bb2025 counterpart on both sides; {shown} shown")


if __name__ == "__main__":
    main()
