"""R3.6: gate game options one at a time with FFB_GAME_OPTIONS (both harnesses read it).

For every (option, value, skill) below and every edition, the cell is the first skill squad
(data/teams_skills/<ed>/team_<race>_sk.json) that fields the skill, or the human squad when the
option needs no skill; an option whose skill no squad of the edition fields is skipped. Each cell
is one 5-seed gate.py run (fresh seeds, its own FFB_PARITY_ROOT), --workers of them at once
(default 1: one after the other).

usage: python -I scripts/options_gate.py --exe <ffb-parity.exe> --jar <ffb-ai.jar> --root <dir>
       [--only <option,...>] [--editions bb2016,bb2020,bb2025] [--n 5] [--workers 1] [--mask 0x1F]
Writes <root>/summary.txt (one line per cell) and prints it.
"""
import argparse
import concurrent.futures
import glob
import json
import os
import subprocess
import sys
import threading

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

# UPSTREAM_BACKLOG U4.3: cells for mechanics no other cell reaches (docs/NEVER_REACHED.md, "For
# U4.3"). Each is (label, FFB_GAME_OPTIONS value or "", {edition: squad[+star]}, harness
# environment, gate.py --extra). Only the editions named run; the squad is a skill squad
# (data/teams_skills), "+star.<id>" hires that star on the home side (--home-star).
#   FFB_INDUCEMENT_CASH sets FREE_INDUCEMENT_CASH in both engines (runner.rs, HeadlessGameSetup); under
#   --coverage-bias both agents then hire a star, a pair, mercenaries, staff and buy one of each
#   COVERAGE_INDUCEMENTS entry (ParityRunner.coverageHires / coverageInducements, random_agent.rs
#   coverage_hires / coverage_inducements) and use them (Wizard, Weather Mage, Igor, bribes, ...).
#   FFB_HIRE_SAME_STAR=1: the away team reads the star / staff list in the home team's order, so both
#   hire the same one; with allowStarOnBothTeams / allowStaffOnBothTeams false Java reports
#   doubleHiredStarPlayer / doubleHiredStaff (bb2016 StepBuyInducements :370, bb2020
#   StepBuyCardsAndInducements :546 / :609, bb2025 StepBuyInducements :480 / :542).
#   FFB_CARDS=<home>;<away> hands bb2016 cards before the start (R3.5d); the agents play the first
#   playable card by name. A bought card is not gated: Java's drawn card is JD-003 (PQ-001). Each
#   team holds at most one card per InducementDuration: Java's active cards are a HashSet<Card>
#   (InducementSet.fCardsActive, Card has no hashCode), so two of one duration are deactivated
#   (bb2016 StepEndTurn.deactivateCards :593-607) in identity-hash order, the PQ-001 order.
CASH = "2000000"
BUY = {"FFB_INDUCEMENT_CASH": CASH}
BIAS = "--coverage-bias 1"
COVERAGE_CELLS = [
    ("buy", "", {"bb2016": "human_sk", "bb2020": "human_sk", "bb2025": "human_sk"}, BUY, BIAS),
    # Riotous Rookies is offered only to a LOW_COST_LINEMEN roster (bb2020 / bb2025 ogre, snotling;
    # bb2016 has none); the biased agents buy it last, as the rest of the purchase cell.
    ("buyRookies", "", {"bb2020": "ogre_sk", "bb2025": "ogre_sk"}, BUY, BIAS),
    ("buy+sameStar", "allowStarOnBothTeams=false,allowStaffOnBothTeams=false",
     {"bb2016": "human_sk", "bb2020": "human_sk", "bb2025": "human_sk"},
     dict(BUY, FFB_HIRE_SAME_STAR="1"), BIAS),
    ("cards", "", {"bb2016": "human_sk"},
     {"FFB_CARDS": "Witch's Brew,Blatant Foul,Rabbit's Foot;Belt of Invulnerability,Greased Shoes,Pit Trap"}, ""),
    # Boa Kon'ssstriktr carries bb2020's Look Into My Eyes; under the bias both agents declare it
    # whenever it is offered (heuristic_agent.rs immediate_base_weight, ActivationChoice default:).
    ("lookIntoMyEyes", "", {"bb2020": "lizardman_sk+star.boa_kon_ssstriktr"}, {}, BIAS),
    # Pile Driver squads (khemri_sk bb2020, old_world_alliance_treeman_sk bb2025: its Pile Driver is
    # a dwarf lineman; black_orc_sk's goblin and ogre_sk's snotling rarely knock anyone down):
    # unbiased, both agents accept the Pile Driver dialog (ParityRunner PILE_DRIVER arm,
    # random_agent.rs "pileDriver").
    ("pileDriver", "", {"bb2020": "khemri_sk", "bb2025": "old_world_alliance_treeman_sk"}, {}, ""),
    # Prayers to Nuffle from a team-value gap (prayerAmount): a cross cell, halfling_sk (the
    # dearest squad) v snotling_sk (the cheapest). bb2020 pushes StepPrayers only with
    # inducementPrayersAvailableForUnderdog (bb2020 StepBuyCardsAndInducements.java:673-678;
    # bb2025 StepPrayers.java:77-88 adds the underdog's prayers only with it). Unbiased: the
    # biased underdog spends its petty cash, which closes the gap before the prayers are counted
    # (bb2020 StepPrayers.java:65).
    # bb2020 Stab + Multiple Block on one player (squad dark_elf_stabmb_sk, U4.3), under the bias:
    # a Multiple Block whose target is stabbed reports the stab injury (bb2020
    # StepMultipleBlockFork.java:119 -> StepReportStabInjury).
    ("stabMultipleBlock", "", {"bb2020": "dark_elf_stabmb_sk"}, {}, BIAS),
    ("prayers", "inducementPrayersAvailableForUnderdog=true",
     {"bb2020": "halfling_sk:snotling_sk", "bb2025": "halfling_sk:snotling_sk"}, {}, ""),
]


