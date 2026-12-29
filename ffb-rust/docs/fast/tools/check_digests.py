"""Checks the team-file digest in each recording's identity (m37 r19, `|teams DIGEST`) against
the digest of the team files in this checkout, as `jobs::team_files_digest` computes it.

Usage: python -I check_digests.py ROOT KEY_DIR [KEY_DIR...]

ROOT is the ffb-rust directory whose data/ holds the team files. A side `NAME[+star][@dir]`
reads DIR/bb2025/team_NAME.json with DIR its @dir, data/teams_skills for *_sk, data/teams_stats
for *_st, else data/teams (FFB_TEAMS_DIR as fast-bench sets it). Prints each recording whose
digest differs, and per key directory the counts. A wrong digest was written while another
thread had FFB_TEAMS_DIR pointed elsewhere (the race fixed in cache_run.rs).
"""
import hashlib
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from extract_jobs import identity  # noqa: E402


def side_file(root, text):
    name, d = text, None
    if "@" in name:
        name, d = name.split("@", 1)
    name = name.split("+", 1)[0]
    if d is not None:
        base = d if os.path.isabs(d) else os.path.join(root, d)
    elif name.endswith("_sk"):
        base = os.path.join(root, "data/teams_skills")
    elif name.endswith("_st"):
        base = os.path.join(root, "data/teams_stats")
    else:
        base = os.path.join(root, "data/teams")
    return os.path.join(base, "bb2025", "team_%s.json" % name)


def digest(root, home, away, cache):
    h = hashlib.sha256()
    for t in (home, away):
        p = side_file(root, t)
        if p not in cache:
            try:
                with open(p, "rb") as f:
                    b = f.read()
                try:
                    b = b.decode("utf-8").replace("\r\n", "\n").encode("utf-8")
                except UnicodeDecodeError:
                    pass
                cache[p] = b
            except OSError:
                cache[p] = None
        b = cache[p]
        if b is None:
            h.update(b"absent")
        else:
            h.update(len(b).to_bytes(8, "little"))
            h.update(b)
    return h.hexdigest()[:16]


def main():
    root = sys.argv[1]
    cache = {}
    for key_dir in sys.argv[2:]:
        n = bad = 0
        for d in sorted(os.listdir(key_dir)):
            dd = os.path.join(key_dir, d)
            if not os.path.isdir(dd):
                continue
            for f in sorted(os.listdir(dd)):
                if not f.endswith(".rec"):
                    continue
                parts = identity(os.path.join(dd, f)).split("|")
                if not parts[-1].startswith("teams "):
                    continue
                got = parts[-1][6:]
                if len(parts) >= 9:
                    home, away = parts[5], parts[6]
                else:
                    home, away = parts[1], parts[2]
                n += 1
                want = digest(root, home, away, cache)
                if got != want:
                    bad += 1
                    print("BAD %s/%s: %s v %s seed %s agent %s digest %s want %s" % (os.path.basename(key_dir), os.path.join(d, f), home, away, parts[4], parts[3], got, want))
        print("KEYDIR %s recordings=%d wrong_digest=%d" % (key_dir, n, bad))


if __name__ == "__main__":
    main()
