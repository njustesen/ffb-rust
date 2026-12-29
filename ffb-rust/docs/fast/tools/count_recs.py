"""Counts the recordings (*.rec) of the differential cache per key directory.

Usage: python -I count_recs.py CACHE_DIR [CACHE_DIR ..]
Prints, per key directory (newest first): recordings, matchup directories, megabytes, and the
newest recording's modification time.
"""
import os
import sys
import time


def main():
    for cache in sys.argv[1:]:
        rows = []
        for key in os.listdir(cache):
            kd = os.path.join(cache, key)
            if not os.path.isdir(kd):
                continue
            n = size = 0
            newest = 0.0
            dirs = 0
            for d in os.listdir(kd):
                dd = os.path.join(kd, d)
                if not os.path.isdir(dd):
                    continue
                dirs += 1
                for f in os.listdir(dd):
                    if f.endswith(".rec"):
                        st = os.stat(os.path.join(dd, f))
                        n += 1
                        size += st.st_size
                        newest = max(newest, st.st_mtime)
            rows.append((newest, key, n, dirs, size))
        rows.sort(reverse=True)
        print(cache)
        for newest, key, n, dirs, size in rows:
            print("  %s %7d recs %5d dirs %8.1f MB  %s" % (key, n, dirs, size / 1e6, time.strftime("%m-%d %H:%M", time.localtime(newest))))


if __name__ == "__main__":
    main()
