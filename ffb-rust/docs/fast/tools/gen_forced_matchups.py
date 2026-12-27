"""Writes the forced coverage set of docs/fast/COVERAGE_STATUS.md (12-25) as a fast-bench matchup file.

    python -I docs/fast/tools/gen_forced_matchups.py [OUT_DIR]   (default D:/ffb_fast/runs/matchups)
    python -I docs/fast/tools/gen_forced_matchups.py --second [OUT_DIR]

The second form writes forced2.txt and options2.txt instead (12-26; see `second()` below: the rules
the m19 ledger never reached, run with `--coverage-bias 1 --inducement-cash 2000000`).

Writes forced.txt. The set aims at the rules none of the other sets (bias, skill, options, star,
inducement, inducement_same) reach: the stars whose special skills had no hit in the merged ledger
(Treacherous, Look Into My Eyes, Multiple Block, Kick Team-Mate, Quick Bite, Pile Driver, ...),
each fielded on one side of a cross, and two skill-squad cells (Multiple Block, Pile Driver).
Every line is `HOME[+star.X] AWAY[+star.Y] A-B`
(crates/ffb-fast-bridge/src/jobs.rs). Run with `--coverage-bias 1`.

The seeds come from one Rust-only hunt (12-25, cov13_forced_hunt): 40 seeds a cell in the unused
upper part of the seed map's `options` block, 45001-45360, the same on every run. They are fixed
here and never re-hunted.

Reads and runs nothing.
"""
import os
import sys

OUT = sys.argv[1] if len(sys.argv) > 1 else "D:/ffb_fast/runs/matchups"

# (home, away): the rules aimed at, home / away.
CELLS = [
    ("lizardman+star.boa_kon_ssstriktr", "skaven+star.hakflem_skuttlespike"),  # Look Into My Eyes / Treacherous
    ("nurgle+star.guffle_pusmaw", "underworld_37844+star.grak_and_crumbleberry"),  # Quick Bite / Kick Team-Mate
    ("dwarf+star.grim_ironjaw", "khemri+star.gretchen_w_chter"),  # Multiple Block / Incorporeal
    ("high_elf+star.gloriel_summerbloom", "wood_elf+star.roxanna_darknail"),  # Shot to Nothing / Slashing Nails
    ("skaven+star.glart_smashrip", "halfling+star.jordell_freshbreeze"),  # Frenzied Rush / Steady Footing
    ("undead+star.ivan_the_animal_deathshroud", "ogre+star.josef_bugman"),  # Strip Ball / Taunt
    ("underworld+star.fungus_the_loon", "nurgle+star.lord_borak_the_despoiler"),  # Whirling Dervish / Leader
    # The squad directory named (12-26): without it the two cells were plain jobs and played the
    # lineman fallback team (their seeds were hunted on those lineman games; kept as they are).
    ("khemri_sk@data/teams_skills", "undead_sk@data/teams_skills"),  # Multiple Block squads
    ("old_world_alliance_treeman_sk@data/teams_skills", "old_world_alliance_treeman_sk@data/teams_skills"),  # Pile Driver
]
FIRST = 45001
PER_CELL = 40


