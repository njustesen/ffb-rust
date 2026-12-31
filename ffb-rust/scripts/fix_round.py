"""The fix round (docs/PARITY_SUITE_REVIEW_2026-12-15.md, steps 2 and 8a): after a batch of fixes,
instead of a new certification, check the open cert's reds and the quick suites on the head.

    python -I scripts/fix_round.py --cert cert32h --exe <ffb-parity.exe> --jar <ffb-ai.jar>
        [--revision R] [--name <round>] [--workers 4]
        [--server-exe <ffb-server.exe> --tape-replay <tape_replay.exe>] [--bc-games 100]
        [--suites reds,mirror,bias,skill,bc] [--limit N]

1. reds: every cell red in the open cert -- the mirror / cross / star / bias sweep logs
   (../runs/<suite>_<cert>/scratch/sweep_w*.log), the skill results (D:/ffb_sksweep/<cert>/results.txt)
   and the options summary (D:/ffb_options/<cert>/summary.txt), judged as cert_tally.py judges
   them -- each played again on its own mapped seeds (scripts/seed_map.py, user 2026-12-21:
   every game its own seed, the same on every run; scripts/gate.py, an options cell through
   scripts/options_gate.py --only --seeds map). A red BC game (D:/ffb_bcset/<cert>/verdicts.txt)
   is played again on its own seed (bc_set.py --repro).
2. mirror and bias: the whole suites (sweep_worker.ps1 over sweepjobs/w1-6.txt, -seeds map:<suite>).
3. skill: the whole suite (sksweep.py, teams_skills + teams_stats, map:skill).
4. bc: the first --bc-games games of the BC set (bc_set.py --fixed; the certification plays 1,000).
The seed map's block follows --revision (set = head, unset = base).

Everything runs under <root>/<name> (default D:/ffb_fixround/<cert>_<date-time>), and every part
is resumable: a rerun with the same --name plays only what has no verdict yet. One verdict line at
the end, also in <root>/<name>/verdict.txt: `FIX ROUND GREEN` or `FIX ROUND RED`, with the counts.
--limit N plays only the first N cells of each suite (a smoke of the script itself).
"""
import argparse
import concurrent.futures
import datetime
import glob
import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(HERE)                       # ffb-rust/
sys.path.insert(0, HERE)
from run_paths import RUNS as OUTER  # noqa: E402  (the cert scratch dirs: <checkout root>/runs)
from cert_tally import BC_GREEN, strict  # noqa: E402
import seed_map  # noqa: E402


def own_seeds(suite, line, rev):
    """User, 2026-12-21 (every game its own seed, the same on every run): a red is played again
    on its own mapped seeds (scripts/seed_map.py), else on the seeds its verdict line names."""
    cell = seed_map.line_cell(suite, line)
    try:
        if cell:
            return seed_map.seeds_str(suite, cell, rev)
    except KeyError:
        pass
    m = seed_map.SEEDS.search(line)
    return f"{m.group(1)}-{m.group(2)}" if m else None

SUITE_DIRS = {"mirror": "mirror_{}", "cross": "cross_{}", "star": "starjobs_{}", "bias": "bias_{}"}
STAR_LINE = re.compile(r"^(\S+?)_vs_(\S+) (bb20\d\d) @(\S+) \[(\S+)\|(\S+)\]")
CROSS_LINE = re.compile(r"^(\S+?)_vs_(\S+) (bb20\d\d) @(\S+)\s")
MIRROR_LINE = re.compile(r"^(\S+) (bb20\d\d) @(\S+)\s")
SKILL_LINE = re.compile(r"^(bb20\d\d) (\S+) parity=")
OPTION_LINE = re.compile(r"^(\S+) (bb20\d\d) (\S+): ")
BC_SEED = re.compile(r" seed=(\d+)$")


def read_lines(path):
    return open(path, encoding="utf-8", errors="replace").read().splitlines() if os.path.exists(path) else []


