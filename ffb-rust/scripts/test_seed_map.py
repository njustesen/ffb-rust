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
    assert seed_map.seeds_for("bc", "1", "head") == (base + 1, base + 1)
    assert seed_map.seeds_for("bc", "1000", "head") == (base + 1000, base + 1000)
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
    print("ok  verdict lines map back to their cells")


if __name__ == "__main__":
    for t in (test_every_seed_once, test_stable, test_blocks, test_lookup_and_errors, test_line_cell):
        t()
    print("all seed_map tests passed")
