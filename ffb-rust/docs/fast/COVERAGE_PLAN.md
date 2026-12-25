# From 0 matrix hand-backs to 100 % of BB2025 (Rust-only)

Written 2026-12-25 from a read-only survey of `fast-core`. The matrix (`full.txt`, 13,612 games,
41 plain rosters, default options, no purchases) proves only what those games reach. "Done" for
§F means every step kind, skill, option, prompt, star, inducement and prayer has a native count
above zero in some comparison set, or a written reason (dead in BB2025, or proved by a unit test
only). Never Java; every set below runs with `fast-bench` alone.

## 1. What is still unported (static count, production code)

515 `Unported` returns, 130 `Recv::Unknown`, 34 `Offer::Unknown`, 17 named `Err(Unported(..))`.

**Step kinds not wired: 44 of 178** (`ffb-fast/src/steps/mod.rs` wired list; refused at
`ffb-fast-bridge/src/runner.rs` entry).

| Group | Kinds |
|---|---|
| Star special rules (20) | AllYouCanEat, AutoGazeZoat, BalefulHex, BlackInk, CatchOfTheDay, FuriousOutburst ×4, InitLookIntoMyEyes, LookIntoMyEyes, QuickBite, RaidingParty, NextStepAndRepeat, ThenIStartedBlastin + End, ThrowKeg + EndThrowKeg, Treacherous, WisdomOfTheWhiteDwarf |
| Multiple Block (7) | MultiBlockFork, BlockRollMultiple, DauntlessMultiple, DoubleStrength, FoulAppearanceMultiple, DispatchDumpOff, ApothecaryMultiple |
| Skills (5) | PileDriver, DropActingPlayer, Pro, HailMaryPass, KickoffScatterRollAskAfter (option askForKickAfterRoll) |
| Inducements and prayers (4) | Wizard, WeatherMage, ThrowARock, Prayer |
| Start of game (4) | InitStartGame, Weather, Spectators, PettyCash (before the first decision: invisible to the native-decision figure) |
| Dead in BB2025 (4) | InitKickTeamMate, KickTeamMate, KickTmDoubleRolled, EndKickTeamMate (class a, `docs/NEVER_REACHED.md`): document, do not port |

**Branches inside wired steps** (hand-back points): pass/catch/scatter ~50, init_selecting 50,
block family ~60, apothecary 21 (poison, Regeneration inducement, Pastries, Plague Doctor),
end_turn 17 (Star of the Show, zapped player, overtime, CONDITIONAL_REROLL), kickoff 18,
end_game 10 (concession, admin), movement ~37 (Consummate Professional), 34 undecided re-roll
offers. Skill/inducement paths: lightning/fireball/zap (`special_effect.rs`), inducement use
windows (`init_inducement.rs`), purchase (`buy_inducements.rs`), prayers, Riotous Rookies, trap
doors, `handle_staller`, Chomp, Squig Rage / Wisdom removal, pick-up partners.

**Game options off default**: refused at entry — five bomb options, allowBrawlerOnBothBlocks,
swoopDistance (`convert.rs`); held as unheld — the `foul_unheld` set (FOUL_BONUS,
FOUL_BONUS_OUTSIDE_TACKLEZONE, SNEAKY_GIT_BAN_TO_KO, CHAINSAW_TURNOVER, Biased Referee, Under
Scrutiny, Fouling Frenzy), Animal Savagery option off, overtime. 103 of 136 options are read on a
live BB2025 path (`docs/fast/options.md`); the core holds 19 as bits.

**State the position does not hold** (`convert.rs` refusals, each a rule not yet ported): granted
skills, carry partners, chomped / carried players, Blast It, trap doors, plague-ridden revision,
Getting Even hatred, Dodgy Snack, tracked skill enhancements, more than one mascot use, odd
bribes, teams above 32 slots.

**Mid-game entry refusals** (`runner.rs` `enter_view`: engine fields with no JSON key) vanish once
the fast core starts games itself (F12.27); they matter only for F5.4. One is a real rule gap:
the coach setting dodgeBlock.

## 2. Why the matrix cannot reach them

- `full.txt` has only mirror and cross cells of plain rosters.
- `fast_bench` forces `FFB_TEAMS_DIR=data/teams`, so skill squads (`_sk`, `_st`) cannot load.
- Stars only through process-wide `FFB_HOME_STAR` / `FFB_AWAY_STAR`.
- Option overrides (`FFB_GAME_OPTIONS`, overtime, golden goal, inducement cash) exist only in
  ffb-parity's own game path, not in the bridge's `new_oracle_game`.
