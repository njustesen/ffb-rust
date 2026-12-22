"""Tests for scripts/seed_map.py (user, 2026-12-21: "all the thousand matches across all parity
suites all use a unique seed" and "when we run all the tests again, each match use the same seed
again"). Built from the real job files.

    python -I scripts/test_seed_map.py
"""
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import seed_map  # noqa: E402


def build():
    seed_map._CACHE.clear()
    return seed_map.full_map()


def test_every_seed_once():
    owner = {}
    games = 0
    for suite, rev, cell, a, b in build():
        assert a <= b
        for s in range(a, b + 1):
            assert s not in owner, f"seed {s} shared by {owner[s]} and {(suite, rev, cell)}"
            owner[s] = (suite, rev, cell)
            games += 1
    print(f"ok  every seed once: {games} games, {len(owner)} distinct seeds")


def test_stable():
    assert build() == build(), "the map differs between two builds"
    print("ok  identical when built twice")


def test_blocks():
    spans = seed_map.validate()
    for suite, rev, cell, a, b in build():
        s = seed_map.start(suite, rev)
        assert s <= a and b < s + seed_map.BLOCK, f"{suite}/{rev} {cell} {a}-{b} outside its block"
    # bc_set.py --fixed plays game i on BC_SEED_BASE + i: the map's BC block must agree.
    base = int(re.search(r"^BC_SEED_BASE = (\d+)", open(os.path.join(HERE, "bc_set.py"), encoding="utf-8").read(), re.M).group(1))
    assert seed_map.seeds_for("bc", "1", "base") == (base + 1, base + 1)
    assert seed_map.seeds_for("bc", "1000", "base") == (base + 1000, base + 1000)
    print(f"ok  {len(spans)} blocks disjoint, every suite inside its block, BC = bc_set.py BC_SEED_BASE {base}")


def test_lookup_and_errors():
    first = seed_map.cells("star")[0]
    assert seed_map.seeds_str("star", "  ".join(first.split()), "head") == "1-2"
    assert seed_map.seeds_str("cross", seed_map.cells("cross")[0], "head") == "10001-10001"
    assert seed_map.seeds_str("mirror", seed_map.cells("mirror")[1], "base") == "90003-90004"
    for bad in (("star", first, "base"), ("star", "bb2025 nobody x nobody y", "head"), ("nosuite", "x", "head")):
        try:
            seed_map.seeds_str(*bad)
        except KeyError:
            continue
        raise AssertionError(f"no error for {bad}")
    # the CLI the workers call: the revision comes from FFB_SERVER_REVISION
    env = dict(os.environ, FFB_SERVER_REVISION="u14head")
    out = subprocess.run([sys.executable, "-I", os.path.join(HERE, "seed_map.py"), "seeds", "star"] + first.split(),
                         capture_output=True, text=True, env=env)
    assert out.stdout.strip() == "1-2", out
    env.pop("FFB_SERVER_REVISION")
    out = subprocess.run([sys.executable, "-I", os.path.join(HERE, "seed_map.py"), "seeds", "star", first],
                         capture_output=True, text=True, env=env)
    assert out.returncode == 2 and "no base block" in out.stderr, out
    print("ok  lookup by cell, unmapped suite / cell / revision is an error")


