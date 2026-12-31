"""The suite seed map: every game of every parity suite has its OWN seed, the same on every run.

User, 2026-12-21: "Make sure that all the thousand matches across all parity suites all use a
unique seed. I.e. not 1,2,3... for star players, 1,2,3.. for cross, etc. It should be 1,2,3...
and then 1001, 1002, ..." and "And still make sure that when we run all the tests again, each
match use the same seed again".

Each (suite, revision) owns a fixed block of 10,000 seeds (BLOCKS below). The suite's cells, in
the schedule order the chain uses, are numbered i = 1..N; cell i with k seeds per cell plays
    start + (i-1)*k .. start + i*k - 1.
A cell is found by its identity (the job line's words, see `cells`), never by a worker's line
number, so a re-sharded schedule or a subset (starrest, fix-round reds, --only) still plays each
cell's own seeds. Blocks start on round numbers so a suite gaining a cell never moves another
suite's seeds (which would void the Java-output cache, scripts/java_cache.py). A suite's own cells
shift only when its own schedule changes.

Revision: head = FFB_SERVER_REVISION set and non-empty, base = unset. A (suite, revision) with no
block is an error, never a silent fallback.

    python -I scripts/seed_map.py seeds <suite> <cell words...>   -> "a-b" (exit 2 if unmapped)
    python -I scripts/seed_map.py table                            -> the block table
    python -I scripts/seed_map.py --check <cert> [--revision head|base] [--outer DIR]
        every verdict line of the cert's suites whose seeds= differ from the map is listed;
        exit 1 if any (cert_tally.py runs it too). DIR holds <suite>_<cert>/scratch (default
        scripts/run_paths.py RUNS = <checkout root>/runs).
"""
import glob
import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)                         # ffb-rust/ (committed data)
# The job files are not under version control; they live in the main checkout (cert_chain.ps1).
JOBS_OUTER = os.environ.get("FFB_JOBS_OUTER", "C:/Users/Admin/niels/ffb-rust")
VIEW_JOBS = os.environ.get("FFB_VIEW_JOBS", "D:/ffb_view_jobs/cert11")
BLOCK = 10000
BC_GAMES = 1000

# suite -> (seeds per cell, {revision: block start})
BLOCKS = {
    "star":            (2,  {"head": 1}),
    "cross":           (1,  {"head": 10001}),
    "mirror":          (2,  {"head": 20001, "base": 90001}),
    "skill":           (10, {"head": 30001, "base": 110001}),
    "options":         (10, {"head": 40001}),
    "view_mirror_1.0": (2,  {"head": 50001}),
    "view_mirror_0":   (2,  {"head": 60001}),
    "view_mirror_1e6": (2,  {"head": 70001}),
    # bc_set.py BC_SEED_BASE = 80000; the BC set plays BB2025 at the BASE revision (bc_set never
    # sets FFB_SERVER_REVISION), so its block is the base one (a head block made cert_tally crash).
    "bc":              (1,  {"base": 80001}),
    "bias":            (2,  {"head": 120001, "base": 100001}),
    # The cross and star client-view suites (view_suite.py, 4,012 jobs each, one game per job as
    # they always ran with fresh:1); they run at the head revision like the mirror views.
    "view_cross":      (1,  {"head": 130001}),
    "view_star":       (1,  {"head": 140001}),
}

# The soak (scripts/soak.py; user, 2026-12-22): a never-ending background run beside the suites, NOT
# a suite: it has no cells of its own and no verdict file a cert reads, so it is deliberately not
# in BLOCKS (full_map, check and the off-map count never see it). Game n plays SOAK[rev] + n. Its
# blocks lie above the suites' blocks AND above the fresh counter (scripts/seed_alloc.py, from
# 1,000,001 up; it refuses to hand out a seed from SOAK_FIRST on), and below 2^31.
SOAK = {"head": 1_000_000_001, "base": 1_500_000_001}
SOAK_SPAN = 500_000_000
SOAK_FIRST = min(SOAK.values())


