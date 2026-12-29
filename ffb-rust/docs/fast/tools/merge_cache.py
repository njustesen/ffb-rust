"""Copies the recordings of several fast-bench caches into one cache directory, key by key,
without overwriting (m37 cache consolidation).

Usage: python -I merge_cache.py DEST KEYS SRC [SRC...]

KEYS is a comma-separated list of slow-key directory names (e.g. 1c9e00cb3b384f22,...); only
those key directories are copied. A cache is DIR/KEY/<sub>/<file>; every file of a source is
copied to the same relative path under DEST unless a file is already there. A file already
there with the same bytes counts as `same`; with other bytes as `conflict` (the earlier source
wins: give the sources in order of precedence) and is printed. Prints per source and key the
counts copied / same / conflict, then a TOTAL line.
"""
import filecmp
import os
import shutil
import sys


def main():
    dest, keys, srcs = sys.argv[1], sys.argv[2].split(","), sys.argv[3:]
    total = [0, 0, 0]
    for src in srcs:
        for key in keys:
            kd = os.path.join(src, key)
            if not os.path.isdir(kd):
                continue
            n = [0, 0, 0]
            for root, _dirs, files in os.walk(kd):
                rel = os.path.relpath(root, src)
                out_dir = os.path.join(dest, rel)
                os.makedirs(out_dir, exist_ok=True)
                for f in files:
                    a = os.path.join(root, f)
                    b = os.path.join(out_dir, f)
                    if not os.path.exists(b):
                        shutil.copy2(a, b)
                        n[0] += 1
                    elif filecmp.cmp(a, b, shallow=False):
                        n[1] += 1
                    else:
                        n[2] += 1
                        print("CONFLICT %s kept %s" % (a, b))
            print("SRC %s key %s copied=%d same=%d conflict=%d" % (src, key, n[0], n[1], n[2]))
            for i in range(3):
                total[i] += n[i]
    print("TOTAL copied=%d same=%d conflict=%d" % tuple(total))


if __name__ == "__main__":
    main()