def cells(options, option_sets, coverage_cells=()):
    """Every cell as (tag, FFB_GAME_OPTIONS value, skill, root-directory stem, environment, extra
    gate arguments, {edition: squad} or None)."""
    for name, value, skill in options:
        yield f"{name}={value}", f"{name}={value}", skill, f"{name}_{value}", {}, "", None
    for label, assignments, skill in option_sets:
        yield label, assignments, skill, label.replace("+", "_"), {}, "", None
    for label, assignments, squads, env, extra in coverage_cells:
        yield label, assignments, None, label.replace("+", "_"), env, extra, squads


ROSTERS = os.path.join(HERE, "..", "data", "rosters")

# A skill no skill squad fields but a star carries (data/star_players/<ed>.json): the cell is that
# squad with the star hired, a pairing the star suite already plays (starjobs_full). Kick Team-Mate
# bb2020 / bb2025 is Grak's (with Crumbleberry). bb2016 Kick Team-Mate is on no roster or star;
# since U4.3 (decided 12-14) the squad ogre_ktm_sk carries it. The SKIPs left are Java-proved
# (R1.3): bb2020 Piling On registers no property (skill/bb2020/PilingOn.java `eligible()` false, so
# a squad carrying it fields nothing; only Ball & Chain piles on in bb2020), Java has no bb2025
# Piling On and no bb2016 Brawler class.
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


