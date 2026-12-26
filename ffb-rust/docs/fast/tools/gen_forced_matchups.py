"""Writes the forced coverage set of docs/fast/COVERAGE_STATUS.md (12-25) as a fast-bench matchup file.

    python -I docs/fast/tools/gen_forced_matchups.py [OUT_DIR]   (default D:/ffb_fast/runs/matchups)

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


if __name__ == "__main__":
    main()