def collect_reds(cert, outer, rev="head"):
    """(kind, label, gate spec, gate --extra, own seeds) for every red cell of the open cert, plus
    the red option cells as (tag, edition) and the red BC seeds."""
    cells, options, bc = [], [], []
    for suite, d in SUITE_DIRS.items():
        scratch = os.path.join(outer, d.format(cert), "scratch")
        files = sorted(glob.glob(os.path.join(scratch, "sweep_w*.log")) + glob.glob(os.path.join(scratch, "sweep_w*.lost")))
        for f in files:
            for line in read_lines(f):
                if "PARITY:" not in line and "NO VERDICT" not in line:
                    continue
                # cert_tally's judge; cross may hold 1 or 2 seeds per cell (review step 3)
                if strict(line, (1, 2) if suite == "cross" else 2, False):
                    continue
                if suite == "star":
                    m = STAR_LINE.match(line)
                    if m:
                        h, a, ed, sc, hs, as_ = m.groups()
                        cells.append((suite, line.split("#")[0].strip(), f"{ed}:{h}:{a}@{sc}",
                                      f"--home-star {hs} --away-star {as_}", own_seeds(suite, line, rev)))
                elif suite == "cross":
                    m = CROSS_LINE.match(line)
                    if m:
                        h, a, ed, sc = m.groups()
                        cells.append((suite, f"{h}_vs_{a} {ed} @{sc}", f"{ed}:{h}:{a}@{sc}", "",
                                      own_seeds(suite, line, rev)))
                else:
                    m = MIRROR_LINE.match(line)
                    if m:
                        race, ed, sc = m.groups()
                        cells.append((suite, f"{race} {ed} @{sc}", f"{ed}:{race}@{sc}",
                                      "--coverage-bias 1" if suite == "bias" else "", own_seeds(suite, line, rev)))
    hires = json.load(open(os.path.join(REPO, "data", "teams_skills", "star_hires.json"), encoding="utf-8"))
    for line in read_lines(os.path.join("D:/ffb_sksweep", cert, "results.txt")):
        m = SKILL_LINE.match(line)
        if not m or strict(line, None if "@" in m.group(2) else 10, False):
            continue
        ed, label = m.groups()
        squad = label.split("@")[0]
        star = hires.get(ed, {}).get(squad)
        # the skill suite plays scale 1.0 with --coverage-bias 0 (cert_chain.ps1's sksweep call)
        cells.append(("skill", line.split(" parity=")[0], f"{ed}:{squad}@1.0",
                      "--coverage-bias 0" + (f" --home-star {star}" if star else ""), own_seeds("skill", line, rev)))
    for line in read_lines(os.path.join("D:/ffb_options", cert, "summary.txt")):
        m = OPTION_LINE.match(line)
        if m and not line.startswith("SKIP") and not strict(line, None, False):
            options.append((m.group(1).split("=")[0], m.group(2), line.split(":")[0]))
    for line in read_lines(os.path.join("D:/ffb_bcset", cert, "verdicts.txt")):
        if line.startswith("bc ") and not BC_GREEN.search(line):
            m = BC_SEED.search(line)
            if m:
                bc.append(int(m.group(1)))
    return cells, options, bc


def run_reds(a, out, env, cells, options, bc):
    """Phase 1: each red cell on its own mapped seeds (scripts/seed_map.py; 2 fresh ones only for a
    line that names none and is on no map). One line per cell in <out>/reds.txt."""
    path = os.path.join(out, "reds.txt")
    done = {l.split(" | ")[0] for l in read_lines(path)}
    gate = os.path.join(HERE, "gate.py")
    jobs = []
    for kind, label, spec, extra, seeds in cells:
        key = f"{kind} {label}"
        if key in done:
            continue
        root = os.path.join(out, "reds", re.sub(r"[^\w.@-]+", "_", key))
        cmd = [sys.executable, "-I", gate, "--exe", a.exe, "--root", root, "--mask", a.mask, "--n", "2"]
        if seeds:
            cmd += ["--seeds", seeds]
        if extra:
            cmd += ["--extra", extra]
        cmd += [spec]
        jobs.append((key, cmd))
    for opt, ed, tag in options:
        key = f"options {tag}"
        if key in done:
            continue
        root = os.path.join(out, "reds", re.sub(r"[^\w.@-]+", "_", key))
        jobs.append((key, [sys.executable, "-I", os.path.join(HERE, "options_gate.py"), "--exe", a.exe,
                           "--jar", a.jar, "--root", root, "--only", opt, "--editions", ed, "--n", "2",
                           "--seeds", "map", "--mask", a.mask]))

    def one(job):
        key, cmd = job
        p = subprocess.run(cmd, env=env, capture_output=True, text=True, errors="replace", cwd=REPO)
        verdicts = [l for l in p.stdout.splitlines() if l.startswith(("ok ", "RED ")) or ": ok " in l or ": RED " in l]
        green = bool(verdicts) and all(l.startswith("ok ") or ": ok " in l for l in verdicts)
        line = f"{key} | {'GREEN' if green else 'RED'} | " + " || ".join(v.strip()[:300] for v in verdicts or [p.stdout.strip()[-300:]])
        with open(path, "a", encoding="utf-8") as fh:
            fh.write(line + "\n")
        print("  " + line[:260], flush=True)

    with concurrent.futures.ThreadPoolExecutor(max(1, a.workers)) as ex:
        list(ex.map(one, jobs))
    # BC reds: the same seed again (bc_set.py --repro), one after the other.
    bc_out = os.path.join(out, "bcred_repro", "verdicts.txt")
    replayed = {int(m.group(1)) for m in (BC_SEED.search(l) for l in read_lines(bc_out)) if m}
    for seed in bc:
        if seed not in replayed:
            subprocess.run(bc_cmd(a, out, "bcred") + ["--repro", str(seed)], env=env, cwd=REPO)


