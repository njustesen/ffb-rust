"""U1.1: find the upstream christerk/ffb commit that ffb-java/ffb derives from.

Compares git blob hashes (path -> blob) of `ffb-java/ffb` at our import commit with the tree of
every upstream commit in a date window; the commit with the fewest differing files in the engine
modules (ffb-common, ffb-server) is the base. Read-only on both repositories.

Usage: python -I scripts/upstream_base.py --ours <repo> --import-commit 60ad6f0fd
           --upstream D:/ffb_upstream [--since 2026-01-01] [--until 2026-06-01] [--top 10]
       add --list <commit> to print the differing engine files against one upstream commit.
"""
import argparse
import subprocess

MODULES = ("ffb-common/", "ffb-server/")


def tree(repo, commit, prefix=""):
    out = subprocess.run(["git", "-C", repo, "ls-tree", "-r", commit] + ([prefix] if prefix else []),
                         capture_output=True, text=True, encoding="utf-8", errors="replace").stdout
    files = {}
    for line in out.splitlines():
        meta, path = line.split("\t", 1)
        if prefix:
            path = path[len(prefix):]
        if path.startswith(MODULES) and "/src/main/" in path:
            files[path] = meta.split()[2]
    return files


def diff(ours, theirs):
    return sorted(p for p in set(ours) | set(theirs) if ours.get(p) != theirs.get(p))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ours", required=True)
    ap.add_argument("--import-commit", required=True)
    ap.add_argument("--upstream", required=True)
    ap.add_argument("--since", default="2026-01-01")
    ap.add_argument("--until", default="2026-06-01")
    ap.add_argument("--top", type=int, default=10)
    ap.add_argument("--list")
    a = ap.parse_args()
    ours = tree(a.ours, a.import_commit, "ffb-java/ffb/")
    if a.list:
        for p in diff(ours, tree(a.upstream, a.list)):
            side = "ours only" if p not in tree(a.upstream, a.list) else ("upstream only" if p not in ours else "differs")
            print(side, p)
        return
    commits = subprocess.run(["git", "-C", a.upstream, "log", "--all", "--format=%H %ad %s", "--date=short",
                              "--since", a.since, "--until", a.until],
                             capture_output=True, text=True, encoding="utf-8", errors="replace").stdout.splitlines()
    scored = []
    for c in commits:
        h = c.split()[0]
        scored.append((len(diff(ours, tree(a.upstream, h))), c))
    scored.sort()
    print("engine files (src/main of ffb-common, ffb-server) in ours: %d; commits scanned: %d" % (len(ours), len(scored)))
    for n, c in scored[:a.top]:
        print("%4d  %s" % (n, c[:120]))


if __name__ == "__main__":
    main()