def test_line_cell():
    st = seed_map.cells("star")[0].split()
    line = f"{st[1]}_vs_{st[3]} {st[0]} @1.0 [{st[2]}|{st[4]}] #w1/1   2.0m  PARITY: 2/2 games match  seeds=1-2"
    assert seed_map.line_cell("star", line) == seed_map.cells("star")[0]
    mi = seed_map.cells("mirror")[0].split()
    assert seed_map.line_cell("mirror", f"{mi[1]} {mi[0]} @{mi[2]}    1.0m  PARITY: 2/2") == seed_map.cells("mirror")[0]
    cr = seed_map.cells("cross")[0].split()
    assert seed_map.line_cell("cross", f"{cr[1]}_vs_{cr[2]} {cr[0]} @1.0   1m  PARITY: 1/1") == seed_map.cells("cross")[0]
    sk = seed_map.cells("skill")[0]
    assert seed_map.line_cell("skill", f"{sk} parity=10/10 reports=10/10 rc=0 seeds=30001-30010") == sk
    op = seed_map.cells("options")[0]
    tag, ed = op.rsplit(" ", 1)
    assert seed_map.line_cell("options", f"{tag} {ed} human_sk: ok  bb2016:human_sk ...") == op
    vm = seed_map.cells("view_mirror_1.0")[0].split()
    assert seed_map.line_cell("view_mirror_1.0", f"OK  {vm[0]}_{vm[1]}_vs_{vm[2]} | PARITY: 2/2") == seed_map.cells("view_mirror_1.0")[0]
    vc = seed_map.cells("view_cross")[0].split()
    assert seed_map.line_cell("view_cross", f"BAD {vc[0]}_{vc[1]}_vs_{vc[2]} | PARITY: 0/1 | seeds=1-1") == seed_map.cells("view_cross")[0]
    print("ok  verdict lines map back to their cells")


def test_view_cross_star():
    """The cross / star client views (view_suite.py map:view_cross / map:view_star): one game per
    job line of D:/ffb_view_jobs/cert11/{cross,star}.txt, blocks 130001 / 140001; the summary
    name of every job (view_suite.job_name) is unique, so each verdict finds its own cell."""
    assert len(seed_map.cells("view_cross")) == 4012 and len(seed_map.cells("view_star")) == 4012
    assert seed_map.seeds_str("view_cross", seed_map.cells("view_cross")[0], "head") == "130001-130001"
    assert seed_map.seeds_str("view_star", seed_map.cells("view_star")[-1], "head") == "144012-144012"
    for suite in ("view_cross", "view_star"):
        names = {seed_map._view_name(c) for c in seed_map.cells(suite)}
        assert len(names) == 4012, f"{suite}: two jobs share a summary name"
    st = seed_map.cells("view_star")[0].split()
    strip = lambda s: s[len("star."):] if s.startswith("star.") else s
    line = f"OK  {st[0]}_{st[1]}_vs_{st[3]}__{strip(st[2])}__{strip(st[4])} | PARITY: 1/1 | seeds=140001-140001"
    assert seed_map.line_cell("view_star", line) == seed_map.cells("view_star")[0]
    # every other suite keeps the seeds it had before these blocks were added: 19,986 games
    old = [g for g in build() if g[0] not in ("view_cross", "view_star")]
    assert sum(b - a + 1 for *_, a, b in old) == 19986, sum(b - a + 1 for *_, a, b in old)
    assert sum(b - a + 1 for *_, a, b in build()) == 19986 + 8024
    print("ok  view_cross / view_star: 4,012 + 4,012 games, own blocks, the other 19,986 unchanged")


def test_soak_block():
    """The soak (scripts/soak.py) is no suite: not in BLOCKS, so the map and the off-map check do
    not see it; its seeds lie above every mapped seed and above the fresh counter's range."""
    import seed_alloc
    assert "soak" not in seed_map.BLOCKS
    top = max(b for *_, b in build())
    assert top < seed_alloc.FIRST <= seed_alloc.LAST == seed_map.SOAK_FIRST - 1
    assert seed_map.soak_seed(0, "head") == 1_000_000_001 and seed_map.soak_seed(7, "head") == 1_000_000_008
    assert seed_map.soak_seed(0, "base") == seed_map.soak_seed(seed_map.SOAK_SPAN - 1, "head") + 1
    for bad in (-1, seed_map.SOAK_SPAN):
        try:
            seed_map.soak_seed(bad, "head")
        except KeyError:
            continue
        raise AssertionError(f"no error for soak game {bad}")
    print("ok  soak blocks: outside BLOCKS, above the map and the fresh range, head and base disjoint")


if __name__ == "__main__":
    for t in (test_every_seed_once, test_stable, test_blocks, test_lookup_and_errors, test_line_cell,
              test_view_cross_star, test_soak_block):
        t()
    print("all seed_map tests passed")