def main():
    lines = []
    for i, (home, away) in enumerate(CELLS):
        a = FIRST + i * PER_CELL
        lines.append(f"{home} {away} {a}-{a + PER_CELL - 1}")
    path = os.path.join(OUT, "forced.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    print(f"{path}: {len(lines)} cells")


# --- the second forced set (12-26, `--second`) ---------------------------------------------------
# Written by `python -I docs/fast/tools/gen_forced_matchups.py --second [OUT_DIR]`: forced2.txt and
# options2.txt only (forced.txt and every other file stay as they are: the other lanes read their
# recordings). Both are run with `--coverage-bias 1 --inducement-cash 2000000` (the coverage
# buyer: wizards, prayers when their maximum allows, kegs, ...) and the cache D:/ffb_fast/cache2.
# The rules aimed at are the ones the m19 ledger had never reached or reached only a few times
# (docs/fast/COVERAGE_STATUS.md). Seeds: fixed ranges in the unused upper part of the seed map's
# `options` block (forced2 from 46001, options2 from 47001), the same on every run.
SKD = "@data/teams_skills"
CELLS2 = [
    # Quick Bite (StepCatchScatterThrowIn pushes the QuickBite sequence when the catcher stands next
    # to an opposing Guffle): Guffle against passing teams, and on both sides.
    ("nurgle+star.guffle_pusmaw", "high_elf", 30, "Quick Bite v high elf"),
    ("nurgle+star.guffle_pusmaw", "elf", 30, "Quick Bite v elf"),
    ("nurgle+star.guffle_pusmaw", "nurgle+star.guffle_pusmaw", 30, "Quick Bite both sides"),
    # Look Into My Eyes (the heuristic weights it up under the coverage bias).
    ("lizardman+star.boa_kon_ssstriktr", "human", 30, "Look Into My Eyes"),
    # Bounding Leap declared (Rowana Forestfoot).
    ("gnome+star.rowana_forestfoot", "dwarf", 20, "Bounding Leap"),
    # Zap on Stunty players, the wizard bought by the coverage buyer; Stunty squads both sides.
    (f"halfling_sk{SKD}", f"goblin_sk{SKD}", 20, "wizard on Stunty"),
    (f"snotling_sk{SKD}", f"halfling_sk{SKD}", 20, "wizard on Stunty, Riotous Rookies"),
    # I'll Be Back (Kreek's first send-off for his secret weapon is ignored).
    ("skaven+star.kreek_rustgouger", "dwarf", 20, "I'll Be Back"),
]
FIRST2 = 46001
# Fixed-range cells after the run of CELLS2 (home, away, first, last, label). Quick Bite: the 30-seed
# cells above never reached the QuickBite step; the hunt r1_hunt_qb (46301-46600, 12-26) reached it
# at seed 46492 (heuristic) and the quick-bite branch of the catch about once in 10 heuristic games.
FIXED2 = [
    ("nurgle+star.guffle_pusmaw", "nurgle+star.guffle_pusmaw", 46401, 46500, "Quick Bite hunt range"),
]
# Cells with harness-forced actions (ffb-fast-bridge src/forced.rs, the `harnessForce` option):
# rules no agent plays. No agent casts Zap (the Random agent's coverage spell is a Fireball), and
# none buys Josef Bugman, Bretonnian Pastries or a second Riotous Rookies (home, away, first, last,
# forced actions[,more options], label). FORCE_VERSION is forced.rs `VERSION` (the option value
# names the recordings; the bridge refuses another version).
FORCE_VERSION = 3
FORCED2 = [
    ("human", "orc", 46601, 46640, "zap", "the wizard's Zap"),
    # The pastries' maximum is 0 unless set (the engine sets 5 for local games only).
    ("dwarf", "human", 46641, 46660, "bugman+pastries,inducementBretonnianPastriesMax=1",
     "Josef Bugman, Bretonnian Pastries"),
    ("snotling", "ogre", 46661, 46680, "rookies2+bugman", "two Riotous Rookies (Low Cost Linemen), Josef Bugman"),
]

# options2: the options no set had flipped (m19 ledger, 55 of 103). Every option named in `opts=`
# counts in the ledger; the values here are off the default and keep the game playable.
COSTS = ("inducementAposCost=80000,inducementBretonnianPastriesCost=10000,inducementBribesCost=90000,"
         "inducementBribesReducedCost=40000,inducementChefsCost=250000,inducementChefsReducedCost=90000,"
         "inducementExtraTrainingCost=90000,inducementMortuaryAssistantsCost=90000,"
         "inducementPlagueDoctorsCost=90000,inducementKegsCost=40000,inducementMascotCost=20000,"
         "inducementMercenariesExtraCost=20000,inducementMercenariesSkillCost=40000,"
         "inducementPrayersCost=40000,inducementRiotousRookiesCost=90000,inducementWizardsCost=140000,"
         "inducementBiasedRefCost=110000,inducementBiasedRefReducedCost=70000,"
         "inducementTempCheerleaderCost=10000,inducementPartTimeCoachCost=10000,"
         "inducementWeatherMageCost=20000,inducementJosefBugmanCost=90000,inducementDummy=10000")
MAXES = ("inducementAposMax=1,inducementBretonnianPastriesMax=2,inducementBribesMax=2,"
         "inducementBribesReducedMax=4,inducementChefsMax=2,inducementChefsReducedMax=2,"
         "inducementExtraTrainingMax=3,inducementMortuaryAssistantsMax=2,inducementPlagueDoctorsMax=2,"
         "inducementKegsMax=3,inducementMascotMax=2,inducementMercenariesMax=3,inducementPrayersMax=3,"
         "inducementRiotousRookiesMax=3,inducementStarsMax=1,inducementStaffMax=1,"
         "inducementWizardsMax=2,inducementBiasedRefMax=2,inducementBiasedRefReducedMax=2,"
         "inducementTempCheerleaderMax=3,inducementTempCheerleaderTotalMax=10,"
         "inducementPartTimeCoachMax=2,inducementPartTimeCoachTotalMax=6,inducementWeatherMageMax=2,"
         "inducementJosefBugmanMax=2")
OPTIONS2 = [
    # The costs (special-rule inducements: Masters of Undeath, Favoured of Nurgle).
    (f"necromantic_sk{SKD}", f"nurgle_sk{SKD}", 20, COSTS, "inducement costs"),
    # The maximums (Low Cost Linemen, Bribery and Corruption, Master Chef keyword); prayers bought.
    (f"snotling_sk{SKD}", f"halfling_sk{SKD}", 20, MAXES, "inducement maximums"),
    # Both, on the Stunty / Bribery and Corruption cross (wizards, prayers, trap doors).
    (f"goblin_sk{SKD}", f"undead_sk{SKD}", 20, COSTS + "," + MAXES, "inducement costs and maximums"),
    (f"human_sk{SKD}", f"orc_sk{SKD}", 10, "mvpNominations=2,turntime=120", "mvpNominations, turntime"),
    (f"human_sk{SKD}", f"human_sk{SKD}", 10, "maxPlayersOnField=10", "maxPlayersOnField"),
    (f"human_sk{SKD}", f"human_sk{SKD}", 10, "minPlayersOnLos=2", "minPlayersOnLos"),
    (f"human_sk{SKD}", f"human_sk{SKD}", 10, "maxPlayersInWideZone=1", "maxPlayersInWideZone"),
    (f"human_sk{SKD}", f"human_sk{SKD}", 10, "overtime=true,overtimeKickOffResults=blitz", "overtime blitz"),
    (f"human_sk{SKD}", f"human_sk{SKD}", 10, "overtime=true,overtimeKickOffResults=solidDefence", "overtime solid defence"),
    (f"human_sk{SKD}", f"human_sk{SKD}", 10, "overtime=true,overtimeKickOffResults=blitzOrSolidDefence", "overtime blitz or solid defence"),
    (f"human_sk{SKD}", f"human_sk{SKD}", 10, "overtime=true,overtimeKickOffResults=randomBlitzOrSolidDefence", "overtime random"),
]
FIRST_OPT2 = 47001


def second():
    lines, a = [], FIRST2
    for home, away, n, label in CELLS2:
        lines.append(f"{home} {away} {a}-{a + n - 1}   # forced2 {label}")
        a += n
    for home, away, lo, hi, label in FIXED2:
        lines.append(f"{home} {away} {lo}-{hi}   # forced2 {label}")
    for home, away, lo, hi, force, label in FORCED2:
        names, _, rest = force.partition(",")
        extra = f",{rest}" if rest else ""
        lines.append(f"{home} {away} {lo}-{hi} opts=harnessForce={names}@{FORCE_VERSION}{extra}   # forced2 {label}")
    opts, a = [], FIRST_OPT2
    for home, away, n, o, label in OPTIONS2:
        opts.append(f"{home} {away} {a}-{a + n - 1} opts={o}   # options2 {label}")
        a += n
    for name, ls in (("forced2.txt", lines), ("options2.txt", opts)):
        path = os.path.join(OUT2, name)
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(ls) + "\n")
        print(f"{path}: {len(ls)} cells")