def plan(options=None, option_sets=None, coverage_cells=None, editions=("bb2016", "bb2020", "bb2025"), only=()):
    """The schedule in order: (tag, tag_name, assignments, skill, stem, env, extra, edition, squad,
    star) per cell; squad None = a SKIP. tag = "<tag_name> <edition>" names the cell
    (scripts/seed_map.py maps it to the cell's seeds)."""
    options = OPTIONS if options is None else options
    option_sets = OPTION_SETS if option_sets is None else option_sets
    coverage_cells = COVERAGE_CELLS if coverage_cells is None else coverage_cells
    for tag_name, assignments, skill, stem, cell_env, cell_extra, squads in cells(options, option_sets, coverage_cells):
        if only and tag_name.split("=")[0] not in only:
            continue
        for ed in editions:
            star = None
            if squads is not None:
                # A U4.3 cell names its squad per edition and runs only there.
                if ed not in squads:
                    continue
                squad, _, star = squads[ed].partition("+")
                star = star or None
            else:
                # exact squad match, then a star carrier, then the spelling-tolerant match.
                squad = squad_for(ed, skill, fuzzy=False)
                if squad is None and (ed, skill) in STAR_CARRIERS:
                    squad, star = STAR_CARRIERS[(ed, skill)]
                if squad is None:
                    squad = squad_for(ed, skill)
            yield f"{tag_name} {ed}", tag_name, assignments, skill, stem, cell_env, cell_extra, ed, squad, star


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--exe")
    ap.add_argument("--jar")
    ap.add_argument("--root")
    ap.add_argument("--only", default="")
    ap.add_argument("--editions", default="bb2016,bb2020,bb2025")
    ap.add_argument("--n", default="5")
    # User, 2026-12-21: "we need a stable test set ... the same set of seeds per parity suite
    # run". --seeds a-b plays the same seeds in every cell on every run (passed to gate.py);
    # without it each cell draws --n fresh seeds as before. --seeds map (cert_chain.ps1's default,
    # user 12-21 "all use a unique seed"): each cell its own range from scripts/seed_map.py.
    ap.add_argument("--seeds", default=None)
    ap.add_argument("--extra", default="", help="passed to gate.py --extra (e.g. \"--coverage-bias 1\")")
    ap.add_argument("--set", default="", help="option list replacing OPTIONS: name=value:skill,...")
    ap.add_argument("--workers", type=int, default=1,
                    help="cells run at once (each its own gate.py, root and fresh seeds)")
    ap.add_argument("--mask", default="0x1F", help="CPU affinity mask passed to gate.py for every cell")
    ap.add_argument("--list", action="store_true",
                    help="print the cells that would run (and the count) without running them")
    a = ap.parse_args()
    options, option_sets, coverage_cells = OPTIONS, OPTION_SETS, COVERAGE_CELLS
    if a.set:
        options, option_sets, coverage_cells = [], [], []
        for entry in a.set.split(","):
            nv, _, skill = entry.partition(":")
            name, _, value = nv.partition("=")
            options.append((name, value, skill or None))
    only = {s for s in a.only.split(",") if s}
    if not a.list and not (a.exe and a.jar and a.root):
        ap.error("--exe, --jar and --root are required unless --list")
    if not a.list:
        os.makedirs(a.root, exist_ok=True)
    summary = os.path.join(a.root, "summary.txt") if a.root else None
    judged = (open(summary, encoding="utf-8").read().splitlines()
              if summary and os.path.exists(summary) else [])
    # One slot per scheduled cell, in schedule order: a SKIP or a verdict once known, None while
    # the cell runs or waits. summary.txt holds the known slots, rewritten after every cell.
    lines = []
    tasks = []
    runnable = 0
    for tag, tag_name, assignments, skill, stem, cell_env, cell_extra, ed, squad, star in plan(
            options, option_sets, coverage_cells, a.editions.split(","), only):
            if squad is None:
                lines.append(f"SKIP {tag} (no {ed} squad fields {skill})")
                print(lines[-1], flush=True)
                continue
            runnable += 1
            if a.list:
                print(f"CELL {tag} {squad}" + (f" +{star}" if star else ""))
                continue
            env = dict(os.environ)
            if assignments:
                env["FFB_GAME_OPTIONS"] = assignments
            env.update(cell_env)
            root = os.path.join(a.root, f"{stem}_{ed}")
            # U4.3: the Rust run's coverage JSON (step ids run, report kinds, events) per cell, the
            # evidence that a cell fields its mechanic (ffb-parity main.rs FFB_COVERAGE_JSON).
            os.makedirs(root, exist_ok=True)
            env["FFB_COVERAGE_JSON"] = os.path.join(root, "coverage.json")
            # Resumable: a cell already judged in an earlier, interrupted run is kept.
            done = next((l for l in judged if l.startswith(f"{tag} {squad}: ") and "PARITY:" in l), None)
            if done:
                lines.append(done)
                print(done, flush=True)
                continue
            cmd = [sys.executable, "-I", os.path.join(HERE, "gate.py"), "--exe", a.exe, "--root", root,
                   "--mask", a.mask, "--n", a.n]
            if a.seeds == "map":
                # User, 2026-12-21: every game its own seed, the same on every run -- the cell's
                # range from the suite seed map (scripts/seed_map.py, looked up by the cell tag).
                sys.path.insert(0, HERE)
                import seed_map
                cmd += ["--seeds", seed_map.seeds_str("options", tag)]
            elif a.seeds:
                cmd += ["--seeds", a.seeds]
            extra = (a.extra + (f" {cell_extra}" if cell_extra else "")
                     + (f" --home-star {star}" if star else "")).strip()
            if extra:
                cmd += ["--extra", extra]
            cmd += [f"PARITY_CP={a.jar}", f"{ed}:{squad}"]
            lines.append(None)
            tasks.append((len(lines) - 1, f"{tag} {squad}", cmd, env))
    if a.list:
        print(f"CELLS {runnable}")
        return

    lock = threading.Lock()

    def write_summary():
        # Written after every cell so an interrupted run resumes (and cert_tally can read it live).
        with open(summary, "w", encoding="utf-8") as fh:
            fh.write("".join(l + "\n" for l in lines if l is not None))

    def run_cell(task):
        slot, label, cmd, env = task
        # Each cell has its own FFB_PARITY_ROOT (gate.py: <root>/<cell>_<ed>/<tag>) and a fresh JVM,
        # so cells on the same squad never share a log path when they run side by side.
        p = subprocess.run(cmd, env=env, capture_output=True, text=True, errors="replace")
        verdict = next((l for l in p.stdout.splitlines() if l.startswith(("ok ", "RED "))), p.stdout.strip()[-200:])
        with lock:
            lines[slot] = f"{label}: {verdict.strip()}"
            print(lines[slot], flush=True)
            write_summary()

    # Review 2026-12-15 step 5: --workers cells at once (1 = one after the other, as before).
    with concurrent.futures.ThreadPoolExecutor(max(1, a.workers)) as ex:
        for f in [ex.submit(run_cell, t) for t in tasks]:
            f.result()
    write_summary()


if __name__ == "__main__":
    main()
