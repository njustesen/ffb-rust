"""Writes the comparison sets of docs/fast/COVERAGE_PLAN.md §3 as fast-bench matchup files.

    python -I docs/fast/tools/gen_coverage_matchups.py [OUT_DIR]   (default D:/ffb_fast/runs/matchups)

Writes bias.txt, skill_dir.txt (skill.txt until 12-26), options.txt, star.txt, inducement.txt, inducement_same.txt. Every line
is `HOME[+star.X] AWAY[+star.Y] A-B [opts=k=v,..]` (crates/ffb-fast-bridge/src/jobs.rs). The seeds
are fixed: each cell its own range from the suite seed map (scripts/seed_map.py, head revision),
the same on every run:

- bias: the 123 bb2025 mirror cells of full.txt (`<squad> <scale>`), the map's `bias` block
  (2 seeds a cell). Run with `--coverage-bias 1`.
- skill: every bb2025 squad of data/teams_skills and data/teams_stats (mirror, the star of
  data/teams_skills/star_hires.json on the home side, as scripts/sksweep.py), the map's `skill`
  block (10 seeds a cell); plus the hunted seed of data/teams_skills/seed_hunts.json (gnome_sk 21).
- star: the bb2025 cells of the star schedule (starjobs_full/w1-3.txt of the main checkout, read
  only), the map's `star` block (2 seeds a cell; the index computed here as seed_map does, checked
  against `seed_map.py seeds` for a sample).
- options: one cell per bb2025-live boolean option (docs/fast/options.md) flipped from the
  harness's value (ffb-parity BASELINE_SETUP_OPTIONS, else the factory default), swoopDistance=1,
  overtime with golden goal, the Pile Driver squad, prayers from a team-value gap. The squad is the
  first skill squad that fields the option's skill (as scripts/options_gate.py picks it), else
  human_sk. These cells are not the parity options suite's, so their seeds are numbered here in the
  map's `options` block (10 a cell, from 40001).
- inducement: skill-squad mirrors and crosses with purchases. Run with `--coverage-bias 1
  --inducement-cash 2000000`; inducement_same.txt also with `--hire-same-star`. Seeds follow the
  options cells in the `options` block.

Reads only; runs nothing but `python -I scripts/seed_map.py` (for the bias and skill ranges and
the star sample).
"""
import glob
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
MAIN = "C:/Users/Admin/niels/ffb-rust"  # main checkout: job files, read only
OUT = sys.argv[1] if len(sys.argv) > 1 else "D:/ffb_fast/runs/matchups"
SEED_MAP = os.path.join(REPO, "scripts", "seed_map.py")
ENV = dict(os.environ, FFB_SERVER_REVISION="head")


def seeds(suite, cell):
    p = subprocess.run([sys.executable, "-I", SEED_MAP, "seeds", suite] + cell.split(),
                       capture_output=True, text=True, env=ENV)
    if p.returncode != 0:
        raise SystemExit(f"seed_map: {suite} {cell}: {p.stderr.strip()}")
    return p.stdout.strip()


def write(name, lines):
    path = os.path.join(OUT, name)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    print(f"{path}: {len(lines)} cells")


def squads(kind):
    return sorted(os.path.basename(f)[5:-5] for f in glob.glob(os.path.join(REPO, "data", kind, "bb2025", "team_*.json")))


# --- bias -------------------------------------------------------------------------------------
def bias():
    lines = []
    for line in open(os.path.join(OUT, "full.txt"), encoding="utf-8"):
        if "# mirror scale" not in line:
            continue
        squad = line.split()[0]
        scale = line.split("# mirror scale")[1].strip()
        lines.append(f"{squad} {squad} {seeds('bias', f'bb2025 {squad} {scale}')}   # bias mirror scale {scale}")
    return lines


# --- skill ------------------------------------------------------------------------------------
def squad_dir(sq):
    """`sq@data/teams_skills` / `sq@data/teams_stats`: the squad directory named on the side.

    12-26: a line with no star, options or `@dir` was a plain job, built by
    `harness::new_oracle_game`, which reads FFB_TEAMS_DIR (data/teams) whatever the name and fell
    back to the lineman team for a squad name: those cells played lineman games. The runner now
    treats a `_sk` / `_st` name as not plain and stops on a side fielded as the fallback; the
    explicit directory stays for older binaries and the stand-alone start.
    """
    if sq.endswith("_sk"):
        return f"{sq}@data/teams_skills"
    if sq.endswith("_st"):
        return f"{sq}@data/teams_stats"
    return sq


