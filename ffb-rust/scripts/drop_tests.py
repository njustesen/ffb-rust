#!/usr/bin/env python3
"""Remove named `#[test]` functions (with their doc comments) from a Rust file.

    drop_tests.py FILE test_name [test_name ...]

For an edition twin built from the serving file (docs/FINISH_BACKLOG.md R4.2): the copied test
module holds tests that assert another edition's rule. They are removed here by name and the
edition's own tests are written by hand from the Java class. Never use this to silence a test of
the edition the file is for.
"""
import io
import re
import sys

sys.path.insert(0, __file__.rsplit("\\", 1)[0].rsplit("/", 1)[0])
from resolve_edition_gates import mask, match_brace  # noqa: E402


def main():
    path, names = sys.argv[1], sys.argv[2:]
    src = io.open(path, encoding="utf-8", newline="").read()
    crlf = "\r\n" in src
    src = src.replace("\r\n", "\n")
    missing = []
    for name in names:
        masked = mask(src)
        m = re.search(r"\n([ \t]*)fn " + re.escape(name) + r"\s*\(", masked)
        if not m:
            missing.append(name)
            continue
        start = m.start() + 1
        # walk back over attributes and comment lines directly above
        while True:
            prev_end = start - 1
            prev_start = src.rfind("\n", 0, prev_end) + 1
            line = src[prev_start:prev_end].strip()
            if line.startswith("#[") or line.startswith("//"):
                start = prev_start
            else:
                break
        brace = masked.find("{", m.end())
        end = match_brace(masked, brace) + 1
        if src[end:end + 1] == "\n":
            end += 1
        if src[end:end + 1] == "\n" and src[start - 2:start] == "\n\n":
            end += 1
        src = src[:start] + src[end:]
    if crlf:
        src = src.replace("\n", "\r\n")
    io.open(path, "w", encoding="utf-8", newline="").write(src)
    print("removed %d test(s) from %s" % (len(names) - len(missing), path))
    if missing:
        print("NOT FOUND: " + ", ".join(missing))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
