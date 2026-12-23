"""Tally a cert's suite verdicts: judged / green / red per suite, reds listed.

A gate line is green when it matches
    PARITY: n/n games match ... REPORTS: n/n games identical, 0 differ, 0 skipped.
(the "required coverage items are MISSING" note on some mirror gates is not a parity red).

Usage:
  python -I scripts/cert_tally.py cert9 [--revision head|base]
    -> mirror ../runs/mirror_<name>, cross ../runs/cross_<name>, star ../runs/starjobs_<name>
       (scratch/sweep_w*.log, expected 330 / 4012 / 4012; the directory is scripts/run_paths.py
       RUNS) and skill D:/ffb_sksweep/<name>/results.txt (expected 116,
       lines 'parity=n/n reports=n/n rc=0').
"""
import glob
import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from run_paths import RUNS as ROOT  # noqa: E402  (the directory holding <suite>_<name>/)
GREEN = re.compile(r"PARITY: (\d+)/\1 games match.*REPORTS: \1/\1 games identical, 0 differ, 0 skipped\.")
SKILL_GREEN = re.compile(r"parity=(\d+)/\1 reports=(\d+)/\2 rc=0")
VIEW_GREEN = re.compile(r"^OK .*CLIENT VIEW: (\d+) steps, \1 identical")
# U5.1: a bc game is green only with the cross-replay comparison (states, reports, events) SAME;
# a line from before U5.1 carries no compare="..." and cannot pass on absent data (U0.1).
BC_GREEN = re.compile(r'^bc GREEN .* compare="SAME states=\d+ reports=\d+ events=\d+"')


UNHANDLED = re.compile(r"unhandled=(\d+)")
SEEDS = re.compile(r"seeds=(\d+)-(\d+)")
GAMES = re.compile(r"(?:PARITY: |parity=)(\d+)/(\d+)")
FULL = {k: re.compile(k + r": (\d+)/(\d+) games \w+, (\d+) differ, (\d+) skipped\.") for k in ("REPORTS", "EVENTS", "STACK")}


def strict(line, per_cell, legacy_ok):
    """U0.1: a gate line cannot pass on absent data. The games judged equal the seeds the line
    names (and the suite's fixed size per cell, when it has one); REPORTS, EVENTS and STACK each
    n/n with 0 differ and 0 skipped. A line from before U0.1 carries no EVENTS / STACK: it passes
    only when `legacy_ok` (the suite's raw per-cell outputs were checked complete and clean)."""
    g, s = GAMES.search(line), SEEDS.search(line)
    if not g or not s or g.group(1) != g.group(2):
        return False
    n = int(g.group(2))
    sizes = per_cell if isinstance(per_cell, tuple) else (per_cell,)
    if n == 0 or n != int(s.group(2)) - int(s.group(1)) + 1 or (per_cell and n not in sizes):
        return False
    for k, rx in FULL.items():
        m = rx.search(line)
        if not m:
            if legacy_ok:  # raw_clean checked all three lines in the per-cell outputs
                continue
            return False
        if not (int(m.group(1)) == int(m.group(2)) == n and m.group(3) == "0" and m.group(4) == "0"):
            return False
    return True


def raw_clean(files, expect):
    """U0.1 for a run whose verdict lines predate the EVENTS / STACK columns: every per-cell raw
    output exists (one per scheduled cell) and holds all three lines at n/n, 0 differ, 0 skipped."""
    if len(files) != expect:
        print("       raw outputs %d of %d scheduled cells" % (len(files), expect))
        return False
    bad = 0
    for f in files:
        t = open(f, encoding="utf-8", errors="replace").read()
        for rx in FULL.values():
            m = rx.findall(t)
            if not m or m[-1][0] != m[-1][1] or m[-1][2] != "0" or m[-1][3] != "0" or m[-1][1] == "0":
                bad += 1
                if bad <= 5:
                    print("       raw RED", f)
                break
    return bad == 0


def tally(label, files, marker, green_re, expect, per_cell=None, raw=None):
    judged = green = unhandled = 0
    reds = []
    legacy = None  # computed on the first line without EVENTS / STACK
    for f in files:
        for line in open(f, encoding="utf-8", errors="replace"):
            if marker not in line:
                continue
            judged += 1
            if green_re is not None:
                ok = bool(green_re.search(line))
            else:
                if legacy is None and "EVENTS: " not in line:
                    legacy = raw is not None and raw_clean(*raw)
                ok = strict(line, per_cell, bool(legacy))
            if ok:
                green += 1
            else:
                reds.append("%s: %s" % (f, line.strip()[:300]))
            # FINISH_BACKLOG R1.2: dialogs ParityRunner left to the unseeded RandomStrategy
            # (the workers append `unhandled=N`); any one fails the suite.
            m = UNHANDLED.search(line)
            if m:
                unhandled += int(m.group(1))
    status = "GREEN" if judged == expect and green == expect and unhandled == 0 else "open"
    print("%-6s judged %5d/%d  green %5d  red %d  unhandled-dialogs %d  %s"
          % (label, judged, expect, green, len(reds), unhandled, status))
    for r in reds[:30]:
        print("   RED", r)
    return status == "GREEN"


