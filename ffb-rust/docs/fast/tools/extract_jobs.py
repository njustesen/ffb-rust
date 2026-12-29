"""Writes the jobs of one key directory of the differential cache as matchup files, to record
them again under another key (m37 r19: the re-record of the shared caches).

Usage: python -I extract_jobs.py KEY_DIR OUT_PREFIX

Reads each recording's identity (`key|home|away|agent|seed[|home text|away text|opts]`, from
cache.rs `encode`) and writes OUT_PREFIX_random.txt and OUT_PREFIX_heuristic.txt, one matchup
line per game (`HOME AWAY SEED-SEED [opts=..]`, jobs.rs), for `fast-bench --diff --agent
random|heuristic`. The run's flags (cash, bias, same star) are not in the identity: they are
the set's (they make its key). Prints the counts and any agent tag other than random and
heuristic3f800000 (scale 1.0).
"""
import os
import sys

import zstandard


def var(b, at):
    v = 0
    shift = 0
    while True:
        x = b[at]
        at += 1
        v |= (x & 0x7F) << shift
        if x & 0x80 == 0:
            return v, at
        shift += 7


def identity(path):
    with open(path, "rb") as f:
        raw = zstandard.ZstdDecompressor().decompressobj().decompress(f.read())
    n, at = var(raw, 8)
    return raw[at:at + n].decode("utf-8")


def main():
    if sys.argv[1] == "--show":
        # `--show FILE...`: each recording's identity.
        for p in sys.argv[2:]:
            print("%s: %s" % (p, identity(p)))
        return
    key_dir, prefix = sys.argv[1], sys.argv[2]
    lines = {"random": [], "heuristic": []}
    odd = 0
    for d in sorted(os.listdir(key_dir)):
        dd = os.path.join(key_dir, d)
        if not os.path.isdir(dd):
            continue
        for f in sorted(os.listdir(dd)):
            if not f.endswith(".rec"):
                continue
            parts = identity(os.path.join(dd, f)).split("|")
            # (since m37 r19 a last field "teams DIGEST")
            if parts[-1].startswith("teams "):
                parts = parts[:-1]
            tag, seed = parts[3], parts[4]
            if len(parts) >= 8:
                home, away, opts = parts[5], parts[6], "|".join(parts[7:])
            else:
                home, away, opts = parts[1], parts[2], ""
            line = "%s %s %s-%s" % (home, away, seed, seed)
            if opts:
                line += " opts=" + opts
            if tag == "random":
                lines["random"].append(line)
            elif tag == "heuristic3f800000":
                lines["heuristic"].append(line)
            else:
                odd += 1
                print("ODD agent tag %s in %s/%s" % (tag, d, f))
    for agent, ls in lines.items():
        with open("%s_%s.txt" % (prefix, agent), "w", encoding="utf-8") as out:
            for l in ls:
                out.write(l + "\n")
        print("%s: %d games" % (agent, len(ls)))
    print("odd: %d" % odd)


if __name__ == "__main__":
    main()