def soak_seed(n, rev):
    """The seed of soak game n (0, 1, 2, ...) at the revision; the same every time."""
    if not 0 <= n < SOAK_SPAN:
        raise KeyError(f"seed_map: soak game {n} is outside the soak block ({SOAK_SPAN} games)")
    return SOAK[rev] + n


def _job_lines(paths):
    out = []
    for p in paths:
        for line in open(p, encoding="utf-8"):
            if line.strip():
                out.append(" ".join(line.split()))
    return out


def _skill_cells():
    # sksweep.py's order: editions, then SKSWEEP_DIRS (teams_skills,teams_stats), then sorted files.
    return [f"{ed} {os.path.basename(f)[5:-5]}" for ed in ("bb2016", "bb2020", "bb2025")
            for d in ("teams_skills", "teams_stats")
            for f in sorted(glob.glob(os.path.join(REPO, "data", d, ed, "team_*.json")))]


def _options_cells():
    sys.path.insert(0, HERE)
    import options_gate
    return [c[0] for c in options_gate.plan() if c[8] is not None]


_CACHE = {}


def cells(suite):
    """The suite's cells in schedule order, each as its identity string."""
    if suite in _CACHE:
        return _CACHE[suite]
    if suite in ("mirror", "bias"):
        c = _job_lines([f"{JOBS_OUTER}/ffb-rust/sweepjobs/w{i}.txt" for i in range(1, 7)])
    elif suite == "cross":
        c = _job_lines([f"{JOBS_OUTER}/crossjobs_cert2/w{i}.txt" for i in range(1, 7)])
    elif suite == "star":
        c = _job_lines([f"{JOBS_OUTER}/starjobs_full/w{i}.txt" for i in range(1, 4)])
    elif suite == "skill":
        c = _skill_cells()
    elif suite == "options":
        c = _options_cells()
    elif suite.startswith("view_mirror_"):
        c = _job_lines([f"{VIEW_JOBS}/mirror{suite[len('view_mirror_'):]}.txt"])
    elif suite in ("view_cross", "view_star"):
        c = _job_lines([f"{VIEW_JOBS}/{suite[len('view_'):]}.txt"])
    elif suite == "bc":
        c = [str(i) for i in range(1, BC_GAMES + 1)]
    else:
        raise KeyError(f"seed_map: unknown suite {suite!r}")
    if len(set(c)) != len(c):
        raise ValueError(f"seed_map: {suite} schedule names a cell twice")
    _CACHE[suite] = c
    return c


def revision(env=None):
    return "head" if (env if env is not None else os.environ).get("FFB_SERVER_REVISION", "") else "base"


def start(suite, rev):
    k, starts = BLOCKS[suite]
    if rev not in starts:
        raise KeyError(f"seed_map: suite {suite} has no {rev} block (FFB_SERVER_REVISION "
                       f"{'set' if rev == 'head' else 'unset'}); add one to BLOCKS")
    return starts[rev]


def seeds_for(suite, cell, rev=None):
    """(first, last) seed of the cell; KeyError if the suite, revision or cell is unmapped."""
    rev = rev or revision()
    cell = " ".join(str(cell).split())
    k = BLOCKS[suite][0]
    try:
        i = cells(suite).index(cell)
    except ValueError:
        raise KeyError(f"seed_map: {suite} has no cell {cell!r}") from None
    a = start(suite, rev) + i * k
    return a, a + k - 1


def seeds_str(suite, cell, rev=None):
    a, b = seeds_for(suite, cell, rev)
    return f"{a}-{b}"


def full_map():
    """[(suite, revision, cell, first, last)] for every mapped game set."""
    out = []
    for suite, (k, starts) in BLOCKS.items():
        for rev in starts:
            s = starts[rev]
            for i, c in enumerate(cells(suite)):
                out.append((suite, rev, c, s + i * k, s + i * k + k - 1))
    return out


