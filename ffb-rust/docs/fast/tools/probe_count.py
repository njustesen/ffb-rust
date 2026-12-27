"""Count the probe lines of a run's output by kind.

Usage: python -I docs/fast/tools/probe_count.py <output file> [marker]

A probe line holds the marker (default `M37S_PROBE`); the text after it is the kind. With
`--exact` the kinds are counted as written; by default the digits in a kind are kept, so give
the probe a short fixed text when only the site matters.
"""

import collections
import sys


def main(argv):
    if not argv:
        print(__doc__)
        return 2
    path = argv[0]
    marker = argv[1] if len(argv) > 1 else "M37S_PROBE"
    counts = collections.Counter()
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            at = line.find(marker)
            if at < 0:
                continue
            counts[line[at + len(marker):].strip()] += 1
    total = sum(counts.values())
    print(f"{total} probe lines, {len(counts)} kinds")
    for kind, n in counts.most_common():
        print(f"{n:8d}  {kind}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
