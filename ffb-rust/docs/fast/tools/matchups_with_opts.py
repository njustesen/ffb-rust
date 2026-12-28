"""A matchup file with an option added to every line (m37 r16).

    python -I docs/fast/tools/matchups_with_opts.py IN OUT OPTS [TAG]
        every line of the matchup file IN, with OPTS (e.g. harnessForce=skillecho@3) added
        (joined with a comma to an opts= field the line has), comment tagged TAG.
    python -I docs/fast/tools/matchups_with_opts.py --stops GAMES_TSV OUT OPTS [TAG]
        one line per STOPped game of a run (home, away, its seed), with OPTS.
"""
import csv
import sys


def with_opts(line, opts, tag):
    body, _, comment = line.partition("#")
    parts = body.split()
    if len(parts) < 3:
        return line
    for i, p in enumerate(parts):
        if p.startswith("opts="):
            parts[i] = p + "," + opts
            break
    else:
        parts.append("opts=" + opts)
    comment = comment.strip()
    if tag:
        comment = (comment + " " + tag).strip()
    return " ".join(parts) + ("   # " + comment if comment else "")


def main(argv):
    if argv[0] == "--stops":
        games, out, opts = argv[1], argv[2], argv[3]
        tag = argv[4] if len(argv) > 4 else ""
        with open(games, newline="", encoding="utf-8") as f:
            rows = [r for r in csv.DictReader(f, delimiter="\t") if r["stop"]]
        lines = [f"{r['home']} {r['away']} {r['seed']}-{r['seed']} opts={opts}   # {tag}".rstrip(" #") for r in rows]
    else:
        src, out, opts = argv[0], argv[1], argv[2]
        tag = argv[3] if len(argv) > 3 else ""
        with open(src, encoding="utf-8") as f:
            lines = [with_opts(l.rstrip("\n"), opts, tag) if l.strip() and not l.lstrip().startswith("#") else l.rstrip("\n") for l in f]
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    print(f"wrote {out}: {len(lines)} lines")


if __name__ == "__main__":
    main(sys.argv[1:])