# --- the third forced set (12-27, `--third`) -----------------------------------------------------
# Written by `python -I docs/fast/tools/gen_forced_matchups.py --third [OUT_DIR]`: forced3.txt only
# (every other file stays as it is). Run with `--coverage-bias 1 --inducement-cash 2000000` and the
# cache D:/ffb_fast/cache2, as forced2. The rules aimed at are the ones the m29 ledger (with the
# report evidence of the skills, `ledger::skill_evidence`) never saw run natively
# (docs/fast/COVERAGE_STATUS.md, 12-27). Seeds: the fixed range 48001-48400 in the unused upper
# part of the seed map's `options` block (bias/skill/star/full have blocks of their own; options
# 40001-40500, inducement 40601-40710, forced 45001-45360, forced2 46001-46680, options2
# 47001-47140), the same on every run.
CELLS3 = [
    # Look Into My Eyes (ported 12-27): Boa Kon'ssstriktr against ball carriers that stand still.
    ("lizardman+star.boa_kon_ssstriktr", "human", 40, "Look Into My Eyes v human"),
    ("lizardman+star.boa_kon_ssstriktr", "dwarf", 40, "Look Into My Eyes v dwarf"),
    ("amazon+star.boa_kon_ssstriktr", "orc", 20, "Look Into My Eyes v orc"),
    # Right Stuff with a single-die skill re-roll (Puggy Baconbreath's Halfling Luck) on throwing
    # teams.
    ("halfling+star.puggy_baconbreath", "dwarf", 30, "Right Stuff, Halfling Luck (halfling)"),
    ("old_world_alliance_ogre+star.puggy_baconbreath", "human", 30, "Right Stuff, Halfling Luck (ogre)"),
    # The jump's dialogs: Griff Oberwald's and Jordell Freshbreeze's Leap (Swift as the Breeze).
    ("human+star.griff_oberwald", "dwarf", 25, "Jump, Griff Oberwald"),
    ("halfling+star.jordell_freshbreeze", "dwarf", 25, "Jump, Jordell Freshbreeze"),
    ("elf+star.jordell_freshbreeze", "undead+star.grak_and_crumbleberry", 20, "Jump, Jordell v Grak"),
]
FIRST3 = 48001


def third():
    lines, a = [], FIRST3
    for home, away, n, label in CELLS3:
        lines.append(f"{home} {away} {a}-{a + n - 1}   # forced3 {label}")
        a += n
    assert a - 1 <= 48400, a
    path = os.path.join(OUT3, "forced3.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    print(f"{path}: {len(lines)} cells, seeds {FIRST3}-{a - 1}")


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--second":
        OUT2 = sys.argv[2] if len(sys.argv) > 2 else "D:/ffb_fast/runs/matchups"
        second()
    elif len(sys.argv) > 1 and sys.argv[1] == "--third":
        OUT3 = sys.argv[2] if len(sys.argv) > 2 else "D:/ffb_fast/runs/matchups"
        third()
    else:
        main()
