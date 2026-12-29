"""Compares the recordings of two key directories of the differential cache, game by game.

Usage: python -I compare_recs.py OLD_KEY_DIR NEW_KEY_DIR [--max N] [--skip-dirs SUBSTR]

A recording (cache.rs `encode`, zstd) starts with MAGIC (8 bytes), the identity and the
conversion key (each a varint length and bytes), then the engine's side and the converted
positions. The identity holds the cache key (and since m37 r19 the team files' digest), so it
differs between keys; this compares the rest. Per game: equal (the bytes after the identity are
the same, conversion key included), conv (another conversion key: compared anyway, and the
first differing offset is told), differ, or missing (no recording in NEW_KEY_DIR). Matched by
the path below the key directory. conv_only counts games whose bytes after the conversion key
are all equal; for the others the section of the first difference is named (pregame, strings,
tables: the players' tables of the conversion, or later). Matched by (HOME-AWAY[~TAG]/AGENT-SEED.rec); games sorted by path, the
first N taken.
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


def split(raw):
    at = 8
    n, at = var(raw, at)
    ident = raw[at:at + n]
    at += n
    n, at = var(raw, at)
    conv = raw[at:at + n]
    at += n
    return raw[:8], ident, conv, raw[at:]


def sections(rest):
    """The end offsets (in the bytes after the conversion key) of the pregame interval, the
    strings, the players' tables (conversion), the slot maps and the stacks; the states follow."""
    at = 0
    out = []
    if rest[at] == 1:
        at += 1
        _, at = var(rest, at)
        for _ in range(2):
            n, at = var(rest, at)
            for _ in range(2 * n):
                _, at = var(rest, at)
        n, at = var(rest, at)
        for _ in range(2 * n):
            _, at = var(rest, at)
    else:
        at += 1
    out.append(("pregame", at))
    for name in ("strings", "tables"):
        n, at = var(rest, at)
        for _ in range(n):
            k, at = var(rest, at)
            at += k
        out.append((name, at))
    return out


def strings(rest):
    at = sections(rest)[0][1]
    n, at = var(rest, at)
    out = []
    for _ in range(n):
        k, at = var(rest, at)
        out.append(rest[at:at + k])
        at += k
    return out


def where(rest, offset):
    for name, end in sections(rest):
        if offset < end:
            return name
    return "maps/stacks/states"


def load(path):
    with open(path, "rb") as f:
        return zstandard.ZstdDecompressor().decompressobj().decompress(f.read())


def main():
    old, new = sys.argv[1], sys.argv[2]
    limit = int(sys.argv[sys.argv.index("--max") + 1]) if "--max" in sys.argv else 10 ** 9
    skip = sys.argv[sys.argv.index("--skip-dirs") + 1] if "--skip-dirs" in sys.argv else None
    paths = []
    for d in sorted(os.listdir(old)):
        if skip and skip in d:
            continue
        if "--only" in sys.argv and sys.argv[sys.argv.index("--only") + 1] not in d:
            continue
        dd = os.path.join(old, d)
        if os.path.isdir(dd):
            for f in sorted(os.listdir(dd)):
                if f.endswith(".rec"):
                    paths.append(os.path.join(d, f))
    paths = paths[:limit]
    counts = {"equal": 0, "conv": 0, "differ": 0, "missing": 0}
    for p in paths:
        q = os.path.join(new, p)
        if not os.path.exists(q):
            counts["missing"] += 1
            continue
        m0, i0, c0, r0 = split(load(os.path.join(old, p)))
        m1, i1, c1, r1 = split(load(q))
        if m0 == m1 and c0 == c1 and r0 == r1:
            counts["equal"] += 1
            continue
        kind = "conv" if c0 != c1 else "differ"
        counts[kind] += 1
        first = next((k for k in range(min(len(r0), len(r1))) if r0[k] != r1[k]), min(len(r0), len(r1)))
        if first == len(r0) == len(r1):
            counts["conv_only"] = counts.get("conv_only", 0) + 1
            continue
        sec = where(r0, first)
        counts["first_in_" + sec] = counts.get("first_in_" + sec, 0) + 1
        print("%s %s: magic %s/%s, rest %d/%d bytes, first difference at %d (%s)" % (kind.upper(), p, m0, m1, len(r0), len(r1), first, sec))
        if sec == "strings" and "--show-strings" in sys.argv:
            s0, s1 = strings(r0), strings(r1)
            k = next((i for i in range(min(len(s0), len(s1))) if s0[i] != s1[i]), None)
            print("   strings %d/%d, first differing string %s" % (len(s0), len(s1), k))
            if k is not None:
                a, b = s0[k], s1[k]
                c = next((i for i in range(min(len(a), len(b))) if a[i] != b[i]), min(len(a), len(b)))
                print("   old: ...%s" % a[max(0, c - 150):c + 150].decode("utf-8", "replace"))
                print("   new: ...%s" % b[max(0, c - 150):c + 150].decode("utf-8", "replace"))
    print("COMPARE games=%d %s" % (len(paths), " ".join("%s=%d" % kv for kv in counts.items())))


if __name__ == "__main__":
    main()