def bc_cmd(a, out, name):
    cmd = [sys.executable, "-I", os.path.join(HERE, "bc_set.py"), "--root", out, "--name", name,
           "--jar", a.jar, "--workers", str(a.workers), "--port", str(a.bc_port)]
    if a.server_exe:
        cmd += ["--server-exe", a.server_exe]
    if a.tape_replay:
        cmd += ["--tape-replay", a.tape_replay]
    return cmd


def jobfiles(a, out):
    files = [os.path.join(a.jobs_dir, f"w{i}.txt") for i in range(1, 7)]
    if not a.limit:
        return files
    # a smoke: the first --limit cells of the schedule, in one job file
    cells = [l for f in files for l in read_lines(f) if l.strip()][: a.limit]
    path = os.path.join(out, "limit_jobs.txt")
    with open(path, "w", encoding="utf-8") as fh:
        fh.write("\n".join(cells) + "\n")
    return [path]


def run_mirror_bias(a, out, env, suites):
    """Phase 2: sweep_worker.ps1 over the mirror schedule, plain and with --coverage-bias 1."""
    queue = []
    for suite in ("mirror", "bias"):
        if suite not in suites:
            continue
        for k, jf in enumerate(jobfiles(a, out), 1):
            wargs = ["powershell", "-NoProfile", "-File", os.path.join(HERE, "sweep_worker.ps1"),
                     "-jobfile", jf, "-mask", str(int(a.mask, 0)), "-tag", f"w{k}",
                     "-scratch", os.path.join(out, suite, "scratch"), "-root", f"{out}/{suite}/games".replace("\\", "/"),
                     "-exe", a.exe, "-seeds", f"map:{suite}"]
            if suite == "bias":
                wargs += ["-bias", "1"]
            queue.append(wargs)
    with concurrent.futures.ThreadPoolExecutor(max(1, a.workers)) as ex:
        list(ex.map(lambda w: subprocess.run(w, env=env, cwd=REPO, stdout=subprocess.DEVNULL), queue))


def run_skill(a, out, env):
    """Phase 3: the skill suite (as cert_chain.ps1 calls it)."""
    e = dict(env, SKSWEEP_DIRS="teams_skills,teams_stats")
    if a.limit:
        e["SKSWEEP_LIMIT"] = str(a.limit)
    subprocess.run([sys.executable, "-I", os.path.join(HERE, "sksweep.py"), a.exe, f"{out}/skill",
                    "map:skill", "1.0", "0", str(a.workers)], env=e, cwd=REPO, stdout=subprocess.DEVNULL)


def tally_sweep(scratch, per_cell):
    judged = green = 0
    for f in glob.glob(os.path.join(scratch, "sweep_w*.log")) + glob.glob(os.path.join(scratch, "sweep_w*.lost")):
        for line in read_lines(f):
            if "PARITY:" in line or "NO VERDICT" in line:
                judged += 1
                green += strict(line, per_cell, False)
    return judged, green


