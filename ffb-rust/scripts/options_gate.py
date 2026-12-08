"""R3.6: gate game options one at a time with FFB_GAME_OPTIONS (both harnesses read it).

For every (option, value, skill) below and every edition, the cell is the first skill squad
(data/teams_skills/<ed>/team_<race>_sk.json) that fields the skill, or the human squad when the
option needs no skill; an option whose skill no squad of the edition fields is skipped. Each cell
is one 5-seed gate.py run (fresh seeds), run one after the other so no two runs share a match-up.

usage: python -I scripts/options_gate.py --exe <ffb-parity.exe> --jar <ffb-ai.jar> --root <dir>
       [--only <option,...>] [--editions bb2016,bb2020,bb2025] [--n 5]
Writes <root>/summary.txt (one line per cell) and prints it.
"""
import argparse
import glob
import json
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, "..", "data", "teams_skills")

# (option name, flipped value, skill the option is about or None)
OPTIONS = [
    ("foulBonus", "true", None),
    ("foulBonusOutsideTacklezone", "true", None),
    ("clawDoesNotStack", "false", "Claw"),
    ("pilingOnDoesNotStack", "true", "Piling On"),
    ("pilingOnInjuryOnly", "true", "Piling On"),
    ("pilingOnArmorOnly", "true", "Piling On"),
    ("pilingOnToKoOnDouble", "true", "Piling On"),
    ("pilingOnUsesATeamReroll", "false", "Piling On"),
    ("rightStuffCancelsTackle", "true", "Right Stuff"),
    ("sneakyGitAsFoulGuard", "true", "Sneaky Git"),
    ("sneakyGitBanToKo", "true", "Sneaky Git"),
    ("sneakyGitCanMoveAfterFoul", "true", "Sneaky Git"),
    ("standFirmNoDropOnFailedDodge", "true", "Stand Firm"),
    ("spikedBall", "true", None),
    ("divingTackleLeavingTzOnly", "false", "Diving Tackle"),
    ("allowSpecialActionsFromProne", "true", None),
    ("allowBrawlerOnBothBlocks", "true", "Brawler"),
    ("extraMvp", "true", None),
    ("argueTheCall", "false", "Secret Weapon"),
    ("askForKickAfterRoll", "true", None),
    ("allowKtmReroll", "true", "Kick Team-Mate"),
    ("enableStallingCheck", "true", None),
    ("bombUsesMb", "true", "Bombardier"),
    ("catchWorksForBombs", "true", "Bombardier"),
    ("bombBouncesOnEmptySquares", "true", "Bombardier"),
    ("bomberPlacedProneIgnoresTurnover", "true", "Bombardier"),
    ("bombTeamMateKnockDownCausesTurnover", "true", "Bombardier"),
    ("animalSavageryLashOutEndsActivation", "true", "Animal Savagery"),
    ("endTurnWhenHittingAnyPlayerWithTtm", "true", "Throw Team-Mate"),
    ("allowSpecialBlocksWithBallAndChain", "true", "Ball & Chain"),
    ("mbStacksAgainstChainsaw", "true", "Chainsaw"),
    ("mbStacksAgainstChainsaw", "false", "Chainsaw"),
    ("pettyCash", "false", None),
    ("pettyCashAffectsTv", "true", None),
    ("inducements", "false", None),
    ("wizardAvailable", "false", None),
    # R3.6c / R3.4f, joined to the options suite in R3.8.
    ("overtime", "true", None),
    ("usePredefinedInducements", "true", None),
    ("forceTreasuryToPettyCash", "true", None),
    ("allowStarOnBothTeams", "true", None),
    ("allowStaffOnBothTeams", "true", None),
]

# Cells that set several options at once: (label, "name=value,name=value", skill or None).
OPTION_SETS = [
    ("overtime+overtimeGoldenGoal", "overtime=true,overtimeGoldenGoal=true", None),
]


def cells(options, option_sets):
    """Every cell as (tag, FFB_GAME_OPTIONS value, skill, root-directory stem)."""
    for name, value, skill in options:
        yield f"{name}={value}", f"{name}={value}", skill, f"{name}_{value}"
    for label, assignments, skill in option_sets:
        yield label, assignments, skill, label.replace("+", "_")


ROSTERS = os.path.join(HERE, "..", "data", "rosters")

# A skill no skill squad fields but a star carries (data/star_players/<ed>.json): the cell is that
# squad with the star hired, a pairing the star suite already plays (starjobs_full). Kick Team-Mate
# bb2020 / bb2025 is Grak's (with Crumbleberry). The SKIPs left are Java-proved (R1.3): bb2016 KTM
# is no bb2016 skill (user ruling 2026-11-20/21, R3.7), bb2020 Piling On is on no roster or star,
# and Java has no bb2025 Piling On and no bb2016 Brawler class.
STAR_CARRIERS = {
    ("bb2020", "Kick Team-Mate"): ("vampire", "star.grak_and_crumbleberry"),
    ("bb2025", "Kick Team-Mate"): ("undead", "star.grak_and_crumbleberry"),
}


