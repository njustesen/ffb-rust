#!/usr/bin/env python3
"""Find generator params built without their `rules` field (FINISH_BACKLOG R4.2g).

    python -I scripts/find_edition_default_params.py

Several `step/generator/bb2025/*` generators serve more than one edition and choose the
sequence by a `rules` field in their params struct, whose `Default` is BB2025. A push site
that writes `XParams::default()` or `XParams { .., ..Default::default() }` without `rules`
therefore builds the BB2025 sequence whatever the game's edition (it cost sixteen iterations
on goblin bb2020 seed 85, and two more sites were found on 2026-12-03).

Lists every non-test site in the engine that builds such a params struct without naming
`rules`, with the step package it is in. A site under `step/bb2025/` in a class only BB2025
builds is harmless; one under `step/bb2016`, `step/bb2020`, `step/mixed`, `step/action`,
`step/phase` or `step/sequences.rs` is a wrong sequence for some edition unless that step
never runs for it. Exits 1 when a site is in an edition package (bb2016 / bb2020).
"""
import io
import re
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent.parent
ENGINE = REPO / "ffb-rust/crates/ffb-engine/src"
GEN = ENGINE / "step/generator/bb2025"


def strip_tests(src):
    m = re.search(r"#\[cfg\(test\)\]\s*\n\s*(?:pub\s+)?mod\s", src)
    return src[:m.start()] if m else src


def main():
    sys.stdout.reconfigure(errors="replace")
    params = {}  # struct name -> module
    for f in sorted(GEN.glob("*.rs")):
        code = strip_tests(io.open(f, encoding="utf-8", errors="replace").read())
        for m in re.finditer(r"pub struct (\w+Params)\s*\{([^}]*)\}", code):
            if re.search(r"\bpub rules\s*:", m.group(2)):
                params[m.group(1)] = f.stem
    hits = []
    for f in sorted(ENGINE.rglob("*.rs")):
        if GEN in f.parents:
            continue
        code = strip_tests(io.open(f, encoding="utf-8", errors="replace").read())
        rel = f.relative_to(ENGINE).as_posix()
        for name, mod in params.items():
            # is `name` in this file the bb2025 generator's struct?
            imported = re.search(
                r"generator::bb2025::(?:%s::)?(?:\{[^}]*\b%s\b[^}]*\}|%s\b)" % (mod, name, name), code)
            if not imported:
                continue
            for m in re.finditer(r"\b%s\s*(::default\(\)|\{)" % name, code):
                line = code.count("\n", 0, m.start()) + 1
                if code[code.rfind("\n", 0, m.start()) + 1:m.start()].lstrip().startswith(("//", "use ", "pub struct")):
                    continue
                # a local `use ..generator::bb2016::..::{XParams}` just above shadows the import
                if re.search(r"generator::bb20(?:16|20)::", code[max(0, m.start() - 320):m.start()]):
                    continue
                if m.group(1).startswith("::"):
                    hits.append((rel, line, name, "::default()"))
                    continue
                depth, k = 0, m.end() - 1
                while k < len(code):
                    if code[k] == "{":
                        depth += 1
                    elif code[k] == "}":
                        depth -= 1
                        if depth == 0:
                            break
                    k += 1
                body = code[m.end():k]
                if not re.search(r"\brules\b", body):
                    hits.append((rel, line, name, "literal without rules"))
    rc = 0
    for rel, line, name, kind in hits:
        pkg = rel.split("/")[1] if rel.startswith("step/") and "/" in rel[5:] else rel
        if pkg in ("bb2016", "bb2020"):
            rc = 1
        print("%-10s %s:%d  %s %s" % (pkg, rel, line, name, kind))
    print("%d site(s); %d params structs with a rules field" % (len(hits), len(params)))
    return rc


if __name__ == "__main__":
    sys.exit(main())
