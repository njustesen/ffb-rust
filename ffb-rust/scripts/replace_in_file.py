#!/usr/bin/env python3
"""Literal find-and-replace in one file, read fully BEFORE the file is opened for writing.

    replace_in_file.py FILE OLD NEW [OLD NEW ...]

Exists because `open(f, 'w').write(open(f).read().replace(..))` truncates the file before it is
read (two rebuilt step files were emptied that way on 2026-12-02). Prints the count per pair;
exits 1 when a pair matched nothing.
"""
import io
import sys


def main():
    sys.stdout.reconfigure(errors="replace")  # a cp1252 console cannot print every OLD text
    path, pairs = sys.argv[1], sys.argv[2:]
    if len(pairs) % 2:
        print("OLD NEW pairs expected")
        return 2
    with io.open(path, encoding="utf-8", newline="") as fh:
        src = fh.read()
    if not src:
        print("refusing to rewrite an empty file: " + path)
        return 2
    rc = 0
    nl = "\r\n" if "\r\n" in src else "\n"
    for old, new in zip(pairs[0::2], pairs[1::2]):
        new = new.replace("\\n", nl)  # `\n` in NEW is a line break (as in cut_between.py)
        n = src.count(old)
        print("%4d x %r" % (n, old[:60]))
        if n == 0:
            rc = 1
        src = src.replace(old, new)
    with io.open(path, "w", encoding="utf-8", newline="") as fh:
        fh.write(src)
    return rc


if __name__ == "__main__":
    sys.exit(main())
