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
]


ROSTERS = os.path.join(HERE, "..", "data", "rosters")


def squad_for(edition, skill):
    """The first skill squad whose own file (extra skills) or race roster (position skills)
    names the skill."""
    if skill is None:
        return "human_sk"
    needle = json.dumps(skill)[1:-1]
    for path in sorted(glob.glob(os.path.join(DATA, edition, "team_*_sk.json"))):
        squad = os.path.basename(path)[len("team_"):-len(".json")]
        texts = [open(path, encoding="utf-8").read()]
        race = squad[:-len("_sk")]
        roster = os.path.join(ROSTERS, edition, f"roster_{race}.json")
        if os.path.exists(roster):
            texts.append(open(roster, encoding="utf-8").read())
        if any(needle in t for t in texts):
            return squad
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe", required=True)
    ap.add_argument("--jar", required=True)
    ap.add_argument("--root", required=True)
    ap.add_argument("--only", default="")
    ap.add_argument("--editions", default="bb2016,bb2020,bb2025")
    ap.add_argument("--n", default="5")
    ap.add_argument("--extra", default="", help="passed to gate.py --extra (e.g. \"--coverage-bias 1\")")
    ap.add_argument("--set", default="", help="option list replacing OPTIONS: name=value:skill,...")
    a = ap.parse_args()
    options = OPTIONS
    if a.set:
        options = []
        for entry in a.set.split(","):
            nv, _, skill = entry.partition(":")
            name, _, value = nv.partition("=")
            options.append((name, value, skill or None))
    only = {s for s in a.only.split(",") if s}
    os.makedirs(a.root, exist_ok=True)
    lines = []
    for name, value, skill in options:
        if only and name not in only:
            continue
        for ed in a.editions.split(","):
            squad = squad_for(ed, skill)
            tag = f"{name}={value} {ed}"
            if squad is None:
                lines.append(f"SKIP {tag} (no {ed} squad fields {skill})")
                print(lines[-1], flush=True)
                continue
            env = dict(os.environ)
            env["FFB_GAME_OPTIONS"] = f"{name}={value}"
            root = os.path.join(a.root, f"{name}_{value}_{ed}")
            cmd = [sys.executable, "-I", os.path.join(HERE, "gate.py"), "--exe", a.exe, "--root", root,
                   "--mask", "0x1F", "--n", a.n]
            if a.extra:
                cmd += ["--extra", a.extra]
            cmd += [f"PARITY_CP={a.jar}", f"{ed}:{squad}"]
            p = subprocess.run(cmd, env=env, capture_output=True, text=True, errors="replace")
            verdict = next((l for l in p.stdout.splitlines() if l.startswith(("ok ", "RED "))), p.stdout.strip()[-200:])
            lines.append(f"{tag} {squad}: {verdict.strip()}")
            print(lines[-1], flush=True)
    with open(os.path.join(a.root, "summary.txt"), "w", encoding="utf-8") as fh:
        fh.write("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