- Purchases need `FFB_COVERAGE_BIAS` + `FFB_INDUCEMENT_CASH` + option `freeInducementCash`;
  the bridge never sets the option, so no wizard, mage, rock, bribe, rookie, mascot or star hire.

## 3. New comparison sets (Rust-only)

**Harness changes** (ffb-fast-bridge, plus behaviour-neutral accessors in `ffb_parity::harness_api`):

1. Matchup syntax `HOME[+star.X][@dir] AWAY[+star.Y][@dir] A-B [opts=k=v,..]`.
2. `new_oracle_game_with(seed, home, away, extra_opts)` (base options + per-job options +
   `freeInducementCash`), used by view.rs, census.rs, cache.rs.
3. `harness_api` accessors for an explicit team directory and for applying a star.
4. Flags `--coverage-bias F`, `--inducement-cash N` (set before threads start).
5. Job specs in the cache identity.
6. A generator writing `D:/ffb_fast/runs/matchups/{bias,skill,options,star,inducement}.txt`
   from the seed map blocks (star 1, skill 30001, options 40001, bias 120001).

| Set | Built from | Games (×2 agents) |
|---|---|---|
| bias | 123 mirror cells × 2, bias 1 | 492 |
| skill | 43 squads × 10, star hires, gnome 21 | ~862 |
| options | one cell per live option flipped; buy / buyRookies / sameStar / pileDriver / prayers / overtime + golden goal | ~740 |
| star | 1,640 cells × 2 | 6,560 |
| inducement | human_sk, ogre_sk mirrors + 4–6 cross pairs, cash 2M, bias 1 | ~200 |
| forced | `diff_game_with` tweak hook: concession, accept every offer, dodgeBlock | small |

Decision (mine, 2026-12-25): rare paths no set reaches (Look Into My Eyes, Treacherous, Quick
Bite, trap doors, each kick-off result, each weather) get Rust-only seed hunts **once**; the found
seeds are written to a file and stay fixed from then on, as `data/teams_skills/seed_hunts.json`
already does. Paths no seed reaches are driven by the forced set.

## 4. Coverage ledger (F5.7)

At each decision interval where the fast core was active and the comparison passed, count as
native: the old engine's step counts (`ffb_engine::step::take_step_counts()` before/after), skill
touches (`ffb_model::skill_touch::take()`, the agent's look-ahead under `suppress()`), the prompt
kind, and the options off default in that game; count the same as handed back otherwise. Cross-
check with a fast-side StepId trace behind a `ledger` feature. Output `ledger.tsv` (kind, id,
native, handed back, engine total) per run; merge all sets; compare with the denominators: 178
StepIds, 174 skills, 103 live options, prompts, reports, 63 stars, 17 inducements, 16 prayers,
11 kick-off results. Every zero needs a reason. Ledger runs are live (recordings keep no step
counts).

## 5. Ordered backlog after the matrix reaches 0

1. Harness (§3) and ledger (§4); run all sets on the current core; rank OUTs into the work list.
2. Option refusals and unheld options (small each; the options set proves them).
3. Multiple Block, all 7 steps (khemri_sk, nippon_sk, undead_sk).
4. Skills: Pile Driver + DropActingPlayer, Pro, Hail Mary; Consummate Professional; undecided
   re-roll offers and the other block re-rolls; Leader / partner injuries; stalling, Chomp,
   carried players, Blast It.
5. Pregame and inducements (F12): purchase, Riotous Rookies, prayers, trap doors, use windows
   with Wizard (lightning, fireball, zap) and the zapped player, WeatherMage, ThrowARock, mascot,
   bribes, Plague Doctor, Mortuary Assistant, Pastries, Biased Referee, staff, mercenaries.
6. Stars (F10): the 20 special steps, star skills in batches, granted skills, Wisdom and Baleful
   Hex removal.
7. Start of game and standalone start (F12.1, F12.3, F12.27).
8. End of game (concession, admin) and dodgeBlock via the forced set.
9. Mid-game entry refusals (F5.4 only).
10. F13 legal actions green on every set; then F14.1 (hand-back compiled out, all sets), F14.5
    (never-played list), F14.4 gate.
