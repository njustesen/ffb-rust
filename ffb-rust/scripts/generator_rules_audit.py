#!/usr/bin/env python3
"""List the call sites that build an edition-gated sequence WITHOUT passing `rules`.

    generator_rules_audit.py [ParamsType ...]      (default: every *Params with a `rules` field)

A generator params struct with a `rules` field defaults to BB2025 (`..Default::default()` or
`XParams::default()`), so a call site that omits it builds the BB2025 sequence in a BB2016 /
BB2020 game (memory: "Edition-Gated Generator Defaults"; it cost ~16 iterations once). The fall
steps made that fatal for BB2020 on 2026-12-02: the bb2020 GO_FOR_IT / JUMP / MOVE_DODGE classes
need the sequence without STEADY_FOOTING.

Prints `path:line  ParamsType  [default|literal]` for every site without `rules:`; exit 1 if any
is in a file that can run in a game (not under generator/, not a test module).
"""
import io
import os
import re
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates")


def params_with_rules():
    names = set()
    gen = os.path.join(ROOT, "ffb-engine", "src", "step", "generator")
    for dp, _, fs in os.walk(gen):
        for f in fs:
            if not f.endswith(".rs"):
                continue
            s = io.open(os.path.join(dp, f), encoding="utf-8").read()
            for m in re.finditer(r"pub struct (\w+Params)\s*\{([^}]*)\}", s):
                if re.search(r"\bpub rules\s*:", m.group(2)):
                    names.add(m.group(1))
    return names


def main():
    args = sys.argv[1:]
    only = [a.split("=", 1)[1] for a in args if a.startswith("--only=")]
    names = set(a for a in args if not a.startswith("--")) or params_with_rules()
    bad = 0
    for dp, _, fs in os.walk(ROOT):
        if os.sep + "generator" in dp or os.sep + "target" in dp:
            continue
        for f in sorted(fs):
            if not f.endswith(".rs"):
                continue
            path = os.path.join(dp, f)
            if only and not any(o in path.replace("\\", "/") for o in only):
                continue
            s = io.open(path, encoding="utf-8").read()
            tests_at = s.find("#[cfg(test)]")
            for name in sorted(names):
                for m in re.finditer(r"\b" + name + r"(::default\(\)|\s*\{)", s):
                    in_tests = tests_at >= 0 and m.start() > tests_at
                    if in_tests:
                        continue
                    line = s.count("\n", 0, m.start()) + 1
                    if m.group(1).startswith("::default"):
                        kind = "default"
                    else:
                        depth, k = 0, m.end() - 1
                        while k < len(s):
                            if s[k] == "{":
                                depth += 1
                            elif s[k] == "}":
                                depth -= 1
                                if depth == 0:
                                    break
                            k += 1
                        if re.search(r"\brules\b\s*[:,}]", s[m.end():k + 1]):
                            continue
                        kind = "literal"
                    # which module's params is it? (the same name exists per edition)
                    imp = re.search(r"generator::(\w+)::[\w:{}, ]*\b" + name, s)
                    edition = imp.group(1) if imp else "?"
                    rel = os.path.relpath(path, os.path.join(ROOT, "..")).replace("\\", "/")
                    print("%s:%d  %s (%s)  %s" % (rel, line, name, edition, kind))
                    bad += 1
    print("%d call site(s) without rules" % bad)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