def verdict(a, out, suites, n_cells, bc_reds):
    rows = []
    if "reds" in suites:
        lines = read_lines(os.path.join(out, "reds.txt"))
        g = sum(" | GREEN | " in l for l in lines)
        rows.append(("reds", len(lines), g, n_cells))
        rr = read_lines(os.path.join(out, "bcred_repro", "verdicts.txt"))
        rows.append(("bc reds", len(rr), sum(bool(BC_GREEN.search(l)) for l in rr), len(bc_reds)))
    want = a.limit or 330
    for suite in ("mirror", "bias"):
        if suite in suites:
            j, g = tally_sweep(os.path.join(out, suite, "scratch"), 2)
            rows.append((suite, j, g, want))
    if "skill" in suites:
        lines = [l for l in read_lines(os.path.join(out, "skill", "results.txt")) if "parity=" in l]
        rows.append(("skill", len(lines), sum(strict(l, 10, False) for l in lines), a.limit or 118))
    if "bc" in suites:
        lines = [l for l in read_lines(os.path.join(out, "bc", "verdicts.txt")) if l.startswith("bc ")]
        rows.append(("bc", len(lines), sum(bool(BC_GREEN.search(l)) for l in lines), a.bc_games))
    ok = all(j == w and g == w for _, j, g, w in rows)
    text = "".join(f"{name:<8} judged {j:>4}/{w:<4} green {g:>4}  red {j - g}\n" for name, j, g, w in rows)
    text += (f"FIX ROUND {'GREEN' if ok else 'RED'} ({a.cert} on {a.exe} + {a.jar}"
             + (f", revision {a.revision}" if a.revision else "") + ")\n")
    with open(os.path.join(out, "verdict.txt"), "w", encoding="utf-8") as fh:
        fh.write(text)
    print(text, end="")
    return ok


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cert", required=True, help="the open cert whose reds are checked (e.g. cert32h)")
    ap.add_argument("--exe", required=True)
    ap.add_argument("--jar", required=True)
    ap.add_argument("--revision", default=None, help="FFB_SERVER_REVISION for every game (default: base)")
    ap.add_argument("--name", default=None, help="the round's directory under --root (resume with the same name)")
    ap.add_argument("--root", default="D:/ffb_fixround")
    ap.add_argument("--workers", type=int, default=4)
    ap.add_argument("--mask", default="0x7FF", help="CPU affinity of the game processes")
    ap.add_argument("--server-exe", default=None, help="ffb-server.exe for the BC games (default: ffb-server-<X>.exe beside an --exe named ffb-parity-<X>.exe)")
    ap.add_argument("--tape-replay", default=None, help="tape_replay.exe for the BC games (default: tape_replay-<X>.exe beside --exe)")
    ap.add_argument("--bc-games", type=int, default=100)
    # bc_set.py's default ports (22400 + worker) belong to a certification's BC set, which may
    # run at the same time: a second server on one of them panics at bind (RED unfinished).
    ap.add_argument("--bc-port", type=int, default=22600, help="first server port of the BC games")
    ap.add_argument("--suites", default="reds,mirror,bias,skill,bc")
    ap.add_argument("--limit", type=int, default=0, help="only the first N cells / squads / games of each suite (a smoke)")
    ap.add_argument("--outer", default=OUTER, help="where <suite>_<cert>/scratch live (default ../runs)")
    ap.add_argument("--jobs-dir", default=os.path.join(REPO, "sweepjobs"), help="the mirror schedule (w1-6.txt)")
    ap.add_argument("--list", action="store_true", help="print the open cert's reds and stop")
    a = ap.parse_args()
    suites =[s for s in a.suites.split(",") if s]
    # The BC games play on the binaries frozen with --exe (D:/ffb_star/bin/ffb-parity-<X>.exe ->
    # ffb-server-<X>.exe, tape_replay-<X>.exe), else bc_set.py's own <target>/release ones.
    m = re.match(r"ffb-parity-(.+)\.exe$", os.path.basename(a.exe))
    for flag, stem in (("server_exe", "ffb-server"), ("tape_replay", "tape_replay")):
        frozen = os.path.join(os.path.dirname(a.exe), f"{stem}-{m.group(1)}.exe") if m else ""
        if getattr(a, flag) is None and frozen and os.path.exists(frozen):
            setattr(a, flag, frozen)
    if a.limit:
        a.bc_games = min(a.bc_games, a.limit)
    name = a.name or f"{a.cert}_{datetime.datetime.now():%m%d_%H%M}"
    out = os.path.join(a.root, name)
    env =dict(os.environ, PARITY_CP=a.jar, JAVA_TOOL_OPTIONS="-Xmx1g -XX:+UseSerialGC")
    if a.revision:
        env["FFB_SERVER_REVISION"] = a.revision
    print(f"fix round {out}: {a.cert} on {a.exe} + {a.jar}", flush=True)

    cells, options, bc = collect_reds(a.cert, a.outer, "head" if a.revision else "base")
    if a.limit:
        cells, options, bc = cells[: a.limit], options[: a.limit], bc[: a.limit]
    print(f"reds of {a.cert}: {len(cells)} game-suite cells, {len(options)} option cells, {len(bc)} BC games", flush=True)
    if a.list:
        for kind, label, spec, extra, seeds in cells:
            print(f"  {kind:<6} {label:<60} gate {spec} {extra} seeds {seeds}")
        for opt, ed, tag in options:
            print(f"  option {tag}")
        for seed in bc:
            print(f"  bc     seed {seed}")
        return 0
    os.makedirs(out, exist_ok=True)
    if "reds" in suites:
        run_reds(a, out, env, cells, options, bc)
    if "mirror" in suites or "bias" in suites:
        print("mirror / bias", flush=True)
        run_mirror_bias(a, out, env, suites)
    if "skill" in suites:
        print("skill", flush=True)
        run_skill(a, out, env)
    if "bc" in suites:
        print(f"bc: {a.bc_games} games", flush=True)
        subprocess.run(bc_cmd(a, out, "bc") + ["--games", str(a.bc_games), "--fixed"], env=env, cwd=REPO)
    return 0 if verdict(a, out, suites, len(cells) + len(options), bc) else 1


if __name__ == "__main__":
    sys.exit(main())