def squad_for(edition, skill, fuzzy=True):
    """The first skill squad whose own file (extra skills) or race roster (position skills)
    names the skill."""
    if skill is None:
        return "human_sk"
    # The data spells some skills differently per edition ("Ball and Chain", "Throw Team-mate"):
    # compare case-insensitively with "&" read as "and". An exact match missed them and left
    # allowSpecialBlocksWithBallAndChain and endTurnWhenHittingAnyPlayerWithTtm ungated (cert21).
    # The exact match is tried first over every squad (it keeps the picks earlier runs made), the
    # normalized one only when that finds none.
    def norm(text):
        return text.lower().replace("&", "and")
    squads = []
    for path in sorted(glob.glob(os.path.join(DATA, edition, "team_*_sk.json"))):
        squad = os.path.basename(path)[len("team_"):-len(".json")]
        texts = [open(path, encoding="utf-8").read()]
        race = squad[:-len("_sk")]
        roster = os.path.join(ROSTERS, edition, f"roster_{race}.json")
        if os.path.exists(roster):
            texts.append(open(roster, encoding="utf-8").read())
        squads.append((squad, texts))
    exact = json.dumps(skill)[1:-1]
    for squad, texts in squads:
        if any(exact in t for t in texts):
            return squad
    if not fuzzy:
        return None
    for squad, texts in squads:
        if any(norm(skill) in norm(t) for t in texts):
            return squad
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe")
    ap.add_argument("--jar")
    ap.add_argument("--root")
    ap.add_argument("--only", default="")
    ap.add_argument("--editions", default="bb2016,bb2020,bb2025")
    ap.add_argument("--n", default="5")
    ap.add_argument("--extra", default="", help="passed to gate.py --extra (e.g. \"--coverage-bias 1\")")
    ap.add_argument("--set", default="", help="option list replacing OPTIONS: name=value:skill,...")
    ap.add_argument("--list", action="store_true",
                    help="print the cells that would run (and the count) without running them")
    a = ap.parse_args()
    options, option_sets = OPTIONS, OPTION_SETS
    if a.set:
        options, option_sets = [], []
        for entry in a.set.split(","):
            nv, _, skill = entry.partition(":")
            name, _, value = nv.partition("=")
            options.append((name, value, skill or None))
    only = {s for s in a.only.split(",") if s}
    if not a.list and not (a.exe and a.jar and a.root):
        ap.error("--exe, --jar and --root are required unless --list")
    if not a.list:
        os.makedirs(a.root, exist_ok=True)
    lines = []
    runnable = 0
    for tag_name, assignments, skill, stem in cells(options, option_sets):
        if only and tag_name.split("=")[0] not in only:
            continue
        for ed in a.editions.split(","):
            # exact squad match, then a star carrier, then the spelling-tolerant match.
            squad = squad_for(ed, skill, fuzzy=False)
            star = None
            if squad is None and (ed, skill) in STAR_CARRIERS:
                squad, star = STAR_CARRIERS[(ed, skill)]
            if squad is None:
                squad = squad_for(ed, skill)
            tag = f"{tag_name} {ed}"
            if squad is None:
                lines.append(f"SKIP {tag} (no {ed} squad fields {skill})")
                print(lines[-1], flush=True)
                continue
            runnable += 1
            if a.list:
                print(f"CELL {tag} {squad}" + (f" +{star}" if star else ""))
                continue
            env = dict(os.environ)
            env["FFB_GAME_OPTIONS"] = assignments
            root = os.path.join(a.root, f"{stem}_{ed}")
            # Resumable: a cell already judged in an earlier, interrupted run is kept.
            done = next((l for l in (open(os.path.join(a.root, "summary.txt"), encoding="utf-8").read().splitlines()
                                     if os.path.exists(os.path.join(a.root, "summary.txt")) else [])
                         if l.startswith(f"{tag} {squad}: ") and "PARITY:" in l), None)
            if done:
                lines.append(done)
                print(done, flush=True)
                continue
            cmd = [sys.executable, "-I", os.path.join(HERE, "gate.py"), "--exe", a.exe, "--root", root,
                   "--mask", "0x1F", "--n", a.n]
            extra = (a.extra + (f" --home-star {star}" if star else "")).strip()
            if extra:
                cmd += ["--extra", extra]
            cmd += [f"PARITY_CP={a.jar}", f"{ed}:{squad}"]
            p = subprocess.run(cmd, env=env, capture_output=True, text=True, errors="replace")
            verdict = next((l for l in p.stdout.splitlines() if l.startswith(("ok ", "RED "))), p.stdout.strip()[-200:])
            lines.append(f"{tag} {squad}: {verdict.strip()}")
            print(lines[-1], flush=True)
            # Written after every cell so an interrupted run resumes (and cert_tally can read it live).
            with open(os.path.join(a.root, "summary.txt"), "w", encoding="utf-8") as fh:
                fh.write("\n".join(lines) + "\n")
    if a.list:
        print(f"CELLS {runnable}")
        return
    with open(os.path.join(a.root, "summary.txt"), "w", encoding="utf-8") as fh:
        fh.write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
