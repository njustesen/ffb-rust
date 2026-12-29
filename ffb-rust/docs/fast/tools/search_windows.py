"""Groups the `SEARCH report` lines of a run (FFB_FAST_SEARCH_REPORTS) into the search tries'
windows (a window starts at its playerAction report) and summarises them.

Usage: python -I search_windows.py <output file> [--show N]
Prints the count of windows by the block results of their blockChoice reports (in order) and,
with --show N, the first N windows whose block results all push (PUSHBACK, POW, POW/PUSH,
STUMBLE...), each as its report ids with the pushback reports' squares.
"""
import json
import sys
from collections import Counter

PUSHING = {"PUSHBACK", "POW", "POW_PUSHBACK", "POW/PUSH", "STUMBLE", "DEFENDER STUMBLES", "DEFENDER DOWN"}


def windows(path):
    cur = None
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            if not line.startswith("SEARCH report k "):
                continue
            parts = line.rstrip("\n").split(" ", 5)
            rid = parts[4]
            body = parts[5] if len(parts) > 5 else ""
            if rid == "playerAction":
                if cur:
                    yield cur
                cur = []
            if cur is None:
                cur = []
            try:
                obj = json.loads(body) if body else {}
            except ValueError:
                obj = {}
            cur.append((rid, obj))
    if cur:
        yield cur


def main():
    path = sys.argv[1]
    show = int(sys.argv[sys.argv.index("--show") + 1]) if "--show" in sys.argv else 0
    kinds = Counter()
    shown = 0
    for w in windows(path):
        results = tuple(o.get("blockResult") for r, o in w if r == "blockChoice")
        kinds[results] += 1
        if show and shown < show and len(results) >= 2 and all(r in PUSHING for r in results):
            shown += 1
            print("WINDOW", " ".join(r if r != "blockChoice" else "blockChoice(%s,%s)" % (o.get("defenderId"), o.get("blockResult")) for r, o in w))
            for r, o in w:
                if r == "pushback":
                    print("   ", json.dumps(o)[:300])
    for k, n in kinds.most_common():
        print(n, k)


if __name__ == "__main__":
    main()
