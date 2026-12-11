"""Periods Claude was working, from the session transcripts' timestamps.

    python -I scripts/work_periods.py <transcript.jsonl>... --since "2026-12-09 17:00" --out <file.json>

Every assistant entry of a transcript carries an ISO timestamp. Entries less than GAP minutes apart
are one period; periods shorter than MIN minutes (an idle /loop check-in) are dropped. Writes
[[start epoch, end epoch], ...] in time order. Read by progress_window.py.
"""
import datetime
import json
import re
import sys
import time

GAP = 15 * 60
MIN = 10 * 60
STAMP = re.compile(r'"type":\s*"assistant".*?"timestamp":\s*"([^"]+)"|"timestamp":\s*"([^"]+)".*?"type":\s*"assistant"')


def main():
    args = sys.argv[1:]
    since = time.mktime(time.strptime(args[args.index("--since") + 1], "%Y-%m-%d %H:%M"))
    out = args[args.index("--out") + 1]
    files = [a for a in args if a.endswith(".jsonl")]
    stamps = []
    for path in files:
        mine = []
        with open(path, encoding="utf-8", errors="replace") as f:
            for line in f:
                if '"assistant"' not in line:
                    continue
                m = STAMP.search(line)
                if not m:
                    continue
                t = datetime.datetime.fromisoformat((m.group(1) or m.group(2)).replace("Z", "+00:00")).timestamp()
                if t >= since:
                    mine.append(t)
        if mine:
            print(path, time.strftime("%m-%d %H:%M", time.localtime(min(mine))), "->",
                  time.strftime("%m-%d %H:%M", time.localtime(max(mine))), len(mine), "entries")
        stamps += mine
    stamps.sort()
    periods = []
    for t in stamps:
        if periods and t - periods[-1][1] <= GAP:
            periods[-1][1] = t
        else:
            periods.append([t, t])
    periods = [p for p in periods if p[1] - p[0] >= MIN]
    for a, b in periods:
        print(time.strftime("%m-%d %H:%M", time.localtime(a)), "-", time.strftime("%H:%M", time.localtime(b)))
    with open(out, "w", encoding="utf-8") as f:
        json.dump(periods, f)


if __name__ == "__main__":
    main()