def skill():
    hires = json.load(open(os.path.join(REPO, "data", "teams_skills", "star_hires.json"), encoding="utf-8"))["bb2025"]
    hunts = json.load(open(os.path.join(REPO, "data", "teams_skills", "seed_hunts.json"), encoding="utf-8"))["bb2025"]
    lines = []
    for sq in squads("teams_skills") + squads("teams_stats"):
        if sq in hires:
            lines.append(f"{sq}+{hires[sq]} {sq} {seeds('skill', f'bb2025 {sq}')}   # skill")
        else:
            lines.append(f"{squad_dir(sq)} {squad_dir(sq)} {seeds('skill', f'bb2025 {sq}')}   # skill")
    for sq, ranges in sorted(hunts.items()):
        home = f"{sq}+{hires[sq]}" if sq in hires else squad_dir(sq)
        away = sq if sq in hires else squad_dir(sq)
        for r in ranges:
            lines.append(f"{home} {away} {r}   # skill hunted seed")
    return lines


# --- star -------------------------------------------------------------------------------------
def star():
    cells = []
    for i in range(1, 4):
        for line in open(f"{MAIN}/starjobs_full/w{i}.txt", encoding="utf-8"):
            if line.strip():
                cells.append(" ".join(line.split()))
    lines, sample = [], []
    for i, cell in enumerate(cells):
        ed, h, hs, a, as_ = cell.split()
        if ed != "bb2025":
            continue
        a0 = 1 + 2 * i
        lines.append(f"{h}+{hs} {a}+{as_} {a0}-{a0 + 1}   # star")
        if len(sample) < 3 or i == len(cells) - 1:
            sample.append((cell, f"{a0}-{a0 + 1}"))
    for cell, want in sample:
        got = seeds("star", cell)
        if got != want:
            raise SystemExit(f"star seeds of {cell}: here {want}, seed_map {got}")
    return lines


# --- options ----------------------------------------------------------------------------------
# The skill an option is about (scripts/options_gate.py OPTIONS, read only).
OPTION_SKILL = {
    "clawDoesNotStack": "Claw", "pilingOnDoesNotStack": "Piling On", "rightStuffCancelsTackle": "Right Stuff",
    "sneakyGitAsFoulGuard": "Sneaky Git", "sneakyGitBanToKo": "Sneaky Git", "standFirmNoDropOnFailedDodge": "Stand Firm",
    "divingTackleLeavingTzOnly": "Diving Tackle", "allowBrawlerOnBothBlocks": "Brawler", "argueTheCall": "Secret Weapon",
    "allowKtmReroll": "Kick Team-Mate", "bombUsesMb": "Bombardier", "catchWorksForBombs": "Bombardier",
    "bombBouncesOnEmptySquares": "Bombardier", "bomberPlacedProneIgnoresTurnover": "Bombardier",
    "bombTeamMateKnockDownCausesTurnover": "Bombardier", "animalSavageryLashOutEndsActivation": "Animal Savagery",
    "endTurnWhenHittingAnyPlayerWithTtm": "Throw Team-Mate", "allowSpecialBlocksWithBallAndChain": "Ball & Chain",
    "mbStacksAgainstChainsaw": "Chainsaw", "swoopDistance": "Swoop", "carriedPlayerBouncesFromCarrier": "I'll Carry You",
    "allowBallAndChainReRoll": "Ball & Chain", "chainsawTurnover": "Chainsaw",
}
# ffb-parity BASELINE_SETUP_OPTIONS (crates/ffb-parity/src/runner.rs), the booleans.
BASELINE = {"mbStacksAgainstChainsaw": "true", "allowBallAndChainReRoll": "true", "clawDoesNotStack": "false",
            "enableStallingCheck": "true", "wizardAvailable": "true", "inducementPrayersAvailableForUnderdog": "false",
            "allowStaffOnBothTeams": "true", "forceTreasuryToPettyCash": "false", "pettyCashAffectsTv": "true"}