def validate():
    """Blocks are disjoint and each suite fits its block; raises AssertionError otherwise."""
    spans = sorted((s, s + BLOCK - 1, suite, rev) for suite, (_, st) in BLOCKS.items() for rev, s in st.items())
    for (a0, a1, sa, ra), (b0, b1, sb, rb) in zip(spans, spans[1:]):
        assert a1 < b0, f"blocks overlap: {sa}/{ra} {a0}-{a1} and {sb}/{rb} {b0}-{b1}"
    for suite, (k, st) in BLOCKS.items():
        used = len(cells(suite)) * k
        assert used <= BLOCK, f"{suite} needs {used} seeds, its block holds {BLOCK}"
    # the soak blocks: above every suite block and the fresh counter's range, disjoint, below 2^31
    soak = sorted(SOAK.values())
    assert spans[-1][1] < 1_000_001 <= SOAK_FIRST, "a suite block reaches the fresh or the soak seeds"
    assert all(a + SOAK_SPAN <= b for a, b in zip(soak, soak[1:])) and soak[-1] + SOAK_SPAN - 1 < 2 ** 31
    return spans


# --- verdict lines -> (suite, cell, seeds) ------------------------------------------------------
STAR_LINE = re.compile(r"^(\S+?)_vs_(\S+) (bb20\d\d) @(\S+) \[(\S+)\|(\S+)\]")
CROSS_LINE = re.compile(r"^(\S+?)_vs_(\S+) (bb20\d\d) @(\S+)\s")
MIRROR_LINE = re.compile(r"^(\S+) (bb20\d\d) @(\S+)\s")
SKILL_LINE = re.compile(r"^(bb20\d\d) (\S+) parity=")
OPTION_LINE = re.compile(r"^(.+) (bb20\d\d) (\S+): ")
VIEW_LINE = re.compile(r"^(?:OK |BAD) (\S+) \|")
SEEDS = re.compile(r"seeds=(\d+)-(\d+)")
BC_SEED = re.compile(r" seed=(\d+)$")


def _view_name(cell):
    f = cell.split()
    if len(f) == 3:
        return f"{f[0]}_{f[1]}_vs_{f[2]}"
    strip = lambda s: s[len("star."):] if s.startswith("star.") else s
    return f"{f[0]}_{f[1]}_vs_{f[3]}__{strip(f[2])}__{strip(f[4])}"


def verdict_files(cert, outer):
    """(suite, [files]) of the cert, as cert_tally.py finds them."""
    out = []
    for suite, d in (("mirror", "mirror_"), ("bias", "bias_"), ("cross", "cross_"), ("star", "starjobs_")):
        sc = os.path.join(outer, d + cert, "scratch")
        out.append((suite, sorted(glob.glob(os.path.join(sc, "sweep_w*.log")) + glob.glob(os.path.join(sc, "sweep_w*.lost")))))
    out.append(("skill", [os.path.join("D:/ffb_sksweep", cert, "results.txt")]))
    out.append(("options", [os.path.join("D:/ffb_options", cert, "summary.txt")]))
    for s in ("1.0", "0", "1e6"):
        out.append((f"view_mirror_{s}", [os.path.join("D:/", f"ffb_view_{cert}_mirror{s}", "summary.txt")]))
    for s in ("cross", "star"):
        out.append((f"view_{s}", [os.path.join("D:/", f"ffb_view_{cert}_{s}", "summary.txt")]))
    out.append(("bc", [os.path.join("D:/ffb_bcset", cert, "verdicts.txt")]))
    return [(s, [f for f in fs if os.path.exists(f)]) for s, fs in out]


def line_cell(suite, line):
    """The cell a verdict line names (identity string), or None if the line is no cell verdict."""
    if suite == "star":
        m = STAR_LINE.match(line)
        return m and f"{m.group(3)} {m.group(1)} {m.group(5)} {m.group(2)} {m.group(6)}"
    if suite == "cross":
        m = CROSS_LINE.match(line)
        return m and f"{m.group(3)} {m.group(1)} {m.group(2)}"
    if suite in ("mirror", "bias"):
        m = MIRROR_LINE.match(line)
        return m and f"{m.group(2)} {m.group(1)} {m.group(3)}"
    if suite == "skill":
        m = SKILL_LINE.match(line)
        return m and f"{m.group(1)} {m.group(2)}"
    if suite == "options":
        if line.startswith("SKIP"):
            return None
        m = OPTION_LINE.match(line)
        return m and f"{m.group(1)} {m.group(2)}"
    if suite.startswith("view_"):
        m = VIEW_LINE.match(line)
        if not m:
            return None
        key = ("names", suite)
        if key not in _CACHE:
            _CACHE[key] = {_view_name(c): c for c in cells(suite)}
        return _CACHE[key].get(m.group(1), "?" + m.group(1))
    return None