def main():
    name = sys.argv[1]
    ok = True
    # U0.1: the game suites are judged strictly (fixed 2 seeds per cell, all three verdict lines);
    # a run from before U0.1 is checked through its per-cell raw outputs instead.
    suites = [("mirror", "mirror_" + name, 330), ("cross", "cross_" + name, 4012),
              ("star", "starjobs_" + name, 4012)]
    # UPSTREAM_BACKLOG U5.2: the `bias` suite (mirror schedule, --coverage-bias 1) is part of a
    # certification from cert25 on; earlier certs predate it.
    m = re.match(r"cert(\d+)$", name)
    if not m or int(m.group(1)) >= 25 or os.path.isdir(os.path.join(ROOT, "bias_" + name)):
        suites.append(("bias", "bias_" + name, 330))
    for label, d, expect in suites:
        # a verdict line a worker could not append to its log goes to a .lost file: sweep_worker.ps1
        # writes <log>.lost (sweep_w1.log.lost), star_worker.ps1 / cross_worker.ps1 sweep_<tag>.lost
        # (sweep_w1.lost); sweep_w*.lost matches both
        files = sorted(glob.glob(os.path.join(ROOT, d, "scratch", "sweep_w*.log")) +
                       glob.glob(os.path.join(ROOT, d, "scratch", "sweep_w*.lost")))
        raw = [f for f in glob.glob(os.path.join(ROOT, d, "scratch", "*.log")) if "sweep_w" not in os.path.basename(f)]
        # User, 2026-12-15 (suite review step 3): cross plays 1 seed per cell (cross_worker.ps1
        # "fresh:1"); a cross run started before the change played 2, and both are judged.
        per_cell = (1, 2) if label == "cross" else 2
        ok &= tally(label, files, "PARITY:", None, expect, per_cell=per_cell, raw=(raw, expect))
    skill = os.path.join("D:/ffb_sksweep", name, "results.txt")
    # TEST_STRATEGY: 116 squads (110 _sk + 6 _st), 10 seeds each; the 5 seed-hunt extras run only on fixed seeds.
    # U4.3 added two squads (bb2016 ogre_ktm_sk, bb2020 dark_elf_stabmb_sk): 118 from cert25 on.
    n_skill = 118 if (not m or int(m.group(1)) >= 25) else 116
    ok &= tally("skill", [skill] if os.path.exists(skill) else [], "parity=", None, n_skill, per_cell=10,
                raw=(glob.glob(os.path.join("D:/ffb_sksweep", name, "raw_*.txt")), n_skill))
    # R3.8: the options suite (scripts/options_gate.py, one `<cell> <squad>: <gate verdict>` line
    # per cell). The expected count is the gate's own cell list, so adding a cell moves it.
    options = os.path.join("D:/ffb_options", name, "summary.txt")
    cells = subprocess.run([sys.executable, "-I", os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                                                "options_gate.py"), "--list"],
                           capture_output=True, text=True).stdout
    m = re.search(r"^CELLS (\d+)$", cells, re.M)
    ok &= tally("option", [options] if os.path.exists(options) else [], "PARITY:", None,
                int(m.group(1)) if m else 0)
    # U2.4: the replay suite (scripts/replay_suite.py run on the frozen pair) is part of a
    # certification from cert25 on; one judged line, its VERDICT.
    c = re.match(r"cert(\d+)$", name)
    verdict = os.path.join("D:/ffb_replay_suite", name, "verdict.txt")
    if not c or int(c.group(1)) >= 25 or os.path.exists(verdict):
        ok &= tally("replay", [verdict] if os.path.exists(verdict) else [], "VERDICT", re.compile(r"VERDICT GREEN"), 1)
        if os.path.exists(verdict):
            print("       " + open(verdict, encoding="utf-8").readline().strip())
    # §Q1.4: the client view is part of the certification. scripts/view_suite.py writes one
    # `OK`/`BAD` line per job to <root>/summary.txt; roots D:/ffb_view_<name>_<suite>
    # (mirror = one root per heur scale: _mirror0, _mirror1.0, _mirror1e6, 110 jobs each).
    for label, suffixes, expect in (("view-m", ("mirror0", "mirror1.0", "mirror1e6"), 330),
                                    ("view-c", ("cross",), 4012), ("view-s", ("star",), 4012)):
        files = [os.path.join("D:/", "ffb_view_%s_%s" % (name, s), "summary.txt") for s in suffixes]
        ok &= tally(label, [f for f in files if os.path.exists(f)], " ", VIEW_GREEN, expect)
        # §Q1.5: suite-level coverage (view_suite.py writes coverage.txt when a root is DONE).
        for s in suffixes:
            cov = os.path.join("D:/", "ffb_view_%s_%s" % (name, s), "coverage.txt")
            text = open(cov, errors="replace").read() if os.path.exists(cov) else ""
            cov_ok = "all required items present" in text
            print("%-6s coverage %-10s %s" % (label, s, "OK" if cov_ok else ("MISSING items" if text else "not run")))
            ok &= cov_ok
    # R9.1 / U5.1: the BC set (scripts/bc_set.py --name <name>, one `bc GREEN|RED ... seed=N` line
    # per game), 1,000 games, part of ALL GREEN.
    bc = os.path.join("D:/ffb_bcset", name, "verdicts.txt")
    ok &= tally("bc", [bc] if os.path.exists(bc) else [], " seed=", BC_GREEN, 1000)
    # User, 2026-12-21: every game its own seed, the same on every run. A verdict whose seeds are
    # not the cell's range in the seed map (scripts/seed_map.py; block by FFB_SERVER_REVISION, or
    # --revision head|base after the cert name) fails the tally: a wrong block is never silent.
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import seed_map
    rev = sys.argv[sys.argv.index("--revision") + 1] if "--revision" in sys.argv else seed_map.revision()
    ok &= seed_map.check(name, rev, ROOT) == 0
    print("ALL SUITES GREEN (incl. client view)" if ok else "NOT ALL GREEN")


if __name__ == "__main__":
    main()
