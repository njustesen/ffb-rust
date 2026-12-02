#!/usr/bin/env python3
"""Cut the text from START (inclusive) up to END (exclusive) out of a file; both must occur once
after each other. Optionally put REPLACEMENT in its place (use \\n for a newline).

    cut_between.py FILE START END [REPLACEMENT]

Reads the whole file before opening it for writing (see replace_in_file.py).
"""
import io
import sys


def main():
    path, start, end = sys.argv[1], sys.argv[2], sys.argv[3]
    repl = sys.argv[4] if len(sys.argv) > 4 else ""
    with io.open(path, encoding="utf-8", newline="") as fh:
        src = fh.read()
    if not src:
        print("refusing to rewrite an empty file: " + path)
        return 2
    nl = "\r\n" if "\r\n" in src else "\n"
    if src.count(start) != 1:
        print("START occurs %d times" % src.count(start))
        return 1
    a = src.index(start)
    b = src.find(end, a + len(start))
    if b < 0:
        print("END not found after START")
        return 1
    out = src[:a] + repl.replace("\\n", nl) + src[b:]
    with io.open(path, "w", encoding="utf-8", newline="") as fh:
        fh.write(out)
    print("cut %d chars from %s" % (b - a, path))
    return 0


if __name__ == "__main__":
    sys.exit(main())