def check(cert, rev, outer, quiet=False):
    """Every verdict line of the cert against the map. Returns the number of problems."""
    problems = 0
    for suite, files in verdict_files(cert, outer):
        ok = bad = 0
        shown = []
        if suite == "bc":
            if rev not in BLOCKS["bc"][1]:
                # the BC set plays at the base revision only; a head cert has no BC block
                if files:
                    problems += 1
                    print(f"SEEDS bc  a BC verdict file under a {rev} cert, but BC has no {rev} block")
                continue
            a, b = seeds_for("bc", "1", rev)[0], seeds_for("bc", str(BC_GAMES), rev)[1]
            seen = set()
            for f in files:
                for line in open(f, encoding="utf-8", errors="replace"):
                    m = BC_SEED.search(line.rstrip())
                    if not line.startswith("bc "):
                        continue
                    s = int(m.group(1)) if m else None
                    if s is None or not a <= s <= b or s in seen:
                        bad += 1
                        shown.append(f"seed {s} outside {a}-{b} or repeated: {line.strip()[:160]}")
                    else:
                        ok += 1
                    seen.add(s)
        else:
            for f in files:
                for line in open(f, encoding="utf-8", errors="replace"):
                    cell = line_cell(suite, line)
                    if not cell:
                        continue
                    got = SEEDS.search(line)
                    try:
                        want = seeds_str(suite, cell, rev)
                    except KeyError as e:
                        bad += 1
                        shown.append(f"{e}: {line.strip()[:160]}")
                        continue
                    have = f"{got.group(1)}-{got.group(2)}" if got else "none"
                    if have == want:
                        ok += 1
                    else:
                        bad += 1
                        shown.append(f"{cell}: seeds={have}, map {want}")
        problems += bad
        if files and not quiet:
            print(f"SEEDS {suite:<16} on map {ok:5d}  off map {bad}")
            for s in shown[:10]:
                print("   OFF", s)
    if not quiet:
        print(f"SEED MAP {'OK' if problems == 0 else 'VIOLATED'} ({cert}, revision {rev}, {problems} off-map lines)")
    return problems


def main(argv):
    if argv[:1] == ["seeds"] and len(argv) >= 3:
        try:
            print(seeds_str(argv[1], " ".join(argv[2:])))
        except (KeyError, OSError, ValueError) as e:
            print(e, file=sys.stderr)
            return 2
        return 0
    if argv[:1] == ["table"]:
        validate()
        for suite, (k, st) in BLOCKS.items():
            n = len(cells(suite))
            for rev, s in st.items():
                print(f"{suite:<16} {rev:<5} {n:5d} cells x{k:<3} = {n * k:5d} games  seeds {s}-{s + n * k - 1}"
                      f"  (block {s}-{s + BLOCK - 1})")
        for rev, s in SOAK.items():
            print(f"{'soak (no suite)':<16} {rev:<5} game n plays seed {s} + n  (block {s}-{s + SOAK_SPAN - 1})")
        return 0
    if argv[:1] == ["--check"] and len(argv) >= 2:
        rev = revision()
        sys.path.insert(0, HERE)
        from run_paths import RUNS as outer   # <checkout root>/runs, where the suite logs live
        rest = argv[2:]
        for i, a in enumerate(rest):
            if a == "--revision":
                rev = rest[i + 1]
            if a == "--outer":
                outer = rest[i + 1]
        return 1 if check(argv[1], rev, outer) else 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
