#!/usr/bin/env python3
"""Remove every line whose stripped text equals one of the given TEXTs.

    drop_lines.py FILE TEXT [TEXT ...]

For deleting a statement that occurs many times at different indentations (a call that an
edition's class does not make). Reads the whole file before opening it for writing (see
replace_in_file.py). Prints the count per text; exits 1 when a text matched nothing.
"""
import io
import sys


def main():
    sys.stdout.reconfigure(errors="replace")
    path, texts = sys.argv[1], sys.argv[2:]
    with io.open(path, encoding="utf-8", newline="") as fh:
        lines = fh.read().splitlines(keepends=True)
    if not lines:
        print("refusing to rewrite an empty file: " + path)
        return 2
    rc = 0
    for text in texts:
        kept = [ln for ln in lines if ln.strip() != text]
        n = len(lines) - len(kept)
        print("%4d x %r" % (n, text[:60]))
        if n == 0:
            rc = 1
        lines = kept
    with io.open(path, "w", encoding="utf-8", newline="") as fh:
        fh.write("".join(lines))
    return rc


if __name__ == "__main__":
    sys.exit(main())
