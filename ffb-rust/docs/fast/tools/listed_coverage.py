"""Where the fast engine did not answer: per decision kind over many run directories.

Usage: python -I listed_coverage.py DIR [DIR ...]

For every DIR with a legal.txt (fast-bench --diff with --legal / --legal-oracle /
--legal-dialog), the per-step rows are summed: decisions, listed, unsupported, overflow, and
the agent / soundness counters that also mean "no answer" (agent_unmapped, agent_unported,
agent_refused, sound_refused, sound_unported, bad_code). Printed: one table by step over all
directories, then one row per directory.

Then the counters of the other outputs that nobody prints in the certification table:
  summary.txt     FASTDIFF native < decisions (decisions handed back to the existing engine)
  bridge.txt      "no engine inverse N", "fast out of sync N", NOLIST lines
  selfplay.txt    "purchase inputs=N" (before 12-29 "buy-nothing fallbacks=N"), SELFPLAY-END lines that are not "over"
"""
import os
import re
import sys

KEYS = ["decisions", "listed", "unsupported", "overflow", "agent_unmapped", "agent_unported", "agent_refused",
        "sound_refused", "sound_unported", "bad_code"]


def legal_rows(d):
    p = os.path.join(d, "legal.txt")
    if not os.path.exists(p):
        return None
    head, rows = None, {}
    with open(p, encoding="utf-8", errors="replace") as f:
        for line in f:
            t = line.rstrip("\n").split("\t")
            if head is None:
                if t[0] == "step":
                    head = t
                continue
            if len(t) != len(head) or t[0] == "TOTAL":
                continue
            row = dict(zip(head, t))
            try:
                rows[t[0]] = {k: int(row.get(k, "0") or 0) for k in KEYS}
            except ValueError:
                continue
    return rows


def other_counters(d):
    out = []
    p = os.path.join(d, "summary.txt")
    if os.path.exists(p):
        for line in open(p, encoding="utf-8", errors="replace"):
            if line.startswith("FASTDIFF "):
                kv = dict(tok.split("=", 1) for tok in line.split() if "=" in tok)
                try:
                    dec, nat = int(kv.get("decisions", 0)), int(kv.get("native", 0))
                    if nat and nat < dec:
                        out.append("handed back %d of %d decisions" % (dec - nat, dec))
                except ValueError:
                    pass
    p = os.path.join(d, "games.tsv")
    if os.path.exists(p):
        stops, outs = {}, 0
        with open(p, encoding="utf-8", errors="replace") as f:
            head = f.readline().rstrip("\n").split("\t")
            for line in f:
                row = dict(zip(head, line.rstrip("\n").split("\t")))
                if row.get("stop"):
                    stops[row["stop"]] = stops.get(row["stop"], 0) + 1
                try:
                    outs += int(row.get("out", "0") or 0)
                except ValueError:
                    pass
        for why, n in sorted(stops.items(), key=lambda kv: -kv[1]):
            out.append("games.tsv stop x%d: %s" % (n, why[:100]))
        if outs:
            out.append("games.tsv out %d" % outs)
    p = os.path.join(d, "bridge.txt")
    if os.path.exists(p):
        for line in open(p, encoding="utf-8", errors="replace"):
            if line.startswith("games "):
                m = re.search(r"no engine inverse (\d+)", line)
                if m and m.group(1) != "0":
                    out.append("no engine inverse " + m.group(1))
                m = re.search(r"fast out of sync (\d+)", line)
                if m and m.group(1) != "0":
                    out.append("fast out of sync " + m.group(1))
            elif line.startswith("NOLIST "):
                out.append(line.strip()[:120])
    p = os.path.join(d, "selfplay.txt")
    if os.path.exists(p):
        for line in open(p, encoding="utf-8", errors="replace"):
            # (12-29) "purchase inputs" since the purchase became a start input.
            m = re.search(r"(?:buy-nothing fallbacks|purchase inputs)=(\d+)", line)
            if m and m.group(1) != "0":
                out.append("purchase inputs " + m.group(1))
            if line.startswith("SELFPLAY-END") and not line.rstrip().endswith(" over"):
                out.append(line.strip())
    return out


def main():
    total, per_dir = {}, []
    for d in sys.argv[1:]:
        rows = legal_rows(d)
        if rows is None:
            continue
        s = {k: 0 for k in KEYS}
        for step, r in rows.items():
            t = total.setdefault(step, {k: 0 for k in KEYS})
            for k in KEYS:
                t[k] += r[k]
                s[k] += r[k]
        per_dir.append((d, s))
    cols = ["step"] + KEYS
    print("| " + " | ".join(cols) + " |")
    print("|" + "---|" * len(cols))
    for step in sorted(total, key=lambda k: -(total[k]["unsupported"] + total[k]["overflow"])):
        t = total[step]
        if t["unsupported"] + t["overflow"] + sum(t[k] for k in KEYS[4:]) == 0:
            continue
        print("| " + " | ".join([step] + ["{:,}".format(t[k]) for k in KEYS]) + " |")
    all_t = {k: sum(t[k] for t in total.values()) for k in KEYS}
    print("| ALL | " + " | ".join("{:,}".format(all_t[k]) for k in KEYS) + " |")
    print()
    print("| dir | " + " | ".join(KEYS) + " |")
    print("|" + "---|" * (len(KEYS) + 1))
    for d, s in per_dir:
        print("| " + os.path.basename(os.path.normpath(d)) + " | " + " | ".join("{:,}".format(s[k]) for k in KEYS) + " |")
    print()
    for d in sys.argv[1:]:
        for c in other_counters(d):
            print("OTHER %s: %s" % (os.path.basename(os.path.normpath(d)), c))


if __name__ == "__main__":
    main()