def live_bools():
    out = []
    for line in open(os.path.join(REPO, "docs", "fast", "options.md"), encoding="utf-8"):
        if not line.startswith("| ") or not line.rstrip().endswith("| read live |"):
            continue
        f = [c.strip() for c in line.split("|")]
        name, typ, default = f[3].strip("`"), f[4], f[5].strip("`")
        if typ == "bool" and name != "rulesVersion":
            out.append((name, default))
    return out


def squad_for(skill):
    """The first skill squad whose file or roster names the skill (options_gate.squad_for)."""
    if skill is None:
        return "human_sk"
    norm = lambda t: t.lower().replace("&", "and")
    texts = []
    for sq in squads("teams_skills"):
        t = [open(os.path.join(REPO, "data", "teams_skills", "bb2025", f"team_{sq}.json"), encoding="utf-8").read()]
        roster = os.path.join(REPO, "data", "rosters", "bb2025", f"roster_{sq[:-3]}.json")
        if os.path.exists(roster):
            t.append(open(roster, encoding="utf-8").read())
        texts.append((sq, t))
    exact = json.dumps(skill)[1:-1]
    for sq, t in texts:
        if any(exact in x for x in t):
            return sq
    for sq, t in texts:
        if any(norm(skill) in norm(x) for x in t):
            return sq
    return "human_sk"


OPTIONS_START = 40001


def options():
    cells = []  # (home, away, opts, label)
    for name, default in live_bools():
        have = BASELINE.get(name, default)
        flip = "false" if have == "true" else "true"
        sq = squad_for(OPTION_SKILL.get(name))
        cells.append((sq, sq, f"{name}={flip}", f"{name}={flip}"))
    for name, value in [("swoopDistance", "1"), ("chainsawTurnover", "allAvBreaks")]:
        sq = squad_for(OPTION_SKILL.get(name))
        cells.append((sq, sq, f"{name}={value}", f"{name}={value}"))
    cells.append(("human_sk", "human_sk", "overtime=true,overtimeGoldenGoal=true", "overtime+overtimeGoldenGoal"))
    # (No options: the squad directory is named, see `squad_dir`.)
    cells.append((squad_dir("old_world_alliance_treeman_sk"), squad_dir("old_world_alliance_treeman_sk"), "", "pileDriver"))
    cells.append(("halfling_sk", "snotling_sk", "inducementPrayersAvailableForUnderdog=true", "prayers"))
    lines = []
    for i, (h, a, opts, label) in enumerate(cells):
        s = OPTIONS_START + 10 * i
        lines.append(f"{h} {a} {s}-{s + 9}" + (f" opts={opts}" if opts else "") + f"   # options {label}")
    return lines, OPTIONS_START + 10 * len(cells)


INDUCEMENT_CELLS = [
    ("human_sk", "human_sk"), ("ogre_sk", "ogre_sk"), ("snotling_sk", "snotling_sk"),
    ("human_sk", "orc_sk"), ("halfling_sk", "snotling_sk"), ("dwarf_sk", "elf_sk"),
    ("necromantic_sk", "nurgle_sk"), ("khemri_sk", "undead_sk"), ("vampire_sk", "lizardman_sk"),
    ("goblin_sk", "chaos_dwarf_sk"),
]


def inducement(start):
    start = (start + 99) // 100 * 100 + 1  # a round start after the options cells
    lines = []
    for i, (h, a) in enumerate(INDUCEMENT_CELLS):
        s = start + 10 * i
        lines.append(f"{h} {a} {s}-{s + 9}   # inducement")
    s = start + 10 * len(INDUCEMENT_CELLS)
    same = [f"human_sk human_sk {s}-{s + 9} opts=allowStarOnBothTeams=false,allowStaffOnBothTeams=false   # inducement same star"]
    return lines, same


def main():
    os.makedirs(OUT, exist_ok=True)
    write("bias.txt", bias())
    # skill_dir.txt since 12-26 (skill.txt's plain squad lines had played the lineman fallback).
    write("skill_dir.txt", skill())
    write("star.txt", star())
    opt, end = options()
    write("options.txt", opt)
    ind, same = inducement(end)
    write("inducement.txt", ind)
    write("inducement_same.txt", same)


if __name__ == "__main__":
    main()
