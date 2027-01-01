# Fast core: coverage status (2026-12-25)

The first run of the coverage sets of [COVERAGE_PLAN.md](COVERAGE_PLAN.md) on the fast core of
branch `fast-core-runs` (= `fast-core` at f91789c5c plus the harness of this page). Each set was
played once, live, in ledger mode (`--ledger`: no cache, both engines play every game), with
`--agent both --threads 4`. The machine was shared with another 12-thread run, so the wall
times are not speed figures.

## m38 certified (12-30, lane S)

The m38 certificate: [CERTIFICATION.md](CERTIFICATION.md), `docs/fast_cert_manifest.json`.

- Source `9f89c0b37` (fast-core-start). Exes `D:/ffb_fast/m38b.exe` (profile fast, sha256
  `04104175…fdf4c6`) and `D:/ffb_fast/m38b_debug.exe` (debugopt, `cc301de7…11d6a7`).
- One script, `docs/fast/tools/cert_m38.sh`, two copies on disjoint set lists into
  `D:/ffb_fast/cert_m38b`, cache `D:/ffb_fast/cache_m38_cert` (copied from `cache_m37`, 100 %
  hits). All 59 sets passed: the 6 source checks, the 2 unit suites, 37 release `--diff` sets,
  8 debug `--diff` sets, 2 fast paths, 4 self-play runs.
- Totals, release `--diff`: 36,399 games, 26,320,726 decisions, 0 differences, 0 panics, 0 OUTs,
  248 STOPs (all stated: the engine random agent's skill loops in t_* sets, fo's 64 no-prompt
  ends), oracle 24,450,597 equal of 24,450,597, missing 0, extra 0, early stops 6,344,143 with
  0 wrong. Debug `--diff`: 3,872 games, 2,351,215 decisions, 0 differences, 0 panics, no
  assert. Coverage columns over both: listed 28,259,693, input (purchases) 56,902, truncated
  (Mvp) 470, unsupported 0, overflow 0, bad code 0, no-inverse 0, out of sync 0.
- Self-play (wide 10,200 and f1 720, release and debug): 21,840 games, 4,820,118 decisions, 74
  not over, all the two Java stalls (50 punts into the crowd, 24 JD-002 referee), 0 refused.
- Found by the certification (first pass on `m38.exe` / `m38_debug.exe` from `2cc397d0d`, fault
  finding only):
  - the class-a assert at Intensive Training's held skill, reached by `legal()` trials in the
    debug sets: `t_dbg_zap2` 22 panics (human v orc seed 944810, decision 2), `t_dbg_lashmate` 6
    (lizardman+glotl_stop v human seed 945544). Fixed in `9f89c0b37` (class d, citing the Java
    dialog; unit test).
  - The script passed both sets (exit 0). Fixed in `5c700f82b` (`--cert` fails on differences and
    panics; a verdict per set; `rescan`, which flipped no other set).
  - The candidate list for the same pattern (class-a `debug_assert!(false)` a trial can reach
    from a command): 12 decision sites and 3 post-die sites in command-reached functions, read
    one by one, none reachable with a code a lister varies. The debug exe with the oracle on
    inducement 200, options2 280, forced3 460 and skill_dir 862 (every code tried): 0
    differences, 0 panics, 0 missing / extra.
- The release sets of the first pass (all 41) were clean too; none of their results is in the
  certificate.

## 12-29 The measurement hole closed (lane S, after m37)

What `legal()` gives no list for is now counted and fails a certification run:
- `fast-bench --diff --cert` appends `LEGAL-COVERAGE decisions= listed= unsupported= overflow=
  input=` and `LEGAL-UNLISTED` lines to `summary.txt`, and exits non-zero (a panic: the fast crates name no process API) with a `FAIL` line when a
  decision has no list (unsupported or overflow). `input` is the purchase at BuyInducements, a
  game-start input like the roster (not a listed decision, not a failure).
- `fast-bench --selfplay --cert` fails (non-zero exit) on any end other than "over" and the engine's
  own stalls (the referee's JD-002; a throw-in from inside the pitch after a punt into the
  crowd, where Java's ThrowInMechanic throws), and on a start error.
- Debug builds assert in `Machine::apply_command` that no command is refused after it drew a
  die (a post-die site classed d).
- `cert_table.py` shows unsupported, overflow and input (purchases); `cert_m37s.sh` runs the
  wide self-play (`docs/fast/matchups/m37s_selfplay_wide.txt`: 10,200 games, store_a's three
  lines and the 36 bb2025 mirrors), release and debug, with `--cert`. `FFB_COVERAGE_BIAS`
  steers the engine agents only: a biased and a plain self-play played the same 10,200 games.
  The uniform and by-kind picks never leave the set-up (all 10,200 games capped at 20,000
  decisions in Setup), so the guided pick is the only usable one.
- `unported_sites.py --check` prints how many class-d decision sites may follow a die
  (`--d-after-die` lists them, `--strict-d` fails on any). 88 at first; the hand rows
  "before any die" (apothecary, block_roll, pushback, pick_up, apply_kickoff_result) and
  resolved call edges per function bring it to 52. The tool then drops calls in blocks or arms
  that end in `return` before the site (27 left), and the 27 were read by hand: 26 are refused
  before any die (other match arms, helpers called first, two never reached) and carry a tsv
  reason; one was real. Shadowing refused a failed roll that a re-roll could follow after the
  d6; it now refuses that answer before the die (`failed_roll_stands` reads the position only).
  `--check --strict-d` passes: 0 left.

The lists filled:
- MVP: the sets of exactly k = min(mvpNominations, eligible) players, the dialog's answers
  (StepMvp.java, `DialogPlayerChoiceParameter(..., maxSelects, maxSelects)`); other sizes are
  `client_never_sends`. Past 17 eligible (C(18,6) > CAP) the list holds the first CAP sets in
  the set order, marked `LegalBuf::truncated()` (every listed code legal, every unlisted set
  of that size legal too; the choice moves SPP only); `--cert` takes it at Mvp only, its own
  coverage column "truncated".
- BuyInducements: the fast step refuses a purchase that costs more than the team's available
  gold, as Java's `handleTeamInducements` throws (StepBuyInducements.java:179-183).
- Player sets with no plain code (five or more players over slots 0-11 and 20-31): the
  indexed form (`legal::PLAYERS_INDEXED`, a side table in `LegalBuf`; SEARCH_API).
- A punt into the crowd (StepPuntDirection's touchback throw-in from the punter's square): the
  throw-in rolls its direction die and waits, as Java does before it throws (dark_elf mirror
  seed 991685 had stopped "unported CatchScatterThrowIn").
- InitSelecting: a THROW_TEAM_MATE / KICK_TEAM_MATE declaration with nobody declared, no pass
  state and no stalling mark is tried again (it had been left out as refused; the debug
  self-play met 338 games where it is accepted, chaos_pact, gnome, goblin, halfling and ogre
  mirrors).

Input column, per set (the BuyInducements decisions that move from "unsupported"): forced2
1,520; skill_dir 444; star 12,832; full 19,616; forced 1,280; forced3 920; options 80;
options2 560; inducement 400; inducement_same 40; scenes 144; bias 0.

Two post-die refusals the debug self-play found (the new assert), fixed by refusing before the
re-roll's die when the step could wait again after it:
- MoveDodge, an unrecorded re-roll source (a skill name) then the Arm Bar choice of two Arm Bar
  opponents (chaos mirror 990665, chaos_ogre mirror 991027): `arm_bar_wait_possible`.
- Jump, an unrecorded source then the Diving Tackle / free-skill wait (dwarf v human 970687,
  old_world_alliance_ogre mirror 995121): `wait_possible_after_roll`.

**No engine inverse (the eng check's hole).** The eng run (`--legal-bridge 1
--legal-engine-selfplay --agent random`, f1_matchups18, 720 games) had 2,633 listed codes it
could not give the engine. All of them were inverses missing from `legal_bridge::candidates()`
for kinds `runner::action_of` already maps: Mvp, ArgueTheCall (one player and the list),
Bribes (one and the list), PickMeUp, the kick-off Charge / Solid Defence choice, Dwarfen Wisdom,
Shadowing / Tentacles, Animal Savagery, Blood Lust, Punt, punt to the crowd, Safe Pair of
Hands, Hit and Run, Trickster, Swoop, Raiding Party, Foul, Throw Team-Mate, Wisdom's skill,
the Getting Even keyword and the Raise Dead position. None was client_never_sends and none was
a fast-only code. With them added: "no engine inverse 0" over 152,627 codes played. Under
`--cert` an engine self-play now fails on any code without an engine command (the allowed list
is empty), on a fast core out of sync, or on a fast-core fault.

The same run found one fast-core fault: a dump-off by a player of the ACTIVE team (black_orc v
dark_elf 61559: a block on a team-mate who holds the ball and has Dump-Off). DumpOffBehaviour
checks no team. The fast Pass sequence's dump-off is ported for the opposing defender only, and
its listed USE_SKILL then hit pass_steps' "a pass the fast core never starts" after the list's
early stop. `dump_off::command` now refuses that answer before any die (class d), with a test.
Settled (12-30): it is client_never_sends, one step earlier.
- A probe showed what happened in 61559. Dark elf 36 (away, the active team) declared a BLOCK
  on his own team-mate 38, who held the ball and has Dump-Off.
- The fast list offered that BLOCK, because the InitBlocking lister listed every player on the
  pitch.
- The existing engine takes it: it offers the dump-off, and on yes plays the team-mate's pass
  (DumpOffBehaviour checks no team).
- The Java client never sends it. It blocks only a player `BlockLogicExtension.isBlockable`
  accepts: `isValidBlitzTarget` needs `game.getTeamAway().hasPlayer(player)`, an opponent from
  the client's side (BlockLogicExtension.java:202-216). The other way a team-mate is hit,
  Animal Savagery's lash-out, pushes no block sequence (no DumpOff step).
- Why getTeamAway() means "opponent" in the client: each client's model has its own coach as
  home. The server sends the away coach a transformed game (ServerCommunication.java:568,
  `sendAwaySession(gameState, gameStateCommand.transform())`). `Game.transform` swaps the
  teams, the turn data and `homePlaying` (Game.java:658-666).
- The list now drops a BLOCK naming a team-mate (`legal::client_never_sends`, unit test
  `a_block_target_is_an_opponent_only`). The dump-off refusal stays, as the answer that only
  follows such a block.
- The diff runs never showed it because the engine-side agents (random, heuristic) pick block
  targets among opponents. Only the engine self-play, which plays the fast list's own codes,
  sent one.
- After the change: eng f1 under `--cert` gives no engine inverse 0 and out of sync 0, with 715
  games over. The 5 "engine without prompt" games (black_orc v dark_elf 61522, 61524, 61540,
  61550, 61553) all end on `Away PuntToCrowd { punt_to_crowd: true }`: the punt stall below.
  forced2 is unchanged (0 differences, agent misses 0).

The same rule checked on every target declaration the listers make (12-30). Only the
InitBlocking BLOCK named a team-mate; it is fixed above.

| Declaration | Lister (legal.rs) | Target side listed | Client check |
|---|---|---|---|
| BLOCK at StepInitBlocking | the InitBlocking arms | opponents (was: anybody) | `BlockLogicExtension.isBlockable`: opponent |
| BLOCK at a declared player's wait (StepInitSelecting) | the trial arm | opponents | the same |
| Block declaration with defender (ACTIVATE_BLOCK) | `activations` / `activations_trial`, `block_target` | adjacent blockable opponents | the same |
| Blitz target (SELECT_PLAYER at StepSelectBlitzTarget) | `blitz_targets` | the blitzer himself or a valid opponent | `SelectBlitzTargetLogicModule` / `isValidBlitzTarget` |
| Multiple block targets (MULTI_BLOCK) | `multi_blocks`, `block_target` | opponents | `SynchronousMultiBlockLogicModule` (`isBlockable`) |
| Foul (FOUL at InitMoving or InitFouling; the Foul composite) | `foul_target`, `target_side` | downed opponents | the foul state: opponent |
| Gaze, Stab, Breathe Fire, Chainsaw, Chomp, Projectile Vomit, Flashing Blade, Kick 'Em, Vicious Vines, bomb, keg (ACTIVATE_WITH_TARGET) | `composite_side` / `target_side` = opponent | opponents | `GazeLogicModule` (actor team != victim team), `isBlockable` for the block alternatives |
| Pass, hand-off, Throw/Kick Team-Mate (ACTIVATE_WITH_TARGET, PASS, HAND_OFF) | `target_side` = team-mate | team-mates | Java targets a team-mate: left as is |
| All You Can Eat bombs | any side | anybody | the agents aim at team-mates too; left as is |

**The two engine stalls of the self-play are Java's, and the existing engine stalls the same
way.**
- *Punt into the crowd* (43 games, dark_elf mirror). Java: StepPuntDirection (bb2025) with
  `outOfBounds` publishes THROW_IN at `fieldModel.getBallCoordinate()`
  (StepPuntDirection.java:123-131), the punter's interior square. StepCatchScatterThrowIn rolls
  the direction die, then `ThrowInMechanic.interpretThrowInDirectionRoll`
  (mechanics/bb2025/ThrowInMechanic.java:22-52) handles edge squares only and throws
  `IllegalStateException("Unable to determine throwInDirection.")` at :52. The existing Rust
  engine reaches the same square and stalls there: its throw-in step spends the die and
  returns without progress, the JD-001 guard (`step/bb2025/shared/step_catch_scatter_throw_in.rs`
  :736-761). Checked both ways:
  - The eng run: 7 punts to the crowd, each "engine without prompt" with the fast core's list
    empty and in sync.
  - A forced diff (`harnessForce=puntcrowd@3`, dark_elf mirror 998001-998030, 60 games):
    6 punt-to-crowd answers, 0 differences, 0 STOPs.

  **Java-defect candidate for the user (like JD-001, a second way in):** a punt into the crowd
  throws in from an interior square, and stock Java stalls on it. JD-001's fix flag
  (`punt_distance_clears_out_of_bounds`) does not cover this path.
- *Referee* (12 games, goblin mirror): JD-002, a foul on a Ball & Chain player.

**What the self-play reaches** (c8, the wide list, 10,200 games, guided pick). Decisions were
made at 67 waiting steps. Action kinds never played: SELECT_SKILL, RAIDING_PARTY_TARGET,
USE_SINGLE_BLOCK_DIE, USE_MULTI_BLOCK_DICE, ACTIVATE_SKILL_MOVE, FOUL (a foul is declared with
its target), USE_INDUCEMENT, ACKNOWLEDGE, SELECT_WEATHER, WIZARD_SPELL, BUY_INDUCEMENTS (the
purchase is a start input), PRAYER_CHOICE, MULTI_BLOCK, BLOCK_CHOICE_FOR_TARGET,
RE_ROLL_FOR_TARGET, USE_HATRED, FURIOUS_OUTBURST_SQUARE, INTERCEPT_WITH_SKILL,
RE_ROLL_MODIFIER_CHOICE, KICKOFF_RESULT_CHOICE, DWARFEN_WISDOM_CHOICE.
- Why: the list is mirrors of fixed rosters with no stars, no inducements and no overtime.
- Those kinds are covered by the diff sets, not by this job. Each kind maps to a set where the
  agents play it (12-30, c9, `legal.txt` AGENT-KIND lines):

| kind | set that plays it (count) |
|---|---|
| 50 SELECT_SKILL | forced2 (94) |
| 51 RAIDING_PARTY_TARGET | star (100) |
| 53 USE_SINGLE_BLOCK_DIE | forced |
| 54 USE_MULTI_BLOCK_DICE | forced2 (6) |
| 55 ACTIVATE_SKILL_MOVE | wisdom_forced |
| 56 FOUL | options2 |
| 64 USE_INDUCEMENT, 65 ACKNOWLEDGE, 66 SELECT_WEATHER, 67 WIZARD_SPELL, 68 BUY_INDUCEMENTS, 69 PRAYER_CHOICE | forced2 (3,388 / 687 / 833 / 1,520 / 1,520 / 176) |
| 80 MULTI_BLOCK, 81 BLOCK_CHOICE_FOR_TARGET | options2 |
| 82 RE_ROLL_FOR_TARGET | forced |
| 90 FURIOUS_OUTBURST_SQUARE | star (50) |
| 91 INTERCEPT_WITH_SKILL | star (4) |
| 100 KICKOFF_RESULT_CHOICE | options2 |
| 101 DWARFEN_WISDOM_CHOICE | forced2 (160) |
| **83 USE_HATRED** | **no set.** No list held it: StepBlockRoll takes it, but the lister never listed it, so the agents never sent it, and neither did the self-play or the oracle (the oracle uses the same lister). Fixed 12-30: the BlockRoll lister lists it when the dialog offers it (`block_roll::hatred_offered`: the attacker holds Hatred unused, a Skull among the dice, the defender carries a hated keyword; Java `evaluateHatredAvailability` and DialogBlockRollPropertiesHandler :99-100), unit test `a_block_roll_lists_the_hatred_re_roll`. The dwarf roster holds Hatred. A first cut (c10) listed it for every block, as the step takes it from anyone: the wide self-play then played it by non-holders and stopped at a Pushback with nothing listed (amazon mirror 990195); for a player without the dialog's offer it is client_never_sends. |
| **92 RE_ROLL_MODIFIER_CHOICE** | **no set.** Listed at StepJump for Swift as the Breeze, but no roster or star in `data/` holds that skill (only `skills/mixed_skills.json`), so no fielded team can reach it. (12-30) Covered by the unit test `steps::jump::tests::the_modifier_choice_is_listed` (the list and the command from bb2025 StepJump; direct list = oracle, the trial accepted); noted in `docs/fast/ACCEPTED_CODES.md`, the table of accepted-but-unlisted codes (`docs/fast/tools/accepted_codes.py --check`, in the cert script). |
- `selfplay.txt` prints `SELFPLAY-STEP-ALL`, `SELFPLAY-KIND` and `SELFPLAY-KIND-NEVER` lines
  for it.

Wide self-play, c5 (10,200 games each): release guided, release biased, debug biased: 10,145
over, 43 "empty list CatchScatterThrowIn" (dark_elf punts to the crowd), 12 "empty list
Referee"; SELFPLAY-CERT ok, 0 panics.

## 12-30 m37 r18: the player table is fixed for the game (lane T, the strict split)

Everything a game changes about its players is now the position's (`players::Players`). The
table a game starts with stays its table to the end; no step makes a new one, and there are no
table versions.

- What moved into the position:
  - steps 3 / 3b: the raise cells, and each slot's form behind one checked setter;
  - step 4: the grants (a tracked holder's, Wisdom);
  - step 5: the prayers' enhancements and Intensive Training's skill (temporaries); their forms
    are appended to the table's form store in the pre-game (`append_forms`, no lock on the
    read path, a copy made before an append valid for ever);
  - step 7: a hire, a rookie and a double hire's removal. Each is a virtual base of the store,
    one per origin (team, candidate, a mercenary's extra skill: `players::origin`). The raise
    slots, the zap entries and each slot's metadata (categories, trainable, hire kind and name)
    are read by origin. `REMAKE` is gone.
- Hash (`state_hash.rs`): the raise slots in the first word; one word when every slot reads his
  own table player and no zap is held; else a mask word, the changed slots' keys and the zap
  entries. Equality reads the same keys. Costs: SEARCH_API.md "Sizes and costs".
- Codec: a virtual base is an escape byte and its origin, so every older cache entry reconverts.
- The legal-list format and the action codes did not change.
- Found on the way: `apothecary::raise_player` read the table's raise slot, wrong once a hire
  moved it (6 Apothecary OUTs in forced2 on the first step-7 gate; fixed before the commit).
- The purchase input of a standalone start (lane S, `buy_inducements::buy`) goes through the
  same path as the purchase command (`hire_players`, `Players::hire`).

End-of-split gate on `D:/ffb_fast/m37t_s8b.exe` (fast-core-legal with fast-core-start through
83ebf10d1 and the step-8 hash compare; the machine shared, 2-4 threads):

| job | games | differences | oracle equal / checks | notes |
|---|---|---|---|---|
| skill_dir, forced2, forced3 (`--no-cache`) | 862 / 760 / 460 | 0 | | 0 OUTs |
| lane T sets (bnc, bnc2, feed, options, fo, lashout, lashany, lashmate, zapwisdom, zap2, mercvi, mercvll; cache_m37t) | 7,720 | 0 | | 0 OUTs, all hits |
| bncrush, live46031 (oracle) | 320 / 1 | 0 | 208,117 / 208,117; 746 / 746 | early wrong 0 |
| oracle skill_dir, forced2, zapwisdom, lashout | 862 / 760 / 640 / 600 | 0 | all equal (2,069,967 checks) | early wrong 0 |
| eng_k1, eng_f1, legal / dialog skill_dir, dialog_k1 | 200 / 720 / 862 / 862 / 400 | 0 | | |
| end_skill_dir, end_forced2, end_star (`--cert`, oracle, ledger, cache_m37t) | 862 / 760 / 6,560 | 0 | 655,160; 532,762; 4,982,105, all equal | unsupported 0, overflow 0 outside the purchase input; forced2 107 MVP lists truncated (lane S's stated limit); star 1 agent miss, the known Ball & Chain path (seed 5955) |
| verify-fastpath | 18,885 | 0 mismatches | | |

- The end jobs were meant to reconvert cache_m37's recordings (keys 433d3c, 1c9e00, 673c14
  copied into cache_m37t). The merged build's engine-side keys are new (1462159a, 02150c52), so
  every game was played live by both engines and recorded into cache_m37t: a stronger check
  than a reconversion.
- Debug (`m37t_s7_dbg.exe`): forced2 760, mercvi 960, zap2 320, lashmate 600, eng_f1 720,
  bncrush 320 (oracle 208,117 equal), all 0 differences; selfplay_f1 719 over, 1 "empty list
  Referee" (as every run since r3). Debug on the merged build (`m37t_s8b_dbg.exe`): forced2 760,
  mercvi 960, 0 differences; selfplay_f1 719 over and 1 "empty list CatchScatterThrowIn"
  (black_orc v dark_elf seed 61530 after 119 decisions, the same in release). The Referee
  stop is gone; this stop came with the merge of fast-core-start (lane S's files), not with the
  split, and is handed to lane S.
- Unit suites on the merged code: ffb-fast 1,628 + source_checks + unported_sites, ffb-fast-start
  13, ffb-fast-bridge 123: all pass. UNPORTED_SITES: up to date, 745 sites.

## 12-29 After m37: four biased self-play stops, and a new certification job

Lane T found these by playing fast self-play with `FFB_COVERAGE_BIAS=1`. Lane S reproduced all
four on `D:/ffb_fast/m37.exe` and on the round-22 build, so the certified m37 has them.

| seed | matchup | stop | last action |
|---|---|---|---|
| 970370 | dwarf v human | unported MoveDodge | USE_RE_ROLL naming Break Tackle |
| 970522 | dwarf v human | overflow ApplyKickoffResult | kick-off |
| 971471 | orc v skaven | overflow ApplyKickoffResult | kick-off |
| 971503 | orc v skaven | overflow ApplyKickoffResult | kick-off |

- **The overflows** are a legal-list policy limit, not a buffer and not an engine bug.
  - `legal()` refused to list more than 1,024 Charge or Solid Defence player sets.
  - A Charge whose kicking team has all eleven players free has 2^11 = 2,048 sets. The server
    takes any of them (the d3+3 limit is only the client's).
  - The code list holds `CAP` = 16,384 codes, so it was never full. No Scratch or trial stack is
    involved.
  - Fix (`legal.rs`): every set is listed. The most a list can hold is 2,048 sets for a Charge,
    or 2 × 1,486 for a Solid Defence in its own turn mode, and both fit.
  - Test: `a_charge_of_eleven_free_players_lists_every_set` (StepApplyKickoffResult.java
    `handleCommand`), which checks the list against the oracle.
- **The MoveDodge stop**: `move_dodge.rs` `command`, the branch for a source name the payload
  does not hold. Its table row was class d (refused at the decision), and that was wrong.
  - The accept names Break Tackle (`SKILL|29`), and `recorded_source` has no value for it.
  - The re-roll itself works (the Deathroller has the skill). The re-rolled die then fails, and
    Break Tackle's modifier choice brings the dialog again.
  - Only at that second wait, after a die, was the answer unported. The early stop had accepted
    the code at its first die, so the list offered it.
  - Fix: when a modifier skill could make the step wait again (an unused Break Tackle, or an
    unused skill that ignores the dodge modifiers), such an answer is refused before any die.
    It is now a true class d.
  - The old branch is class a, with a debug assertion. The site table now has 749 sites,
    0 blocking.
  - Test: `a_re_roll_named_by_a_modifier_skill_is_refused_before_the_die`
    (StepMoveDodge.java `handleCommand`).
- **Why certification did not see them:**
  - The `--diff` sets follow the existing engine's agent. Neither engine's agent names a skill
    that is not a re-roll source, so the post-die unported never came up.
  - The oracle tries each code with the same early stop, so it agreed with the list.
  - The overflows did happen in the sets, but they were not counted. `legal.txt` has
    `unsupported` and `overflow` columns, `cert_table.py` does not print them, and the oracle
    checks only listed decisions.
  - m37 certified sets, overflowed ApplyKickoffResult decisions: forced2 10, star 7, bias 7,
    full 19, inducement 33, options 3, options2 8.
  - The m37 fast self-play runs used no bias.
- **Still not listed** (seen in the same columns; known limits, not in self-play without cash):
  - BuyInducements is unsupported (purchases; self-play buys nothing).
  - Mvp overflows with rosters bought past 16 players: forced2 120, inducement 100,
    options2 40.
  - ApplyKickoffResult is unsupported for a set without a code: forced2 14, inducement 11.

**New certification job, the biased fast self-play.** The 3,000 games of
`docs/fast/matchups/m37s_bias_selfplay.txt` (= lane T's `m37t_store_a`). Required: 0 stops on
the release build and on the debug build.

```
FFB_COVERAGE_BIAS=1 <exe> --selfplay --threads 4 --matchups docs/fast/matchups/m37s_bias_selfplay.txt --out <dir>
FFB_COVERAGE_BIAS=1 <debug exe> --selfplay --threads 4 --reps 0 --matchups docs/fast/matchups/m37s_bias_selfplay.txt --out <dir>
```

Results on the fixed build (`m37s_b2.exe` / `m37s_b2_debug.exe`): release 3,000 over, debug
3,000 over, 0 stops, 678,645 decisions, no assertion.

Also from now on, a certified set reports its `unsupported` and `overflow` decisions beside
the oracle count.

## 12-29 m37 certified

Both halves are green on source `886f5ca35`. The report for sign-off is
[CERTIFICATION.md](CERTIFICATION.md); the record is `docs/fast_cert_manifest.json`.
- Frozen exes: `D:/ffb_fast/m37.exe` (release, sha256 `35bc07a63673b29b…1aab0`) and
  `D:/ffb_fast/m37_debug.exe` (debugopt, `36de831793d6cd9e…375e1`).
- Lane S: the eleven sets with the skill echo, 24,966 games, 18,647,961 decisions. Scenes,
  wisdom_forced, setup, bc1 and rg1 add 206 games. The debug scenes and debug wisdom_forced
  ran too. Every set had 0 differences, 0 panics, 0 STOPs and 0 OUTs. The oracle had 0 missing
  and 0 extra, and the early stop gave 0 wrong verdicts. Outputs are in `D:/ffb_fast/cert_m37/`.
  `docs/fast/tools/cert_table.py` prints the table from the run directories.
- Lane T: twelve forced sets, 6,240 games, 4,297,895 decisions, 0 differences. Its 119 STOPs
  are the engine random agent's skill loops plus fo's 64 no-prompt ends. bncrush ran 320 games
  with the oracle 208,117 equal. The oracle also ran on skill_dir, forced2, zapwisdom and
  lashout, with 0 missing and 0 extra. legal, dialog, engine self-play and the debug runs were
  all clean. Outputs are in `D:/ffb_fast/runs_legal/m37t_c17_*`.
- Sites: 748, 0 blocking, early stop on by default (178 of 178 kinds). Unit tests pass on the
  candidate and on the finalize tip: ffb-fast 1,616 debug / 1,610 release, bridge 122,
  start 9.
- The harness race is fixed in `0e1ca7bba` (CERTIFICATION.md §5). `cache_m37_cert` had 0 wrong
  digests in all six keys.
- Cache consolidation: `D:/ffb_fast/cache_m37` holds the certified recordings of both lanes.
  - Sources, in order of precedence: `cache_m37_cert`, `cache_m37t`, then cache2's six r19
    keys. `docs/fast/tools/merge_cache.py` copied 56,292 recordings.
  - 862 paths were in both: cache2's copies of the echo skill_dir games. The cert copies were
    kept. 827 of cache2's differ only in an older conversion key, and 35 in a `playerIds` order
    (Pick-me-up).
  - Digest check of `cache_m37` (`check_digests.py`): 56,292 recordings, 0 wrong digests.
    By key: 1c9e00 29,224, 433d3c 14,964, 673c14 40, a7efc6 1,704, b5a2e9 6,280,
    b8325c 4,080.

## 12-27 The unported sites, inventoried (m37, in progress)

Goal of m37: remove the reason `legal()` cannot stop a trial at its first die (SPEED.md round 5
item 1): the `Flow::Unported` and refusal sites a trial can still reach after the die. Round 1
(commit `33cd57eaa`) did step 1 of the task, the inventory; nothing in the engine's behaviour or
in `legal()` changed, so m36 stays the certified build and no set was re-run.

- **`docs/fast/tools/unported_sites.py`** (`python -I`, reads `crates/ffb-fast/src` only) writes
  [UNPORTED_SITES.md](UNPORTED_SITES.md) and the generated `src/legal/early_stop.rs`; `--check`
  fails when either is stale; `--step K` lists a kind's blocking sites, `--family K1,K2,..` the
  union for a group of kinds, `--path K FILE LINE` the call chain from a kind's start to a site.
  - A site: a produced `Flow::Unported` (820), `Recv::Unknown` (141) or `Unported("..")` error
    (21), outside comments and `#[cfg(test)]` items: **982**.
  - Phase, from a call graph of the crate (names resolved conservatively; the dispatch macros and
    the driver are boundaries, a parameter to a pushed step counts at that step): **655
    post-die** (reachable from a step's `start` / `set_param` / `init_param`: they decide whether
    a trial may stop at its die), **326 decision** (only from a `command`: the trial's own
    command), 1 other.
  - Form: 265 of the post-die sites only answer a helper's `None` / `Err` / `Unknown` (they go when
    the helper is made total); 36 "undecided" helpers are listed (reroll, injury, players,
    block_roll, jump, pass_steps, ...).
  - Class: rules plus `docs/fast/tools/unported_classes.tsv` (hand rows). So far a 44, b 84,
    c 0, d 216, **unclassified 638** (576 of them post-die). The (d) rows are the decision
    refusals of action kinds a step does not read; (b) rows name a skill / property or a re-roll
    offer the fast core does not decide, or carry a hand reason. Every other row still needs its
    engine step read; the script leaves it unclassified rather than guess.
  - Per step kind: the sites of its start closure and the kinds it pushes. **Early-stop set: 24
    kinds** (clean, pushing only clean kinds): the pregame and kick-off helpers, GotoLabel,
    InitActivation, Horns, SetDefender, PickMeUp, ... None of the kinds a block, move, pass or
    the end of an action runs is in it.
  - No ported kind pushes an unported kind (the Kick Team-Mate chain is never pushed).
- **`tests/unported_sites.rs`**: the per-file counts of the source must equal the table's "Sites
  per file", so a site added or removed without regenerating the table fails the build's tests.
- **`tests/source_checks.rs`** now blanks each `#[cfg(test)]` item instead of cutting a file at
  the first one: init_selecting.rs, go_for_it.rs, end_feeding.rs, injury.rs, select.rs,
  players.rs, board.rs, machine.rs, legal.rs and bomb_steps.rs had code after a test-only item
  that the heap/format check never read. It reads it now; no violation.
- Tests (debug): ffb-fast 1,515 passed (one new: the early-stop kinds are ported), 6 ignored,
  3 + 2 source checks.

What blocks early stop, by family (`--family`, unique sites of the kinds' start closures):

| family (kinds) | sites | own / helper | recv |
|---|---|---|---|
| block: BlockRoll .. EndBlocking + the injury chain (18 kinds) | 139 | 81 / 58 | 25 |
| move: Move, MoveDodge, GoForIt, Jump, PickUp, .. EndMoving + the injury chain (19) | 131 | 80 / 51 | 21 |
| end of an action / turn: EndSelecting, EndFeeding, EndTurn, InitSelecting, .. (10) | 55 | 41 / 14 | 12 |
| team-mate throw: ThrowTeamMate .. EndThrowTeamMate + the injury chain (16) | 116 | 63 / 53 | 36 |

(The team-mate throw family matters for k1_scope: InitThrowTeamMate is 41-44 % of its `legal()`,
53.6 rolled trials a decision, SPEED.md round 5.)

The injury chain (HandleDropPlayerContext, SteadyFooting, Apothecary, CatchScatterThrowIn,
PlaceBall, FallDown, GettingEven, injury.rs) is about 50 of the block and move rows. A trial
stops early only when every entry still on its stack is in the set, and the steps that end an
action (EndMoving, EndBlocking, EndFeeding, EndSelecting, EndTurn) are on the stack of every
block and move trial and push nearly every other kind (the "pushes" column of the table): so the
three families together, about 280 post-die sites, are the first unit that pays. (A finer rule,
which entries can still run before the next decision, could shrink the unit; it needs a proof
that no goto skips the step that waits, so the plan starts with the plain rule.)

How much early stop can give (from SPEED.md round 5's probe and the m36 lineman self-play kinds,
not re-measured; ns after the die per rolled code × rolled codes per decision × the kind's share
of decisions): InitMoving's jump trials 1,168 × 4.8 × 6.1 % = 0.34 µs a decision, BlockRoll's
re-roll trials 712 × 1.1 × 37.8 % = 0.30, InitSelecting's declared trials 1,937 × 9.1 × 1.5 % =
0.26, the rest under 0.1 together: about 0.9-1.0 µs of lineman's 4.5 µs `legal()` (quiet
machine). Early stop alone would bring lineman to about 3.5 µs, not under 3: InitBlocking (34
steps before its die), Pushback (49 trials, no die) and the select list are pre-die work that
early stop does not touch.

Plan for the rest of m37:
1. Make the undecided helpers total, largest callers first (`reroll.rs` offers and uses,
   `injury.rs` `block_with_modification`, `players.rs` `derive` / `temp::apply`,
   `select::change_player_action`, `moves::update_move_squares`): each port is from the
   engine's mechanic, with unit tests from its tests; their 265 helper sites then go with them.
2. Read the remaining post-die sites of the three families against the engine steps and class
   them in `unported_classes.tsv`; (a): debug_assert + the engine's behaviour (no panic in
   release); (b): port, and add a forced matchup or position so the path is reached in a
   comparison; (c): one refusal at conversion / game start.
3. The 141 `recv` sites: a per-key list of the fast publishers (a script option) to show which
   values can arrive; a receiver whose every publisher fits is (a).
4. Use the table: a trial rule set (like `UpToThrow`) whose `Steps::tail` answers
   `Tail::Decision` once a die was drawn and every remaining entry is `early_stop` (no forwarded
   command; only for plain `trial`, not the throw snapshot or the trials that look at the stopped
   machine); debug builds also run the full trial and assert the same verdict; `--legal-oracle`
   keeps running every trial to the end.
5. For lineman under 3 µs, the pre-die work too: InitBlocking's 34 steps before BlockRoll, the
   Pushback trials (direct list from the pushback squares).

### Lane T (team-mate throw family; `legal()` pre-die work)

- **The team-mate throw family's own sites** (the ten step files right_stuff, swoop,
  init_scatter_player, always_hungry, throw_team_mate, end_throw_team_mate,
  init_throw_team_mate, dispatch_scatter_player, end_scatter_player, eat_team_mate):
  77 → 39 sites; the table 982 → 944 sites, early-stop set 24 → 25 kinds (EatTeamMate).
  - (a), closed (38): every `recv` site of the family (ThrownPlayerId, ThrownPlayerState,
    PassResultParam, Direction, CoordinateTo, BloodLustAction, ...) answers what every fast
    publisher gives (`throw_team_mate::{player_word, state_word_of, pass_result_of}`; a value no
    publisher gives is a `bad_value` panic in debug builds outside tests, the natural default in
    release); the impossible own conditions (no thrower at InitThrowTeamMate, a Swoop take-off
    without its target, a second Always Hungry roll, the thrown player throwing himself, a
    property held by another skill than Bullseye / Swoop / Always Hungry, the in-the-air state
    word, the scatter start off the pitch) are `debug_assert!`s with the engine's behaviour.
  - (b), left with rows in `unported_classes.tsv`: the Answered/Offer re-roll helpers, the crowd
    landing (`handle_ttm_crowd`), the landing injury, `change_player_action` at the throw and the
    Swoop take-off, the Pro / single-die Always Hungry escape.
  - (c), for the single refusal at entry: EndThrowTeamMate `move_due_to_bloodlust` (gate: a
    Blood Lust player with Throw / Kick Team-Mate), a negative `swoopDistance` option.
- **Pushback's free squares by class** (`Lister::push_square`, direct arm): a free pitch
  square that is not the pushed player's is read by `pushback::command` only through `on_ball`;
  the run to StepFollowup's wait reads no square. One trial per class (`on_ball` false / true)
  when it stops at StepFollowup without a die; the rest `put_alike` (debug builds and the oracle
  try every square). Checks: `--legal-oracle` skill_dir 655,153 of 655,160 equal, 0 missing,
  7 extra unported (unchanged); `--legal` skill_dir 0 misses, 0 refused; `--legal-dialog`
  k1_scope and skill_dir 0 off-dialog rows; debug self-play k1_scope (200 over) and
  f1_matchups18 without an assert; engine self-play k1_scope and f1_matchups18 0 differences;
  skill_dir, forced2, forced3 from cache2 0 differences, 100 % hits, nothing recorded.
  `legal_hot` ns (`--selfplay --kinds 1`, one thread, `m37t_before.exe` / `m37t_push.exe`
  under `D:/ffb_fast/runs_legal`, alternating; the machine shared):

  | set | Pushback trials | Pushback before → after (pair 1; pair 2) | TOTAL before → after (pair 1; pair 2) |
  |---|---|---|---|
  | lineman 1-20, reps 5 | 49.0 → 8.1 | 13,047 → 2,046; 11,354 → 1,703 | 6,033 → 5,578; 5,056 → 5,086 |
  | k1_scope | 50.5 → 10.0 | 11,274 → 1,985; 11,192 → 1,852 | 8,394 → 8,179; 8,227 → 7,662 |

  Pushback is 2.6 % of the decisions: about 0.25 µs a decision, inside the noise of TOTAL.
- Not done: InitBlocking's pre-die steps (every BLOCK reads its defender in the 34 steps; no
  class key was proven), the select list (no trials: its cost is the lister itself), the
  team-mate throw's rolled trials (the square is read after the die: early stop's work).
- **After the helper lane's merge** (reroll.rs decides every offer and answer): the dead
  `Offer::Unknown` / `Answered::Unknown` / `use_team == None` / `only_skill_with == None` arms
  of the lane's step files (the family above, the pass, Hail Mary, interception, bomb, keg,
  punt, gaze, hex, Blood Lust, Pro, Blastin', negatrait files) are `debug_assert!`s with the
  natural answer; the table 944 → 899 sites, early stop 25 → 28 kinds.
- **CatchScatterThrowIn: a failed catch by the acting player with Catch and Pro** (m37h_rerolls
  seeds 937003 and 937036, the two OUTs of that set): `catch_ball_1121` raises the dialog with
  Catch as its skill and Pro as the team re-roll option, so `offered_re_roll_skill` is none and
  a bare accept is "TRR" (`handle_command_1121`); a named source is the one named. Ported
  (`catch_ball` waits, `command` takes `src::TEAM` for that dialog), unit test
  `a_failed_catch_with_the_catch_skill_re_rolls`; m37h_rerolls from cache_m37h 0 OUTs.
- **EndPassing: Blood Lust with a blood-lust action** (lane S's m37s_bloodlust, 16 OUTs at
  EndPassing; recorded with `--coverage-bias 1` only, key 7a72d555): step_end_passing.rs
  :196-210 (Java :164-170) undoes the pass (`has_passed` false, no pass coordinate), calls
  `change_player_action(acting, bloodlust_action, false)` (move squares) and pushes the Move
  sequence with its defaults. Ported, unit test `a_blood_lust_action_undoes_the_pass_and_moves_on`
  (the engine's `bloodlust_action_pushes_move_sequence_and_resets_has_passed` and
  `bloodlust_move_restores_the_move_squares`); m37s_bloodlust from cache_m37s 16 → 0 OUTs,
  0 differences. After merging origin/fast-core-start the table is 855 sites, early stop 29.
- **injury.rs: Ball & Chain and convertStunToKO for every injury helper** (`handle_injury`: a
  type whose failed armour places prone breaks a Ball & Chain defender's armour first; the type's
  own `armour_roll` decides whether that skips the dice). No armour dice: the dodge fall (Arm
  Bar on the injury), the team-mate throw hit for SPP (Lethal Flight on the injury), the KTM
  fumble, the crowd push / trap door / crowd landing, Breathe Fire, the bomb. The armour rolled as
  anyone's (types that call `do_armor_roll` unconditionally): the block on a prone or stunned
  player, Sabotaged, Projectile Vomit, the stab and the spiked ball, Blastin'. Every result goes
  through `evaluated_converting` (STUNNED → KO, even a held one; a knocked-out Ball & Chain player
  gets no apothecary); the foul refuses only when an injury modification can fire. Left as
  refusals, class c with a `debug_assert!` (`injury::unfielded_props`): IGNORE_FIRST_ARMOUR_BREAK,
  PREVENT_ARMOUR_MODIFICATIONS, PREVENT_DAMAGING_INJURY_MODIFICATIONS (no bb2025 skill, roster or
  star has them; Lucky Charm is a bb2016 card and not in the bb2025 prayer table), and Dwarfen
  Grit (in `dropped_skills` of every bb2025 star). Unit tests per helper
  (`a_block_on_a_prone_or_stunned_player` and the Ball & Chain cases of the dodge, TTM hit, KTM,
  sabotage, stab, spiked ball, crowd push, trap door, Blastin', Breathe Fire tests).
- **The team-mate throw family's (b) rows**: the Always Hungry escape offer is ported
  (`reroll::other_offer` for the thrown player; unit test
  `a_thrown_players_own_re_roll_skill_shapes_the_escape_offer`); `use_skill(Swoop)` and the
  `other_choice` Unknown arm are (a); the crowd landing, the landing injury and Right Stuff's
  landing are `debug_assert!`s (only the class-c properties are left in their helpers); Right
  Stuff's Consummate Professional is a class-c row. Left (b): Swoop in the kick-off Blitz turn
  mode, `change_acting_player` at the Swoop take-off and `change_player_action` at the throw
  (both for the Wisdom of the White Dwarf grant removal; I'll Carry You is in Grak's bb2025
  `dropped_skills`, not fielded). Table 855 → 849 sites, early
  stop 29 → 30 kinds (AlwaysHungry). New set `D:/ffb_fast/runs_legal/matchups/m37t_bnc.txt`
  (goblin fanatics v goblin / snotling / chaos dwarf, seeds 937401-937460, `--coverage-bias 1`),
  recorded into `D:/ffb_fast/cache_m37t` (key 7a72d555): 120 of 120 games, 0 differences.
  Probe counts there (debug build, removed after): Ball & Chain bomb 14, dodge fall with Arm Bar
  2, vomit 1; the escape offer by team re-roll 10, by the thrown player's single-die skill 0. The
  crowd push, block on the ground, sabotage, stab, foul, Breathe Fire, KTM and TTM-hit Ball &
  Chain branches were not reached by random play (unit tests only).
- **Merged origin/fast-core-start (651f0bd5a)**, table 843 sites, early stop 30. Then the dead
  re-roll arms of the negative-trait and star-skill steps (bone_head, chomp, foul_appearance,
  breathe_fire, projectile_vomit, getting_even, trap_door): `Offer::Unknown` and
  `Answered::Unknown` are never produced (`reroll::ask` / `other_offer` / `team_offer` /
  `use_source_of` are total), so their arms are `debug_assert!`s with the natural answer (the
  failure / no offer). Table 843 → 831 sites, early stop 30 → 32 (BoneHead, FoulAppearance).

### Lane S, round 3 (the block and move families classified; branch fast-core-start)

- **The stand-up and Kick 'em declarations at InitSelecting**: `ActivatePlayer` with StandUp,
  StandUpBlitz or KickEmBlitz converts to `act::ACTIVATE` in the bridge (`runner.rs action_of`,
  `legal_bridge.rs` candidates); `init_selecting::activate` dispatches them alone (unit test
  `the_stand_up_and_kick_em_declarations_dispatch_themselves`). convert.rs is not changed.
- **KICK_EM_BLITZ at InitMoving**: the self-block check before the Blood Lust take, a BLITZ_MOVE
  path arm, and the block of a blitzing player (DispatchPlayerAction, UsingChainsaw false,
  BlockDefenderId, then the goto; tests `a_block_of_a_blitzing_player_is_dispatched`,
  `a_blitz_move_takes_its_path`). m37s_blockgate live (240 games): 0 differences, 0 OUTs.
- **More than three argued / failed-bribe players** (EndTurn): the two sets are a 17-bit mask a
  team, both teams, both sets: 68 bits in p[2..6] plus W1 bits 11-15 and W0 bit 15 (the
  Position does not grow). The failed-bribe set can hold both teams: it is cleared only when a
  team's bribe question closes with an answer, so an away player stays in it while home is asked
  (the first argue run's 4 OUTs). A player in team slot 17 or up refuses the step (class c: a
  team of more than 17). Tests `the_state_round_trips_through_the_payload` (every bit, slots 17
  and 31 refused), `the_sets_share_the_words`. Reached by `m37s_argue` (goblinsw with the argue
  option against human and dwarf, seeds 78391-78480): without `--coverage-bias` 180 games,
  0 differences, 0 OUTs, argued sets up to 7 a team (247 gates over 3); with it 0 differences,
  4 OUTs, all at Prayer (not this family), a failed set of one away player stored.
- **SteadyFooting**: no player falls to the failure (the engine's `player_id None`); the
  property without the skill cannot happen (only Steady Footing has it); the special-effect label
  keeps the turnover (only the SpecialEffect generator uses it, with RevertEndTurn false).
- **Apothecary**: the waiting statuses at execute and a type 0 are `debug_assert!`s.
- **GoForIt: a jumping BLITZ** past MA + 1 counts the square at each of its two rolls (the
  repeat clears the re-rolled action, as in the engine); the refusal is gone (test in
  `the_block_of_a_blitz_counts_a_square_and_uses_the_blitz`).
- **Probes after merging origin/fast-core-legal** (595912c83, merge 37a9058d8; 480 vampire games,
  0 differences, 0 OUTs): EndFeeding's pass-continuation branch is entered (68,934 times with
  the thrower not passing, 627 passing) but the continuation itself never; EndPassing's not-fed
  Blood Lust branch is reached 17 times.
- **The f1 self-play stop** ("unported HandleDropPlayerContext", 1 of 720 debug games) does not
  come back: f1_matchups18 debug engine self-play 720 games, 0 differences, 0 STOPS, 0 OUTs.
- **Classes**: every post-die site of the block family (18 kinds: 109 sites, 56 own, 53 helper)
  and of the move family (19 kinds: 122 sites, 76 own, 46 helper) now has a class; none is
  unclassified (59 and 73 before). Left (b): block 55, move 66, most of them helper answers
  owned by the reroll / injury / select / moves lanes (`use_skill`, `use_source`, `handle_*`,
  `change_player_action`, `update_move_squares`, `drop_player` of a Ball and Chain player). Neither
  family is free of post-die sites outside (c) / (d) yet. Table: 850 sites, early stop 29 kinds.
- Gate: tests of ffb-fast (1,536 passed, 6 ignored), ffb-fast-bridge, ffb-fast-io and
  ffb-fast-start green; skill_dir, forced2, forced3 from cache2 with `--cache-only` 0 differences,
  0 OUTs, 100 % hits; engine self-play k1_scope (200) and f1_matchups18 (720) 0 differences,
  0 STOPS; `--verify-fastpath` lineman 0 mismatches. `m37s_argue` recorded into
  `D:/ffb_fast/cache_m37s` (fast build, `--inducement-cash 2000000`, key 68e88fcdec740811):
  180 games, 0 differences, 0 OUTs, 1 known Juggernaut agent-loop STOP.

### Lane S, round 4 (Prayer OUTs, payload limits of the block and move families)

- **The 4 Prayer OUTs of `m37s_argue --coverage-bias`** (seeds 78437 and 78477, both agents):
  Intensive Training choosing Dirty Player, which `prayer::learn` refused as a valued skill. In
  bb2025 Dirty Player is a static +1 on armour and on injury (`bb2025/DirtyPlayer.java`,
  `armor_modifier_factory.rs`, `injury_modifier_factory.rs`); its value is never read, so it is
  learned (Animosity, Hatred, Working in Tandem stay refused). Test
  `intensive_training_teaches_dirty_player`. m37s_argue with `--coverage-bias 1
  --inducement-cash 2000000` live (debug): 180 games, 0 differences, 0 OUTs.
- **Payload limits closed as (a)** (debug assertion off in the unit tests, the engine's
  behaviour for the value that cannot come, no site any more):
  - EndBlocking, a third player hit: TARGET_PLAYER_ID reaches an EndBlocking only from
    BlockRollMultiple's `next_step`, once a roll, two rolls at most; no Frenzy block follows a
    multiple block.
  - Followup in a MULTIPLE_BLOCK: no multiple-block sequence holds a Followup; Block and Blitz
    Block sequences come from a blitz, a declared Block / Vicious Vines or the Frenzy block.
  - InitBlocking, MULTI_BLOCK_DEFENDER_ID: only the bb2016 Block generator sends one.
  - EndMoving and PickUp, THROWN_PLAYER_ID: the one bb2025 publisher with such a step below it is
    InitMoving's team-mate throw command arm, which the fast InitMoving refuses at the decision.
  - EndMoving, USING_CHAINSAW / USING_STAB / VOMIT / BREATHE_FIRE / CHOMP true: only the GUI's
    `BlockKind` / `FoulWithChainsaw` commands at InitMoving set them (no agent action).
  - MoveDodge and DivingTackle, USING_BREAK_TACKLE / USING_MODIFYING_SKILL /
    SELECTED_DODGE_MODIFIER_SKILLS true: only after the modifier-skill answer (no agent action);
    DivingTackle's Break Tackle re-check is off under OPTIONAL_DODGE_MODIFIERS.
  - CatchScatterThrowIn, USING_MODIFYING_SKILL false: no bb2025 step publishes false.
  - Jump, USING_DIVING_TACKLE true: DivingTackle and the Jump step publish it only to the steps
    after the Jump of their Move sequence.
- **Payload limits left (b), with the argument** (tsv notes): the fifth knocked-down player of one
  EndBlocking can occur (a push block gives at most 3 by itself; Spiked Ball stabs of failed
  catches add one each); the engine's list is unbounded, and holding more needs a list kind
  `FieldKind::PlayerRun` does not have (phase and word 4's high bits are free). Two players on the
  two trap doors (13 squares apart) need a push chain of 14 players in one sequence. Neither was
  forced.
- **Item 4**: the failed-bribe set with more than 3 players is the 17-bit mask of round 3 (no
  count anywhere; a set of one stored in play, more in the unit test), nothing to class. The
  EndFeeding continuation (cont = true) is reachable: a Blood Lust vampire still suffering passes
  to a team-mate (EndPassing path 5 publishes END_PLAYER_ACTION false), then feeds on a thrall;
  InitFeeding republishes END_PLAYER_ACTION false and END_TURN false and EndFeeding pushes the
  Pass sequence. The agents decline FEED, and the fast InitFeeding refuses a named victim (the
  bite: InjuryTypeBitten has no injury.rs helper), so it is blocked on the injury lane, not forced.
- **Counts**: block family 105 sites, b 52, unclassified 0; move family 114 sites, b 60,
  unclassified 0. DivingTackle has no own site left and joins the early-stop kinds. Table: 839
  sites, early stop 30 kinds.
- Gate: tests of the four crates green; skill_dir (862), forced2 (760), forced3 (460) from cache2
  with `--cache-only` 0 differences, 0 OUTs, 100 % hits (known agent-loop STOPs only); debug engine
  self-play k1_scope (200) and f1_matchups18 (720) 0 differences, 0 STOPS; `--verify-fastpath`
  lineman 0 mismatches; m37s_blockgate live debug with `--coverage-bias 1` 240 games,
  0 differences, 0 OUTs, 0 panics (no debug assertion fired). `m37s_argue` with `--coverage-bias 1
  --inducement-cash 2000000` recorded into `D:/ffb_fast/cache_m37s` (fast build, key
  4151eb96526d72ac): 180 games, 0 differences, 0 OUTs.

### Lane S, round 5 (the knocked-down set, own (b) sites of the block and move families)

- **The fifth knocked-down player at EndBlocking: a set, no limit.** The engine's
  `knocked_down_players` list is only filtered (`retain`), tested for emptiness and offered as the
  Pile Driver choice's players; no dice and no report iterate it, so its order and repeats change
  nothing. The step now holds a set of slots in 50 payload bits: a bit for each team slot below 20
  of each team, plus two 5-bit entries for players in higher team slots (p[0], p[1] bits 1-15,
  p[4] bits 6-15 with the Blood Lust action in six bits, p[5] bits 14-15, `Entry::phase`, which
  the bridge now compares for EndBlocking; `FieldKind::KnockedSet` in the bridge). A first cut
  with no high entries refused 53 forced2 games (Riotous Rookies with 2,000,000 inducement cash
  sit in team slots 20 and up) where the old 4-player list had held them; with the two entries
  forced2 is back to 0 OUTs. Refused only for a third knocked-down player in team slot 20 or up
  in one block (class b: the whole 64-slot mask does not fit in the entry). Tests
  `the_knocked_down_set_holds_any_players_but_a_third_in_a_high_team_slot`, and the injury test
  holding two high players and refusing a third.
- **Ported (b)**: Pogo cancelling Prehensile Tail when the free modifiers are optional (the jump's
  minimum counts the tails only when the cancelling skill is not selected; test
  `pogo_cancels_prehensile_tail_only_when_selected`). Two cancelling skills on one player stay
  refused (class c).
- **Closed as (a)** (debug assertion off in the unit tests, the engine's behaviour or the refusal
  kept): the stab / chainsaw alternate still held in the modified word (replaced); the chainsaw
  labels; the CatchScatterThrowIn deflection modes (bb2020 only) and the diving-catch divers count;
  EndMoving's move stack without a path or with a start off the pitch (MOVE_STACK is published with
  the path's length, MOVE_START is the mover's pitch square); EndBlocking's temporary
  canPerformSecondChainsawAttack, canUseVomitAfterBlock without Putrid Regurgitation, forceSecondBlock
  without Frenzy, and Followup's Fend / Taunt properties without the skills (only those skills carry
  the properties; bb2025 grants temporary properties only by Incorporeal and Baleful Hex).
- **Class c**: the chainsaw turnover option values the steps do not name and a temporary
  grantsSppFromSpecialActionsCas.
- **Left (b)**: the re-roll choices the reroll helpers leave undecided (`Choice::Unknown` in
  JumpUp, MoveDodge, PickUp, Jump), Consummate Professional (a ReRollModifierChoice dialog: needs
  legal support), the jump's diving tackle / Swift as the Breeze / two free skills / single-die
  offer, Secure the Ball after Trickster by a non-acting player, the catch umbrellas (CP, a diving
  catcher not under the ball, an undecided re-roll), the pushback outcomes (Ball and Chain carries
  canPushBackToAnySquare without Grab, so that refusal is real), the apothecary's poison / failed
  Regeneration / Getting Even tails, Ball and Chain falls (Violent Innovator against a prone player,
  FELL_FROM_RUSH), and two players on the trap doors (a 14-player chain).
- **Counts**: block family 102 sites (own 50, helper 52), b 42, unclassified 0; move family 113
  sites (own 67, helper 46), b 56, unclassified 0. Table: 835 sites, early stop 30 kinds.
- Gate: tests of the four crates green; skill_dir (862), forced2 (760), forced3 (460) from cache2
  with `--cache-only` 0 differences, 0 OUTs, 0 misses (known agent-loop STOPs only); debug engine
  self-play k1_scope (200) and f1_matchups18 (720) 0 differences, 0 STOPs; `--verify-fastpath`
  lineman 0 mismatches; debug live with `--coverage-bias 1`: m37s_blockgate 240 games and the new
  `m37s_r5` (Pogo v Prehensile Tail, Pile Driver; seeds 78481-78560) 160 games, 0 differences,
  0 OUTs, 0 panics (no debug assertion fired). `m37s_r5` recorded into `D:/ffb_fast/cache_m37s`
  (fast build, key 7a72d55535d52f9f): 160 games, 0 differences, 0 OUTs.
- **After merging origin/fast-core-legal (fbeb437f9; item 3 of round 4)**: the helper arms the
  merge made dead are gone from the block and move steps: `change_player_action` refusals
  (EndBlocking ×5, EndMoving, InitBlocking, InitMoving → `change_player_action_held`),
  `update_move_squares` refusals (EndMoving, InitMoving, DropDivingTackler, Followup,
  HandleDropPlayerContext, Jump, Move, Tentacles), SteadyFooting's `use_team` (`use_team_held`),
  `unused_skill_with`'s undecided arm (BlockChainsaw ×2, InitBlocking: `only_skill_with` is always
  `Some`) and the Jump's several-cancel refusal. Class c through `entry::class_c`: Consummate
  Professional at Jump, JumpUp, PickUp ×2 and CatchScatterThrowIn ×2, Two for One at the
  Apothecary ×3, and two new gates for BlockChainsaw (a CHAINSAW_TURNOVER value the steps do not
  name; `grantsSppFromSpecialActionsCas` as a temporary property). EndBlocking's Watch Out! pick
  and Move's two once-per-game rush skills became class a. Counts: block family 79 sites, b 31;
  move family 90 sites, b 40; unclassified 0. Table 771 sites, early stop 41 kinds. Step kinds of
  the two families with no (b) site left: Move, InitMoving, InitBlocking, EndMoving, Followup,
  HandleDropPlayerContext, SteadyFooting, Shadowing, PlaceBall, DivingTackle, BlockChoice,
  BlockDodge, BlockStatistics, BothDown, Juggernaut. Gate: the four fast crates green (lib 1543,
  bridge 110 + 7 ignored); cache-only skill_dir 862 / forced2 760 / forced3 460, 0 differences,
  0 OUTs, 100 % hits; verify-fastpath 0 mismatches; debug self-play k1_scope 200 and
  f1_matchups18 720, 0 differences; debug live m37s_r5 160 and m37s_blockgate 240 games,
  0 differences, 0 OUTs, 0 panics.

### Lane S, round 6 (the early-stop rule, the dead helper arms, early stop measured)

- **The early-stop rule** (`unported_sites.py` `blocks_early_stop`): a site blocks a step kind's
  start closure unless it is class a (impossible by construction: a debug assertion and the
  engine's behaviour) or class c asserted (a `debug_assert!` "refused at entry" within six lines
  above it). Neither can produce `Unported` in a release run of an entered game. Before, every
  site of the closure blocked. The set grew from 41 to 55 kinds. `--family` now counts the
  blocking sites only.
- **Dead helper arms to class a** (the helpers are total since m37): `steps::re_rolled` for the
  `use_skill` / `use_source` / `use_source_of` / `use_pro` results (BlockRoll ×5, GoForIt ×2,
  Jump, JumpUp, PickUp ×2, MoveDodge, Tentacles), `steps::drop_held` for `drop_player` (Wrestle
  ×2, DropDivingTackler, CatchScatterThrowIn's spiked ball; it refuses only a slot off the
  roster or a thrown player), `Offer::Unknown` arms (GoForIt, Jump, PickUp, Tentacles),
  Wrestle's `handle_ball_and_chain_hit` None, and `Choice::Unknown` (MoveDodge ×2, JumpUp,
  PickUp: `reroll::choice` answers Unknown only for an acting player off the playing team, which
  play never makes; the assertion is off in the unit tests, whose random fast-path positions make
  one; PickUp's `reroll::other_choice` never answers Unknown). BlockRoll's
  `add_block_die_skill` now returns one skill (test
  `the_skills_that_add_a_block_die_are_one_skill`: Gored by the Bull alone).
- **Counts (blocking sites)**: block family 21 (own 13, helper 8), move family 23 (own 13,
  helper 10), all b. Table 748 sites, early stop 55 kinds.
- **Early stop in `legal()`** (`legal.rs` `trial_early`, `Early<D>`; `Scratch::early`, off by
  default): an applied trial stops at the first step start after its first die when that step
  and every stack entry are early-stop kinds, with the verdict accepted; debug builds and the
  oracle run the full trial too and assert the same verdict. Test
  `a_trial_stops_early_over_early_stop_kinds_only`. It never stops a trial in self-play
  (lineman 20 games, k1_scope 200 games; `fast-bench --selfplay --kinds 1 --early-probe`), for
  two reasons: a block's dice are drawn inside BlockRoll, which then waits, so no step starts
  after the die (InitBlocking 94-100 % of rolled trials, BlockRoll 69 %); and the steps below
  the die are never all in the set: SteadyFooting is the nearest blocker for InitMoving (77 %),
  the declared InitSelecting (46-73 %), Followup (100 %), BlockRoll (31 %) and RightStuff (89 %),
  with Apothecary, CatchScatterThrowIn, TrapDoor, HandleDropPlayerContext, FallDown, MoveDodge,
  PickUp and EndMoving / EndBlocking always on the stack under it; passes stop at Intercept /
  EndPassing / MissedPass, ThrowTeamMate at DispatchScatterPlayer / TrapDoor, the coin choice at
  ReceiveChoice; the turn-structure base (Kickoff, Setup, InitKickoff, Mvp ...) is under every
  stack. The check alone cost move trials about a third (lineman InitMoving ns_per_trial
  4,405 / 4,685 to 6,200 / 6,345), so it stays off. The early path is out of line
  (`trial_with_early_stop`, cold): inlined into every trial it slowed the default trials too.
  With it off, alternating pairs against c428cc22a on k1_scope (shared machine) show no cost:
  legal_hot ns, before / after, InitThrowTeamMate 146,078 / 131,549, InitBlocking 46,665 /
  41,346, Pushback 3,074 / 2,728, select 5,583 / 5,059, InitMoving 21,486 / 19,454, TOTAL
  13,004 / 11,671 (the pair before: 12,114 / 8,973).
- Legal oracle on skill_dir (cache-only): 655,160 checks, all equal, 0 missing, 0 extra (was 7
  extra unported). Dialog audit: 0 off-dialog codes on skill_dir and k1_scope; the agent's 34
  off-dialog answers on skill_dir (hand-offs, InitMoving 29, select 5) are the same with the
  c428cc22a build.
- Gate: the four fast crates green (lib 1545, bridge 110 + 7 ignored); cache-only skill_dir 862 /
  forced2 760 / forced3 460, 0 differences, 0 OUTs, 100 % hits; verify-fastpath 0 mismatches;
  debug self-play k1_scope 200 and f1_matchups18 720, 0 differences; debug live m37s_r5 160 and
  m37s_blockgate 240, 0 differences, 0 OUTs, 0 panics (the one known Juggernaut agent-loop STOP).

### Lane S, round 7 (the Hail Mary listing, the oracle on every set, EARLY_STOP_ALL)

- **The forced2 oracle finding** (64 InitSelecting decisions, 608 listed codes the oracle found
  unported): all were ACTIVATE_WITH_TARGET HailMaryPass composites of a ball carrier without the
  Hail Mary Pass skill (forced2 player 44: Pass, Sure Hands, Strong Passing Game ...). The direct
  list put the Hail Mary composites for any carrier; the trial halts at `hail_mary_pass::run`'s
  Strong Passing Game refusal. The client never offers the action there
  (`LogicModule.isHailMaryPassActionAvailable`: `canPassToAnySquare` and no blizzard), so the
  list now refuses it at the root (`legal.rs` `hail_mary_offered`, in the direct list, the
  activation trials and `client_never_sends`), and a thrower with the skill and Strong Passing
  Game gets his composites by trial (the Strong Passing Game dialog is not ported). Test
  `the_hail_mary_pass_is_listed_for_a_carrier_with_the_skill_only`. The probe's soundness sample
  now names the halt (`legal_probe.rs`, `CHANGES`).
- **The dump-off pass lists no end** (found by the debug self-play gate, f1_matchups18
  black_orc v dark_elf seed 61549: the list offered END_TURN at StepInitPassing in the DumpOff
  turn mode, the engine took it, ended the blocker's turn and left his block without an acting
  player, where BlockRoll / EndBlocking assert one): the defending coach answers the dump-off
  with a square only (the engine's mixed StepInitPassing surfaces the DumpOffTarget prompt, never
  the attacker's END_TURN), so `legal.rs` `dump_off_wait` drops both ends there. Test
  `the_dump_off_pass_lists_no_end`.
- **The oracle on every cached set** (`--diff --legal-oracle --cache D:/ffb_fast/cache2
  --cache-only --agent both`, each set with its manifest flags), checks / equal / missing /
  extra (refused, unported, accepted), 0 differences and 0 OUTs on every set:

  | set | games | oracle checks | equal | missing | extra |
  |---|---|---|---|---|---|
  | forced2 | 760 | 532,631 | 532,631 | 0 | 0 / 0 / 0 (was 608 extra unported) |
  | forced3 | 460 | 327,768 | 327,768 | 0 | 0 / 0 / 0 |
  | options2 | 280 | 227,591 | 227,591 | 0 | 0 / 0 / 0 |
  | inducement | 200 | 148,700 | 148,700 | 0 | 0 / 0 / 0 |
  | inducement_same | 20 | 14,137 | 14,137 | 0 | 0 / 0 / 0 |
  | bias | 492 | 339,896 | 339,896 | 0 | 0 / 0 / 0 |
  | forced | 720 | 496,163 | 496,163 | 0 | 0 / 0 / 0 |
  | options | 1000 | 762,278 | 762,278 | 0 | 0 / 0 / 0 |
  | skill_dir | 862 | 655,160 | 655,160 | 0 | 0 / 0 / 0 |
  | star | 6560 | not finished: every game reconverted, about 1 h 40 (stopped at 1,565 games, 0 differences, 0 panics in games.tsv) |
  | full | 13612 | not finished: about two hours with every game reconverted (stopped at 246 games) |

  Every set but forced2 / forced3 / skill_dir had recordings of an older conversion: the run
  reconverted them (`reconverted` = games, `recorded=0`) and wrote the reconverted recordings
  back into cache2 (the cache's own keep-on-reconvert rule; about 190 MB over the sets above).
- **Own (b) sites to class a, with proof** (debug assertions):
  `move_dodge::stalling_roll_at_end_of_turn` is total (its only refusal is a Squig Rage carrier,
  refused at entry; the kick-off return branch of `is_considered_stalling` needs a KickoffReturn
  turn and the helper answers false outside a regular turn), which closes MoveDodge's stalling
  arm, Jump's `free_optional` and CatchScatterThrowIn's `may_use_skill_re_roll_automatically`;
  Jump's `free_skills` (test `the_free_jump_skills_are_of_regular_usage`) and `selected_bits`;
  BlockRoll's `wait_half` (`skill_half` always answers); Pushback's crowd branch (the waiting
  player and the chain squares come with `hooks`' Crowd; `pop_pushes` refuses nothing, as
  `update_move_squares` does not); the Apothecary's poisoned flags (bb2025 never sets them: the
  engine's bb2025 StepDropFallingPlayers keeps `defender_poisoned` false, it comes from Piling
  On's Weeping Dagger, no bb2025 skill). Family counts (blocking sites): move 18 (was 23),
  block 18 (was 21).
- **Left (b), not ported this round**: Jump's Diving Tackle on a leap (the opposing coach's
  player choice, `check_diving_tackle_1121`), Swift as the Breeze's rescue option, two free
  modifier skills, the single-die skill's jump re-roll offer; the failed Regeneration offer with
  two single-die skills and the Getting Even / raise tails; the diving catch; Pushback's
  `hooks` refusals; PickUp's Secure the Ball rescue for a picker who is not the acting player
  (reachable after a Zoat's Trickster trigger), PickUp 173 and the drop_falling_players 253 / 296
  injuries (injury.rs and reroll.rs lanes); EndBlocking's third knocked-down player in team slot
  20 or up (the payload).
- **Early stop: `EARLY_STOP_ALL`** (generated into `legal/early_stop.rs` with
  `BLOCKING_POST_DIE_SITES`): a trial stops at its first die when the whole table holds no
  blocking post-die site; `Scratch::early` stays off, the debug / oracle full-trial assertion
  stays. Test `a_trial_stops_at_its_first_die_only_when_the_table_is_settled` (the settled case
  forced in the test). Blocking post-die sites left: 305 (312 before this round's proofs), per
  file in `UNPORTED_SITES.md` "Blocking post-die sites" and `unported_sites.py --blocking`: the
  most are multi_block 46, pass_steps 33, prayer 12, init_selecting 10, special_effect 10,
  punt_steps 9, kickoff 8, end_turn 7, bomb_steps 6, raiding_party 6, jump 5.
- Speed: lineman self-play legal_hot_ns TOTAL 7,836 / 7,768 against the round-6 build's 7,879 /
  7,757 (alternating pairs, shared machine): no cost.
- Gate: lib 1549 green; the four fast crates green (bridge 110 + 7 ignored); oracle runs above
  (cache-only skill_dir / forced2 / forced3 0 differences, 100 % hits); verify-fastpath 0
  mismatches; debug self-play k1_scope 200 and f1_matchups18 720, 0 differences (f1 had the
  dump-off panic before its fix); debug live m37s_r5 160 and m37s_blockgate 240, 0 differences,
  0 OUTs, 0 panics (the one known Juggernaut agent-loop STOP).

### Lane S, round 8 (the lane-T merge, the multiple block classified, Indomitable's dialog)

- **Merge of origin/fast-core-legal (74b38ed6c)**: the generated `UNPORTED_SITES.md` and
  `legal/early_stop.rs` regenerated over the conflict. The caller hunks lane T left: TrapDoor's
  `handle_trap_door` and Pushback's crowd push (`handle_crowd_push`, whose only refusal is a
  bb2016 card property, `injury::unfielded_props`) and DropFallingPlayers' two sabotage injuries
  (`handle_sabotaged`: Dwarfen Grit or a card property) are asserted class c, refused at entry.
  The early-stop tests no longer depend on the generated set: `legal::in_early_set` reads a
  tiny set the tests give it (`EARLY_TEST_SET`, test builds only), so receive_choice can join
  the set.
- **The unclassified post-die sites of my files** (multi_block 46, dauntless 2, stand_up 2,
  block_ball_and_chain 1, move_ball_and_chain 1, pile_driver 1):
  - class a, debug-asserted: every parameter receiver of the multiple block (the pair comes
    once, as the init parameter of `seqs::multi_block`, from the listed MULTI_BLOCK command;
    InitSelecting's publication is consumed by EndSelecting; the slots come from the two hooks
    and StepDoubleStrength; `BLOCK_KEY_SET` from the fork), the hook's pair arithmetic, the
    re-roll availabilities (total since m37), the acting player and the board's state word of
    StepBlockRollMultiple, StepApothecaryMultiple's result reads (no gap among the first n
    results), its Getting Even look-up and the question's attacker; Dauntless' team re-roll use
    (`use_team_held`) and its offer; StandUp's acting player and its re-roll helpers; the
    parameters of BlockBallAndChain (OLD_DEFENDER_STATE), MoveBallAndChain (the setting "none"
    only) and PileDriver (SKIP_PILE_DRIVER only);
  - Dauntless with Blind Rage as the recorded source: only the stray "yes" to the Blind Rage
    dialog makes it; that answer is now turned away at the command (class d) when the roll would
    run again, so `execute` never meets it (class a there);
  - class c, debug-asserted: StepApothecaryMultiple's `injury::apply` (Two for One), the
    multiple block's Hatred and Getting Even with a keyword that is not held (`keyword::UNHELD`,
    refused at entry);
  - **ported**: StepDoubleStrength's Indomitable skill-use dialog for one Dauntless success
    (the step waits; any USE_SKILL naming Indomitable marks the skill and publishes
    DOUBLE_TARGET_STRENGTH_FOR_PLAYER, as the engine does without reading the flag; another
    command goes on without it); the list offers both answers. Test
    `the_indomitable_dialog_doubles_the_one_target`;
  - left (b), rows in `unported_classes.tsv`: a Dauntless minimum below 1 (the 3-bit minimum),
    the INDOMITABLE player choice for two successes (the command is not mapped), a fourth injury
    result (the payload holds three), a shared single-Apothecary result, the failed
    Regeneration offer, Bretonnian Pastries, one player with two Getting Even results, two
    Getting Even pushes, the raise tails (table, slot, position choice).
- **Own (b)**: CatchScatterThrowIn's spiked ball (already asserted, its row now c) and PickUp's
  recorded-source use (class a: the re-roll helpers are total, and a picker who is not the
  acting player waits with the team source only). Not ported (each studied): Jump's Diving
  Tackle on a leap, Swift as the Breeze, two free modifier skills and the single-die offer;
  the Apothecary's failed Regeneration offer and tails; the diving catch; Pushback's `hooks`;
  PickUp's Secure the Ball rescue for a picker who is not the acting player (the engine asks
  `ask_for_reroll_if_available_request` for him, ignoring Sure Hands under the server switch:
  a reroll.rs offer the lane does not have); InitSelecting's BLITZ_MOVE continuation and the
  pinned Confusion player; EndTurn's six (Baleful Hex removal, the unzap table, bribes, Star of
  the Show). EndBlocking's third knocked-down player in team slot 20 or up stays (b): no hard
  team size bounds it (16 rostered players, two stars, two to four Riotous Rookies bought in
  game and raised players can pass slot 20), so neither an entry gate nor class a holds.
- Blocking post-die sites after the merge: 139 (with lane T's hunks), 92 after this round
  (`unported_sites.py --blocking`): multi_block 11, init_selecting 6, end_turn 6, jump 5,
  prayer 5, drop_falling_players 4, special_effect 4, apothecary 3, pass_steps 3,
  projectile_vomit 3, two each in block_chainsaw, catch_scatter_throw_in, end_feeding,
  end_game, foul_chainsaw, select_blitz_target_end, treacherous, wisdom_of_the_white_dwarf,
  and one in 26 files.
- Gate: lib 1551 green; the four fast crates green (bridge 110 + 7 ignored); oracle star 6560
  (4,982,098 checks, all equal, 0 missing / extra, 0 differences, 0 OUTs; round-7 exe) and
  forced 720 (496,163 checks, all equal; BlockRollMultiple 32 and DauntlessMultiple 1 decisions
  checked) on cache2, cache-only; verify-fastpath 0 mismatches; debug self-play k1_scope 200,
  0 differences; debug live m37s_r5 160 and m37s_blockgate 240, 0 differences, 0 OUTs, 0 panics
  (the known Juggernaut agent-loop STOP). **Red, not mine to fix**: debug self-play
  f1_matchups18 has 6 panics, all goblin v snotling (seeds 61081, 61083, 61088, 61095, 61098,
  61119), at lane T's new debug assertion in `injury::drop_player` ("Ball and Chain on a player
  who can be thrown is refused at entry"): the goblin Fanatic, who cannot be thrown, is dropped in
  the mode THROWN_PLAYER. Before the merge that arm returned Unported without asserting (the
  round-7 debug exe plays seed 61081 to its end). Repro: `m37s_r8a_debug.exe --diff
  --legal-engine-selfplay --no-cache --agent random --matchups
  D:/ffb_fast/runs_start/matchups/m37s_r8_bc.txt --threads 1`. The debug build's cache key
  differs from the fast profile's, so every cached oracle run uses the fast-profile exe.

### Lane S, round 9 (the hard core: Jump's Diving Tackle, InitSelecting, EndTurn, the catch)

Each item: ported from the engine step, unit-tested from its tests, reached in a comparison
(a harness force where play does not reach it, counted with a probe that was removed after),
0 differences.

- **Jump: Diving Tackle on a leap** (`steps/jump.rs`, `check_diving_tackle_1121`). After a
  successful leap with an eligible tackler next to the take-off square, the opposing coach is
  always asked (PlayerChoice DIVING_TACKLE: none or one of `eligible_jump_tacklers`; the legal
  list and the decider/kind in `legal.rs` / `legal/prompt.rs`). When Diving Tackle's +2 would
  trip the jumper, the free modifier skill is asked first, then the re-roll offer
  (`dtRerollAsked`, `modifierChoiceOffered`); the re-roll answered there makes JUMP the
  re-rolled action without spending anything, and the kept roll is judged again after the
  answer. An accepted Diving Tackle adds +2, is reported once (`alreadyReported`) and
  USING_DIVING_TACKLE goes out after the leap. Every rolled die clears
  `modifierChoiceOffered`. The payload holds `usingDivingTackle` (+1, two bits),
  `alreadyReported`, `dtRerollAsked` in the ROLL word and `modifierChoiceOffered` in the RR
  word; the Jump's `set_param` takes USING_DIVING_TACKLE (its own publication reaches it while
  it waits). **The single-die offer** is ported with it: an offer only Halfling Luck / Thinking
  Man's Troll raise is the bb2025 "TRR" offer. Tests `diving_tackle_is_always_asked`,
  `diving_tackle_can_stop_a_leap`, `a_single_die_skill_raises_the_jump_re_roll_offer`,
  `the_re_roll_is_offered_before_a_tripping_diving_tackle`, and the set_param test.
  Reached with the new force `leapdt` (`forced.rs`: a Leap player next to a standing opposing
  Diving Tackle player declares a jump and lands two squares away): `m37s_r9_jump.txt` (slann
  v slann, wood elf v slann, goblin v dwarf, 160 games), 103 Diving Tackle answers, 39 re-roll
  offers before the answer; 0 differences, 0 panics. Two OUTs in one game (heuristic 78577):
  a "Drive Bonus ReRoll" named at the jump's re-roll offer, then the Diving Tackle question
  makes the step wait again. The fast core refuses a named source at a step that records the
  command's source and waits again (`steps::command`, "records"), and the payload's three
  source bits cannot hold the twelve composed names: a representation limit, not new (it was
  hidden behind the unported Diving Tackle).
  Left (b): Swift as the Breeze's option against the +2 and two free skills with the +2 (the
  same two limits as without Diving Tackle: the re-roll modifier choice has no fast action
  kind, and the skills' order is not held).
- **InitSelecting**: BLITZ_MOVE without a target selection is no continuation: it falls
  through to `start_after_blitz_continuation` and retires the player (test
  `a_blitz_move_without_a_target_retires_the_player`; not met in play). The pinned gazer: a
  rooted or chomped player with an unused Hypnotic Gaze activated to MOVE ends the action at
  once (EndPlayerAction, the goto label), as the engine's `pinned_gazer` does (test
  `a_pinned_gazer_ends_the_action`). Reached with the new force `pinnedgazer` on
  `m37s_r9_init.txt` (vampire v underworld_sk, 120 games): 5 pinned gazers, 0 differences.
  The TTM/KTM leftover dispatch is class a (debug-asserted).
- **EndTurn: Star of the Show with the secret-weapon gates.** `isHomeTurnEnding`, which the
  engine keeps outside its JSON, is held in two `Entry::phase` bits (`PH_ENDING_SET`,
  `PH_ENDING_HOME`, captured with the turn number), loaded from the step's unsaved fields
  (`runner::load_unsaved`) and compared (`decided`). The gates now answer with an accepted
  Star of the Show, and the last pass grants the re-roll to the team whose turn ended (unset:
  the playing team, as the engine reads it). Test
  `star_of_the_show_after_the_argue_gates_goes_to_the_team_whose_turn_ended` (also after an
  off-turn touchdown) and the bridge's `the_unsaved_fields_load`. Set `m37s_r9_star.txt`
  (vampire with Count Luthor v goblin, 200 games, `m37s_r9_star_probe8`): an accepted Star of
  the Show answered after the gates 7 times, 0 differences, 0 OUTs (3 STOPs: the random agent's
  known loop at a Juggernaut SkillUse prompt).
  EndTurn's other five stay (b): the Baleful Hex removal at the turn start (twice) and the
  unzap at the drive end need the players' table (`players.rs`, not this lane's), the bribes
  held other than as the one inducement need the inducement set's representation; the fifth is
  the drive end of a game no bb2025 comparison fields (class c, refused at entry).
- **The diving catch**: the refusal of a held catcher who is not under the ball
  (`regular_catch`, `handle_bomb`) is gone; such a catcher catches as anyone does, as the
  engine's `handle_regular_catch` calls `catch_ball` for whoever the catcher is. In play the
  refusal was never met: the catch choice moves the ball to the chosen diver first
  (`player_choice`, as the engine's `handle_player_choice`). Forced with the new force
  `divingcatch` (the last diver offered is chosen) on `m37s_r9_catch.txt` (elf_sk v elf,
  slann v elf_sk, and an all-Diving-Catch elf mirror `elf_dc`, 200 games): 0 differences.
- **Apothecary**: the failed-Regeneration offer is class a (the inducement takes the
  REGENERATION bit only with a use left; the single-die skill and the team offer are decided),
  debug-asserted outside the unit tests. The raise tails, Getting Even tails, the shared result,
  the fourth injury result and the multiple block's Pastries stay (b): table representations.
- **Multiple block**: the Dauntless minimum below 1 cannot be: bb2025 has no temporary strength
  modifier (its temporary stat modifiers are the prayers' MA -1 / AV +1 and Dodgy Snack's
  MA -1 / AV -1), so the target's strength is his base strength, and the roll is required only
  for eff < ST < eff + 6: the minimum is 2 to 6 (test `a_required_dauntless_minimum_is_2_to_6`;
  class a, debug-asserted). Indomitable's player choice for two successes (the command is not
  mapped), the fourth injury result, two Getting Even results / pushes stay (b).
- **PickUp's Secure the Ball for a non-acting picker** stays (b): the engine asks
  `ask_for_reroll_if_available_request` for him, which does NOT ignore his Sure Hands
  (`find_player_reroll_source` for a non-acting player), with the team re-roll gated on his
  team: a re-roll offer for another player that `reroll.rs` does not have; met only after a
  Trickster jumps onto the ball during a Secure the Ball action.
- **Item 8 (EndBlocking slot 20 or up)**: no bound holds (see round 8); nothing grows, the site
  stays (b).
- Blocking post-die sites (`unported_sites.py --blocking`): 86 → 85 (743 sites in all):
  multi_block 10; end_turn, prayer 5; drop_falling_players, jump, special_effect 4;
  init_selecting, pass_steps, projectile_vomit 3; apothecary, block_chainsaw,
  catch_scatter_throw_in, end_feeding, end_game, foul_chainsaw, select_blitz_target_end,
  treacherous, wisdom_of_the_white_dwarf 2; 26 other files 1.
- The full oracle of round 8 (`m37s_r8_or_full`, full.txt, 13,612 games, cache-only):
  TOTAL decisions 10,310,090, listed 10,290,455, unsupported 19,616, overflow 19,
  agent_miss 0, sound_refused 0, oracle_equal 10,290,455 of 10,290,455, missing 0, extra 0;
  0 differences, 0 OUTs, 123 STOPs (the random agent's loops at Juggernaut / Safe Pass
  SkillUse prompts).
- Gates (debug `m37s_r9c_debug.exe`, fast `m37s_r9.exe`, unit tests ffb-fast 1558 + bridge
  110 and the rest, all pass): debug live m37s_r5 160 games (r9b), forced2 `--agent both` 760,
  m37s_r9 jump 160 / init 120 / catch 200 / star 200, m37s_blockgate 240: 0 differences, 0 panics; the
  only OUTs the jump set's two named-re-roll OUTs above. Debug self-play k1_scope 200: 0
  differences; f1_matchups18 720: 6 differences, all the injury.rs Ball and Chain class-c
  assertion (goblin v snotling, `injury.rs:3368`), the other lane's red, not this round's.
  Cache-only oracle star.txt (6,560 games, 100 % hits): 0 differences, 0 OUTs, the same TOTAL as
  round 8's (27 agent misses and 4 "no prompt" STOPs, both already there). `--speed
  --verify-fastpath` lineman: 0 mismatches, position 3,496 bytes (unchanged). forced2 is not in
  the cache (760 misses), so it ran live.

### Lane S, round 10 (self-play stops, the star oracle's agent misses, Drive Bonus at the jump)

- **Self-play f1 on the merged tree** (origin/fast-core-legal 2e694fd4c merged). The
  standalone fast self-play (`--selfplay`, f1_matchups18, 720 games) ended 5 games "stopped
  Empty" (gnome v imperial_nobility seeds 61042, 61056, 61065, 61072, 61076) and 1 "empty list
  Referee" (goblin v snotling 61089). The five were a **list fault**: at the Trickster's square
  wait the list offered every square within 3 (`squares_near`), but the engine's dialog offers
  the eligible squares only (`move_squares`). A square outside them re-ran the Trickster step,
  which saved TRICKSTER as the last turn mode and flipped `home_playing` twice. The game then
  ended its turn in Trickster mode with nothing listed. The list now offers `move_squares`
  only (test `the_square_wait_lists_the_eligible_squares_only`). After the fix, 719 games were
  over and 1 ended "empty list Referee" (61089): JD-002, the engine's own Referee wait after a
  foul (payload FACTS 19: held, armour broken, no armour roll). The engine self-play
  (`--legal-engine-selfplay`, 720 games, 0 differences, 0 STOPs) shows the same JD-002 wait on
  61081 and 61095 ("engine without prompt").
- **The star oracle's 27 agent misses** (each an action the engine's agent sent that the list
  did not offer), by cause:
  - Catch of the Day, 8 misses: the action was not declarable at the selection. It was missing
    from `DECLARABLE` and from `skill_action_skill`.
  - Unchannelled Fury, 8 misses: the Fury of the Blood God dialog. After an accepted re-roll
    that failed again, the re-roll state still reads UNCHANNELLED_FURY with the team re-roll.
    With an offer still open, the list took the dialog for the re-roll offer.
  - Animal Savagery, 5 misses: the same fault at the Primal Savagery question.
  - Intercept, 5 misses (4 Yoink!, 1 Thinking Man's Troll): the dialog's named skill
    (`intercept::dialog_skill`, step_intercept.rs :700-712) was not listed as
    INTERCEPT_WITH_SKILL. The interceptor is now the catcher slot of the re-roll sources.
  - InitMoving, 1 miss: the **agent's off-dialog answer**. In star seed 5955 (chaos_pact v
    snotling, random agent), decision 491, Kreek Rustgouger (Ball and Chain) is on a
    BlitzMove after his block, with 0 move left. The engine's Move prompt offers five
    adjacent squares: (9,6), (9,8), (11,6), (11,7), (11,8). The agent sends a four-square
    path through (9,8). The engine ignores it (no die, the same prompt at decision 492), and
    the fast core does the same (0 differences). Nothing to list.

  The two dialog faults are fixed with an `Entry::phase` bit in each step (`PH_FURY`,
  `PH_PRIMAL`). The bit is set when the step asks its skill question and cleared when the
  question is answered. The bridge loads it from the engine's prompt (a skillUse prompt,
  `dialog_loads`) and compares it (`decided`). Tests
  `the_fury_dialog_after_a_spent_re_roll_is_told_from_the_re_roll_offer` and the re-roll case
  in `the_re_roll_of_a_failed_roll`.

  The cache-only star oracle on the fixed build (`m37s_r10c_or_star`, 6,560 games, 100 %
  hits) finds 1 agent miss (was 27): the off-dialog Ball and Chain path above. The other
  totals: sound_refused 0, agent_unported 0, oracle_equal 4,982,098 of 4,982,098, 0
  differences, 0 OUTs. Its 68 STOPs are unchanged: 56 Juggernaut, 6 Kaboom, 2 Safe Pass, and
  4 with no prompt.
- **The 4 "no prompt" STOPs** (star seeds 587, 2311, 5643, 7296) are the engine's agent and
  the engine, not the list. In each, after a Throw Team-Mate, the SkillUse Bullseye prompt
  (StepSwoop / StepInitScatterPlayer) is answered by the engine's random agent with
  `UseSkill { Block, true }`, and the engine then has no prompt. The fast core follows with 0
  differences. This is the family of the Juggernaut / Safe Pass / Kaboom "no progress" STOPs:
  the agent answers a skill prompt with another skill.
- **Drive Bonus at the jump.** A named team-re-roll source used to be refused at a step that
  records the command's source and waits again. The jump now has its own source table
  (`reroll::source_field_named`, `jump::SOURCE_NAMES`: the seven names an agent sends there)
  and holds the recorded name while it waits again (test
  `a_named_source_is_held_while_the_jump_waits_again`). Jump is out of the "records" list.
  `m37s_r9_jump` (160 games): 0 OUTs (was 2), 0 differences. The engine's agents name Drive
  Bonus only at a ReRollProperties / ReRollModifierChoice dialog
  (`agent::offered_team_source`), never at the block dialog. The other steps that record the
  source (PickUp, Catch, RightStuff, JumpUp, Intercept) return Unported only when a name is
  held and the step waits again: 0 OUTs in every set.

  The star oracle's new NAMED tally (agent USE_RE_ROLL with a name, per step) shows where a
  Drive Bonus re-roll is answered. It is reached at the rush (GoForIt 478), the dodge
  (MoveDodge 452), the pick-up (PickUp 55), the pass (Pass 30) and the catch
  (CatchScatterThrowIn 19). It is also reached at the negative traits (Really Stupid 60, Bone
  Head 24, Unchannelled Fury 19, Take Root 13, Animal Savagery 12, Blood Lust 9), at Throw
  Team-Mate 11, Right Stuff 5, Jump 1, and others. All of these hold the name or take it at
  once: 0 differences, 0 OUTs. The block is never reached, for the reason above, so no set
  can reach it with the engine's agents. The star set is the set for the other five; no new
  set is needed.
- **PickUp: Secure the Ball for a non-acting picker** is ported (`secure_rescue_other`,
  `secure_offer_other`: his Sure Hands, else the other-player offer; the engine's
  `ask_for_reroll_if_available_request`, 1121 :320-328). Test
  `secure_the_ball_by_the_player_on_the_ball_asks_with_his_sure_hands`.
- **InitSelecting**: a non-Move dispatch now takes the engine's tail, which was Unported
  before. RemoveConfusion goes on to the next step. A Hail Mary bomb without a target ends the
  action. Every other action publishes DispatchPlayerAction. Test
  `the_other_dispatches_take_the_engine_tail`. Site 1188 (a foul dispatched without a target,
  only from an engine-loaded step) stays (b).
- **EndTurn bribes**: reclassified (a). In bb2025 only the "bribes" inducement type has
  AVOID_BAN, so the converter's "not the one inducement" mark cannot be set. Both sites are
  debug-asserted.
- **Needs players.rs (the other lane)**:
  - Baleful Hex removal at the turn start (end_turn `refresh_players_for_turn_start`, the
    table's HAS_TO_MISS_TURN) needs
    `Players::remove_property(&mut self, slot: Slot, p: Prop) -> bool`. It removes a property
    the table (not the overlay) holds and returns false when the representation cannot.
  - The drive-end unzap of every zapped player needs `unzapped()` to answer `Some` whenever
    the zap bits equal `g.zapped`, beyond ZAP_HELD.
  - The two free modifier skills at the jump (jump.rs 635, 702) need
    `Players::skill_before(&self, slot: Slot, a: SkillId, b: SkillId) -> Option<bool>`: the
    order of the player's skills as the engine lists them (roster, then gained), `None` when
    it is not held.
  - Swift as the Breeze's option (jump.rs 616, 715) needs a re-roll-modifier-choice action
    kind, which is an API change. It stays blocked.
- **Merged origin/fast-core-legal aa2c2b329** (league options). The list now offers nothing
  at the Mvp step's parked wait (`mvp::PH_PARKED`, the engine's wait without a prompt; a
  check in `an_mvp_nomination_lists_the_sets_of_the_size_asked`). The Trickster hunk the
  other lane wrote is already in, as `move_squares`: the step fills those with
  `trickster::eligible` at the wait. The engine's behaviour on an ineligible square is under
  "Suspected engine defects" (the Rust engine re-runs the step; Java ignores the command).
- Gates on the merged tree (debug `m37s_r10d_debug.exe`, fast `m37s_r10d.exe`):
  - forced2 760 games: 0 differences, 0 OUTs; 15 STOPs (13 Saboteur, 2 Juggernaut).
  - m37s_r9 jump 160 / init 120 / catch 200 / star 200, m37s_blockgate 240, m37s_r5 160:
    0 differences, 0 panics, 0 OUTs.
  - Engine self-play: f1 720 games, 0 differences, 718 over and 2 JD-002 Referee waits
    (61081, 61095); k1 200 games, 0 differences, all over.
  - Fast self-play f1: 719 over and 1 JD-002 (61089).
  - `--verify-fastpath` lineman 1-20: 0 mismatches, position 3,496 bytes (unchanged).
  - Unit tests: ffb-fast 1,567 and bridge 110 on the round's commit, and 1,571 and 110 on
    the merged tree: all pass.
  - Cache-only full oracle (`m37s_r10d_or_full`, full.txt, 13,612 games, 100 % hits):
    agent_miss 0, sound_refused 0, oracle_equal 10,290,455 of 10,290,455, 0 differences,
    0 OUTs. Its 123 STOPs are the same as round 8's (115 Juggernaut, 8 Safe Pass).
- **Merged origin/fast-core-legal 236d1fd2f** (Baleful Hex on a table player is class a,
  unzap rebuilt from the table, the double zap). Two edits on this side:
  - The decider asks a dump-off thrower his own Pass question (legal/prompt.rs, the hunk
    from the other lane, with a check in `the_defenders_block_skills_go_to_his_coach`).
  - forced.rs: both lanes had taken force bit 1024 (`leapdt` and `foendturn`), so
    `foendturn` moves to 8192. The option names, not the bits, name the games.

  On that tree: m37s_r5 160 games and m37s_blockgate 240, 0 differences, 0 OUTs; fast
  self-play f1 719 over and 1 JD-002; unit tests ffb-fast 1,572 and bridge 110, all pass.
- Blocking post-die sites (`unported_sites.py --blocking`): 62 → 59 on this lane's commit,
  57 after the first merge, 53 after the second (the other lane's end_game, end_turn,
  special_effect and wisdom sites): multi_block 10; prayer 5; drop_falling_players, jump 4;
  pass_steps, special_effect 3; init_selecting, apothecary, block_chainsaw,
  catch_scatter_throw_in, end_turn, select_blitz_target_end 2; 12 other files 1.

### Lane S, round 11 (representation work: Swift as the Breeze, the knocked-down set, the blitz target's end)

- **EndBlocking, a slot of 20 or more (item 4): no state growth.** The knocked-down set no
  longer keeps a 20-bit mask per team. It keeps up to seven entries of slot + 1, seven bits
  each, in the same 50 raw bits (49 used), so any slot 0 to 63 fits (`end_blocking::KNOCKED_MAX`,
  `knocked_set`, `put_knocked_set`). One block knocks down at most four players: the attacker,
  two defenders of a multiple block, and a player pushed into the crowd. An eighth player is
  class a, debug-asserted in `set_param`. Position size is unchanged, so no byte cost goes to
  the user. Tests: the 27 end_blocking tests, rewritten for the entries.
- **Jump: Swift as the Breeze (item 3), ported with an additive action kind.** The new kind
  is `act::RE_ROLL_MODIFIER_CHOICE` = 92 (Small: a = `SkillId`, b 0). It is documented in
  `LEGAL_ACTIONS.md` (round 5 table) and `SEARCH_API.md` (kinds table). No existing code, list
  order or list format changed.
  - jump.rs:
    - Payload: bit 15 of the re-roll word is the engine's `usingModifierIgnoringSkill` (`SWIFT_SHIFT`).
    - The failed roll asks with `modifierChoiceOffered` set when the skill would save the jump (`swift_saves`).
    - The re-roll offer after a used re-roll asks too (re_roll_possible false).
    - Against Diving Tackle the skill's leap does not trip.
    - The command checks the option (`modifier_option`), marks the skill used and leaps without a roll.
  - The list offers the skill beside the offer's re-rolls (legal.rs catch-all at StepJump). `legal_dialog.rs` takes it from the engine's `modifierOptions`.
  - `legal_bridge.rs` maps it to `ReRollModifierChoice` (JUMP). The runner maps the engine's one-skill choice back to it.
  - Tests:
    - `swift_as_the_breeze_is_a_modifier_option`;
    - `swift_as_the_breeze_after_a_re_roll_and_against_diving_tackle`;
    - `swift_as_the_breeze_without_an_option_changes_nothing` (20 jump tests pass).
  - Forced set `m37s_r11_swift`: halfling + Jordell Freshbreeze v slann, both ways, 78901-78960, `harnessForce=leapdt+swift@3`. The new force bit 16384 `swift` picks the one-skill option.
    - Result: 120 games, 80,986 decisions, 100 % native, 0 differences, 0 STOPs, 0 OUTs.
    - Probe run (`m37s_r11_swift_b`, an `eprintln` in forced.rs, removed after): 4 forced choices of [SwiftAsTheBreeze] at rolls 3/5, 4/5, 4/5 and 2/4, all followed with 0 differences.
  - The two free modifier skills (jump.rs 673, 753) still wait for `Players::skill_before` from the other lane.
- **SelectBlitzTargetEnd, both sites ported.**
  - The Blood Lust selected branch (engine :145-166). It clears the target's mark, sets defender none, sets the Blood Lust action, marks the blitz used, then the move sequence with `bloodlust_action`.
  - The cancelled selection with used skills. When the player has acted, each skill is marked used. The Frenzied Rush / Slashing Nails grant is taken back, and a grant the table does not track is class a, asserted. The position is restored on any failure.
  - Tests: `a_blood_lust_blitzer_drops_the_target_and_moves`, `a_cancelled_selection_with_a_used_skill`.
- **InitSelecting 1188 (a foul dispatched without a target)**:
  - InitFouling takes `act::FOUL` naming the defender.
  - The legal list offers it for the foul targets.
  - A foul dispatch without a target publishes only DispatchPlayerAction, as the engine does.
  - Tests: `the_foul_command_names_the_defender` and new asserts in `the_other_dispatches_take_the_engine_tail`.
- **CatchScatterThrowIn**:
  - `catch_ball` uses `use_team_held` for the team re-roll.
  - Its other refusals are asserted: Catch's own re-roll is always held, and a source outside the step's table cannot occur.
  - The two sites are class a.
- **Pushback, a defender both rooted and chomped**:
  - The engine runs Take Root and Monstrous Mouth (both priority 1) in its registry's HashMap order. Either one ends the push with the same parameters, and the last value of each is the same. Only the report differs, and the fast core keeps no reports.
  - The fast core takes it as chomped.
  - Test: the `both` case in `a_rooted_or_chomped_defender_is_not_pushed`.
  - The site (685) stays for the other `hooks` refusals: a skill/property mismatch, no OLD_DEFENDER_STATE before a Stand Firm or Side Step, and a third player in an answer map.
- **multi_block, Indomitable's choice of two (570)**:
  - The engine's StepDoubleStrength shows `DialogPlayerChoiceParameter(INDOMITABLE)` and returns `cont()` without `with_prompt`.
  - Its answer, `Action::IndomitableChoice`, has no producer in the harness: it is used only by the step, the server's command handler and the client encoder. No agent arm, forced action or bridge mapping exists.
  - So no harness game can answer it, and the forced set would need an engine-side prompt first. Not ported.
  - The other nine multi_block sites (fourth result, shared result, mid-loop Regeneration offer, Pastries, raise tails, two Getting Even results) are not done this round.
- **The star oracle's last miss, an off-dialog agent answer** (round 10 probe output, star
  set): `AGENT_MISS seed 5955 decision 491 InitMoving: miss kind 2 path [(9, 8), (8, 8), (7, 9),
  (6, 8)] (n 96) acting 48 action Some(BlitzMove) at Coord { x: 10, y: 7 } ma 4 move 0 flags
  0x400 skills [BallAndChain, ...]`. The heuristic agent answers a Ball and Chain blitzer's
  move with a path the engine's dialog does not offer: Ball and Chain moves by the scatter, not
  by a chosen path. The agent plays off the dialog, so the list is not missing anything.
- **Sites in other lanes' files** (not edited here):
  - injury.rs helpers: block_chainsaw 149/193, drop_falling_players 258/274/323, fall_down 62, stab 74.
  - select.rs 114 (the stalling route search in a kick-off return).
  - end_turn 655 (the drive-end unzap; the other lane is porting it).
  - jump 673/753 (`Players::skill_before`).
- Gates (debug `m37s_r11c_debug.exe`, fast `m37s_r11c.exe`):
  - m37s_r11_swift 120 games: 0 differences, 0 STOPs, 0 OUTs.
  - m37s_blockgate 240 games: 0 differences, 0 OUTs, 1 Juggernaut STOP (also in round 10's run).
  - m37s_r5 160: 0 differences, 0 STOPs, 0 OUTs.
  - m37s_r9 sets: jump 160 and init 120 clean; catch 200 has 1 Safe Pass STOP and star 200 has 3 Juggernaut STOPs, both also seen in round 10. 0 differences and 0 OUTs in all four.
  - forced2 380 games (random agent): 0 differences, 0 OUTs; 15 STOPs (13 Saboteur, 2 Juggernaut), as in round 10.
  - Engine self-play: f1 720 games and k1 200 games, 0 differences, 0 STOPs.
  - Fast self-play f1: 719 over, 1 JD-002 Referee (empty list).
  - `--verify-fastpath` lineman 1-20: 0 mismatches, position 3,496 bytes (unchanged).
  - Legal oracle on m37s_r11_swift (`m37s_r11c_or_swift`, no cache):
    - oracle_equal 80,746 of 80,746; agent_miss 0, sound_refused 0, extra 0;
    - Jump 25 of 25 equal (the modifier option included).
  - Unit tests: ffb-fast 1,576 and bridge 110, all pass.
  - `unported_sites.py --check`: up to date (739 sites).
- Blocking post-die sites (`--blocking`): 53 → 45.
  - By file: multi_block 10; prayer 5; drop_falling_players 4; pass_steps and special_effect 3; apothecary, block_chainsaw, end_turn and jump 2; 12 other files 1 each.
  - Removed this round: catch_scatter_throw_in 2 (class a), select_blitz_target_end 2 (ported), jump 2 (Swift as the Breeze ported), init_selecting 1188 (ported), end_blocking (class a).

### Lane S, round 12 (the multiple block's apothecary step, pushback, the two Indomitable waits)

- **Indomitable (StepDoubleStrength)**: the engine shows the dialog and waits with no agent
  prompt, so no harness game leaves it (under "Suspected engine defects": an agent-prompt gap;
  Java's server waits for the client's answer the same way).
  - The fast step now waits the same way: `double_strength::start` gives Continue, and the old Unported site is gone.
  - The legal list at the two-player INDOMITABLE choice lists nothing (`the_indomitable_player_choice_lists_nothing`), since the dialog rule gives no answers without a prompt. So the wait is class d in effect.
  - The one-player skill-use dialog keeps its two USE_SKILL answers.
- **ApothecaryMultiple (multi_block.rs)**, ported with unit tests from the engine's:
  - A fourth injury result keeps the step's own team's results, in order (`keep_own`), as the engine's `retain` at the start does. Four results of one team, or a fourth with no block result of mode Attacker / Defender to tell the team, stay b.
  - Getting Even with several results (the engine's maps keyed by player): one keyword pushes a GETTING_EVEN step per result; several put each matching result in the keyword question (`several_getting_even_results_push_or_ask_each`).
  - The RAISE_DEAD position question with several candidates: asked before the keyword questions, and answered by the raising team (the step team's opponents). Covered by `a_dead_player_with_two_raise_positions_asks_the_raising_team`, the legal arm, the decider in `legal/prompt.rs`, and the bridge's loader of the open `selectPosition` dialog.
  - The Bretonnian Pastries (`step_apothecary_multiple.rs` :470-617):
    - The statuses widen to 4 bits, with WAIT_FOR_PASTRIES_USE, USE_PASTRIES and DO_NOT_USE_PASTRIES.
    - Which results the open dialog offered the pastries for is kept in `Entry::phase` (`PH_OFFER << i`). The bridge loads it from the dialog's `inducementType`.
    - The DO_REQUEST and NO_APOTHECARY offers, and the offers after the apothecary rolls.
    - The answer (USE_INDUCEMENT with the pastries and the player): the other offers are reset, a use is spent and a D6 rolled, 2+ puts the player in the reserves. ACKNOWLEDGE declines.
    - The double-attacker-down special and the applied final statuses.
    - The legal list offers the pastries per offered player. `legal_dialog` adds USE_INDUCEMENT when a description names an inducement. The steps' command gate admits USE_INDUCEMENT at ApothecaryMultiple.
    - Tests: `knock_outs_are_offered_the_pastries`, `used_pastries_put_one_player_in_the_reserves`, `pastries_for_a_player_not_offered_them_change_nothing`, `a_double_attacker_down_gets_the_pastries_once`, `the_multi_block_dialog_lists_the_pastries_it_offers`.
  - Raise tails: the held candidate's slot taken is class a (debug-asserted). Candidates the table does not hold stay b. A class-c gate at entry (`raise_held`) was tried and withdrawn: it refused 26 of the 4,113 start-run games (Plague Ridden renegades and nurgle; `no_game_of_the_sets_is_refused_at_entry`).
  - Left b: the mid-loop failed Regeneration offer (re-roll / inducement), and a single Apothecary step's shared result.
  - New forced harness option `multiblock` (forced.rs, force bit 32768): an offered Multiple Block replaces a Block or Blitz activation. New set `m37s_r12_multi` (undead_sk, khemri_sk, nippon_sk; 320 games; `harnessForce=multiblock+pastries@3`, Getting Even on, 2 pastries).
  - Probe counts on that set, before the port (320 games):
    - apothecary-multiple starts with results: 116;
    - pastries offers: 5;
    - mid-loop regeneration offers: 3;
    - a fourth result, a shared result, several Getting Even results and the position question: 0.
  - After the port the set's OUTs went from 14 to 6. All 6 are the regeneration offer: 3 at the step and 3 loader refusals of a `preRegeneration` wait.
- **Pushback** (the rest of 685):
  - No starting square: the step waits, as the engine's bare `cont()`.
  - No old defender state counts as having tackle zones (the engine's `unwrap_or(true)`).
  - No attacker, or the attacker on the square: class a.
  - The hooks' other refusals stay b: two players on one square, a chain that does not fit, a skill / property mismatch, a third player in an answer map.
- **select_blitz_target 197**: Shot to Nothing's Hail Mary grant ported, and ungranted at the end. Zoat's Hypnotic Gaze stays b (players.rs).
- **end_turn**: the argue-the-call refusal is class a.
- **Apothecary (single)**: the raise slot taken is class a. `Tail::Unheld` stays b (the raise gate withdrawn, as above).
- **drop_falling_players 301** stays b, owned by the helper lane. The Ball and Chain rush fall needs InjuryTypeDropGFI with the block defender as its attacker, and injury.rs has no such helper.
- **init_selecting 1161** is truly d: the list offers receivers on the pitch only.
- Gates (debug `m37s_r12d.exe`, fast `m37s_r12f.exe`, before the origin/fast-core-legal merge):
  - m37s_r12_multi 320: 0 differences, 0 STOPs, 6 OUTs (all the regeneration offer).
  - m37s_blockgate 240: 0 differences, 0 OUTs, 1 Juggernaut STOP (as before).
  - m37s_r5 160: clean.
  - forced2 380: 0 differences, 0 OUTs, 15 STOPs (13 Saboteur, 2 Juggernaut; as before).
  - `--verify-fastpath` 1-20: 0 mismatches, position 3,496 bytes.
  - ffb-fast lib tests 1,591 pass.
- **Merge of origin/fast-core-legal 4652e4f29** (merge 94b832412; the only conflict was UNPORTED_SITES.md, regenerated). Position still 3,496 bytes.
- **Jump's two free modifier skills (jump 673/753) ported**:
  - The merge gives `Players::skill_before`, which follows the engine's skill order: [Pogo, Leap, Very Long Legs], or [Very Long Legs, Leap] for a frog.
  - It also gives the conversion refusal `convert::jump_order_held` in `raise_of`, which refuses any other order.
  - So `free_candidate` now asks about the first candidate in that order, as the engine does.
  - The one Err left, two candidates `skill_before` cannot order (a non-Pogo skill with the Pogo property), is class a and debug-asserted.
  - The `a_declined_free_skill_fails_the_jump` test now expects Leap to be asked for Leap + Very Long Legs. All 40 jump tests pass.
- Gates after the merge and the jump port (debug `m37s_r12md.exe`, fast `m37s_r12mf.exe`):
  - m37s_r9_jump 160: clean.
  - m37s_r12_multi 320: 0 differences, 0 STOPs, 6 OUTs (the regeneration offer, as before).
  - m37s_r12_multi under `--legal-oracle`: every step oracle_equal, 0 missing, 0 extra, 0 sound refused. ApothecaryMultiple was listed 4 of 4 times.
  - m37s_blockgate 240: 0 differences, 0 OUTs, 1 Juggernaut STOP.
  - m37s_r5 160 and m37s_r9_init 120: clean.
  - forced2 380: 0 differences, 0 OUTs, 15 STOPs (13 Saboteur, 2 Juggernaut).
  - Engine self-play f1 720 and k1 200: 0 differences, 0 STOPs.
  - Fast self-play f1: 719 over, plus 1 JD-002 Referee empty list (as in round 11).
  - `--verify-fastpath` 1-20: 0 mismatches.
  - ffb-fast lib tests: 1,591 pass.
  - m37s_r9_catch 200: 0 differences, 0 OUTs, 1 SafePass STOP (as before).
  - m37s_r9_star 200: 0 differences, 0 OUTs, 3 Juggernaut STOPs (as before).
  - m37s_r11_swift 120: clean.
  - ffb-fast-bridge tests: 110 pass, 7 ignored.
- Blocking table after the merge: 37 post-die sites.
  - multi_block 5, prayer 5, drop_falling_players 4, special_effect 3.
  - block_chainsaw 2, end_turn 2, pass_steps 2.
  - 1 each: init_selecting, select, apothecary, breathe_fire, fall_down, getting_even, kickoff, punt_steps, pushback, select_blitz_target, stab, swoop, trap_door, wisdom_of_the_white_dwarf.
- Helper-owned and other-lane sites after the merge:
  - block_chainsaw 149/193 (handle_chainsaw_modified, injury.rs).
  - drop_falling_players 258 (BlockProneForSpp types), 274/323 (handle_block_modified / prone), 301 (DropGFI with an attacker).
  - fall_down 62 and stab 74.
  - select.rs 114 (kick-off return stalling).
  - end_turn 655, narrower after the merge: an unzap of a frog that holds a grant, or of a table with no known base.
  - getting_even 105, new from the merge: a Hatred next to a temporary Hatred.
  - prayer 190/202/264 (trainable count unknown; Leap learned with Very Long Legs).
  - special_effect 183/195/197.
  - select_blitz_target 200 (Zoat, players.rs).

### Lane S, round 13 (the mid-loop Regeneration, pushback bounds, the declared block's fast path)

- **ApothecaryMultiple: the failed Regeneration re-roll** (`step_apothecary_multiple.rs`
  `ask_for_regeneration_re_rolls`, ported in `multi_block.rs`):
  - A failed Regeneration roll keeps its result marked "pre-regeneration" when the player has a
    re-roll for it (a Mortuary Assistant / Plague Doctor use left, or the team re-roll / skill
    `find_re_roll_options` finds). The mark is bit 15 of the result's high word (results 1 and
    2) and `Entry::phase` bit 64 (result 0): the payload does not grow.
  - The three questions, after the regeneration rolls: one fail with an inducement
    (DialogUseInducement), one fail without (`askForReRollIfAvailable`: the team re-roll or a
    single-die skill, else the result passes), several fails (DialogReRollRegenerationMultiple).
  - The answers: USE_INDUCEMENT with the type and the player re-rolls him (a use spent, the
    Plague Doctor's apothecary use too; no type spends a team re-roll), no player or one not
    held passes every result; USE_RE_ROLL / USE_SKILL / DECLINE_RE_ROLL answer the offer. A 4+
    regenerates the player and removes his result; with no result left the step ends at once
    (the engine's empty working list).
  - The legal list (legal.rs ApothecaryMultiple arm): the offer's re-rolls, or USE_INDUCEMENT
    per failed player, the bare decline and ACKNOWLEDGE.
  - The bridge loads the mark (`runner.rs`: the `preRegeneration` refusal removed; a
    pre-regeneration result that is REGENERATED already is still refused).
  - Tests: `several_failed_regenerations_are_asked_together`,
    `a_chosen_regeneration_is_re_rolled_with_the_inducement`,
    `one_failed_regeneration_is_offered_the_inducement`,
    `one_failed_regeneration_of_the_playing_team_is_offered_the_team_re_roll`.
  - New forced option `regenreroll` (forced.rs bit 65536: the home team buys a Mortuary
    Assistant, and the coach answers the regeneration question with the first player), new set
    `m37s_r13_regen` (undead / khemri / nippon, 4 lines, seeds 79161-79320,
    `harnessForce=multiblock+pastries+regenreroll@3`).
  - Probe counts (debug build, removed after): m37s_r13_regen 320 games, the inducement
    question once, answered with the player, the re-roll rolled and failed; m37s_r12_multi 320
    games, the inducement question 3 times, declined (the random agent's bare answer). The
    several-fails question and the team-re-roll offer were reached by unit tests only.
  - m37s_r12_multi: 6 OUTs → 0 (the 3 step refusals and the 3 loader refusals).
  - The refusal left at the regeneration is `injury::regenerate`'s partner case (Two for
    One), refused at entry: class c, asserted.
  - A skill answer with no offer open, or naming a skill that does not re-roll one die: class
    d (no dialog offers it).
- **The single Apothecary step's shared result** stays b: the Getting Even wait drops the
  status the step needs to go on, and the bridge would have to load statuses of a step that has
  not started. Not reached in 640 games of the two sets.
- **Raise candidates the table does not hold** stay b. What the 26 games of round 12 needed:
  they came from the withdrawn gate's test (`ALLOWS_RAISING_LINEMAN` anywhere in the match), wider
  than a raise. The only team that raises past the table is renegades with the star Guffle
  Pusmaw (Plague Ridden; eligible for chaos, chaos_ogre, chaos_pact, chaos_troll, nurgle,
  renegades): 5 Lineman positions against `RAISE_CANDIDATES` 3 (orc 4). Holding 5 costs two more
  `PlayerData` per team in `Raise::cands` and two in `TableX::next` (table memory, not the
  Position), and a wider `raise.n` in codec.rs (cache keys): both files are outside this lane.
  The apothecary `Tail::Unheld` is the same table and stays b with it.
- **Pushback's hook refusals** (bounded from the engine):
  - A hook's skill without its property, or the property without the skill (Grab, Eye Gouge,
    Stand Firm, Side Step): class a. Each property belongs to its skill only, and the engine's
    temporary property grants are Prevent Armour Modifications, Ignore Tackle Zones When Moving
    and Has To Miss Turn only (`the_hooks_skills_and_their_properties_go_together`).
  - A chain that does not fit: a push chain can turn (each push chooses among three squares),
    so on a 26x15 pitch it is bounded only by the players, up to 21 pushes. The CHAIN word holds
    4; relative 2-bit directions in CHAIN plus GRAB's 14 free bits would hold about 12. Stays b.
  - A third player in an answer map: up to CHAIN_MAX + 1 Stand Firm / Side Step players against
    2 per map; GRAB's free bits could hold 2 more for one map. Stays b.
  - Two players on one square: a multiple block whose first chain moves the second target
    after his starting square was published. Stays b.
- **The dump-off single-die skill** (the other lane's hunk, 96e738f3b): in after the round-12
  merge (`rerolls()` covers the thrower's skills, `legal/prompt.rs` gives the thrower's coach
  the question). New test `a_failed_dump_off_lists_the_throwers_single_die_skill`.
- **Four multi_block decision sites classed d** (hook_command ×2, keyword_answer ×2: a command
  no open question offers).
- **Speed: the pre-die cuts** (no fixed target: as fast as we can). Profile `fast-bench
  --selfplay --kinds` (one thread), `legal_hot` ns a decision by waiting step. All timings were
  taken on a machine shared with a BC training run: only the relative shares carry over.

  | step | lineman 1-20: share of legal_hot | legal_hot ns | trials | rolled | k1_scope share |
  |---|---|---|---|---|---|
  | InitMoving | 24.4 % | 17,588 | 3.5 | 3.5 | 8.3 % |
  | BlockRoll | 18.3 % | 2,240 | 8.8 | 1.1 | 8.4 % |
  | InitSelecting (declared) | 17.7 % | 50,426 | 74.9 | 9.5 | 5.3 % |
  | InitSelecting (select) | 12.6 % | 2,479 | 0 | 0 | 11.3 % |
  | InitBlocking | 11.1 % | 25,988 | 23.0 | 20.0 | 8.8 % |
  | Setup | 5.7 % | 1,245 | 1 | 0 | 3.6 % |
  | InitThrowTeamMate | - | - | - | - | 47.2 % (55 trials, 53 rolled) |
  | TOTAL | 4,394 ns | | 5.9 | 1.2 | 8,351 ns |

  The ordered list, with an estimate each (lineman, ns a decision of `legal()`):
  1. **InitBlocking: the block command's 34 steps before the die** (done this round). Its 21
     BLOCK trials (one per player on the pitch: the step takes any defender, and each runs the
     Block sequence to BlockRoll and rolls) now take a fast path, `fastpath::plain_declared_block`:
     the stack of the block roll is a copy of a canonical run's, with the defender's state and
     square delivered to the entries that took them, and InitBlocking's, InitActivation's and
     BlockRoll's writes made directly. Any defender on the pitch (team-mate or not, next to the
     attacker or not; `plain_pair_with`). Test
     `the_block_command_at_a_declared_block_equals_the_machine_on_random_positions` (80,000
     positions, 16,652 answered, each held to the machine); debug builds hold every answer to the
     machine (`shortcut`). Measured: InitBlocking 25,988 → 17,678 ns (ns per trial 1,133 → 770),
     TOTAL 4,394 → 4,065 ns (−7.5 %); k1_scope InitBlocking's share 8.8 % → 6.2 %. What a trial
     still pays: the machine and position copies, the fast path and its stack copy.
  2. **The select list's block targets by masks** (done, `activations_direct`): the ACTIVATE_BLOCK
     loop reads `near1 & blockable_idle` in place of `block_target` per opponent (debug builds
     check each bit). Small: under 0.05 µs.
  3. **Trials shared between targets, InitBlocking** (next): with item 1 a BLOCK trial is one
     fast-path answer; the 21 differ only in the defender's state, square and the dice count.
     Listing them without a trial needs the verdict known (Accepted unless a step after the die
     refuses): that is early stop's rule (every entry under BlockRoll's wait in the early-stop
     set), so it waits for the table. Estimate: the rest of InitBlocking, about 0.3 µs.
  4. **Route search share**: the search is 3.1 µs of InitMoving's 17.6 µs and 4.2 µs of the
     declared InitSelecting's 50 µs; per decision about 0.25 µs. A search reused across the
     consecutive squares of one mover (the table after one step is the old table less the square
     left) would save most of it; it needs a proof that no other position change (a ball, a
     player knocked down) slips between; not done.
  5. **The select list itself** (12.6 %, 2.5 µs at 22 % of decisions, no trials): the per-player
     reads (`limits::allows`, the dump-off test, the declarations) are already one pass with
     masks; what is left is the code writing. Estimate: under 0.1 µs a decision.
  6. **After the table reaches 0 (early stop)**: InitMoving's and the declared InitSelecting's
     rolled move trials (the square is read after the die), BlockRoll's re-roll trials, and on
     k1_scope the team-mate throw's 53 rolled trials a list (47 % of k1_scope; the band snapshot
     already shares the run up to the throw). Round 6's estimate stands: about 0.9-1.0 µs of
     lineman's `legal()` and most of InitThrowTeamMate.
- **Merge of origin/fast-core-legal b9fa7b4f7**: conflicts only in the two generated files
  (regenerated). Table 742 sites, early stop 127 kinds.
- Gates (debug `m37s_r13md.exe`, fast `m37s_r13mf.exe`, after the merge):
  - m37s_r12_multi 320: 0 differences, 0 STOPs, 0 OUTs (6 before).
  - m37s_r13_regen 320: clean; under `--legal-oracle`: 222,915 checks all equal, 0 missing,
    0 extra (ApothecaryMultiple 6 of 6).
  - m37s_blockgate 240: 0 differences, 0 OUTs, 1 Juggernaut STOP (as before).
  - m37s_r5 160: clean.
  - forced2 380: 0 differences, 0 OUTs, 15 STOPs (13 Saboteur, 2 Juggernaut; as before).
  - skill_dir `--legal-oracle` from cache2: 655,160 checks all equal, 0 missing, 0 extra; 0
    differences, 0 OUTs (the 38 known agent-loop STOPs).
  - Engine self-play f1 720 and k1 200: 0 differences, 0 STOPs.
  - Fast self-play f1: 719 over, plus the 1 JD-002 Referee empty list (as before).
  - Debug self-play k1_scope 200: 200 over, no assertion (every fast path held to the machine).
  - `--verify-fastpath` 1-20: 0 mismatches, position 3,496 bytes (unchanged).
  - forced2 `--legal-oracle` (live; cache2 has no recording under the current key): 371,141
    checks all equal, 0 missing, 0 extra; 0 differences, 0 OUTs.
  - ffb-fast lib tests 1,599 pass; ffb-fast-bridge 110 pass + 7 ignored, and the move-squares
    test fixed: it walked the engine's player map in its HashMap order, so what it granted, and
    its met counts, changed from run to run (Two Heads / Titchy dodgers 18 and 34 on one build,
    against its 20). The ids are sorted now and Two Heads is granted every fourth player (32).
- Blocking table after the merge: 32 post-die sites.
  - prayer 5, multi_block 4, drop_falling_players 3, special_effect 3.
  - block_chainsaw 2, pass_steps 2.
  - 1 each: init_selecting, apothecary, end_turn, fall_down, getting_even, kickoff, punt_steps,
    pushback, select_blitz_target, stab, swoop, trap_door, wisdom_of_the_white_dwarf.
  - multi_block's 4 are all b: the fourth result (×2, payload), the shared result, the raise
    candidates not held. pushback's 1 is the hooks' payload limits (b).

### Lane S, round 14 (continuation entries: the pushback payload limits; route-search reuse)

- **Continuation entries** (`stack::F_CONT`, `machine.rs`): one holding for what a step's payload
  cannot hold, without growing the Position or the Entry.
  - A continuation is an Entry of the owner's step kind with flag bit 3 (`F_CONT`). While the
    owner waits as the current step it sits on top of the stack; for an owner not yet started it
    sits right below the owner's entry.
  - Before the owner runs (`apply_command`, `run_with`), the machine pops the consecutive F_CONT
    entries of the owner's kind into `Fx` (at most `CONT_MAX` = 2). The step reads them with
    `fx.conts()` and writes them with `fx.set_conts()`.
  - After the step, the machine puts them back: on top for Continue / Repeat; under the
    re-inserted step for `push_self`. Otherwise they go with the step. A step that waits on the
    stack with continuations is debug-asserted and halts Unported.
  - Publishes never reach an F_CONT entry (the three walks of `publish_walk` skip them).
  - Hot-path cost: one peek at the stack top per step. `--speed` lineman 1-20: apply_mean 231.2 →
    237.9 ns. Shared machine, within run-to-run noise.
- **Why the board cannot stand in for it**: several chains can end on the same last square. The
  engine's locked pushback squares are in neither the fast Position nor the cached view
  (`cache.rs` keeps only `pushback_locked`), so the path of the chain must be held.
- **Pushback, held** (`steps/pushback.rs`, `Held`, `Chain`):
  - The CHAIN word keeps the first 4 pushes (CHAIN_MAX).
  - The CONT_CHAIN continuation holds:
    - word 0: the root square + 1, when the chain does not start on the game defender's square;
    - word 1: the count of further pushes;
    - from word 2: 5 directions a word.
    - The cap is `CHAIN_CAP` 23 (the engine's bound is 21: the players on the pitch).
  - The CONT_ANSWERS continuation holds the Stand Firm / Side Step answers by chain position
    (4 bits a position). It is written only when the two-player answer map is full.
  - **The player on the starting square is pushed, whoever he is**
    (`state.defender = fieldModel.getPlayer(coord)`). In a multiple block the other target's
    chain can push someone onto this target's square; he is pushed now, and the root is held.
  - Every source of `Outcome::Unported` in `hooks` is now debug-asserted (class a), and the
    tsv row moves from b to a:
    - a starting square and chain that do not fit the position: the step's own state, which only
      the step changes while it waits;
    - no attacker, or the attacker on the square (r7);
    - a hook's skill without its property (r13);
    - a chain position past CHAIN_CAP.
  - Unit tests: `a_chain_longer_than_the_entry_holds` (7 pushes), `a_third_answer_is_held`,
    `the_player_on_the_starting_square_is_pushed`, and `the_machine_carries_the_continuation`
    (through `Machine::apply`). The two impossible-state cases of
    `the_unported_branches_change_nothing` became asserts.
  - **Bridge** (`runner.rs`):
    - Engine answer maps of more than two players are carried as bridge-only F_CONT entries
      (phase `PUSHBACK_RAW`).
    - `pushback_held` rebuilds the chain (with a locked square: the one chain that fits, or the
      fast step's when it is among those that fit) and the answers by chain position.
    - `compare_view` compares the Held structs and leaves the fast top continuations out of the
      stack comparison.
    - Limit: a root other than the defender, with a chain under way, cannot be found on entry.
      The fast step's root is taken when a player stands there.
  - New forced option `pushchain` (forced.rs bit 524288; the other lane has 131072 and 262144): the first occupied square at a
    pushback choice, and "no" to Stand Firm / Side Step.
  - New set `m37s_r14_chain`: chaos dwarf (Stand Firm) against orc, human and nippon (Grab /
    Side Step); 4 lines, seeds 79401-79560, `harnessForce=pushchain@3`.
  - **Probe counts** (removed after; diff checked):
    - m37s_r14_chain, 320 games, 3,649 Pushback decisions: 0 chains past 4, 0 third answers,
      0 roots held.
    - m37s_blockgate 240, m37s_r12_multi 320 and m37s_r13_regen 320: 0 of each.
    - These three paths are reached by the unit tests only. Natural play does not build the
      five-in-a-line clusters a chain past four needs, and pushchain changes only the choice
      among squares that are all occupied.
- **ApothecaryMultiple's fourth result (×2) and the shared result: not done.**
  - `set_param(e, p)` has no context and no access to the stack. Holding a fourth result would
    need a machine hook in the publish walk, inserting a continuation below a step not yet
    started.
  - Every result reader of the step (about 50 `result(e, i)` / `status_of` sites) would then need
    to read across the entry and its continuations, and the bridge would need to load more than
    three results.
  - The design is the same F_CONT entry, below the owner. Estimate: 2-3 hours with the gates.
  - The team of the "team cannot be told" case (site :1227) is the acting team at the step's
    start (`acting == game.home_playing`, engine :351-357). Reading it needs either the context
    in `set_param` or a bit set by `on_push`, plus a bridge load of that bit.
  - Neither path was reached in 960 games (r12_multi, r13_regen, blockgate).
- **Raise candidates 3 → 5** (the other lane's 9b197a445, merged):
  - Every roster's raise positions now fit, renegades' 5 included.
  - The two refusals stay b, narrowed (multi_block `!r.held[raising]`, apothecary
    `Tail::Unheld`). `convert::raise_of` still leaves a raise unheld when:
    - a candidate has a custom keyword no player of the match carries (the slot map holds the
      match's custom keywords only);
    - or the team is full (32 players).
  - Raise candidates with custom keywords exist (e.g. a Dark Elf lineman):
    `runner::tests::some_raise_candidates_have_custom_keywords`.
  - Holding them needs the slot map to take the roster's lineman keywords (convert.rs, the
    cache keys): the other lane's files.
  - New set `m37s_r14_raise`: renegades with Guffle Pusmaw against halfling, wood elf and goblin;
    4 lines, seeds 79601-79760, half with `harnessForce=multiblock@3`.
    - 320 games (debug): 0 differences, 0 STOPs, 0 OUTs.
    - Probes on the raise in Apothecary and in ApothecaryMultiple: 0. A raise by Plague Ridden
      needs Guffle's own block to kill, a few in a thousand games, so the 5-candidate raise is
      reached by unit tests only.
  - After the merge (debug `m37s_r14xp.exe`, fast `m37s_r14xf.exe`):
    - m37s_r12_multi 320: 0 differences, 0 STOPs, 0 OUTs.
    - m37s_blockgate 240: 0 differences, 1 Juggernaut STOP (as before).
    - m37s_r14_chain 320 `--legal-oracle`: 222,637 checks all equal (as before the merge).
    - Engine self-play f1 720: clean.
    - `--verify-fastpath` 1-20: 0 mismatches, position 3,496 bytes.
    - Tests: ffb-fast 1,608 pass, bridge 113 pass.
    - Blocking table: 16 post-die sites, all b.
- **Reach of the round 12-13 unit-only paths** (probes in the bridge at every compared
  ApothecaryMultiple decision; removed):
  - m37s_r12_multi 320: the one-fail inducement question 3 times.
  - m37s_r13_regen 320: the one-fail inducement question once.
  - 0 in both sets: the several-fails question, the team re-roll offer, several Getting Even
    results, the RAISE_DEAD position question, three results held.
  - These need two Regeneration targets both casualties in one multiple block, or a raise with a
    dead player of the step's team. Still unit-only.
- **Speed: route-search reuse** (`legal/routes.rs`, `Inputs`):
  - *Proof.* `run_inputs` reads the position only through `Inputs::of`: the mover's square,
    movement, current move, extra rushes, Ignore Tackle Zones; the dodge table (the tackle-zone
    sets, harder-dodge set, base minimum, count-zones flag); the occupied squares; the rush
    probability; the loose ball, or the pick-up square and probability. Every table array it
    reads back is stamped with this search's epoch. So the observable table (`n`, the cells, the
    first cell per square, `layers`, `overflow`, `masked`, `start`) is a function of (inputs,
    first-step mask, jumps).
  - A search with the last search's inputs and mask, and no jumps either time, keeps the last
    table and does not run.
  - Why not reuse across a mover's squares: after a step the best routes from the new square are
    not in the old table (the old table holds the best route from the old square only, and the
    occupancy changes: the old square is freed, the new one taken). Only an equal-input repeat
    is sound.
  - Test `a_repeated_search_is_the_fresh_table`: 40,000 searches over random positions,
    changed in one input at a time (or not at all), with jump searches between. Every table is
    equal to a fresh search's, cell for cell and bit for bit (28,273 reused, 9,594 searched).
  - Measured (one thread, shared machine):
    - `--selfplay --kinds` lineman seeds 21-60: InitMoving legal_hot 11,317 → 8,491 ns; declared
      InitSelecting 34,615 → 26,349 ns; TOTAL 4,097 → 3,946 ns.
    - The kinds rows time repeated lists of one position, which the reuse favours.
    - The whole loop (`--selfplay` 1-300 ×3): 9,034 → 8,979 ns a decision. Within noise.
    - The real hit is a declared player's list followed by the StepInitMoving list on the same
      board.
- **InitThrowTeamMate, the trials' common prefix**: the run up to the throw is already shared
  (one `throw_snapshot` per distance band; each square only runs from StepThrowTeamMate on).
  - The throw roll is the same for every square of a band (same dice, same modifiers), but the
    scatter and landing read the square. A second snapshot after the roll would share only the
    roll step.
  - Every trial past the roll rolls dice, so it is Accepted unless a later step refuses. That is
    early stop's rule. The gain is left to early stop.
- Gates (debug `m37s_r14dp.exe` with the probes, fast `m37s_r14f.exe`):
  - m37s_r14_chain 320 (fast, `--legal-oracle`): 0 differences; 222,637 checks all equal, 0
    missing, 0 extra (Pushback 3,649 of 3,649). 7 Saboteur STOPs; 10 OUTs, all MoveDodge
    `reRollSource: "Pro"` (the loader's known refusal).
  - m37s_r12_multi 320 and m37s_r13_regen 320 (debug): 0 differences, 0 STOPs, 0 OUTs.
  - m37s_blockgate 240 (debug): 0 differences, 0 OUTs, 1 Juggernaut STOP (as before).
  - m37s_r5 160 (debug): clean.
  - skill_dir `--legal-oracle` from cache2: 655,160 checks all equal, 0 missing, 0 extra; 0
    differences, 0 OUTs (the 38 known agent-loop STOPs).
  - Fast self-play f1: 719 over, plus the 1 JD-002 Referee empty list (as before).
  - forced2 380 `--legal-oracle` (live, fast build): 0 differences, 0 OUTs, 15 STOPs (13
    Saboteur, 2 Juggernaut; as before); 337,861 checks all equal, 0 missing, 0 extra.
  - Engine self-play f1 720 and k1 200: 0 differences, 0 STOPs.
  - `--verify-fastpath` 1-20: 0 mismatches, position 3,496 bytes (unchanged).
  - Debug self-play k1_scope 200: 200 over, no assertion.
  - ffb-fast tests: lib 1,604 pass (6 ignored), the integration tests (unported_sites
    included) pass; ffb-fast-bridge 111 pass + 7 ignored.
- Blocking table: 31 post-die sites (pushback's payload site is gone).

### Lane S, round 15 (ApothecaryMultiple's fourth result and shared result; MoveDodge "Pro"; constructed positions)

- **ApothecaryMultiple holds up to six results** (`MAX` 6: three in the entry, `IN_ENTRY`, three
  in an F_CONT continuation).
  - `Recv::Spill` (`machine.rs`): a step's `set_param` answers it when its entry is full. The
    publish walk records the owner (up to `SPILLS` = 2 a parameter); after the walk
    `Machine::spill` finds the owner, inserts an empty continuation right below it when it has
    none, and hands both to the new `Steps::set_param_cont` (default Unknown; `rules.rs` sends
    ApothecaryMultiple's to `apothecary_multiple::set_param_cont`). An orphan continuation popped
    by `run_with` is skipped. The publish walk's hot path gains one match arm; the spill is
    `#[cold]`.
  - The step's readers take the entry with its continuation: `trait Res` (the entry alone, or
    `W { e, c }`), `at` / `at_mut` map result `i` to the entry or the continuation. `start` and
    `command` wrap the entry with `fx.conts()` and put the continuation back (`W::put_back`);
    `legal.rs` reads the waiting step with the stack top (`W::of_stack`). The pastries offer marks
    live in each holder's phase (`offered`, `set_offered`).
  - `set_param`: a result that does not fit first drops the other team's results (`keep_own`, as
    before); only a fourth of the step's team, or one whose team cannot be told yet, spills.
  - **The shared result** (`InjuryResultShared`, the single Apothecary step's status synced by
    uid): `shared` finds the result of the same player and mode in the entry or the continuation
    and holds the single step's status as this step's (`status_of_single`: DO_NOT_USE /
    RESULT_CHOICE split by the request bit into the pastries' answers; new status
    `WAIT_FOR_IGOR_USE` 11, held before the step starts only). A full entry without the player
    spills, so a fourth result's status reaches the continuation.
  - Unit tests: `a_fourth_result_goes_to_the_continuation_below_the_step` (the machine's spill,
    a fifth into the same continuation, the started step's read), `the_step_applies_four_results_with_its_continuation`,
    `the_shared_result_reaches_the_continuation`, and the r12 test's crowd case (now held).
  - **Bridge**: `load_payload_cont` loads results past the third into a continuation; `loaded`
    puts it below an unstarted step and on top for the waiting step; `dialog_loads_cont` /
    `getting_even_loads_cont` fill the waiting step's; `compare_view` folds each continuation into
    its owner (`read_view` of the pair) and compares the stacks without them. An unstarted step's
    own-team statuses are loaded through `status_of_single` (they were read as FRESH). A result is
    read as REGENERATED only when the engine has not reported it again (`alreadyReported` false:
    the engine's first pass clears the flag, the others are reported again, regenerated ones are
    not); a crowd push's stun to the reserves (injury 9, no apothecary) had been read as
    REGENERATED (m37s_r15b_scene's 62 differences).
  - Sites: the two r12 b rows and the r13 shared-result b row are gone; new class a rows
    (`set_param_cont`'s seventh result, debug-asserted: at most six results in a multiple block;
    the trait default; `shared`'s unknown status, debug-asserted).
- **MoveDodge `reRollSource: "Pro"`** (the 10 OUTs of m37s_r14_chain): the step's source list
  names Pro and Pro TRR in the codes of Sure Hands and Pass (no dodge re-roll), so a command's Pro
  is recorded and loaded. m37s_r15a_chain (320, fast, `--legal-oracle`): 0 differences, 0 OUTs
  (was 10). `convert::tests::the_re_roll_skills_and_source_names_equal_the_engines` asserts the
  old list (`move_dodge::SOURCE_NAMES[..5] == reroll::SOURCE_NAMES[..5]`): convert.rs is the other
  lane's; the line must become `[..3]` (handed over).
- **Loader refusals**: every `Err` of `runner.rs`'s loader and of convert.rs was listed; over the
  latest skill_dir (862), forced2 (380 ×2) and star (200) runs every one counts 0 OUTs. The
  MoveDodge "Pro" one was the only one met (m37s_r14_chain), now ported.
- **Constructed positions** (`forced.rs` → `constructed.rs`, option `harnessScene`): a setup force
  cannot build a chain past four (a push goes into an occupied square only when all of its up to
  three squares are taken, so a one-wide column (`formation`, kept: m37s_r15p_column 320, 0
  differences, 0 OUTs, 0 chains past four) never chains, and eleven players a side set up in
  wide zones cannot make a block five deep). So the runner builds the position mid-game:
  `runner::diff_game_core` takes a `rebuild` callback asked at each decision; when it changes the
  engine's game (only through the engine's public API: `FieldModel::set_player_coordinate`,
  `set_player_state`, `Player::add_skill`), the fast game and the slot map are dropped and entered
  again from the changed engine state, and both engines play on to the end, compared at every
  decision. Scenes (at the first activation prompt of each home turn, one per turn in turn):
  `chain` (a 3-wide block up to six deep behind the blocked player), `crowd` (a multiple block on
  the sideline whose pushes go into the crowd: four results of the targets' team), `crowdregen`
  (`crowd` with Regeneration on the eight opposing players). The scene's activation is declared
  through the tweak, and so are the scene's push choices: `chain` pushes along the row (the
  occupied square in the pushed player's row; `pushchain`'s first occupied square turned the
  chain diagonal, out of the block: m37s_r15c_chain reached no chain), `crowd` into the occupied
  sideline square. Version 2: the crowd scenes' eight opposing players get armour 3 and Stunty
  (more results, more casualties). Scenes are played live only (`--no-cache`).
  - Reach report `FFB_FAST_REACH` (stderr lines at compared decisions, counted with
    `probe_count.py <out> FFB_FAST_REACH`): pushback chain past the entry, root held, answers past
    the entry; ApothecaryMultiple with a fourth result (waiting or on the stack), several failed
    Regenerations, the re-roll offer, the RAISE_DEAD position question, the keyword question.
  - Set `m37s_r15_scene` (version 1, seeds 91801-92000, 400 games, exe r15e): 0 differences,
    0 OUTs, 20 known STOPs; scenes built 4,005, not built 2,207 (no player offered a block, or
    fewer than eight opponents on the pitch); reached (decisions): the re-roll offer of a failed
    Regeneration 1,078, a pushback chain past the entry 937, the Getting Even keyword question 10.
  - Set `m37s_r15_scene2` (version 2, seeds 92001-92400, 800 games, exe r15g): 0 differences,
    0 OUTs, 20 known STOPs (Saboteur / Juggernaut / ReRollOffer no-progress, as before); scenes
    built 6,384; reached: ApothecaryMultiple current with 1 / 2 / 3 results 1,003 / 4,046 / 179,
    the re-roll offer 3,207, a chain past the entry 2,031, **answers past the entry 2**, the
    keyword question 30.
  - Not reached yet: a fourth result (both targets down with their armour broken and both
    pushes into the crowd in one block), several failed Regenerations in one step, the RAISE_DEAD
    position question, the root held (a multiple block whose other target's chain moved the
    first pushed player off the defender's square, in a chain past four), a Plague Ridden raise
    by Guffle Pusmaw (needs a renegades spec with the star). Their unit tests stand; a scene that
    also forces the dice is the next step (the harness may set the engine's dice only through
    the tweak's choices today).
- **Gates** (all 0 differences, 0 panics, 0 OUTs):
  - Debug (debug asserts on), exe r15dp: m37s_r12_multi 320, m37s_r13_regen 320, blockgate 240
    (1 known STOP), r5 160, forced2 380 (15 known STOPs), m37s_r15_scene2 800 (20 known STOPs).
  - Fast with `--legal-oracle`, exe r15g: m37s_r14_chain 320 (7 known STOPs; was 10 OUTs),
    forced2 live 380, skill_dir from cache2 (no bias) 862 (38 known STOPs), star 6,560 (68
    known STOPs: Juggernaut / Kaboom / Safe Pass no-progress, 4 engine-without-prompt; one
    AGENT_MISS line, seed 5955, the known Ball & Chain agent miss of r10).
  - Engine self-play on the legal lists: f1 720, k1 200.
  - `--speed --verify-fastpath` (seeds 1-20, 3 reps): 0 mismatches, 87.5 % fast; fast apply
    193 ns a decision against 202 ns for r14xf in the same minute (no change beyond noise);
    position 3,496 bytes, unchanged.
  - Bridge lib tests: 115 pass, 1 fails: `convert::tests::the_re_roll_skills_and_source_names_equal_the_engines`
    (the convert.rs line handed over above). ffb-fast tests pass.
  - `unported_sites.py --check`: 742 sites (a 360, b 17, c 93, d 222, unclassified 50 as
    before); b down from 20.
- The version-1 scene files (`m37s_r15_scene*.txt` at `@1`) no longer load (version 2); kept as
  the record of the r15b-r15e runs. (m39) Runnable copies at `@3`:
  `docs/fast/matchups/m37s_r15_scene_v3.txt`, `_one_v3.txt`, `_chain_v3.txt`; no cert set reads them.

### Round 16 (lane S): searched scenes, the skill echo, no unclassified site

- Searched scenes (`constructed.rs`, `harnessScene=fourth|regen2|raise|even2|guffle|root@2`, one
  per game): the dice are found by replaying the game (the engine's counted stream; k draws
  burned before the block, the first k whose activation reaches the goal is played). No die is
  set by hand, no engine edit. Probe `m37s_r16_search_probe.txt` (36 games, exe of 12-28 17:50,
  `m37s_r16h_probe`): 0 differences, 0 STOPs, 0 OUTs.
  - fourth found 6/6: a fourth result waiting 11, current with 4 results 11.
  - regen2 found 6/6: several failed Regenerations 6, a failed Regeneration's inducement 6
    (the scene gives the blocked team a Mortuary Assistant: no other source asks in the other
    team's turn).
  - raise found 5/6: the RAISE_DEAD position question 5 (the crowd without Stunty: Stunty
    prevents the raise).
  - guffle found 6/6 (Guffle fielded at the setup by the tweak; Plague Ridden raises from a
    BLOCK only, so he blocks).
  - even2 and root not found: even2 needs two Getting Even players among one step's results
    (10 not built, 24 not found); root's chain onto the second target's square pushes the
    second target himself on (the chain goes into the occupied square), and the order of the
    two pushes follows the dice.
- Fixed on the way: the multiple step's position answer (ported in r12) was refused by
  `steps::command`'s keyword/position filter (5 OUTs ApothecaryMultiple); the AM loader read a
  crowd-push stun as a regenerated result (it now needs a casualty roll; 4 differences in
  regen2).
- STOPs (item 4): the star oracle's 68 no-progress STOPs and the 4 engine-without-prompt stops
  are the random agent's SkillUse placeholder (`UseSkill{Block}` for every skill it has no arm
  for: Juggernaut, Kaboom, Safe Pass re-ask; Bullseye answered as Block swoops without Swoop).
  `docs/fast/tools/stop_cost.py`: r15 star lost 28,552 decisions (0.57 %); skill_dir 29,002
  (4.24 %), forced2 6,678 (1.93 %), scene2 8,695 (1.58 %), chain 1,662 (0.74 %). The harness
  force `skillecho` (forced.rs) answers with the asked skill: star with it
  (`m37s_r16e_star_echo`, 6,560 games, `--legal-oracle`): 4,959,042 decisions, 0 differences,
  0 STOPs, 0 OUTs. (`matchups_with_opts.py` adds the option to a matchup file.)
- Classification (item 3): every site classified; `unported_sites.py --check`: 742 sites, a
  387, b 16, c 93, d 246, unclassified 0. New class-a asserts in init_selecting.rs (deselect
  canAvoidDodging, avoid_dodging, gain_hail_mary) and tentacles.rs (another re-roll source);
  swoop's TTM_SCATTERS_IN_SINGLE_DIRECTION is a (its assert belongs to swoop.rs's owner).
- b sites and players.rs (item 2): deselect Gaze goes with the Zoat port; deselect ungrant
  needs the base kept on a raise-derived table; grant_enhancement needs a second concurrent
  tracked grant (one grant a table today); select_blitz_target needs
  ExcuseMeAreYouAZoat → HypnoticGaze in `tracked_enhancement` and TRACKED, and two grants for a
  player with two tracked skills.

### Round 17 (lane S): the skill echo on every set, the early-stop switch, the grant design

- The eleven certification sets with `harnessForce=skillecho@3` (`m37s_r17e_<set>.txt`, made
  by `matchups_with_opts.py`), recorded into the private cache `D:/ffb_fast/cache_m37s_echo`
  (the existing engine run too: the answers change), every one with `--legal-oracle`
  (`m37s_r17e_<set>`):

  | set | games | decisions | differences | STOPs | OUTs | oracle checks = equal | missing | extra |
  |---|---|---|---|---|---|---|---|---|
  | full | 13,612 | 10,240,160 | 0 | 0 | 0 | 10,220,525 | 0 | 0 |
  | options | 1,000 | 758,401 | 0 | 0 | 0 | 758,318 | 0 | 0 |
  | skill_dir | 862 | 646,446 | 0 | 0 | 0 | 646,002 | 0 (56 in 1 before the fix) | 0 |
  | star | 6,560 | 4,959,042 | 0 | 0 | 0 | 4,946,203 | 0 | 0 |
  | bias | 492 | 335,936 | 0 | 0 | 0 | 335,929 | 0 | 0 |
  | forced | 720 | 492,960 | 0 | 0 | 0 | 491,680 | 0 | 0 |
  | inducement | 200 | 136,967 | 0 | 0 | 0 | 136,423 | 0 | 0 |
  | forced2 | 760 | 525,383 | 0 | 0 | 0 | 523,719 | 0 | 0 |
  | options2 | 280 | 221,981 | 0 | 10 | 0 | 221,373 | 0 | 0 |
  | forced3 | 460 | 319,527 | 0 | 0 | 0 | 318,607 | 0 | 0 |
  | inducement_same | 20 | 14,033 | 0 | 0 | 0 | 13,993 | 0 | 0 |

  options2's 10 STOPs are the old TeamSetup ConfirmSetup loop (every options2 run since m24);
  the echo took away its 12 Saboteur STOPs. The unlisted decisions (BuyInducements unsupported,
  ApplyKickoffResult overflow) and the route-check rows are the same as before the echo.
- Found (mine, fixed): StepDropFallingPlayers after the attacker's Saboteur yes and a failed
  roll (skill_dir, the first state the echo reached): every pass rolls again
  (`SaboteurBehaviour`), so any command changes the state; the direct arm listed only the
  dialog's answers (56 codes missing in 1 decision). `drop_falling_players::rerun_rolls` now
  sends it to the trial list; unit test in legal.rs. Nothing for the other lane.
- Early stop (item 2): `Scratch::early` defaults to `EARLY_STOP_ALL`, so the commit that brings
  the blocking post-die sites to 0 turns it on with no other edit. `--legal-early` (diff) runs
  it on in a side build and re-runs the full trial of every stopped trial, counting a verdict
  that differs (by step and by kind); `--early-unchecked` (selfplay) measures without the
  check. The team-mate throw squares (`trial_from_throw`, band snapshots) took no early stop:
  `throw_with_early_stop` now runs them through the early machine. Side checks, 0 wrong
  verdicts each: skill_dir 249,950 stops (73,530 team-mate throws), forced2 591,064, star
  1,937,209 (592,462 team-mate throws); the oracle stayed equal in all three. With the
  blocking sites (13 at the run: prayer 3, special_effect 3, apothecary, drop_falling_players,
  end_turn, getting_even, multi_block, select_blitz_target, trap_door; 8 after the merge and
  this round's class-a sites) a stopped trial whose
  run would go on to one of them would be Accepted where the full trial gives Unported or
  Refused: none in these sets.
- legal_hot under load (selfplay, one thread, ns a decision, off → on unchecked): lineman
  6,100 → 4,063 (-33 %; InitMoving 28,287 → 8,874, InitSelecting declared 55,122 → 33,786);
  k1_scope 10,069 → 9,824 (-2.4 %) before the throw path, 4,153 (-59 %) with it
  (InitThrowTeamMate 120,973 → 18,114: more trials, as the band reuse is lost, at 113 ns each).
- Scenes (item 4): even2 found 2 of 6 (the Getting Even keyword question 4, a fourth result 2;
  `m37s_r17b_scenes`, 0 differences); root searches both push orders (try k: k / 2 draws, order
  k % 2) and is still not found (24 not found, 9 not built).
- The two `should_panic` tests that need debug assertions are `cfg(debug_assertions)`.
- After merging lane T's convert commit (9d6c3a83a) (gate `m37s_r17f_skill_dir`: every game
  reconverted from the echo cache, 0 differences, oracle 646,002 equal), with players.rs
  given for it:
  - Zoat → Hypnotic Gaze: `tracked_enhancement` and `TRACKED` take Excuse Me, Are You a Zoat?
    (once a game: tracked outside the activation and removed at its end, as the other four;
    the engine's `enhancement_skills` is edition-blind), select_blitz_target grants it; unit
    test. convert.rs `GRANTS` owes the Zoat entry (lane T) before the engine's side of such a
    game reads back.
  - Class a now, debug-asserted: deselect's ungrant (every table with a grant knows its base,
    as end_feeding asserts since r6). Class c, debug-asserted "refused at entry":
    apothecary's `Tail::Unheld` and multi_block's unheld raise (an unheld Getting Even keyword
    is refused at entry; RAISE_CANDIDATES 5 and the slot map's raise keywords from lane T r14
    hold every raise but a full team of 32, a stated limit lane T refuses at entry and at
    purchase; multi_block's line is the one the coordinator gave lane T, word for word).
  - Left b for the grants: grant_enhancement and select_blitz_target with another grant or a
    Wisdom grant held (one per table); the design below, which needs convert to read two.
- Grant design (item 3):
  - Bound from the data: in bb2025 the tracked skills (Frenzied Rush, Slashing Nails, Shot to
    Nothing, Incorporeal) and the Zoat are held only by stars, one each (Glart Smashrip,
    Roxanna Darknail, Gloriel Summerbloom, Gretchen Wächter, Zolcath); no roster position has
    one. So one tracked grant a player, two a team (INDUCEMENT_STARS_MAX), four a match. Two
    at once need one grant to outlive its activation while the second star acts.
  - Held as a small fixed array of (slot, skill, source) entries, not a table per grant, so
    it moves into the Position unchanged once the table is fixed per game after m37:
    `grants: [Grant; 4]` (`Grant` with a source: tracked or Wisdom; an empty entry with
    slot NO_SLOT), kept sorted by slot so comparison and hashing do not depend on the order
    the grants were made in. The granted player is the table's player with the entries'
    enhancements applied where the rules read him (`tracked_enhancement` /
    `wisdom_enhancement` are pure functions of the player and the entry); ungrant = clear
    the entry. Until it moves, the table keeps the one-grant derive as today and the second
    entry goes in the same array; no table is rebuilt per grant.
  - convert.rs must fill and compare the array (today `GRANTS` and one `grant()`): one change
    set with lane T.
  - The Zoat: done (above). A coach's UseSkill of the Zoat's skill at StepSelectBlitzTarget
    reaches it (not a special in bb2025: canGazeAutomaticallyThreeSquaresAway only).
- Classification: 742 sites, a 387, b 16, c 93, d 246 before the merge; after it (lane T r14
  took 3 b off) and this round's: 746 sites, a 394, b 10, c 95, d 247, unclassified 0; 8
  blocking post-die sites (end_turn 2, prayer 2, special_effect 2, select_blitz_target 1,
  trap_door 1).

### Round 18 (lane S): the grant list, the two debug reds, the setup loop, the certification list

- Red 1, `BlockChoice without a block result` (10 panics, debug scene gate): not the scene and
  not the class. The oracle's trial sent a BLOCK_CHOICE whose die index is past the roll's
  dice at BlockRollMultiple (repro `m37s_r18_bc1o`: undead_sk v human_sk 92413, raise scene,
  decision 32, die 2 of a two-dice roll). The engine takes it, publishes no BLOCK_RESULT
  (`block_roll().get(index)` is None), and StepBlockChoice then waits with no prompt. No list
  offers it. `block_roll_multiple::command` now refuses it (class d, unit test).
- Red 2, regen2 92408 ApothecaryMultiple.injuryResults: not debug-only. The release exe gives
  the same result with and without the oracle. The bridge loader read a regenerated Stunty
  crowd push on a 9 (Badly Hurt with no casualty roll) as not regenerated; `runner.rs`
  `load_apothecary_multiple` fixed. The game now has 628 decisions and 0 differences.
- The grant list (players.rs; convert.rs + codec.rs in ONE commit, 568123de4):
  - `TableX` holds one entry per source, `grant` and `wisdom`, each with the table without it
    (`base`, `wbase`; `root()` clears both). `derive` makes a tracked grant next to a held
    Wisdom grant and the reverse, giving the same table in either order (`keep` dedups).
  - Ungrant clears the entry; remade/unzapped strip both entries and make both again.
  - convert `GRANTS` holds the Zoat. `keep_both_table` and codec tag 4 carry both entries.
  - cache.rs reads tag 4 through `keep_both_table`. Test
    `a_game_with_both_grant_entries_is_kept_and_replays_equal`: heuristic seed 4 of
    `human+star.grombrindal@data/teams_grants v orc_sk wisdomgrant`, kept, replay ledger
    equal.
  - select_blitz_target 200 and init_selecting grant_enhancement are class a now.
  - special_effect 226 (a zap of a grant holder) is class a, proven in `zap_player`. The wizard
    casts only in the END_OF_OWN_TURN and END_OF_OPPONENT_TURN windows. StepEndFeeding pushes
    those windows after `mark_skills_tracked_outside_of_activation_and_remove_effects` has
    removed the acting player's enhancement. Every tracked grant is the acting player's, so it
    has gone before any zap.
  - The only acting change inside an activation is a Swoop, and the thrower in a Swoop holds
    no tracked grant. Grants come only from a Blitz, a Gaze, a Hail Mary or Incorporeal.
    Gretchen, the one Incorporeal player, has no Throw Team-Mate, and Intensive Training
    offers stars nothing.
- Wisdom + a tracked star on one team, and the Zoat gaze (item 3):
  - The bb2025 eligibility lists never put Grombrindal on a team with a tracked-skill star
    (`docs/fast/tools/star_skill_teams.py`: SHARED []).
  - So `data/teams_grants/bb2025/team_human.json` gives four human players the tracked skills
    (Frenzied Rush, Slashing Nails, the Zoat, Shot to Nothing), and Grombrindal is hired.
  - New force `harnessForce=wisdomgrant`. It declares Wisdom first and, with a Wisdom grant
    held, a Blitz by a tracked-skill holder. At the blitz target it uses the Zoat's skill once
    per selection; the agents offer only the Frenzy/Claws gains.
  - Reach lines `FFB_FAST_REACH grant list: ...` are in runner.rs.

  | run | games | decisions | differences | both entries (decisions) | Zoat grant | Wisdom only | FR | SN | StN | Inc |
  |---|---|---|---|---|---|---|---|---|---|---|
  | `m37s_r18_wisdom_forced` (oracle) | 120 | 92,734 | 0 | 64 (FR 28, SN 34, Zoat 2) | 79 | 755 | 54 | 60 | 11 | 0 |
  | `m37s_r18_wisdom_tracked` (no force) | 120 | 92,535 | 0 | 0 | 0 | 788 | 106 | 78 | 16 | 0 |
  | `m37s_r18_tracked_stars` (250 star lines of r17e, real stars) | 1,000 | 764,617 | 0 | 0 | 0 | 1,458 | 344 | 107 | 40 | 66 |

  Without the force, no agent uses the Zoat's skill: 0 Zoat grants even with Zolcath fielded.
- options2's 10 ConfirmSetup STOPs (item 4) were caused by the ENGINE random agent, not the
  fast core.
  - `canonical_setup_action` caps the setup at 11 on the pitch. Under `maxPlayersOnField=10`
    the engine refuses the confirmation and the agent confirms again, forever. The fast core
    mirrored the refusal.
  - Fix in `harness.rs` `Player::act`: the random agent confirms once the maximum stands on
    the pitch. The setup draws nothing, so the game stays deterministic.
  - The 10 games now play to the end: 7,802 decisions, 0 differences, 0 STOPs.
  - They are re-recorded fresh into `D:/ffb_fast/cache_m37s_echo` (key 99dbac1bb7b8596f), not
    reconverted.
- Tests on the final tree, all green:
  - release: ffb-fast 1609, bridge 120, start 9;
  - debug, the whole suite: ffb-fast 1615, bridge 120, start 9.
  - The debug suite found one stale case: `an_incorporeal_move_parks_with_the_enhancement`
    built a table without the grant, which is now class a. It is now an `assert_impossible`.
- The whole debug scene gate (`m37s_r16_search_probe.txt`, 72 games, oracle) on the final tree
  ran as `m37s_r18c_debug_scenes` with exe `m37s_r18c_debug.exe`, 6 threads. It was stopped
  at 40 of 72 games.
  - Done: fourth 12, regen2 12, raise 12, even2 random 4. All had 0 differences, 0 panics,
    0 STOPs and 0 OUTs, with the oracle.
  - Not done: the even2 heuristic, guffle and root games. Their searched scenes replay the game
    up to 2 x draws times per home turn. One even2 heuristic game took more than 12 minutes in
    RELEASE under load, and debug is far slower. These lines need a debug run of their own
    with the machine free (certification list step 4).
  - The pre-grant run (`m37s_r18_debug_scenes`) stopped at 39 of 72 games with 0 panics.
- Merge: origin/fast-core-legal 57bf24dbe (lane T round 15) is merged. The conflicts in
  apothecary.rs and the tsv went to lane T's side (entry::raise_unheld, class_c), and the table
  was regenerated.
- Classification after the merge: 749 sites (a 399, b 6, c 96, d 248, unclassified 0). Blocking
  post-die sites: 5.

  | file | blocking post-die |
  |---|---|
  | prayer.rs | 2 |
  | end_turn.rs | 1 |
  | special_effect.rs | 1 |
  | trap_door.rs | 1 |

- Scene `root` (item 5), traced with `FFB_FAST_SEARCH_ALL` on human_sk v orc_sk 92431 (24
  tries):
  - Order 0 (the target on ROOT_A resolved first). The chain runs as designed: six pushes along
    ROOT_PATH, the sixth onto ROOT_B, then a seventh pushes the second target off ROOT_B to
    (3, 7).
  - Then the second target's block makes no Pushback prompt, and the player now on ROOT_B does
    not move. Each try's window ends at the next ActivatePlayer.
  - The root is the fast step's root square for an empty stack whose starting square is not
    the defender's square. The engine therefore never asked about the second target from ROOT_B
    in these tries. Once he is off his square, the attacker at (5, 7) is not adjacent to him at
    (3, 7).
  - Order 1 (the second target first). His push goes before the chain and breaks ROOT_PATH at
    the second push.
  - From the engine's code: bb2025 `generate_block_evaluation_sequence` publishes no
    STARTING_PUSHBACK_SQUARE for a target. It publishes only TargetPlayerId, NrOfDice,
    BlockRoll, DiceIndex, OldDefenderState and BlockResult. The first target's StepPushback
    ends by publishing `StartingPushbackSquare(None)`. So the second target's StepPushback
    takes its starting square from its own hook, at the defender's current square.
  - Not settled in r18 (settled in round 19: class a, he is pushed only from his own square):
    whether the engine skips the second target's push because he moved, or
    because of his die result. The step trace (`FFB_FAST_TRACE`) of one order-0 try settles
    it. If he is skipped because he moved, the state cannot be built through the engine's
    public interface: the engine pushes only a defender standing on his starting square.

### Round 19 (lane S): the cache key narrowed, root settled, debug scenes run, two speed cuts

- **The slow-engine cache key, narrowed** (26181e971, the other lane's `--cache-only` misses):
  - Out of the build key: cache.rs (the recording has its own MAGIC, now in the run key) and
    harness.rs. The agent answers the slow side depends on are versioned by hand:
    `harness::AGENT_VERSION` (1 = the r18 setup confirm). The test
    `the_unkeyed_slow_files_match_their_versions` fails when harness.rs or cache.rs changes
    without a matching AGENT_VERSION or MAGIC bump (the sha256 of each file without its test
    module, from build.rs).
  - data/: the team files a game reads are hashed per game into its identity
    (`jobs::team_files_digest`); `data/teams*` directories are out of the build key, so a new
    team directory moves nothing. The `[profile.*]` sections of Cargo.toml are out of it too.
  - Re-record cost: about 1 core-second a game (skill_dir 862 games in 215 s at 4 threads), so
    about 7 core-hours for cache2's 25k games. cache2 was re-recorded under the new keys, with
    the job lists rebuilt from the old key directories (`docs/fast/tools/extract_jobs.py`,
    `rerecord_cache2.sh`). Every set: 0 differences, 0 panics.

    | set | flags | new key | games |
    |---|---|---|---|
    | same20 | cash + bias + same star | 673c142102e883ae | 20 |
    | bias492 | bias | a7efc619ad14d9a5 | 492 |
    | bias720 | bias | b8325c5733ad98d7 | 720 |
    | cashbias1700 | cash + bias | b5a2e94600121b75 | 1,700 |
    | none7422, none14612, skill_dir (echo specs) | none | 433d3c4fe218bf34 | 7,422 + 14,612 + 862 |

  - `FFB_STARS_DIR` is in the run-time key (the runner sets it when any job of the run hires a
    star or the hire gate is on), so a matchup file without a star line has another key
    (no-flag: 1c9e00cb3b384f22) than one with (433d3c4fe218bf34). Read-side fix, keys
    unchanged: a `--cache-only` miss is looked up under the key with the variable the other
    way, and taken only for a game that hires no star with the gate off (the variable cannot
    have mattered); counted as `star_dir_hits` on the CACHE line. Check: amazon_sk mirror alone
    20 of 20 hits (`star_dir_hits=20`); skill_dir 862 of 862 under 433d3c4fe218bf34,
    `star_dir_hits=0`.
  - Byte check, old echo recordings (ea4fda4b64913e3d) against the new ones, skill_dir 862
    games (`compare_recs.py`, identity and conversion key skipped): 824 identical byte for
    byte. 38 differ, every one first in the strings: the order of a `playerIds` list, nearly
    always StepPickMeUp's. In 5 of them the game then takes another course.
  - The cause is in the engine, not the key or the agent: `step_pick_me_up.rs:78-103` collects
    the players in a std `HashSet` (RandomState, another order in each process). Java
    collects them with `Collectors.toSet()` (a `HashSet<String>`, the same order in every JVM)
    into an ArrayList. ffb-engine is not changed here; the finding goes to the user.
    `nondeterminism.md` lists the other live bb2025 hash orders that can reach dice: the skill
    hook registry (same-priority hooks), Animal Savagery's player list, Swoop's squares, the
    first inducement with a usage, and the prayer-end reports.
  - The fast core keeps the Pick-me-up players as a set and rolls in the command's order. A
    game played from `legal()` codes always rolls in rising slot order. SEARCH_API.md
    Guarantees: "One order for player sets".
- **Root: class a, proven.** The multiple block's second target is pushed only from the square
  he stands on:
  - step/bb2025/block/step_block_choice.rs:224-261 and
    step/action/block/util_block_sequence.rs:22-31 call `find_starting_square(attacker,
    defender's current coordinate)`; util/util_server_pushback.rs:42 builds the push from it;
    mutliblock/step_block_roll_multiple.rs:51-83 publishes no starting square of its own.
  - `pushback::hold_root` now debug-asserts; the unit test keeps the old case as documentation
    (in a debug build it checks the assert fires).
  - Evidence: run `m37s_r19_root` (12 games, release, oracle): 48 searches. With the second
    target's die now chosen to push (`constructed::pushing_die`, scene VERSION 3), about 21,900
    tried windows had both targets pushed back. The engine never pushed a player from a square
    he had left, and no `pushback root` reach line was written. The debugopt run
    (`m37s_r19_debugopt_root`): 12 of 12 games, 0 differences, 0 panics, oracle 9,101 of 9,101
    equal, wall 1,404 s.
  - The scene version is 3. The cert files (`m37s_r16_search_probe`, `m37s_r18_bc1`,
    `m37s_r18_rg1`, `m37s_r19_root`) say `@3`; older matchup files with `@2` are refused.
- **Debug scenes, affordable.** A `debugopt` profile in the workspace Cargo.toml (opt-level 1,
  debug-assertions and overflow-checks on; out of the cache key):
  - even2 + guffle (`m37s_r19_debugopt_scenes`): 24 of 24, 0 differences, 0 panics, oracle
    17,509 of 17,509 equal, wall 2,504 s (3 threads; single heuristic even2 games 500-1,220 s).
  - root: above.
  - Debug self-play with the early stop (`--early-unchecked`, so the debug asserts of the new
    cuts run): lineman 60 games, k1_scope 200 games, 0 refused.
- **Speed, the early stop on, two cuts** (legal.rs):
  - BlockRoll: the three `USE_PRO_BLOCK` answers are tried once per class (`try_alike`) when
    the step holds no re-roll source. A BLOCK_CHOICE out of the roll's range is not alike
    (tried, reverted: 9 of 20 lineman games refused).
  - A jumping player's routes (early stop only): one trial per jump square, the other routes
    through the same square take its verdict (`filter_jumps_from`; debug builds check each
    against a real trial).
  - Self-play, one thread, back to back (`docs/fast/tools/timing_r19.sh`). A = before the
    cuts, C = with them. "legal" is legal_hot TOTAL ns per decision.

    | set | A off | A on | C off | C on | legal A off → A on → C on |
    |---|---|---|---|---|---|
    | lineman 1-20 ×5, round 1 | 14,968 | 11,679 | 14,144 | 11,880 | 6,725 → 5,095 → 4,408 |
    | lineman, round 2 | 13,692 | 12,121 | 13,454 | 12,253 | 6,566 → 4,964 → 4,147 |
    | lineman, round 3 | 16,889 | 12,238 | 14,463 | 11,467 | 7,178 → 4,862 → 4,361 |
    | k1_scope 200 | 22,395 | 14,845 | 21,242 | 15,844 | 13,328 → 6,463 → 6,041 |
    | star (Morg v Varag) 1-20 ×5 | 20,746 | 17,197 | 18,690 | 17,897 | 10,100 → 6,557 → 6,462 |

  - The early stop takes 20-50 % off legal() and 10-35 % off a self-play decision. The cuts
    take a further 8-15 % off legal() on lineman (InitMoving 12,000 → 2,900 ns), less on
    k1_scope and star. The self-play spread between rounds (11,467-12,253 for C on) is as
    wide as the cuts' gain, so the whole-decision gain is within the noise.
  - What is left, lineman C on (legal_hot ns per decision of the kind): InitBlocking about
    33,000, InitSelecting (declared) about 30,000, select about 3,800; BlockRoll about 3,100.
    k1_scope and star: InitThrowTeamMate about 28,000-33,000 and InitBlocking about 33,000-40,000.
  - Parity of the cuts (m37s_r19c.exe):
    - skill_dir with `--legal-oracle --legal-early`: 862 games, 0 differences, oracle 646,002
      of 646,002 equal (r17e had 56 missing at DropFallingPlayers, fixed in r18), early
      247,328 stops 0 wrong.
    - forced2 (same flags plus its set flags): 760 games, 0 differences, oracle 523,719 of
      523,719 equal (as r17e), early 590,540 stops 0 wrong.
    - star: stopped at about 4,000 of 6,560 games when lane T's c32cba6f4 (no blocking site
      left, the early stop on by default) made the merged tree the m37 candidate; the
      candidate's certification runs star in full.
    - `--speed --verify-fastpath` lineman: 18,885 decisions, 87.5 % fast, 0 mismatches.

#### The m37 candidate (886f5ca35): the early stop on by default, its speed

lane T's c32cba6f4 left no blocking post-die site, so `EARLY_STOP_ALL` is true and every run
stops trials at their first die (the two early-stop tests now check the on state; the refusal
stays under a test-only table). Speed of the frozen candidate exe (`m37s_cert.exe`), one thread,
three repeats (`docs/fast/tools/speed_m37s.sh`). The machine was shared with this lane's
certification run (6 threads) and the other lane's.

| measure | lineman | k1_scope | star (Morg v Varag) |
|---|---|---|---|
| self-play ns/decision, 3 runs | 12,175 / 10,682 / 10,672 | 14,045 / 13,158 / 13,734 | 15,846 / 15,510 / 13,830 |
| legal_hot TOTAL ns, 3 runs | 3,882 / 3,800 / 4,198 | 5,639 / 5,600 / 5,417 | 5,945 / 6,190 / 5,541 |
| `--speed` fast copy+apply ns, 3 runs | 346.5 / 329.9 / 319.3 | (nurgle_sk) 397.8 / 386.2 / 377.6 | 356.6 / 350.3 / 351.6 |
| `--speed` engine ns, 3 runs | 113,029 / 106,139 / 100,382 | (nurgle_sk) 120,377 / 112,260 / 110,837 | 116,064 / 111,163 / 112,665 |

Against r19's back-to-back A off (no early stop, no cuts), legal_hot drops from about 6,800 to
about 3,900 ns on lineman and from 13,300 to 5,600 on k1_scope.

The top costs left for the tuning rounds after certification, as share × ns per decision
(legal_hot):
1. InitSelecting (select), the lister itself with no trials: lineman 22 % × 3,600 = about 800 ns;
   k1_scope 25 % × 5,300 = 1,330; star 26 % × 5,800 = 1,520.
2. InitThrowTeamMate, 83-112 trials a decision: k1_scope 4.3 % × 26,000 = about 1,110 ns;
   star 3.9 % × 28,000 = 1,100.
3. InitBlocking, 23 trials: lineman 1.9 % × 30,000 = 570 ns; k1_scope 740; star 1,000.
4. BlockRoll, 8 trials: lineman 36 % × 2,800 = about 1,000 ns; k1_scope 770; star 600.
5. InitSelecting (declared), 22-68 trials: 350-430 ns.

#### The m37 certification command list (run once by the final merge)

Use one frozen exe, `D:/ffb_fast/m37_cert.exe`, a copy of the final
`target/release/fast-bench.exe`, and the frozen debug exe `D:/ffb_fast/m37_cert_debug.exe`, a
copy of `target/debugopt/fast-bench.exe` (`cargo build --profile debugopt -p ffb-fast-bridge
--bin fast-bench`: opt-level 1 with the debug asserts, r19).
Cache `D:/ffb_fast/cache_m37_cert` is recorded on the first run. `M` =
`D:/ffb_fast/runs_start/matchups`. Every line is one command; nothing is scripted.

1. The eleven sets with skillecho, with the oracle and the early side check (`--legal-early`):
   - `m37_cert.exe --diff --cache D:/ffb_fast/cache_m37_cert --legal-oracle --legal-early --threads 8 --agent both --matchups M/m37s_r17e_full.txt --out D:/ffb_fast/cert_m37/full`
   - the same for `options` and `skill_dir`, with no extra flags
   - the same for `star`
   - the same for `bias` and `forced`, plus `--coverage-bias 1`
   - the same for `inducement`, `forced2`, `options2` and `forced3`, plus `--coverage-bias 1 --inducement-cash 2000000`
   - the same for `inducement_same`, plus `--coverage-bias 1 --inducement-cash 2000000 --hire-same-star`
2. Scenes: `m37_cert.exe --diff --no-cache --legal-oracle --legal-early --threads 4 --agent both --matchups M/m37s_r16_search_probe.txt --out D:/ffb_fast/cert_m37/scenes`, and lane T's constructed scenes (bncrush and trapdoors, one file): `m37_cert.exe --diff --no-cache --legal-oracle --legal-early --threads 4 --agent both --coverage-bias 1 --matchups docs/fast/matchups/m37t_bncrush.txt --out D:/ffb_fast/cert_m37/t_bncrush` (live only and without `--ledger`: a constructed scene has no recording). Expected: 320 games, 208,437 decisions. (zap2 and lashany are forced sets, step 3.)
3. Forced sets of both lanes, each line with its set flags, `--legal-oracle --legal-early`:
   - `M/m37s_r18_wisdom_forced.txt`, with no extra flags
   - `M/m37s_r18_setup.txt`, plus `--agent random --coverage-bias 1 --inducement-cash 2000000`
   - `M/m37s_r18_bc1.txt` and `M/m37s_r18_rg1.txt`
   - lane T's forced files, in the repo under `docs/fast/matchups/` (copies of
     `D:/ffb_fast/runs_legal/matchups/`). Each command is `m37_cert.exe --diff --ledger --cache
     D:/ffb_fast/cache_m37_cert --legal-oracle --legal-early --threads 8 --agent both
     --coverage-bias 1 <extra> --matchups docs/fast/matchups/m37t_<set>.txt --out
     D:/ffb_fast/cert_m37/t_<set>`. The options are in the matchup lines. The expected counts
     are from m37 lane T r16 (`m37t_r16h_<set>`). Games are twice the seeds, one game per agent.
     The stops are the random agent's known `UseSkill Block` loops, plus fo's games that end
     with no prompt.

     | set | extra | seeds | options in the lines | games | decisions | stops |
     |---|---|---|---|---|---|---|
     | bnc | | 937401-937460 | none (goblin Ball & Chain lines) | 120 | 84,938 | 6 |
     | bnc2 | | 937461-937580 | `harnessForce=targetbnc@3` | 240 | 160,555 | 0 |
     | feed | | 937701-937880 | `harnessForce=feed@3` | 360 | 225,774 | 3 |
     | options | | 938001-938460 | lash-out, chainsaw turnover, MVP, swoop options | 640 | 438,714 | 9 |
     | fo | | 938201-938300 | `harnessForce=foendturn@3` | 200 | 118,800 | 64 |
     | lashout | | 939801-940100 | `animalSavageryLashOutEndsActivation=false,harnessForce=lashout@3` | 600 | 412,641 | 10 |
     | lashany | | 944501-944800 | `animalSavageryLashOutEndsActivation=false,harnessForce=lashany+lashout@3` | 600 | 399,710 | 13 |
     | lashmate | | 945301-945600 | `animalSavageryLashOutEndsActivation=false,harnessForce=lashball+lashmate@3` | 600 | 415,900 | 13 |
     | zapwisdom | `--inducement-cash 2000000` | 940201-940520 | `harnessForce=zapwisdom@3` | 640 | 471,404 | 1 |
     | zap2 | `--inducement-cash 2000000` | 944801-944960 | `inducementWizardsMax=2,harnessForce=zap2@3` | 320 | 225,530 | 0 |
     | mercvi | `--inducement-cash 2000000` | 941401-941880 | `harnessForce=mercvi+itpick@3` | 960 | 666,183 | 0 |
     | mercvll | `--inducement-cash 2000000` | 941901-942380 | `harnessForce=mercvll+itpick@3` | 960 | 677,746 | 0 |

     The team of 32 has no matchup file. A raising team is held up to 31 players, a stated limit
     refused at entry and at purchase. Its gate is the unit tests (`entry::raise_unheld`,
     `buy_inducements` remake refusal) in steps 4 and 5. It fired 0 times over every set.
     The debug gate of lane T (step 4, `m37_cert_debug.exe --diff --ledger --no-cache
     --legal-oracle --threads 4 --agent both --coverage-bias 1 <extra>`) runs on zap2, lashmate,
     mercvi and bncrush (bncrush without `--ledger`).
4. Debug: `m37_cert_debug.exe --diff --no-cache --legal-oracle --threads 4 --agent both --matchups M/m37s_r16_search_probe.txt --out D:/ffb_fast/cert_m37/debug_scenes`, the same on `M/m37s_r18_wisdom_forced.txt`, and `cargo test -p ffb-fast -p ffb-fast-bridge -p ffb-fast-start` (debug profile, the whole suite).
5. Release unit tests: `cargo test --release -p ffb-fast -p ffb-fast-bridge -p ffb-fast-start`, then `python -I docs/fast/tools/unported_sites.py --check`.

Green means:
- 0 differences, 0 panics, 0 STOPs and 0 OUTs in every set;
- oracle missing = extra = 0, and the early side check has 0 wrong verdicts;
- the debug runs show no assert;
- unported unclassified = 0.

#### Design note for after the m37 freeze: the strict table / Position split (lane T r17, no code)

The user asked for this split. The table is fixed for the game. Everything that changes lives
in the Position.

Today the Position holds one `Players`, 16 B: a reference to a `TableX` plus an identity. Any
change to a player makes a new `TableX`, kept for the process and found by `content_hash`,
and moves the reference there. The changes are zap, unzap, raise, grant, prayer, Intensive
Training and hire.

**The fixed table, laid out at the start.** For every player the table holds:
- his forms:
  - the normal form;
  - the frog form (`Game::add_zapped_player`, with jump code `jump::FROG`);
- the conversion's jump order, `jump`;
- the Intensive Training count, `trainable_slots`;
- `categories_slots`, `kind_slots` and `name_slots`.

Per team it holds the raise candidates (`Raise::cands`, at most 5) and the hire and rookie
candidates (`Hires::data`, `rookie`, at most 32 and 4), each with these same fields.

A slot names a player by a form index. The players present at the start get indices 0-63 by
slot. The candidates get the indices after those.

`next`, `base`, `wbase` and the `Grants` tables go away. So does the interning by content.

**The Position grows by these fields, and nothing else changes during a game:**

| Field today (`TableX` / `Raise` / `Hires`) | Size today | Changed by | In the Position | Grows by |
|---|---|---|---|---|
| `t: Table` (the players by slot) | 64 × 160 B = 10,240 B | hire and remove (pregame), rookies, raise, zap, unzap, prayers, Intensive Training, grants | `form: [u8; 64]`: per slot the player's index in the table (roster player, hire, rookie or raise candidate). The temporaries and grants below are applied on read. | 64 B |
| `cell: [u8; 2]` (the raised candidate) | 2 B | raise (`after_raise`) | as is, because `Raise::slot` is fixed | 2 B |
| `grant`, `wisdom: Option<Grant>` | 2 × 3 B | `grant_tracked` / `ungrant`, `grant_wisdom` / `keep_wisdom` / `unwisdom` (select_blitz_target(_end), init_selecting, acting, end_feeding, wisdom_of_the_white_dwarf, end_turn; special_effect and prayer carry them over) | `grant: [Slot, SkillId; 2]`, 0xFF for none | 4 B |
| `Raise::zap_slot: [Slot; 8]` + `zap_orig: [PlayerData; 8]` + `zap_jump: [u8; 8]` | 8 + 1,280 + 8 B | zap (special_effect), unzap (end_turn at the drive end) | `zap: u64` (a bit per slot: he reads his frog form) and `zap_order: [Slot; 8]`, the engine's list including a second zap of a frog. The original is the table's normal form, and its jump code is the table's. | 16 B |
| `Raise::zap_plain: u64` | 8 B | zap, `Raise::changed`, `remade_plain` | gone: with the temporaries in the Position they are always known (no `temps_known`) | 0 |
| `Raise::temps: [u16; 64]` (prayer enhancements in bits 0-5, the trained skill in bits 8-15) | 128 B | prayer (`with_temp`, `with_learned`), the purchase's slot shift | as is | 128 B |
| `Raise::jump: [u8; 64]` | 64 B | conversion, zap (FROG), unzap; a trained jump skill goes last | gone: the form gives it, plus the trained skill in `temps` | 0 |
| `Hires::trainable_slots`, `categories_slots`, `kind_slots`, `name_slots` | 64 + 128 + 64 + 256 B | the purchase's add and remove (pregame) | gone: they are per form in the table | 0 |
| `next`, `base`, `wbase` (references to tables) | 80 + 16 B | built with the table | gone | 0 |

In all, the Position grows by about 214 B: 3,496 B becomes about 3,710 B, +6 %. The 16 B
`Players` reference stays, now pointing at the game's one table.

Two packings were looked at:
- `form` in 6 bits, which saves 16 B;
- `temps` as an entry list. That would need a proved bound on prayers per game, which is
  not proved, so `temps` keeps one word per slot.

**What it costs and what it settles:**
- Today a read is `pos.players[slot]`, one load. After the split it becomes the form's data
  with `temp::apply` and the grant on top.
- To keep the hot path at one load, the reads that `temps`, the grants and the zap touch
  would test `zap`, `temps[slot] != 0` and the grant slot first, and only then fall back to the
  applied player. Most players hold none of them.
- The state hash and the codec take the new fields. The cache keys change once, at the freeze
  consolidation.
- It removes the stated limits that come from the interning:
  - the `ZAP_HELD` copies of `PlayerData`;
  - the unknown-temporaries sites (special_effect 182's `temps_known` and the drive end's
    held unzap, end_turn 732), which become impossible by construction;
  - the "table not known" `None` paths of `root`, `base` and `wbase`.

For the cache consolidation at the m37 freeze, where every cache is keyed once more: key
`FFB_STARS_DIR` per game, as the team files are (`jobs::team_files_digest`): in the identity of
a game that hires a star or runs with the hire gate, out of the run key. The r19 read-side
fallback (`Cache::star_dir_key`) then goes.

## 12-27 The certification build (m36)

The frozen build for sign-off: `D:/ffb_fast/m36.exe` (sha256 `0401dda0…25ee7e3`), source commit
`a6442862a` on fast-core. The report for sign-off is [CERTIFICATION.md](CERTIFICATION.md); the
record is `docs/fast_cert_manifest.json`. No cache key changed (conversion key
`2a7ecf0131a1b9ef`, the m34 slow keys), so every set was played from the cache: 100 % hits,
0 recorded, 0 reconverted.

What changed since m35 (`a70d589dd`):
- **The move part of the other actions in the fast path** (`fastpath.rs`, commit `a6442862a`).
  A MOVE command at InitMoving now takes the plain-move fast path for BlitzMove, HandOverMove,
  PassMove, FoulMove, ThrowTeamMateMove and KickTeamMateMove, not only for Move:
  - a blitzer's move runs the BlitzMove sequence, so `Waits` gains its InitMoving entry and the
    rest of its stack (`blitz_move_cur`, `blitz_move_rest`, held by the new `MARK_BLITZ_MOVE`).
    The two InitMoving entries are equal, so the stack tells them apart;
  - the first step of the move does what the engine's InitMoving does for that action
    (`move_part_marks`: `commit_target` and the per-action turn flags: foul, hand-off, pass,
    team-mate throw and kick used), and the activation sets the blitz target's `old_state`;
  - refused, so left to the machine: a move-part action at InitSelecting (it dispatches MOVE
    whatever the action), a negative-trait roll on the blitz sequence's first square, the
    failed-dodge prompt for any action but Move, a stand-up with a target set.
  - Tests: the random fastpath-against-machine test runs 160,000 positions, a quarter of the
    Move cases turned into one of the six actions (each 50-78 times, 33 on the blitz
    sequence); the failed-dodge test counts the other actions' dialogs apart.
  - Effect: in listed-code self-play InitMoving's apply drops from 1,672 / 1,897 ns (m35) to
    1,266 / 1,070 ns (lineman, two runs each, shared machine); the engine-agent `--speed` runs
    send no move commands inside these actions, so their fast-path share is unchanged.
- **Tried and dropped: the team-mate throw's open squares in `legal()`.** One trial per band
  for target squares more than four squares from every player and the ball (rows 4-10,
  columns 5-20), with a debug check that the others agree. It held in debug self-play
  (k1_scope, f1_matchups18) but saved no trial: k1_scope's InitThrowTeamMate kept 55.6 trials
  a decision, because with 22 players on the pitch such squares are almost never in range.
  The diff is kept at `D:/ffb_fast/runs/m36_ttm_open_squares.diff`; the code was reverted.
- **Not done: the jump routes' trials** (every jump route is still pushed and checked by
  `filter_from`); no time was left in the round.

Verification (`--diff --ledger --cache D:/ffb_fast/cache2 --cache-only --threads 12 --agent both`,
the m34 flags per set, `D:/ffb_fast/runs/m36_<set>`):

| set | games | decisions | differences | panics | OUTs | stops | wall |
|---|---|---|---|---|---|---|---|
| full | 13,612 | 10,310,090 | 0 | 0 | 0 | 123 | 81 s |
| options | 1,000 | 762,361 | 0 | 0 | 0 | 8 | 5.5 s |
| skill_dir | 862 | 655,604 | 0 | 0 | 0 | 38 | 4.8 s |
| star | 6,560 | 4,994,937 | 0 | 0 | 0 | 68 | 33 s |
| bias | 492 | 339,903 | 0 | 0 | 0 | 8 | 1.9 s |
| forced | 720 | 497,443 | 0 | 0 | 0 | 8 | 2.9 s |
| inducement | 200 | 149,218 | 0 | 0 | 0 | 20 | 1.0 s |
| forced2 | 760 | 534,282 | 0 | 0 | 0 | 15 | 3.4 s |
| options2 | 280 | 228,187 | 0 | 0 | 0 | 22 | 1.4 s |
| forced3 | 460 | 328,688 | 0 | 0 | 0 | 14 | 2.1 s |
| inducement_same | 20 | 14,177 | 0 | 0 | 0 | 0 | 0.1 s |

Games, decisions and stops equal m34's (324 stops, all random-agent games): Juggernaut,
Saboteur, Kick, Kaboom and Safe Pass prompts answered `UseSkill Block` by the random agent;
options2 also has 10 setups the random agent confirms 1,000 times; star has the 4 no-prompt
Bullseye games.

Ledger (`m36_ledger_all`, `--ledger-merge` of the eleven): steps 168 / 178, skills 167 / 176,
options 102 / 103, stars 63 / 63, inducements 16 / 17, prayers 16 / 16, kick-off results 11 / 11,
prompts never native 0 / 88, reports never native 2 / 126. Same as m34.

Other checks on m36:
- **`--legal`**: skill_dir (live) agent miss 0, sound refused 0, sound unported 7, bad code 0,
  sound_ok 223,128,549; full (cache, 663 s) 0 / 0 / 161 / 0, sound_ok 3,628,221,775. Both equal
  m34.
- **`--legal-oracle` skill_dir** (live): 655,160 checks, 655,153 equal, 0 missing, 0 extra
  refused, 7 extra unported. Equal to m34.
- **`--legal-dialog`** (live): 0 rows with off-dialog codes on skill_dir, k1_star300 and
  k1_scope.
- **Engine self-play** (`--legal-engine-selfplay --no-cache --agent random`): a 151,930, b
  153,699 (1 JD-002 stop, seed 62083), c 152,579 (1 JD-002 stop, seed 63086), k1_scope 42,296;
  0 differences, 0 out of sync. Equal to m34/m35.
- **Debug self-play with every fast answer held to the machine**: f1_matchups18 (720 games,
  153,259 decisions) and k1_scope (200 games, 44,576 decisions), no assert.
- **`--speed --verify-fastpath`**: 0 mismatches. lineman 18,885 decisions, 87.5 % fast;
  nurgle_sk mirror 9,548, 82.6 %; star 108,986, 6.9 % (`unconfirmed=1`, the stalled game's
  last decision, as before).
- **Tests**, debug: ffb-fast 1,514 passed, 6 ignored, 3 source checks; ffb-fast-bridge 109
  passed, 7 ignored, 2 source checks; ffb-fast-io and ffb-fast-start 10 passed, 1 ignored.
  Release: the same counts, all passed.
- Sizes unchanged: Position 3,496 B, Machine 3,368 B, Ctx 3,624 B.

Speed (SPEED.md "State at m36"): `--speed` lineman apply 133.1 ns, 493× the existing engine on
the same decisions (m35 in the same pair 131.9 ns); k1_scope 142.1 ns, 508×. `legal()` targets
still not met (CERTIFICATION.md §4).

## 12-27 Nothing skipped, nothing inferred, no off-dialog code (m34)

The third certification re-record. Exe `D:/ffb_fast/m34.exe` (frozen after the last build).
Commits on fast-core:
- `6cb880413`: the merge of `origin/fast-core-start`;
- `ffe455631`: ffb-engine, the granted exception, in a commit of its own;
- `b441056d8`: the bridge and the fast loads;
- `bd1c20866`: the legal arms.

What changed:
- **ffb-engine (`ffe455631`, 8 files, +78 lines, behaviour-neutral).**
  - Seven steps write the fields they kept only in struct fields into `unsaved_json`:
    - EndSelecting `moveStart`;
    - TakeRoot `oldPlayerState`;
    - EndBomb `bombExploded`;
    - BuyInducements `usedInducementGoldHome/Away` and `prayersBoughtHome/Away`;
    - TrapDoor `enteringSquareIds`;
    - LookIntoMyEyes `pushSelect`;
    - ApothecaryMultiple `actingTeam`, `gettingEvenResults` and `availableKeywordsByPlayer`.
  - `DriverGameState::step_stack_unsaved_json()` is a read-only accessor. It returns the current
    step's map and the stack's maps.
  - Josef Bugman needed no engine field: the bridge reads it from the game state (turn data
    `inducement_set`, `Usage::BUGMAN`), as `josefBugmanHome/Away`.
  - Neutrality:
    - `json_fields` is unchanged, so no hash, save or compared output changes.
    - The only reader of `unsaved_json` is `reload_from_json`'s carry into `init_unsaved_json`,
      which is a no-op for these seven steps.
    - `cargo test -p ffb-engine`: 9,008 passed, 0 failed, 16 ignored.
    - `ffb-parity --bench --bench-harness --tier 3` (bb2025 human v orc and dark_elf v dwarf,
      seeds 1-40 each) was run with the exe before and the exe after (HEAD~ built in a
      separate target dir). The logs and events are byte-identical (`diff -r -q` empty). The
      bench mode starts no JVM.
- **Recorded and loaded** (`b441056d8`).
  - `stack_convert.rs` stores the unsaved maps under `rustUnsaved`. `view.rs` carries
    `StackView.getting_even`.
  - `runner.rs` loads them: `load_unsaved`, `unsaved_of`, `getting_even_loads`, and
    `multi_block::load_waiting_behind`.
  - Gone:
    - the five `compare_view` skips: EndSelecting MOVE, TakeRoot `OLD_BASE`, EndBomb
      `F_EXPLODED`, BuyInducements `HIDDEN` / `USED_*`, TrapDoor `HIDDEN`;
    - the three inferences: the LookIntoMyEyes push select from the end label
      (`load_push_select` removed), ApothecaryMultiple ACTING from the stack order, and the
      players waiting behind the keyword question;
    - four `enter_view` refusals: a waiting EndBomb, a waiting second team at BuyInducements,
      a waiting TrapDoor with players still to enter, and the stack-order ApothecaryMultiple.
  - Kept: "BuyInducements with an inducement in a team's set". No set reaches it (0 OUTs).
  - Test: `runner::the_unsaved_fields_load`.
- **The legal arms** (`bd1c20866`, task 3; details in LEGAL_ACTIONS.md "m34").
  - GoForIt, UnchannelledFury, AnimalSavagery, RightStuff, AutoGazeZoat, BlackInk,
    BalefulHex, ThenIStartedBlastin, RaidingParty and WisdomOfTheWhiteDwarf now list what the
    Java client can send at their dialog.
  - The dialog probe reads the re-roll dialog's `skill` / `modifyingSkill`
    (`DialogReRollPropertiesHandler` sends `sendUseSkill(skill, true)` for those).
- **Keys.** The conversion key is unchanged: `2a7ecf0131a1b9ef` (it became that at the merge;
  m33 had `955629022686dde5`). Every slow key changed, because the engine crate changed:

  | sets | m33 slow key | m34 slow key |
  |---|---|---|
  | full, options | `da9db1a414f989c7` | `158e6b20c8bd4166` |
  | skill_dir, star | `3e7a493c445b352a` | `c37f59316bac66bc` |
  | bias | `d66dacfe8a0c11f1` | `7a72d55535d52f9f` |
  | forced | `3f0dd72b4059acc1` | `07dc3769f6482f93` |
  | inducement, forced2, options2, forced3 | `919676a56ca3ef01` | `4151eb96526d72ac` |
  | inducement_same | `b2ad74d345c2f073` | `bbf5e6161f289a42` |
- **Sizes**: Position 3,496 B, Machine 3,368 B, Ctx 3,624 B. They are smaller than m33's
  4,520 / 4,648 because of the merged used-skill compaction. The layout is unchanged by m34.
- **Tests** (debug and release):
  - ffb-fast 1,514 passed, 6 ignored, plus 3 source checks;
  - ffb-fast-bridge 109 passed, 6 ignored, plus 2 source checks;
  - ffb-fast-io and ffb-fast-start 10 passed, 1 ignored.

Before the edits, the merge alone was verified on the old keys (`m34pre.exe`). All eleven sets
were equal to m33, 100 % reconverted, 0 recorded.

Re-record, once (`--diff --ledger --cache D:/ffb_fast/cache2 --threads 12 --agent both`, the m33
flags per set, `D:/ffb_fast/runs/m34r_<set>`): every game a miss, recorded, 0 failed.

| set | games | decisions | differences | panics | OUTs | stops | wall |
|---|---|---|---|---|---|---|---|
| full | 13,612 | 10,310,090 | 0 | 0 | 0 | 123 | 1,221 s |
| bias | 492 | 339,903 | 0 | 0 | 0 | 8 | 39 s |
| skill_dir | 862 | 655,604 | 0 | 0 | 0 | 38 | 72 s |
| options | 1,000 | 762,361 | 0 | 0 | 0 | 8 | 78 s |
| star | 6,560 | 4,994,937 | 0 | 0 | 0 | 68 | 790 s |
| inducement | 200 | 149,218 | 0 | 0 | 0 | 20 | 22 s |
| inducement_same | 20 | 14,177 | 0 | 0 | 0 | 0 | 2.2 s |
| forced | 720 | 497,443 | 0 | 0 | 0 | 8 | 59 s |
| forced2 | 760 | 534,282 | 0 | 0 | 0 | 15 | 75 s |
| options2 | 280 | 228,187 | 0 | 0 | 0 | 22 | 29 s |
| forced3 | 460 | 328,688 | 0 | 0 | 0 | 14 | 40 s |

Nothing is skipped or inferred in `compare_view` any more. Games, decisions and stops are the
same as m33.

Ledger (`m34_ledger_all`): identical to `m33_ledger_all` line for line, apart from the run list:
- steps 168 / 178, skills 167 / 176, options 102 / 103;
- stars 63 / 63, inducements 16 / 17, prayers 16 / 16, kick-off results 11 / 11;
- prompts never native 0 / 88, reports never native 2 / 126.

Other checks (final build):
- **Stand-alone full matrix** (`m34_standalone_full`, `--cache-only`): 13,612 games, 0
  differences, 0 OUTs, 0 panics, 123 stops. Every game was a hit (key `158e6b20c8bd4166`).
  Wall 54 s.
- **`--cache-confirm`**: 0 mismatches.
  - bias: 492 / 492 confirmed (key `7a72d55535d52f9f`).
  - inducement_same: 20 / 20 confirmed (key `bbf5e6161f289a42`).
- **`--legal`**: equal to m33 in every column except `sound_ok`. The off-dialog codes are no
  longer listed, so `sound_ok` is lower.

  | set | agent miss | sound refused | sound unported | bad code | sound_ok (m33) |
  |---|---|---|---|---|---|
  | skill_dir (live) | 0 | 0 | 7 | 0 | 223,128,549 (223,131,355) |
  | forced (live) | 0 | 0 | 0 | 0 | 191,569,167 (191,572,040) |
  | forced2 (live) | 0 | 0 | 608 | 0 | 215,267,770 (215,271,581) |
  | full (cache, 100 % hits) | 0 | 0 | 161 | 0 | 3,628,221,775 (3,628,271,201) |

  The full run took 661 s.
- **`--legal-oracle` skill_dir** (`m34_oracle_skill_dir`, live): 655,160 checks, 655,153
  equal, 0 missing, 0 extra refused, 7 extra unported (PassMove HAND_OFF). This is the same as
  m33.
- **`--legal-dialog`** (live):
  - **0 off-dialog rows** on k1_scope, skill_dir and star slice 300. In m33 there were 0, 1
    (RightStuff 243) and 13 rows (290 decisions).
  - The scripted agent's own off-dialog answers are unchanged (star300 19 InitMoving,
    skill_dir 34, scope 5): HAND_OFF at InitMoving and gaze at a kick-off return, which no
    client sends.
  - The decider mismatches are the post-decline BlockRoll ones, as in m33.
- **Engine self-play** (`--legal-engine-selfplay --no-cache --agent random`): identical to m33.
  0 differences, 0 out of sync.
  - a: 151,930 decisions, 720 over.
  - b: 153,699 decisions, 719 over, plus 1 JD-002 stop (62083).
  - c: 152,579 decisions, 719 over, plus 1 JD-002 stop (63086).
  - "No engine inverse": 2,591 / 2,589 / 2,632.
- **`--speed --verify-fastpath`**: 0 differences and 0 mismatches.
  - lineman: 18,885 decisions, 87.5 % fast path.
  - nurgle_sk mirror: 9,548 decisions, 82.6 %.
  - star games: 108,986 decisions, 6.9 %. `unconfirmed=1` here, which m34pre also shows: the
    stalled game's last decision has nothing after it.

  Timings are in SPEED.md "State at m34". Apply 119.6 ns on lineman, 507× faster than the
  existing engine on the same decisions.

**The 4 star games where "the engine has no prompt and the game is not finished"** (traced; all
the same shape):

| matchup | seed | decision |
|---|---|---|
| necromantic+star.gretchen_w_chter v snotling+star.ripper_bolgrot | 587 | 437 |
| black_orc+star.morg_n_thorg v chaos_troll+star.bilerot_vomitflesh | 2311 | 717 |
| chaos_troll+star.grashnak_blackhoof v snotling+star.morg_n_thorg | 5643 | 466 (after a declined TRR) |
| nurgle+star.guffle_pusmaw v goblin+star.morg_n_thorg | 7296 | 547 |

- A star with Bullseye (Morg 'n' Thorg / Ripper Bolgrot) throws a team-mate. The engine raises
  a SkillUse prompt "Bullseye".
- The engine's random agent answers `UseSkill { skill_id: Block, use_skill: true }`, the wrong
  skill. This is the same "UseSkill Block" fallback behind the Juggernaut / SafePass /
  Saboteur / Kick stalls.
- The step takes the mismatched answer and the stack runs empty with no prompt. The fast core
  does exactly the same (0 differences).
- Cause: the random agent. It is not in JAVA_DEFECTS.md. A real client sends USE_SKILL for the
  skill named in the dialog only. One point is reported as a suspected robustness gap of the
  existing engine and not fixed: its step accepts a USE_SKILL for another skill and ends with
  an empty stack.

Open:
- The Rust engine's BlockRoll decline does not show the dialog again. This is m33's suspected
  defect, unchanged. It is the source of the decider mismatches.
- The random agent's wrong-skill answers (`UseSkill Block` to Juggernaut, SafePass, Saboteur,
  Kick and Bullseye prompts). They cause the 123 stops on full and the 4 no-prompt star games,
  and they cut what those games cover. This is an agent fix (answer with the prompt's skill)
  and needs another re-record, because the agent is in the slow key.
- The one kept refusal, BuyInducements with an inducement in a team's set: it would need the
  set's per-inducement use in the recording. No set reaches it.
- The zero-native ledger rows are unchanged from m32/m33 (10 steps, 9 skills, 1 option,
  1 inducement, 2 reports).

## 12-27 The engine's prompt in every recording, the masks removed (m33)

The second certification re-record. The recording changes went in together (commit
`4f87b8a36`), then every set was recorded once (`--threads 5`, one set at a time). The legal
lane's last two commits were merged before verification (`43a16cf21`, `ff243e713`).

What changed:
- **The recording keeps the engine's prompt.** `View::prompt` / `Facts::prompt` hold the serde
  JSON of `current_prompt` next to the dialog (`view.rs` `prompt_json`). `ViewRec.prompt`
  stores it. The cache format is now `FFBDIFF4`. `view.rs` is in the slow key, so every game
  was a miss and was recorded again. The conversion key `955629022686dde5` is unchanged.
- **BlockRoll's three waits, from the prompt, with no mask.** The engine shows the attacker's
  offer in up to three prompts: ReRollOffer (the team re-roll), BlockSkillReRoll (a skill re-roll
  such as Pro), BlockChoice (the die). `block_roll.rs` keeps which one waits in `Entry::phase`:
  `PH_DEFENDER_DIE` (1 << 1), `PH_SKILL_HALF` (1 << 2), `PH_OWN_DIE` (1 << 3); none set = the
  team offer.
  - `wait_half` gives the first wait; `declined_half` gives the wait after a decline (team offer
    → skill offer if a skill re-roll is held → the die); `set_half` writes it.
  - The fast path (`fastpath::block_roll_prompt`) uses the same functions. BLOCK_CHOICE clears
    all three bits.
  - `runner::dialog_loads` sets the bits from the recorded prompt. `compare_view` compares all
    three bits (`PH_PROMPT` joins `decided`).
  - The list: at the team or skill offer, BLOCK_CHOICE is listed only when the dice count is not
    negative (the attacker may then answer the offer with a die). At the defender's die,
    BLOCK_CHOICE only. So the list is the prompt's list at every wait.
- **Weather Mage: the sum is loaded from the dialog** (`weather_mage::kept_sum`, `NOT_OFFERED`).
  The SUM mask is gone.
- **Apothecary `ST_NEW` is loaded** from `DialogApothecaryChoiceParameter.playerStateNew`
  (`apothecary::new_code`, now `pub const`). The `enter_view` refusal "Apothecary choice between
  two results" and the `ST_NEW` mask are gone.
- **AllYouCanEat: the wait is loaded from the prompt** (a `reRollOffer` prompt →
  `all_you_can_eat::waiting`). The unconditional `waiting()` call and the RR mask are gone.
- **ApothecaryMultiple ACTING** (commit `7e62b9e57`): for the waiting step, from the
  `useApothecaries` prompt's `team_id` (home or away against `home_playing`). Steps lower in the
  stack keep the stack-order inference (below).
- **TrapDoor / Tentacles: the single-die skill re-roll offer is ported** (forced3 seed 48138).
  - The trace: decision 156, ReRollOffer { source TRR, action TRAP_DOOR, `re_roll_skill`
    Some(HalflingLuck), `team_re_roll_option` true }, answered UseSkillReRoll { HalflingLuck }.
    The player is slot 13, the acting player on a Move. The engine's bb2025 `re_roll_offer`
    raises the offer for an unused CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD skill.
  - `reroll::other_offer` now returns `Offer::Asked` for that skill (it returned `Unknown`, a
    hand-back). The decider gives the TrapDoor player's coach. `legal::rerolls` tries the
    TrapDoor player's named skills. `prompt::subject_of` names him.
  - Tests: `trap_door::a_single_die_skill_raises_the_offer` (a named accept re-rolls and spends
    the skill; a bare accept falls; a used skill raises no offer). The Tentacles pass-block test
    checks the same offer, and `what_is_unported` lists ThinkingMansTroll as continuing.
  - The probe (`m33_trap.txt`, the one game): 0 OUTs.
- **Tests**:
  - `block_roll::the_prompt_halves_follow_the_engine`;
  - `prompt::the_block_dice_go_to_the_chooser` (re-rolled → defender; re-shown with Pro unused
    → the attacker's skill offer);
  - `runner.rs`: `the_block_roll_prompt_half_loads_from_the_prompt`,
    `the_weather_mage_sum_loads_from_the_dialog`,
    `the_apothecary_choice_and_the_all_you_can_eat_offer_load`;
  - the TrapDoor and Tentacles tests above.
- **Totals**:
  - ffb-fast 1,511 passed, 4 ignored (+ 3 source checks);
  - ffb-fast-bridge 107 passed, 6 ignored (+ 2 source checks);
  - ffb-fast-io 8 passed;
  - ffb-fast-start 2 passed, 1 ignored.
- No layout change in `state.rs` / `players.rs` / `codec.rs`. `convert.rs` is untouched. Sizes
  are unchanged: Position 4,520, Machine 3,368, Ctx 4,648. The new bits sit in `Entry::phase`.

Re-record (`--diff --ledger --cache D:/ffb_fast/cache2 --threads 5 --agent both`, the m32 flags
per set, `D:/ffb_fast/runs/m33_<set>`): every game a miss, recorded, 0 failed. Then every set
was played again from the cache with the final build (`m33v_<set>`): every game a hit, the same
numbers.

| set | games | decisions | slow key | differences | panics | OUTs | stops |
|---|---|---|---|---|---|---|---|
| full | 13,612 | 10,310,090 | `da9db1a414f989c7` | 0 | 0 | 0 | 123 |
| bias | 492 | 339,903 | `d66dacfe8a0c11f1` | 0 | 0 | 0 | 8 |
| skill_dir | 862 | 655,604 | `3e7a493c445b352a` | 0 | 0 | 0 | 38 |
| options | 1,000 | 762,361 | `da9db1a414f989c7` | 0 | 0 | 0 | 8 |
| star | 6,560 | 4,994,937 | `3e7a493c445b352a` | 0 | 0 | 0 | 68 |
| inducement | 200 | 149,218 | `919676a56ca3ef01` | 0 | 0 | 0 | 20 |
| inducement_same | 20 | 14,177 | `b2ad74d345c2f073` | 0 | 0 | 0 | 0 |
| forced | 720 | 497,443 | `3f0dd72b4059acc1` | 0 | 0 | 0 | 8 |
| forced2 | 760 | 534,282 | `919676a56ca3ef01` | 0 | 0 | 0 | 15 |
| options2 | 280 | 228,187 | `919676a56ca3ef01` | 0 | 0 | 0 | 22 |
| forced3 | 460 | 328,688 | `919676a56ca3ef01` | 0 | 0 | **0** (m32: 1 TrapDoor) | 14 |

- The stops are the random agent's stalls, as in m32: Juggernaut, Saboteur, Kick, SafePass,
  Kaboom, TeamSetup, and 4 star games where the engine has no prompt and the game is not
  finished. They are not hand-backs.
- Recording wall times: full 2,240 s, star 1,070 s, forced 179 s, bias 92 s. From the cache:
  full 90 s, star 44 s.

Ledger (`m33_ledger_all`, the eleven sets): steps 168 / 178, skills 167 / 176, options
102 / 103, stars 63 / 63, inducements 16 / 17, prayers 16 / 16, kick-off results 11 / 11,
prompts never native 0 / 88, reports never native 2 / 126. These are the same counts as m32. The
zero-native rows are the ones classified in m32 below.

What is still inferred or skipped, and exactly what it would need:
- **Not loaded, because the engine keeps it only outside its JSON.** Each field below is a plain
  struct field of an ffb-engine step. That step writes it in neither `json_fields` nor
  `unsaved_json`. `DriverGameState::step_stack_json` returns `json_fields` only, and the stack
  is private. Recording any of them needs two ffb-engine changes, not done here (ffb-engine is
  read-only for this lane):
  1. the step writes the field in `unsaved_json`;
  2. a public accessor returns each stack entry's `unsaved_json` (for example,
     `step_stack_json` also returning it).

  | fast field | engine field | today |
  |---|---|---|
  | EndSelecting MOVE above bit 0 | `StepEndSelecting::move_start` | `compare_view` skips it |
  | TakeRoot `OLD_BASE` | `StepTakeRoot::old_player_state` | skipped |
  | EndBomb `F_EXPLODED` | `StepEndBomb::bomb_exploded` | skipped; a waiting EndBomb is refused |
  | BuyInducements `HIDDEN` / `USED_*` | `StepBuyInducements` gold used, prayers, Josef Bugman | skipped; a waiting second team is refused |
  | TrapDoor `HIDDEN` | `StepTrapDoor::entering_square_ids` | skipped; a waiting TrapDoor with players still to enter is refused |
  | LookIntoMyEyes push select | `StepLookIntoMyEyes::push_select` | inferred from the end label, exact by construction |
  | ApothecaryMultiple ACTING below the top | the step's acting team | inferred from stack order; the waiting step's is loaded from the prompt |
  | players waiting behind the keyword question | `gettingEvenResults` | inferred; two waiting players would show as a difference, and no set reaches that |

  The other refusals of the same kind are not reached by any set (each would be an OUT, and
  there are 0). They are InitFeeding `endPlayerAction`, PassBlock old state, ResolvePass
  interception, the Pushback chain, Bribes argue state and InitPunt answer.
- **No mask is left on dialog or prompt data.** BlockRoll, Weather Mage, Apothecary `ST_NEW`
  and AllYouCanEat are loaded and compared in full.

Other checks (final build):
- **Stand-alone full matrix** (`m33_standalone_full`): 13,612 games, 0 differences, 0 OUTs, 0
  panics, 123 stops. Every game was a cache hit.
- **`--cache-confirm`**: inducement_same 20 / 20 confirmed, bias 492 / 492, 0 mismatches.
- **`--legal`** (0 sound refused everywhere; the agent's off-dialog hand-offs are counted
  apart since the legal lane's `AGENT_OFF_DIALOG`):

  | set | decisions | agent miss | agent off-dialog | decider mismatches | BLOCKDICE |
  |---|---|---|---|---|---|
  | skill_dir (live) | 655,604 | **0** (m32: 1) | 34 | 1,726 (BlockChoice opponent) | 12,867 / 0 |
  | forced (live) | 497,443 | **0** (m32: 1) | 59 | 2,144 (the same) | 10,535 / 0 |
  | forced2 (live) | 534,282 | **0** (m32: 4) | 68 | 1,910 (the same) | 10,603 / 0 |
  | full (cache) | 10,310,090 | **0** (m32: 32) | 391 | (no live engine) | n/a |

  full: 3,628,271,201 codes, 0 refused, 161 unported, 19,616 unsupported, 19 overflows.

  - The agent's off-dialog hand-offs are the scripted agent's HAND_OFF at InitMoving and gaze at
    a kick-off return, which no client sends (see the legal lane's q1 round).
  - The route oracle is unchanged from m32: skill_dir 2 of 314,208 routes differ, forced 4,216
    of 242,421, forced2 14,822 of 250,280. Sound unported: skill_dir 7, forced2 608.
  - forced2's MVP list now overflows (107, m32: 5) instead of being Unsupported (m32: 102). This
    comes from the legal lane's player sets past slot 20, merged here.
- **The decider mismatches are one engine-side cause** (a suspected Rust-engine defect,
  reported and not fixed). After the attacker declines the block re-roll, Java re-runs
  `executeStep`, which calls `showBlockRollDialog(noReRollUsed = true)` (bb2025 `StepBlockRoll`
  :192-196, :349-355). With a negative dice count that dialog goes to the defender. The Rust
  engine's `after_team_reroll_prompt` raises the right prompt (BlockChoice
  `own_choice: false`) but does not show the dialog again. So `game.dialog_parameter` still
  names the attacker. The server's addressee (`decider_ref`, a copy of ffb-server
  `bot::addressee`, routing by the dialog's `choosingTeamId`) therefore hands the defender's die
  to the attacker. The fast decider follows the prompt and Java: `PH_DEFENDER_DIE` → the
  defender. In m32 the fast decider followed the stale dialog (0 mismatches). The m33 numbers
  are exactly m32's post-decline count (skill_dir 1,726, k1_scope 1,073). `decider_ref` is kept
  as the server's copy, so the mismatch stays visible until the engine shows the dialog again.
- **`--legal-oracle` on skill_dir** (`m33_oracle_skill_dir`): 655,160 checks, 655,153 equal, 0
  missing, 0 extra refused, 7 extra unported (PassMove HAND_OFF kind 30, as in m31 and m32).
- **`--legal-dialog`** (live):

  | set | decisions | off-dialog rows | decider mismatches | BLOCKDICE |
  |---|---|---|---|---|
  | k1_scope (400 games) | 308,488 | **0** (m32: BlockRoll 1,162 + 1,073, SelectBlitzTarget) | 1,073 (post-decline, above) | 6,036 / 0 |
  | skill_dir | 655,604 | 1: RightStuff 243 | 1,726 (the same) | 12,867 / 0 |
  | star slice 300 (600 games) | 458,802 | 13 rows, 290 decisions (below) | 1,912 (the same) | 9,156 / 0 |

  Every BlockRoll off-dialog row is gone: the team offer, the skill offer, the die and the
  defender's die each list exactly the prompt's answers. The agent played none of the
  off-dialog codes left (agent 0 on every row). The rows left, all from the legal lane's
  "left for the star lane's merge" checklist (LEGAL_ACTIONS.md):
  - RightStuff, re-roll modifier dialog (skill_dir 243, star 209): USE_SKILL codes from
    `skill_uses()`, which the engine's step accepts (Java `StepRightStuff` takes
    CLIENT_USE_SKILL for Swoop) but the RIGHT_STUFF dialog does not offer.
  - AnimalSavagery re-roll offer, USE_SKILL (19, kept on purpose: the Primal Savagery question
    shares the state). The Primal Savagery question lists re-rolls and a player (1).
  - UnchannelledFury re-roll offer, USE_SKILL (19). GoForIt's star rush skill, USE_SKILL (3).
  - Star player-choice dialogs that list ends or players outside the dialog: AutoGazeZoat (11),
    BalefulHex (2 + 1), BlackInk (1), RaidingParty (9 + 9), WisdomOfTheWhiteDwarf (2 + 3),
    ThenIStartedBlastin (2).
- **Engine self-play** (`--legal-engine-selfplay --agent random`): 0 differences, 0 out of
  sync, 0 class A, **0 class B, 0 capped** in all three sets (m32: 8 / 9 / 10 class B).

  | set | seeds | decisions | over | other |
  |---|---|---|---|---|
  | a `f1_matchups18` | 61001-61720 | 151,930 | 720 | none |
  | b `f1_matchups18b` | 62001-62720 | 153,699 | 719 | 1: goblin v snotling 62083, Referee, no listed code (JD-002) |
  | c `m31_matchups18c` | 63001-63720 | 152,579 | 719 | 1: goblin v snotling 63086, Referee, no listed code (JD-002) |

  The two stops are the known JD-002 shape: a foul on the goblin Ball & Chain player (home_06)
  lying prone, Java's NPE in the Sneaky Git referee hook. The fast core and the engine both
  wait with no prompt. "No engine inverse" (a listed code the engine has no command for) is
  2,591 / 2,589 / 2,632 (m32: 2,566 on a).
- **Speed** (`--speed --verify-fastpath`, lineman v lineman, seeds 1-20, ×100, one
  run, no other run of mine on the machine): 18,885 decisions, 0 differences, 0 unconfirmed.

  | apply_mean | apply_min | copy | copy+apply | engine alone_mean | ratio (apply) | ratio (copy+apply) |
  |---|---|---|---|---|---|---|
  | 117.0 ns | 113.1 ns | 46.5 ns | 163.5 ns | 63.0 µs | **538.5** | 385.3 |

  m32 measured 137.9 ns and a ratio of 520 on a shared machine. FASTPATH 87.5 %, 0 mismatches.
  Sizes are unchanged: Position 4,520, Machine 3,368, Ctx 4,648.

Open before certification:
- The ffb-engine changes in the table above (`unsaved_json` for seven steps plus a public
  accessor), then one re-record, to remove the last five skipped fields and the three
  inferences.
- The Rust engine's BlockRoll decline that does not show the dialog again (the decider
  mismatch above). This is a suspected defect against Java, to be decided on the engine side.
- The star rows of `--legal-dialog` and RightStuff's USE_SKILL (the star lane's merge).
- The random agent's stalls (Juggernaut / Saboteur / Kick / SafePass / Kaboom loops, 123 stops
  on full) end games early. They are not parity faults, but they cut what those games cover.
- The 4 star games where "the engine has no prompt and the game is not finished" (the same 4
  as in m32) were not traced in this round.

## 12-27 The certification re-record: the engine's dialog in every recording (m32)

The one round where the slow-key bridge files (`view.rs`, `cache.rs`) change. Every
recording-data change went in together, then each set was re-recorded once.

What changed:
- **The recording keeps the engine's open dialog.** `View::dialog` / `Facts::dialog` hold
  `game.dialog_parameter.to_json_value(rules)`, the engine's sticky dialog.
  - `ViewRec.dialog` stores it string-indexed. The cache format is now `FFBDIFF3`.
  - `script_facts` reads it back, so the live path and the cached path see the same value.
  - The `engine_answers` "view" string carries it too.
- **`runner::dialog_loads`** loads the waiting step's dialog-only facts. Both `enter_view` and
  `compare_view` (engine side) call it:
  - MoveDodge `ARM_BAR_WAIT` (`1 << 12` of the ROLL word): set from `playerChoice` with mode
    `armBar` and no choice made.
  - BlockRoll `PH_DEFENDER_DIE` (`Entry::phase` bit 1): set from `blockRollProperties` with
    `nrOfDice < 0` and `choosingTeamId` not the acting team.
  - LookIntoMyEyes `PH_ACK`: set from `informationOkay` with text "Look Into My Eyes". This
    replaces the inference `waiting_in_dialog`.
  - The ApothecaryMultiple keyword question: from `selectKeyword` (player + keywords) through
    `apothecary_multiple::load_keyword_question`.
- **The fast steps set and clear the bits**:
  - `move_dodge.rs` sets `ARM_BAR_WAIT` at `fail_dodge`'s several-Arm-Bar wait. It clears it
    at SELECT_PLAYER / SELECT_NONE and at a re-opened offer.
  - `block_roll.rs` sets `PH_DEFENDER_DIE` at every wait from `defender_chooses`. That function
    checks the dice count, a re-roll used or held, or else `attacker_re_rolls` (the newest
    revision's actual properties plus `actionToSource`). BLOCK_CHOICE clears it. The fast path
    (`fastpath::block_roll_prompt`) sets it the same way.
  - `apothecary_multiple`, in the question, keeps only the waiting results, as the engine does.
    Each holds the first opponent who offers the same keywords (`offered_attacker`): the
    engine's question holds no attacker.
- **Lists and decider** read the bits:
  - MoveDodge: the offer lists the re-roll answers only; the Arm Bar wait lists the Arm Bar
    players and SELECT_NONE.
  - BlockRoll with the bit: BLOCK_CHOICE only. The decider gives the defender's coach exactly
    where the bit is set.
  - `prompt::block_re_roll_open` is gone.
- **`compare_view`** compares the new bits:
  - BlockRoll `PH_DEFENDER_DIE`, LookIntoMyEyes `PH_ACK`, ApothecaryMultiple
    `PH_KEYWORD_ASKED | PH_REGEN_DONE` join `decided`. MoveDodge's bit is in the ROLL word,
    which was already compared.
  - The ApothecaryMultiple keyword-question narrowing is gone: the full payload is compared.
- **The dialog probe** (`legal_dialog.rs`) reads `choosingTeamId`. It used to read `teamId`,
  which the block dialog does not have, so before m32 it labelled every negative-count dialog
  "(defender die)".
- **Ported by hand from `fast-core-ind`** (no merge):
  - `ledger.rs` `skill_evidence` (the skillrep rows);
  - `fast_bench --ledger-merge` counting skillrep (SKILLREP lines);
  - `gen_forced_matchups.py --third` (forced3, seeds 48001-48230). Regenerated, the output is
    byte-identical to `D:/ffb_fast/runs/matchups/forced3.txt`.
- **Tests**:
  - `the_arm_bar_wait_bit_is_set_and_cleared`;
  - `the_defender_die_bit_follows_the_dialog`;
  - the keyword loader (with a team-mate offering the same keywords) in
    `a_serious_injury_asks_which_keyword_to_get_even_with`;
  - `prompt::the_block_dice_go_to_the_chooser`, rewritten on the bit (Pro, Pro used, team
    re-roll);
  - in `runner.rs`, four loader tests (`dialog_load_tests`).
- **Totals**:
  - ffb-fast 1,501 passed, 4 ignored (+ 3 source checks);
  - ffb-fast-bridge 105 passed, 6 ignored (+ 2 source checks);
  - ffb-fast-start and ffb-fast-io 9 passed, 1 ignored.
  - `moves_tests::move_squares_equal_the_engines` passes.

Re-record (`--ledger --cache D:/ffb_fast/cache2 --threads 5 --agent both`, the m31 flags,
`D:/ffb_fast/runs/m32_<set>`). Every game was a cache miss and was recorded under the new key.
The conversion key `955629022686dde5` is unchanged.

| set | games | slow key | differences | OUTs |
|---|---|---|---|---|
| full | 13,612 | `94e5b80eff63521a` | 0 | 0 |
| bias | 492 | `450f291ffb30d18c` | 0 | 0 |
| skill_dir | 862 | `26a2842a3832410a` | 0 | 0 |
| options | 1,000 | `94e5b80eff63521a` | 0 | 0 |
| star | 6,560 | `26a2842a3832410a` | 0 | 0 |
| inducement | 200 | `c870b763731e9657` | 0 | 0 |
| inducement_same | 20 | `23d734a86b9e4746` | 0 | 0 |
| forced | 720 | `fac78130ce1e9019` | 0 | 0 |
| forced2 | 760 | `c870b763731e9657` | 0 | 0 |
| options2 | 280 | `c870b763731e9657` | 0 (1 in the recording run, fixed) | 0 |
| forced3 (new) | 460 | `c870b763731e9657` | 0 | 1 (TrapDoor) |

- The key is per set: it mixes in the build key and the flags' environment.
- 0 panics everywhere.
- **options2.** The recording run had one difference: goblin v undead, seed 47048,
  heuristic, decision 141. "ApothecaryMultiple: the keyword question's attacker is not one
  player": several undead players offer the same keywords, and the first loader required a
  unique attacker. Fixed in the fast core (`offered_attacker`, above; not a slow file). Played
  again from the cache (`m32_options2b`): 0 differences. 279 games were hits; the stopped
  game was recorded again in full.
- **forced3.** One TrapDoor hand-back: old_world_alliance_ogre + Puggy Baconbreath v human,
  seed 48138, heuristic. The m31 mascot work removed the `fast-core-ind` lane's 2 → 1. The
  cell's thrower has Halfling Luck, and `trap_door.rs` still hands back the re-roll offer of a
  single-die skill (`reroll::other_offer` → Unknown). That is the documented unported branch
  and the likely cause; a fast-core port can follow without a re-record.

Ledger (`m32_ledger`: the ten sets; `m32_ledger_all`: the ten + forced3). Both give the same
counts:

| kind | m31 | m32 |
|---|---|---|
| steps | 168 / 178 | 168 / 178 |
| skills | 152 / 176 | 167 / 176 (15 by reports only) |
| options | 102 / 103 | 102 / 103 |
| stars | 63 / 63 | 63 / 63 |
| inducements | 16 / 17 | 16 / 17 |
| prayers | 16 / 16 | 16 / 16 |
| kick-off results | 11 / 11 | 11 / 11 |
| prompts never native | 0 / 88 | 0 / 88 |
| reports never native | – | 2 / 126 |

The 15 skills native by reports only (skillrep): Accurate, Cannoneer, Claw, Drunkard, Extra
Arms, Frenzied Rush, Fumblerooski, I'll Be Back, Incorporeal, Leader, Shot to Nothing, Slashing
Nails, Steady Footing, Taunt, Two Heads. Each counts only by its report/roll-modifier name.
Nothing of theirs was ever handed back.

Still zero native, classified:

| kind | id | class | reason |
|---|---|---|---|
| step | INIT_KICK_TEAM_MATE, KICK_TEAM_MATE, KICK_TM_DOUBLE_ROLLED, END_KICK_TEAM_MATE | dead in bb2025 | only bb2016 pushes the KickTeamMate sequence; bb2025 `step_end_selecting.rs` :423-431 sends a kick down the TTM chain |
| step | MULTI_BLOCK_FORK | name only | the step runs as MultipleBlockFork (native); the ledger's name list has the old spelling |
| step | INIT_START_GAME, SPECTATORS, WEATHER, PETTY_CASH, BUY_INDUCEMENTS | before the first decision | run before any decision, so the diff books them to the engine total only (24,966 each over the eleven sets); played natively by the stand-alone start (below) |
| skill | AgilityIncrease, ArmourIncrease, MovementIncrease, PassingIncrease, StrengthIncrease | pregame only | touched only while the team is built (engine total 80); the fast core gets them as stats |
| skill | BugmansXXXXXX | dead | bb2025 `step_buy_inducements.rs` :105-114 is skipped by the return at :98-104 |
| skill | Insignificant | dead | a SkillDef only; no rule reads it |
| skill | WhirlingDervish | fielded, never triggered | the Ball & Chain direction re-roll is asked only with an activation re-roll setting; the agents send none |
| skill | SwiftAsTheBreeze | fielded, never triggered | read only when Jordell's leap fails by its modifiers but not without them; no game rolled that |
| option | rulesVersion | n/a | selects the ruleset; every game is bb2025 |
| inducement | prayers | dead | bb2025 `step_buy_inducements.rs` :416-417 removes it from the list |
| report | fanFactor, freePettyCash | before the first decision | pregame reports (engine total 49,932 / 18,346) |

The ledger's hand-backs are the random agent's stalls (Juggernaut 213, Saboteur 58, Kick 20,
SafePass 13, TeamSetup 10, Kaboom 6, Bullseye 4). They are booked as stops, not OUTs. The
forced3 TrapDoor game accounts for the Move 1 and the `trapDoor` report 1.

What is still inferred or narrowed, and why:
- **Inferred, not in the engine's JSON or dialog:**
  - the Pushback PUSH_SELECT wait (from the end label: `load_push_select`; the
    pushback dialog is not a separate dialog);
  - the ApothecaryMultiple ACTING bit (stack order);
  - players waiting in the keyword question behind the dialog's player (the engine's
    `gettingEvenResults` is not in its JSON). With two waiting players this would show as a
    difference; no set reaches it;
  - the keyword question's attacker. The engine keeps none, and the step and loader both
    hold the first opponent offering the keywords, so this one is exact by construction.
- **Still not loaded from the dialog, by design:**
  - BlockRoll after the attacker declines. The engine does not show a dialog again, so the
    attacker's dialog stays and the bit stays clear. With the bit clear the list also holds
    BLOCK_CHOICE, because the post-decline wait needs it and the payload cannot tell it from
    the offer.
- **Fields `compare_view` skips** (named, unchanged from m31): EndSelecting MOVE above bit 0,
  TakeRoot OLD_BASE, Apothecary ST_NEW, EndBomb F_EXPLODED, AllYouCanEat RR, BuyInducements
  HIDDEN / USED words, TrapDoor HIDDEN (the entering players).
- **Refusals kept:** "PassBlock: the thrower's old player state is not in the stack JSON" is
  not reached by any set. In m31 and m32 every set had 0 OUTs apart from forced3's TrapDoor,
  and a refusal would show as an OUT.

Other checks (the final build, `D:/ffb_fast/runs/m32_*`):
- **Stand-alone full matrix** (`m32_standalone_full`): 13,612 games, 0 differences, 0 OUTs, 0
  panics, 123 stops (the same random-agent stalls). All games were cache hits on the new key.
- **`--cache-confirm`**: inducement_same 20 confirmed, 0 mismatches; bias 492 confirmed, 0
  mismatches.
- **`--legal`** (0 sound refused everywhere):

  | set | decisions | agent miss | decider mismatches | BLOCKDICE |
  |---|---|---|---|---|
  | skill_dir (live) | 655,604 | 1, Fumblerooskie | **0** (m31: 5, MoveDodge Arm Bar) | 12,867 / 0 |
  | forced (live) | 497,443 | 1, the parked Treacherous thrower's PASS | 0 | 10,535 / 0 |
  | forced2 (live) | 534,282 | 4, Fumblerooskie | **0** (m31: 2, BlockRoll defender's die) | 10,603 / 0 |
  | full (cache) | 10,310,090 | 32, Fumblerooskie | (no live engine) | n/a |

  full: 3,628,930,490 codes, 0 refused, 164 unported, 19,616 unsupported, 19 overflows.
- **`--legal-oracle` on skill_dir** (`m32_oracle_skill_dir`): 655,160 checks, 655,153 equal,
  0 missing, 0 extra refused, 7 extra unported (as in m31).
- **`--legal-dialog` live, skill_dir** (`m32_dialog_skill_dir`): decider 655,604 checks, 0
  mismatches.
  - MoveDodge has no off-dialog rows left: the Arm Bar choice (8 decisions) and the dodge
    offer (3,381) are both clean. m31 had Arm Bar 5 and Dodge 7.
  - Left, correctly labelled now:
    - BlockRoll at the attacker's re-roll dialog: ReRollOffer 1,887 and BlockSkillReRoll 40
      list BLOCK_CHOICE.
    - BlockRoll after the attacker declined: BlockChoice(opponent) 1,726. The engine's dialog
      is still the attacker's, and BLOCK_CHOICE is the only answer the engine takes (the
      agent played it 1,726 times).
    - BlockRoll at the defender's die: 301 decisions, clean.
    - InitSelecting BlitzBlockSkill 8 / MultiBlockTargets 11 (the union).
    - RightStuff 243 (the star lane's real answers, kept).
    - SelectBlitzTarget (the probe map's residue).
    - Swoop 2.
- **`--legal-dialog` live, `k1_scope.txt`** (`m32_dialog_scope`, 400 games): 308,488 decider
  checks, 0 mismatches; BLOCKDICE 6,036 / 0.
  - Off-dialog rows left: BlockRoll attacker re-roll dialog 1,162, BlockRoll after the decline
    1,073, SelectBlitzTarget's residue.
- **Why BlockRoll's off-dialog rows are not 0.**
  - The engine's StepBlockRoll accepts BLOCK_CHOICE at the attacker's offer: Java's client
    declines by answering the same dialog with a die. After a decline the engine shows no new
    dialog (`after_team_reroll_prompt`).
  - So the attacker's offer and the post-decline die choice have the same payload and the
    same open dialog, and they differ only in the engine's prompt (`BlockChoice.own_choice`),
    which the recording does not keep per decision.
  - The fast list keeps BLOCK_CHOICE with the bit clear, so the post-decline wait has its
    answer. The decider follows the dialog and matches the engine (0 mismatches).
  - Closing this needs either the prompt's chooser in the recording (another re-record) or a
    fast-only "declined" bit that `compare_view` would have to skip, a mask. Neither is in
    m32.
- **Engine self-play** (`--legal-engine-selfplay --agent random`): 0 differences, 0 out of
  sync, 0 class A in all three sets.

  | set | seeds | over | class B | other |
  |---|---|---|---|---|
  | a `f1_matchups18` | 61001-61720 | 710 | 8 | 1 ArgueTheCall own command (goblin v snotling 61100), 1 capped |
  | b `f1_matchups18b` | 62001-62720 | 711 | 9 | 0 |
  | c `m31_matchups18c` | 63001-63720 | 709 | 10 | 1 no listed code played (goblin v snotling 63082) |

Speed (×2, lineman v lineman, seeds 1-20, ×100, `--verify-fastpath`; the machine was shared
with two other agents' runs, and the engine itself measured about 18 % slower than in m31):

| run | apply_mean | engine alone_mean | ratio |
|---|---|---|---|
| 1 | 137.9 ns | 71.7 µs | 520 |
| 2 | 141.8 ns | 69.8 µs | 492 |

- FASTPATH 87.5 %, 0 mismatches.
- Sizes unchanged: Position 4,520, Machine 3,368, Ctx 4,648. No new Position bytes: the bits
  sit in free bits of an existing payload word and of `Entry::phase`.

## 12-27 Legal lane round q1 (branch fast-core-legal)

The m31 misses, the off-dialog rows and the engine self-play stalls, in `legal.rs` only (no step
file changed). Details, numbers and what is left: `LEGAL_ACTIONS.md`, "Round q1". In short: 0
differences and 0 refused codes on every run; misses 0 on skill_dir / forced / forced2 /
k1_scope / star slice with `--legal`, 5 on skill_dir under the dialog rule (the scripted
agent's gaze at a kick-off return, which no client sends); player sets past slot 20 encoded
(DwarfenWisdom 640/640); class B in self-play set c 8 → 3 → 0 (the last ones: the bomb turn
that never ends, below). The list costs no more than before (28,631 vs 30,832
ns/decision on k1_scope self-play).

### Suspected engine defects

- **StepDoubleStrength (Indomitable) waits with no agent prompt (m37 lane S, round 12): an
  agent-prompt gap, not a rule defect.**
  - The Rust engine (`step/mixed/multiblock/step_double_strength.rs` :34-82) shows the dialog and returns `StepOutcome::cont()` with no `with_prompt`:
    - for one Dauntless success, `DialogSkillUseParameter(Indomitable)`;
    - for two, `DialogPlayerChoiceParameter(INDOMITABLE)`.
  - The driver's `current_prompt()` is then None. The runner stops such a game ("the engine has no prompt and the game is not finished"), so no harness game can leave the step.
  - Java (`ffb-server step/mixed/multiblock/StepDoubleStrength.java` :101-121) shows the same dialogs and waits for the client's CLIENT_USE_SKILL or CLIENT_PLAYER_CHOICE (INDOMITABLE) (:65-99). So the step is faithful. What is missing is only the agent prompt the Rust harness would need to ask.
  - The engine's answer to the choice, `Action::IndomitableChoice`, has no producer in the harness. It is read only by the step, the server's command handler and the client encoder.
  - The fast core waits the same way and runs the engine's commands. USE_SKILL with Indomitable doubles the first player (`player_ids.first()`); any other command goes on without it. The engine's `IndomitableChoice` has no fast kind.
  - At the two-player choice the list offers nothing, since the dialog rule gives no answers without a prompt (`the_indomitable_player_choice_lists_nothing`). The one-player skill-use dialog keeps the two USE_SKILL answers of round 8, which the same missing prompt also never lets an agent send.
  - Class: the fast site is gone, since the step waits instead of refusing. The wait is class d in effect: nothing is listed there.
- **StepPushback: Take Root and Monstrous Mouth run in HashMap order (m37 lane S, round 11):
  a nondeterministic report order.**
  - Both hooks have priority 1 (`skill_behaviour/bb2025/take_root_behaviour.rs` :44, `monstrous_mouth_behaviour.rs` :20).
  - `dispatch::execute_step_hooks_with_registry` gathers the modifiers from `SkillRegistry::behaviours`, a `HashMap<SkillId, _>`, and sorts them by priority only, so the order between the two is the map's.
  - For a defender who is both rooted and chomped, whichever runs first ends the push (stop processing). Both publish the same parameters with the same last values; Monstrous Mouth adds a cleared STARTING_PUSHBACK_SQUARE first. So the position is the same either way.
  - What differs is the report: "Strip ball is prevented as the player is rooted." versus "... chomped." when he holds the ball. Java sorts by `StepModifier.Comparator`; whether its order between equal priorities is fixed there was not checked.
  - The fast core takes chomped and keeps no reports. Not fixed: ffb-engine is read-only for this lane.

- **StepTrickster (bb2025) on an ineligible square (m37 lane S, round 10): the Rust engine
  differs from Java.** In Java `StepTrickster.handleCommand` (ffb-server
  `step/bb2025/block/StepTrickster.java` :128-139), a CLIENT_FIELD_COORDINATE that is not in
  `eligibleSquares` leaves the status UNHANDLED_COMMAND, so `executeStep` does not run and
  nothing changes. The same holds for a USE_SKILL from the wrong coach or for a skill without
  canMoveBeforeBeingBlocked. The Rust engine (`step/bb2025/block/step_trickster.rs` :154-182)
  ignores the square but then calls `execute_step` for every command. With
  `using_trickster == Some(true)` and no square, that runs the used branch again: it saves
  TRICKSTER as `last_turn_mode` and flips `home_playing` a second time. The game later ends
  its turn in Trickster mode with an empty stack. Only an off-dialog answer reaches this (the
  random agent's ineligible square: the five "stopped Empty" ends of fast self-play f1, gnome v
  imperial_nobility 61042, 61056, 61065, 61072, 61076). The fast core follows the Rust engine.
  The legal list now offers the dialog's squares only (`move_squares`, which the step fills with
  the eligible squares as Java's `fieldModel.add(...)` does), so the list never sends such a
  command. Not fixed: ffb-engine is read-only for this lane.

- **Acting strength on a player change (m37 lane S): checked, faithful, no defect.** Java
  `ActingPlayer.setPlayerId` (ffb-common `model/ActingPlayer.java` :70-103, past the same-id
  return at :71-73) sets `setStrength(player.getStrengthWithModifiers())` at :100. The Rust
  model's `ActingPlayer::set_player` (ffb-model `model/acting_player.rs` :170-217) cannot see
  the stats and leaves `strength`, but its caller `change_acting_player` (ffb-engine
  `step/util_server_steps.rs` :304-315) copies `strength_with_modifiers()` when the player
  changed; `clear_player_id` (:222-231) sets 0 as Java's null id does. The fast core does the
  same (`acting::set_player` keeps it, `acting::change_acting_player` sets it). So a block that
  skips InitBlocking starts with the new player's own strength in all three, and EndBlocking's
  Horns / Dauntless reset (step_end_blocking.rs :370-394) is the only other writer.

- **m37 lane S, round 2: what the two unit-test-only ports needed (not defects).** The Blood
  Lust "change" reaches StepEndSelecting only from the Select sequence's Blood Lust dialog, which
  a declared STAND_UP / STAND_UP_BLITZ shows (`shows_action_dialog`); a moving action's dialog
  is the Move sequence's, so `harnessForce=bloodlust` alone never reached it. The `standup`
  force (a prone Blood Lust player declares the stand-up form) does: 25 dispatches in 30 games
  (probe), set `D:/ffb_fast/runs_start/matchups/m37s_blockgate.txt`, 0 differences.
  StepEndFeeding's pass continuation needs END_PLAYER_ACTION false with the thrower acting:
  only StepEndPassing gives that (a Blood Lust thrower who has not fed, its Blood Lust branch
  still unported there, the EndPassing OUTs). A failed Take Root on a PASS_MOVE ends with
  END_PLAYER_ACTION true in both engines (`takerootpass` probe: 65 cancels, 65 EndFeeding with
  END_PLAYER_ACTION 1, 0 continuations).

- **The bomb turn that never ends (Java defect, reproduced faithfully by the Rust engine).**
  Reproduce: engine self-play (`--legal-engine-selfplay --agent random`), goblin v snotling
  seed 61101 (set a, `f1_matchups18.txt`) with a build before the q1 follow-up (q1_f); also
  61085, 61119, 61320 (set a), 62117 (set b), 63118, 63305, 63319 (set c). Sequence:
  1. A bomb is thrown; `StepBombardier` (BombardierBehaviour bb2025, lines 35-51) sets
     BOMB_HOME / BOMB_AWAY.
  2. It is intercepted (StepIntercept bb2025 lines 153-154 and 176-178: INTERCEPTION and back,
     so the last turn mode reads INTERCEPTION) or caught. `StepEndBomb` (mixed, lines 148-160)
     hands the bomb to the catcher in a new Pass sequence and clears the thrower
     (`setThrowerId(null)`).
  3. The catcher's coach sends CLIENT_ACTING_PLAYER with no player (END_PLAYER_ACTION) at that
     `StepInitPassing` (mixed, lines 154-162). The step sets `fEndPlayerAction`, but
     `executeStep` returns at once (lines 182-184: no thrower).
  4. The next CLIENT_PASS (lines 120-140) sets a thrower. `executeStep` then takes the
     END_PLAYER_ACTION branch (lines 193-195) and jumps to END_PASSING.
  5. `StepEndPassing` (bb2025, lines 156-163): an END_PLAYER_ACTION of a THROW_BOMB player
     pushes the EndPlayerAction sequence alone. The Bomb sequence, and with it StepEndBomb's
     turn-mode reset (lines 90-99), is never pushed.

  So the turn mode stays BOMB_* with nobody acting. The next END_TURN, deselect, foul or blitz
  declaration then empties the stack in both engines. Java does the same, so this is not a
  Rust-engine defect against Java. The trigger is a command the Java client never sends:
  `TurnMode.allowEndPlayerAction()` is false in a bomb turn, `BombLogicModule` has no
  END_MOVE, and its `endTurn` sends nothing. Since round q1 the legal lists hold no end in a
  bomb turn, at StepInitSelecting and at StepInitPassing. With that build the self-play class
  B count went 4 / 1 / 3 → 0 / 0 / 0 on sets a / b / c. Nothing changed in ffb-engine.

- **The two Referee stops of the q1 self-play are JD-002 (a known, recorded Java defect).**
  Goblin v snotling seed 61119 (set a, `f1_matchups18.txt` line 4, with q1_g: decision 129) and
  seed 63082 (set c, `m31_matchups18c.txt`, with q1_h and q1_i: decision 170). In both the
  random agent fouls home_06, the goblin roster's Ball & Chain player, lying prone. The fast
  core stops at StepReferee with the facts word 19 = HELD | ARMOUR_BROKEN | NO_ARMOUR_ROLL
  (printed by the NOLIST line since q1_i, `q1_jd_c/engine_selfplay.txt`), and both engines
  wait without a prompt.
  - Java: `UtilServerInjury.handleInjury` lines 72-76 break the armour of a
    `placedProneCausesInjuryRoll` defender without rolling, so `getArmorRoll()` is null. The
    StepReferee hook `skillbehaviour/bb2025/SneakyGitBehaviour.java` lines 93-97 reads
    `armorRoll[0]` whenever the fouler lacks Sneaky Git or the armour is broken: a
    NullPointerException out of `StepReferee.executeStep`.
  - Rust engine: `defect_fixes.referee_survives_missing_armour_roll` (default false) returns
    Continue in `step/action/foul/step_referee.rs`; fast core `steps/referee.rs` lines 64-67, the
    same condition. Recorded as JD-002 in `docs/JAVA_DEFECTS.md` (Java test
    `jd002_refereeOnABallAndChainFoulThrowsNpe`).
  - So these stops are parity, not list gaps. 61119 no longer reproduces with q1_i, because
    the hand-off rule changed the lists the random agent picks from; 63082 still does.

## 12-27 The third lane merge and the dialog rule on m30 (m31)

Merged on top of m30 (`70585751c`):
- `fast-core-start` (`7bfea3ac6`). Conflicts:
  - `reroll.rs`: the star lane's `other_choice` and the reach lane's `other_offer` are both kept.
    They model different engine paths. `other_choice` is `ask_for_re_roll_modifier_choice_for`,
    where a usable-every-turn single-die skill drops the team properties. `other_offer` is
    `re_roll_offer`, where the team option stays. A doc note on `other_offer` records this.
  - `injury.rs`: only two neighbouring tests clashed; both kept.
- `fast-core-ind` (`7586258b1`, auto-merged). It adds the multi-block Getting Even keyword
  question (`apothecary_multiple`, `PH_KEYWORD_ASKED`, status `WAIT_FOR_GETTING_EVEN`).
- `fast-core-legal` (`51226fddf`), dialog rule rounds 1-2. Conflicts:
  - `tentacles.rs`: `offer_waiting` and the legal lane's `is_holder` are both kept.
  - `end_blocking.rs`: doc text only.
  - `legal.rs`: the Tentacles offer arm stays ahead of the lane's Shadowing/Tentacles arm.
  - RightStuff keeps its real answers: re-rolls, skill uses, the thrown player's single-die
    skill re-roll, and USE_SKILL 0/1 for Swoop.

Fixed (legal lists and decider only; the step code is unchanged apart from one visibility
change):
- **ApothecaryMultiple keyword question** (`multi_block::apothecary_multiple::keyword_question`).
  The list holds KEYWORD_SELECTION, one entry per keyword the attacker offers and the named
  player does not already hate. The decider is the named player's coach.
- **Prayer decider**: the praying team, from `prayer::TEAM`. In m30 forced2 this was 130 of the
  mismatches.
- **Apothecary, the Bretonnian Pastries offer**: USE_INDUCEMENT PASTRIES for the injured player
  when his team holds a Knockout Reserve. `apothecary::waits_for_knockout_reserve` is now
  `pub(crate)`.
- **DwarfenWisdom**: a new list arm covering three waits:
  - the dialog (ACKNOWLEDGE, USE_INDUCEMENT none / Dwarfen Wisdom);
  - the player choice (DWARFEN_WISDOM_CHOICE subsets up to the allowed size);
  - the placements (the chosen players on free squares of the half, then END_TURN and
    CONFIRM_SETUP).
  - DWARFEN_WISDOM_CHOICE joins `Form::Players`.
- **The Tentacles and Trap Door offers** list TEAM_MASCOT when the mascot is on offer (tests).

Tests:
- `legal.rs`, new tests:
  - `the_multi_block_keyword_question_lists_the_offered_keywords_of_the_named_player`;
  - `a_prayer_dialog_goes_to_the_praying_team`;
  - `the_pastries_offer_lists_the_pastries_for_the_injured_player`;
  - `dwarfen_wisdom_lists_its_dialog_its_choice_and_its_placements`;
  - `the_trap_door_offer_lists_the_mascot_when_it_is_on_offer`.
  - The Tentacles test now also covers the mascot.
- Totals:
  - ffb-fast 1,499 passed, 4 ignored (+ 3 source checks);
  - ffb-fast-bridge 101 passed, 6 ignored (+ 2 source checks);
  - ffb-fast-start and ffb-fast-io 9 passed, 1 ignored.

Conversion key `955629022686dde5`, unchanged. Each set ran with `--ledger --cache
D:/ffb_fast/cache2 --threads 5 --agent both` and the m30 flags (`D:/ffb_fast/runs/m31_<set>`).
Result: 0 differences and 0 panics in every set, and 0 OUTs.

| set | games | OUTs m30 | OUTs m31 |
|---|---|---|---|
| full | 13,612 | 0 | 0 |
| bias | 492 | 0 | 0 |
| skill_dir | 862 | 0 | 0 |
| options | 1,000 | 0 | 0 |
| star | 6,560 | 0 | 0 |
| inducement | 200 | 1 | 0 |
| inducement_same | 20 | 1 | 0 |
| forced | 720 | 0 | 0 |
| forced2 | 760 | 4 | 0 |
| options2 | 280 | 4 | 0 |

The m30 OUTs came from the mascot branch (Trap Door, Tentacles), EndPassing, ThrowARock and
the Getting Even re-entry. The three merged lanes ported all of them.

Ledger (`m31_ledger.tsv`):
- steps 168 / 178
- skills 152 / 176
- options 102 / 103
- stars 63 / 63
- inducements 16 / 17
- prayers 16 / 16
- kick-off results 11 / 11
- prompts never native: 0 of 88

Other checks:
- **Stand-alone full matrix** (`m31_standalone_full`): 13,612 games, 0 differences, 0 OUTs,
  0 panics, 123 stops (the same random-agent stalls as m30).
- **`--cache-confirm` on inducement_same**: 20 confirmed, 0 mismatches.
- **`--legal`** (0 sound refused everywhere):

  | set | decisions | agent miss | decider mismatches | BLOCKDICE |
  |---|---|---|---|---|
  | skill_dir (live) | 655,604 | 1, Fumblerooskie | 5, MoveDodge Arm Bar (documented) | 12,867 / 0 |
  | forced (live) | 497,443 | 1, the parked Treacherous thrower's PASS (since m28) | 0 | 10,535 / 0 |
  | forced2 (live) | 534,282 | 4, Fumblerooskie | 2, BlockRoll defender's die (m30: 132) | 10,603 / 0 |
  | full (cache) | 10,310,090 | 32, Fumblerooskie | (no live engine) | n/a |

  - forced2's Apothecary misses (30 in m30) are gone.
  - DwarfenWisdom: 480 misses in m30, 0 now. 38 of its 640 lists are Unsupported because an
    eligible player sits in team slot 20 or higher, past `Form::Players`'s 20 bits. The list
    format is fixed, so these are counted, never listed partially.
  - Fumblerooskie: its USE_SKILL changes no state, so no trial can tell it from a refusal.
  - The BlockRoll defender's die needs a recorded dialog bit. Both stay as documented.
- **`--legal-oracle` on skill_dir** (`m31_oracle_skill_dir`): 655,160 checks, 655,153 equal,
  0 missing, 7 extra unported. The same as m30.
- **`--legal-dialog` live** (the off-dialog rows left):
  - `k1_scope.txt`: only the BlockRoll defender's die rows (BlockChoice(opponent) /
    ReRollOffer) and the SelectBlitzTarget probe residue.
  - skill_dir: the BlockRoll defender's die (also its BlockSkillReRoll), InitSelecting
    BlitzBlockSkill / MultiBlockTargets (19 decisions, the union), MoveDodge (Arm Bar 5,
    Dodge 7), RightStuff USE_SKILL (243 decisions, kept on purpose: the star lane's real
    answers), SelectBlitzTarget's residue, Swoop 2.
- **Decider live check on `k1_scope.txt`** (`m31_dialog_scope`, 400 games): 308,488 checks,
  0 mismatches; BLOCKDICE 6,036, 0 mismatches; 0 differences.
- **Engine self-play** (`--legal-engine-selfplay --agent random`): 0 position differences,
  0 out of sync, 0 class A in all three sets.

  | set | seeds | over | class B | other |
  |---|---|---|---|---|
  | a `f1_matchups18` | 61001-61720 | 709 | 9 | 1 ArgueTheCall own command, both stalled (goblin v snotling 61100) |
  | b `f1_matchups18b` | 62001-62720 | 716 | 4 | 0 |
  | c `m31_matchups18c` | 63001-63720 | 708 | 9 | 2 capped, 1 no listed code played (goblin v snotling 63082) |

Speed (×2, lineman v lineman, seeds 1-20, ×100, `--verify-fastpath`):

| run | apply_mean | engine alone_mean | ratio |
|---|---|---|---|
| 1 | 112.9 ns | 60.4 µs | 536 |
| 2 | 115.8 ns | 61.0 µs | 527 |

- FASTPATH 87.5 %, 0 mismatches.
- Sizes unchanged: Position 4,520, Machine 3,368, Ctx 4,648.

## 12-27 The star and reach lanes' rounds merged on m29 (m30)

Merged on top of m29 (`9ba356bdd`): `fast-core-ind` `05645d68c` (star lane: `reroll::other_choice`,
the Right Stuff re-roll dialog for the thrown player's single-die skill and USE_SKILL, Swift as
the Breeze without an option, the Ball & Chain player under the attacker's injury
modification) and `fast-core-start` `44aff66e1` (reach lane: Look Into My Eyes, the Tentacles
team re-roll).

Checked by reading:
- `injury.rs`: the star lane changed `handle_block_modified` only (the Ball & Chain path now
  plays `block_injury_modification`, factored out of `block_with_modification`). m29's
  `handle_chainsaw` / `handle_chainsaw_modified` (`ball_and_chain_props`, `chainsaw_type`) are
  untouched and do not call it. No overlap.
- `init_selecting.rs`: Look Into My Eyes joins the special declarations in `activate` and
  `execute_step`. It reaches neither the parked thrower's CLIENT_PASS arm nor
  `find_passing_distance`.
- `steps/mod.rs`: ACKNOWLEDGE is now also let through to StepLookIntoMyEyes, next to m28's PASS
  at InitSelecting. The two gates are independent.

Fixed (legal lists and decider only, no step behaviour changed):
- **Look Into My Eyes.**
  - New list arm `StepId::LookIntoMyEyes`: ACKNOWLEDGE alone at the information dialog
    (`PH_ACK`), the re-roll answers at the offer.
  - The declaration `PlayerAction::LookIntoMyEyes` is in `DECLARABLE`, for players with the
    skill (`skill_action_skill`).
  - Prompt kind: ReRoll at the offer, Other at the dialog. Decider: the playing coach (as
    before).
- **The Tentacles re-roll offer.**
  - New `tentacles::offer_waiting(e)`. The list holds the re-roll answers only (no
    SHADOW_CHOICE).
  - The decider is the Tentacles player's coach (`owner(pos.g.defender)`); the prompt is a
    ReRoll about him.
- **RightStuff.** USE_SKILL no / yes of the thrown player's skills with
  `TTM_SCATTERS_IN_SINGLE_DIRECTION` (Swoop). His single-die skill's USE_RE_ROLL was already
  listed.
- **Jump.** No new wait; the default arm covers it.

Tests:
- `legal.rs`: `a_failed_landing_of_a_swooping_player_lists_his_swoop`,
  `the_tentacles_re_roll_offer_lists_the_re_roll_answers`,
  `look_into_my_eyes_lists_its_offer_its_dialog_and_its_declaration`.
- `legal/prompt.rs`: `the_tentacles_and_look_into_my_eyes_offers_go_to_their_coach`.
- Totals: ffb-fast 1,479 passed, 4 ignored (+ 3 source checks); ffb-fast-bridge 101 passed,
  6 ignored (+ 2 source checks); ffb-fast-start and ffb-fast-io 9 passed, 1 ignored.

Conversion key `955629022686dde5`, unchanged. Each set ran with `--ledger --cache
D:/ffb_fast/cache2 --threads 5 --agent both` and the m29 flags. Result: 0 differences and 0
panics in every set (`D:/ffb_fast/runs/m30_<set>`).

| set | games | OUTs m29 | OUTs m30 |
|---|---|---|---|
| full | 13,612 | 0 | 0 |
| bias | 492 | 0 | 0 |
| skill_dir | 862 | 0 | 0 |
| options | 1,000 | 0 | 0 |
| star | 6,560 | 9 | 0 |
| inducement | 200 | 1 | 1 |
| inducement_same | 20 | 1 | 1 |
| forced | 720 | 2 | 0 |
| forced2 | 760 | 8 | 4 |
| options2 | 280 | 5 | 4 |

The forced PassBlock old-state OUTs did not come back in forced. The one PassBlock OUT left is
in forced2.

The remaining OUTs (`FFB_FAST_OUT_DETAIL=1`, `m30_forced2_detail`, `m30_options2_detail`):

- **forced2:**
  - TrapDoor, seed 46653, decision 425 (`mascot [8, 0]`).
  - Tentacles, seed 46408, decision 37 (PASS_BLOCK; mascot, single-die skill or Pro). The same
    game later hits the PassBlock old-state OUT.
  - EndPassing on `UseReRoll true`, seed 46064, decision 337.
- **options2:**
  - ThrowARock on UseInducement, seed 47042 decision 68 and seed 47057 decision 36.
  - ApothecaryMultiple on Acknowledge (Getting Even), seed 47048 decision 140, then its
    `availableKeywordsMap` re-entry in the same game.
- **inducement:** TrapDoor, seed 40607 (the mascot branch).
- **inducement_same:** TrapDoor, seed 40710 (the mascot branch).

Ledger (`m30_ledger.tsv`):
- steps 168 / 178 (was 166)
- skills 152 / 176
- options 102 / 103
- stars 63 / 63
- inducements 16 / 17
- prayers 16 / 16
- kick-off results 11 / 11
- prompts never native: 0 of 88

Other checks:
- **Stand-alone full matrix** (`m30_standalone_full`): 13,612 games, 0 differences, 0 OUTs,
  0 panics, 123 stops.
- **`--cache-confirm` on inducement_same**: 20 confirmed, 0 mismatches.
- **`--legal` on skill_dir** (live, `m30_legal_skill_dir`): 655,604 decisions, sound refused 0,
  sound unported 7. One agent miss: the old Fumblerooskie at InitSelecting (declared).
  DECIDER: 5 mismatches, the documented MoveDodge Arm Bar ones. BLOCKDICE: 12,867 checks,
  0 mismatches. All the same as m29.
- **`--legal-oracle` on skill_dir** (`m30_oracle_skill_dir`): 655,160 checks, 655,153 equal,
  0 missing, extra unported 7.
- **`--legal` on forced and forced2** (live, extra; skill_dir does not reach the new waits):
  - The Tentacles re-roll offer: 1 decider check, 0 mismatches. The agent's answer there is
    the unported mascot branch (the Tentacles OUT).
  - No StepLookIntoMyEyes wait came up live. The declaration was never missed.
  - forced: 1 agent miss (the parked Treacherous thrower's PASS at InitSelecting (declared),
    not listed since m28), 0 decider mismatches.
  - forced2 shows old gaps outside this merge: decider 132 (Prayer at StartGame, BlockRoll
    defender's die), misses at Apothecary, DwarfenWisdom and Fumblerooskie.
- **Decider live check on `k1_scope.txt`** (`m30_decider_scope`, 400 games): 308,488 checks,
  0 mismatches; BLOCKDICE 6,036, 0 mismatches; 0 differences.
- **Engine self-play** (`m30_selfplay`, 720 games): 0 position differences, 0 out of sync,
  0 class A, 697 over, 22 class B. The other game, goblin v snotling 61087, is the same as in
  m29.

Speed (×2, lineman v lineman, seeds 1-20, ×100, `--verify-fastpath`):

| run | apply_mean | engine alone_mean | ratio |
|---|---|---|---|
| 1 | 122.6 ns | 60.2 µs | 491 |
| 2 | 114.7 ns | 56.9 µs | 496 |

- FASTPATH 87.5 %, 0 mismatches.
- Sizes unchanged: Position 4,520, Machine 3,368, Ctx 4,648.
- These figures were taken on a quieter machine than m29's (263 ns / 118 µs).

## 12-27 The reach, star and legal lanes merged into fast-core (m29)

Merged on top of m28 (`99727e8ac`): `fast-core-start` (Catch of the Day, Blast It, Star of the
Show, the zap of a player with prayer temporaries, the mercenary's Intensive Training),
`fast-core-ind` (the Jump free-modifier dialog and declared Bounding Leap, the Swift Twins
partner pass, the chainsaw for SPP, the Trickster pick-up in a block, Cannoneer on long passes
only), `fast-core-legal` (legal round 5, `Game::decider()` / `Game::prompt()`, list tuning).

Checked by reading:
- `injury::handle_chainsaw` (the one textual conflict): fast-core's `ball_and_chain_props`
  (a Ball & Chain defender rolls armour; the type places no failed armour prone) with the star
  lane's `chainsaw_type` in `unused_modification`. `InjuryTypeChainsawForSpp` rolls exactly as
  `InjuryTypeChainsaw` (+3 armour unless Iron Hard Skin, `failed_armour_places_prone` false,
  the chainsaw injury modifiers), so the pairing holds for both types. The dropped
  `plain_but_chainsaw` guard is covered by `ball_and_chain_props`. `handle_chainsaw_modified`
  already had the same pairing; the "for SPP" type is no Old Pro type (`itype::OTHER`), so it
  falls through to `handle_chainsaw`.
- `players.rs`: `derive` copies `from.raise` whole, so a derived table keeps `temps`,
  `zap_plain`, `zap_slot` / `zap_orig` and the hires (`merc_drop` / `merc_keep`).
  `TableX::same` compares `raise` with the derived `PartialEq`, so it covers all of them, and
  `tandem` is a `PlayerData` field in `t`. `content_hash` hashes a subset only: equal tables
  still hash equal. A zap in a granted table is refused (`remade` / `unzapped` refuse a grant).
  That is conservative, never a parity break.
- `init_selecting`: the parked thrower's CLIENT_PASS checks range with `pass_distance`, and
  `find_passing_distance` returns PASS_TO_PARTNER only for a pass already in range. The two
  agree, and the distance itself is published by the pass steps.
- data25 regenerated (`fast-bench --gen-data25`): unchanged apart from line endings;
  `start_gen`'s up-to-date test passes.

Fixed (legal and decider only, no step code changed):
- **The Star of the Show question was not in the legal list.** StepEndTurn's wait listed only
  argue and bribe answers, and the decider gave the away coach by the phase bits. New
  `end_turn::star_waiting`. The list now holds USE_SKILL StarOfTheShow no / yes; the decider
  is the scorer's coach; the prompt kind is SkillUse, about the scorer.
- **StepApothecaryMultiple's dialog had no list** (`--legal` skill_dir: one agent miss,
  ACKNOWLEDGE, and one DECIDER mismatch). The list now holds USE_APOTHECARY yes / no for the
  step's injured players (every slot in the oracle) and ACKNOWLEDGE. The decider is the step's
  team (`apothecary_multiple::team_home`, now public); the prompt kind is Apothecary.

Conversion key `955629022686dde5` (was `97fcf4599a269993`): every recording was reconverted.
Each set ran with `--ledger --cache D:/ffb_fast/cache2 --threads 5 --agent both` and its own
flags: bias, forced `--coverage-bias 1`; inducement, forced2, options2 `--coverage-bias 1
--inducement-cash 2000000`; inducement_same also `--hire-same-star`. Result: 0 differences and
0 panics in every set.

| set | games | OUTs m28 | OUTs m29 |
|---|---|---|---|
| full | 13,612 | 0 | 0 |
| bias | 492 | 0 | 0 |
| skill_dir | 862 | 1 (Jump) | 0 |
| options | 1,000 | 0 | 0 |
| star | 6,560 | 37 | 9 (RightStuff 8, Jump 1) |
| inducement | 200 | 5 | 1 (TrapDoor) |
| inducement_same | 20 | 1 | 1 (TrapDoor) |
| forced | 720 | 2 | 2 (LookIntoMyEyes 2) |
| forced2 | 760 | 33 | 8 (Tentacles 4, LookIntoMyEyes 2, EndPassing, TrapDoor) |
| options2 | 280 | 9 | 5 (ThrowARock 2, ApothecaryMultiple 2, DropFallingPlayers) |

Ledger (`m29_ledger.tsv`):
- steps 166 / 178
- skills 152 / 176
- options 102 / 103
- stars 63 / 63
- inducements 16 / 17
- prayers 16 / 16
- kick-off results 11 / 11
- prompts never native: 0 of 88

Other checks:
- **Stand-alone full matrix** (`m29_standalone_full`): 13,612 games, 0 differences, 0 OUTs,
  0 panics, 123 stops.
- **`--cache-confirm` on inducement_same**: 20 confirmed, 0 mismatches.
- **`--legal` on skill_dir** (live, `m29_legal_skill_dir2`, after the two fixes): 655,604
  decisions, sound refused 0, sound unported 7 (InitMoving). One agent miss: the old
  Fumblerooskie declaration at InitSelecting (declared), the same as the legal lane's.
  DECIDER: 655,604 checks, 5 mismatches, all the documented MoveDodge Arm Bar. BLOCKDICE:
  12,867 checks, 0 mismatches.
- **`--legal-oracle` on skill_dir** (`m29_oracle_skill_dir`): 655,160 checks, 655,153 equal,
  0 missing, extra refused 0, extra unported 7.
- **Decider live check on `k1_scope.txt`** (`m29_decider_scope`, 400 games): 308,488 checks,
  0 mismatches; BLOCKDICE 6,036, 0 mismatches; 0 differences.
- **Engine self-play** (`m29_selfplay`, the 720 games of `f1_matchups18.txt`): 0 position
  differences, 0 out of sync, 0 class A, 697 over, 22 class B.
  - The other game, goblin v snotling 61087, ends with the engine without a prompt after an
    agent-played composite Foul declaration. No listed code mapped to it, and the fast core
    stayed in sync.

Speed (×2, lineman v lineman, seeds 1-20, ×100, `--verify-fastpath`):

| run | apply_mean | engine alone_mean | ratio |
|---|---|---|---|
| 1 | 263.4 ns | 118.2 µs | 449 |
| 2 | 262.1 ns | 117.0 µs | 446 |

- FASTPATH 87.5 %, 0 mismatches.
- Sizes unchanged: Position 4,520, Machine 3,368, Ctx 4,648.
- The engine side is 50-85 % slower than in m28 (77.2 / 63.3 µs), and the fast side slowed
  with it. These figures were taken on a loaded machine; measure again on a quiet one.

## 12-26 Grants on any table, the parked thrower's CLIENT_PASS, the chainsaw on Ball & Chain (m28)

Grants on a raised table: `players::derive(from, Change, keep)` builds the table one change
away (a tracked enhancement, a Wisdom grant, a raise) from ANY table, and every derived table
goes through one content-interning store (`ffb_fast_start::game_start::keep_table`, keyed by
`TableX::content_hash`, equality `TableX::same`; set as `players::set_keep` by
`shared_players` and `convert::players_of`). Tables stay immutable statics; equal content is
one table, so a raise then a grant and a grant then a raise reach the same pointer (same
state hash); a fork copies only the `Players` pointer, so a sibling never sees it. The
prepared `Grants` of a root are now `derive` results. A granted table's `base` is the base
root's descendant at the same raise cell (ungrant works on raised tables). No new Position
byte, codec unchanged. New refusal: a raise into the granted player's own slot. Tests:
`a_grant_and_a_raise_reach_the_same_table_in_either_order` (players.rs),
`a_grant_in_one_fork_never_reaches_its_sibling_and_works_in_a_raised_table` (game_start.rs).

StepInitSelecting's CLIENT_PASS (the parked thrower's throw, engine
`step_init_selecting.rs:1264-1308`) is ported (`init_selecting::command`, the act-kind gate in
`steps/mod.rs` lets PASS reach InitSelecting); the three forced "PassBlock: the thrower's old
player state is not in the stack JSON" OUTs were re-entries after that refusal and are gone
with it. The PassBlock old state itself is still not loadable: the engine keeps
`old_acting_player_state` and the dump-off snapshot as StepPassBlock instance fields with no
JSON key, so loading it needs a view/cache change (slow key, full re-record).
`injury::handle_chainsaw(_modified)` takes a Ball & Chain defender (`ball_and_chain_props`):
the chainsaw type does not place a failed armour prone, so he rolls armour; his stun is a
knock-out without an apothecary (`evaluated_converting`). The engine self-play report's
"fast core Empty, engine without a prompt after it" is class B (`legal_bridge::end_label`).

Conversion key `97fcf4599a269993` (was `7d47a9686da4818e`): every set reconverted. 0
differences, 0 panics everywhere.

| set | OUTs m27 | OUTs m28 |
|---|---|---|
| full | 0 | 0 |
| bias | 1 | 0 |
| skill_dir | 1 | 1 (Jump) |
| options | 1 | 0 |
| star | 39 | 37 (RightStuff 8, CatchOfTheDay 8, MissedPass 8, Pass 5, EndTurn 4, Jump 4) |
| inducement | 5 | 5 (MissedPass 4, TrapDoor) |
| inducement_same | 1 | 1 (TrapDoor) |
| forced | 7 | 2 (LookIntoMyEyes 2) |
| forced2 | 33 | 33 |
| options2 | 9 | 9 |

Stand-alone full matrix (`m28_standalone_full`): 13,612 games, 0 differences, 0 OUTs, 0
panics, 123 stops. `--cache-confirm` on inducement_same: 20 confirmed, 0 mismatches. Engine
self-play (`m28_selfplay`, 720 games): 0 out of sync, 698 over, 22 class B. Speed (×2):
apply_mean 157.8 / 118.4 ns, engine alone 77.2 / 63.3 µs (ratio 489 / 535), FASTPATH 87.5 %,
0 mismatches; sizes unchanged.

## 12-26 The legal, start and inducement lanes merged into fast-core (m27)

Merged: `fast-core-legal` (the PASS_BLOCK re-roll team: `reroll::choice` with
`mode_undecided`, `on_re_roll_team`, `re_roll_turn_at`; the stored pass result), then
`fast-core-start` (pastries counter, Strong Passing Game over a stored result, Monstrous Mouth
catch, named mascot, Pro for a non-acting player), then `fast-core-ind` (the failed
Regeneration's re-roll offer: one unused single-die skill raises it, Pro is never listed).
Collisions checked: action kinds, injury kinds, apothecary statuses (7 in 3 bits), pregame bits,
`PlayerData` 160 bytes with Hatred and the Raise fields (codec and its randomized test);
data25 regenerated, unchanged. One fix: an engine `StepEndSelecting` holding
`blockDefenderId` (a composite BLOCK declaration whose Animal Savagery roll waits) is loaded
into `Entry::phase` as `set_param` keeps it and compared (`runner::end_selecting_defender`;
engine self-play lizardman v skaven seed 61157 decision 51 was the one position difference).

Every set was recorded live first (the merges changed the slow key: `CACHEMISS no recording`
everywhere), then replayed from the cache on the final code (`m27b_<set>`, 100 % hits, the same
figures). `--ledger --cache D:/ffb_fast/cache2`, `--agent both`, conversion key
`7d47a9686da4818e`: 0 differences, 0 panics everywhere.

| set | games | slow key | OUTs m26 | OUTs m27 |
|---|---|---|---|---|
| full | 13,612 | afd7d2349f4804c7 | 0 | 0 |
| bias | 492 | 272028726c010ea3 | 1 | 1 (BlockChainsaw) |
| skill_dir | 862 | 4853473c7b1ad82f | 8 | 1 (Jump) |
| options | 1,000 | afd7d2349f4804c7 | 2 | 1 (BlockChainsaw) |
| star | 6,560 | 4853473c7b1ad82f | 120 | 39 (RightStuff 8, CatchOfTheDay 8, MissedPass 8, Pass 5, EndTurn 4, Jump 4) |
| inducement | 200 | 62a655452a506c17 | 7 | 5 (MissedPass 4, TrapDoor) |
| inducement_same | 20 | bc19aeec3e03148e | 1 | 1 (TrapDoor) |
| forced | 720 | b3585cd9e60bf3b6 | 13 | 7 (PassBlock old state 3, InitSelecting 2, LookIntoMyEyes 2; MoveDodge 5 gone) |
| forced2 | 760 | 62a655452a506c17 | 1,185 | 33 (MissedPass 8, EndTurn 6, SpecialEffect 6, Prayer 4, Tentacles 4) |
| options2 | 280 | 62a655452a506c17 | 9 | 9 (MissedPass 4, ThrowARock 2, ApothecaryMultiple 2, DropFallingPlayers) |

Ledger (`m27_ledger.tsv`): steps 165 / 178, skills 150 / 176, options 102 / 103, stars 63 / 63,
inducements 16 / 17, prayers 16 / 16, kick-off results 11 / 11, prompts never native 2 of 88.
Stand-alone full matrix (`m27_standalone_full`, 6 threads): 13,612 games, 0 differences, 0
OUTs, 0 panics, 123 stops. `--cache-confirm` on inducement_same: 20 confirmed, 0 mismatches.
`--legal-oracle` on skill_dir: 655,160 checks, 655,152 equal, extra refused 0, extra unported 8.
Engine self-play (`m27_selfplay2`, 720 games of `f1_matchups18.txt`): 0 position differences,
0 out of sync, 698 over, 22 ends with the fast core Empty and the engine without a prompt (the
legal lane's 22). Speed (lineman v lineman, seeds 1-20, ×100): apply_mean 273.7 / 216.0 ns,
engine alone 115.8 / 99.5 µs (ratio 423 / 461; the first run on a busier machine), FASTPATH
87.5 %, 0 mismatches; sizes unchanged (Position 4,520, Machine 3,368, Ctx 4,648).

## 12-26 StepApothecaryMultiple's apothecary, a bought Bribery and Corruption (fast-core lane m26)

Ported in `StepApothecaryMultiple` (`steps/multi_block.rs`): the Regeneration roll of each
casualty (one D6, 4 or more: a reserve in his box, written after the others and applied first;
a failure with nothing to offer passes), the one apothecaries dialog for every result that may
ask (USE_APOTHECARY for one result, ACKNOWLEDGE for all), the apothecary's cure of a Badly Hurt
or a knock-out and the casualty roll with its choice (USE_APOTHECARY false keeps the old
injury). Per result a status in bits 11-13 of its high word, `PH_REGEN_DONE` in the phase (the
JSON key `injuryResultsRegenerationFailed`). A step that has not started shares its result
objects with the running step of the other team (`DriverStepStack::sync_injury_result`): the
bridge compares its `read_view`, the step's own team's results only, which `retain` keeps at
the start (the others are dropped unread). Still handed back: a failed Regeneration with a
re-roll or inducement to offer, the Pastries, the keyword question and Getting Even, a raise
with a choice. `StepBuyInducements`: a bought Bribery and Corruption is its REROLL_ARGUE uses
(`bribery_left`), which the leave's grant replaces with one use. `StepMoveDodge`: a move
command waits on whatever the acting player's state. The five forced MoveDodge OUTs (a Foul
Appearance pass blocker's failed dodge in PASS_BLOCK mode) are `reroll::choice`'s
`mode_undecided`: the PASS_BLOCK re-roll team of the legal lane, left to its merge.

Runs `m26_<set>` on the final code (`--ledger --cache D:/ffb_fast/cache2`, 6 threads, `--agent
both`): 0 differences, 0 panics everywhere.

| set | games | OUTs m25 | OUTs m26 |
|---|---|---|---|
| full | 13,612 | 0 | 0 |
| bias | 492 | 1 | 1 (BlockChainsaw) |
| skill_dir | 862 | 11 | 8 (ApothecaryMultiple 3 gone) |
| options | 1,000 | 2 | 2 |
| star | 6,560 | 120 | 120 |
| inducement | 200 | 7 | 7 |
| inducement_same | 20 | 1 | 1 (TrapDoor) |
| forced | 720 | 16 | 13 (ApothecaryMultiple 3 gone; MoveDodge 5 = PASS_BLOCK re-roll team) |
| forced2 | 760 | 1,185 | 1,185 |
| options2 | 280 | 170 | 9 (BuyInducements 160 gone; ApothecaryMultiple Getting Even 2) |

Ledger (`m26_ledger.tsv`): steps 164 / 178, skills 149 / 176, options 102 / 103, stars 63 / 63,
inducements 16 / 17, prayers 16 / 16, kick-off results 11 / 11, prompts never native 4 → 3 of
88. Stand-alone full matrix (`m26_standalone_full`, 4 threads): 13,612 games, 0 differences,
0 OUTs, 0 panics, 123 stops. `--cache-confirm` on inducement_same: 20 confirmed, 0 mismatches.
Speed (lineman v lineman, seeds 1-20, ×100, two other lanes' runs on the machine): apply_mean
220.6 / 197.8 ns, engine alone 104.5 / 95.8 µs (ratio 474 / 484), FASTPATH 87.5 %, 0
mismatches; sizes unchanged (Position 4,520, Machine 3,368, Ctx 4,648).

## 12-26 Hatred, the Pro skeleton's Regeneration, the Trickster pick-up (fast-core lane m25)

Ported: Hatred. Whether it is offered (`evaluateHatredAvailability`: the value of the Hatred
skill without the temporary ones, in lower case, contains a keyword of the defender in lower
case) is a new static player-table field `PlayerData::hatred` (the keyword bits found inside the
value, `UNHELD` when the value is not empty; `game_start::hatred_bits`, written by the bridge's
converter, the start crate and `start_gen` into data25) read by `PlayerData::hatred_of`. The
multiple block's `StepBlockRollMultiple` lists the Hatred source against the game's defender;
the single block's `StepBlockRoll` takes CLIENT_USE_HATRED (new action kind `act::USE_HATRED` =
83; source "Hatred" = `src::HATRED` 9; `use_reroll`, then one die in place of the first Skull,
nothing marked). The apothecary's failed Regeneration no longer holds Pro (the passive
Regeneration re-roll of the newest revision is never offered to Pro), so the Pro skeletons'
casualties play on. A Trickster's pick-up by the player on the ball who is not the acting
player (`StepPickUp` on PickUpChoice): the failed pick-up with no re-roll of any kind ends as
the acting player's does; with a skill or team re-roll it is still handed back. New refusal: a
match with a Hatred whose players carry a keyword that is not its name or key in some case
(`convert::position_of`; never seen in the sets).

Runs `m25_<set>` on the final code (`--ledger --cache D:/ffb_fast/cache2`, 6 threads, `--agent
both`, each set with its flags; every recording reconverted, the player table changed): 0
differences, 0 panics everywhere.

| set | games | OUTs m24 | OUTs m25 |
|---|---|---|---|
| full | 13,612 | 0 | 0 |
| bias | 492 | 2 | 1 (BlockChainsaw) |
| skill_dir | 862 | 16 | 11 (Monstrous Mouth 6, AnimalSavagery, Jump, ApothecaryMultiple 3) |
| options | 1,000 | 2 | 2 (BlockChainsaw, InitScatterPlayer) |
| star | 6,560 | 122 | 120 |
| inducement | 200 | 7 | 7 |
| inducement_same | 20 | 1 | 1 (TrapDoor) |
| forced | 720 | 22 | 16 (Apothecary 5 and BlockRollMultiple 1 gone) |
| forced2 | 760 | 1,186 | 1,185 |
| options2 | 280 | 170 | 170 (BuyInducements 160) |

Ledger (`m25_ledger.tsv`): steps 164 / 178, skills 149 / 176, options 102 / 103, stars 63 / 63,
inducements 16 / 17, prayers 16 / 16, kick-off results 11 / 11, prompts never native 5 → 4
of 88; Hatred handed back 4 → 1, Regeneration 38 → 16. Stand-alone full matrix
(`m25_standalone_full`): 13,612 games, 0 differences, 0 OUTs, 0 panics, 123 stops.
`--cache-confirm` on inducement_same: 20 confirmed, 0 mismatches. Speed (lineman v lineman,
seeds 1-20, ×100): apply_mean 141.8 / 184.3 ns (the engine slowed by the same 17 % in the
second run: machine load), FASTPATH 87.5 %, 0 mismatches; sizes unchanged (Position 4,520,
Machine 3,368, Ctx 4,648).

## 12-26 star hand-backs, round 3 (fast-core-ind): Old Pro and StepPro, Lethal Flight, the lash-out at a chainsaw, the second block action

Ported: Old Pro on the chainsaw and its kickback (`injury::handle_chainsaw_modified`, the
alternate in `Scalars::modified`) and on a foul (`handle_foul_modified`: the lower armour die
again on a held armour or a spotted foul); StepPro (new module `steps/pro.rs`, wired, interest
row `PlayerId`): the Pro roll with its team re-roll; StepHandleDropPlayerContext plays the use
of Old Pro through a PRO sequence (push self + StepPro, SUCCESSFUL_PRO in the new phase bit
`PH_PRO_OK` = 2, `modifiedInjuryEndsTurn` derived, a foul's doubles kept in `ALT_HIGH` across
it); the bridge reads chainsaw alternates and checks `modifiedInjuryEndsTurn` against the
derived value. `InjuryTypeTTMHitPlayerForSpp` (`injury::handle_ttm_hit_for_spp`: Lethal Flight
on the armour or the injury, no Stunty table; kind `TTM_HIT_PLAYER` with an attacker, told
apart by the attacker as the crowd push is; the bridge maps "ttmHitPlayerForSpp"). The
Animal Savagery lash-out at a Ball & Chain or chainsaw defender and by a chainsaw attacker.
StepEndBlocking's ALLOW_SECOND_BLOCK_ACTION (the second block, Frenzy unused again). No new
action or injury kinds; no new copied state.

Still refused (star): CatchOfTheDay, RightStuff, CatchScatterThrowIn (other lanes); Pass and
MissedPass's Blast It (pass_steps.rs, left alone); InterceptWithSkill; EndTurn's Star of the
Show at a tied touchdown; Jump on Move (4); a Bullseye dialog answered with another skill;
Apothecary with regeneration on a knock-out; Pushback of a chainsaw defender; BlockRollMultiple.

Runs `s1_<set>_N` on the final code (`--ledger --cache D:/ffb_fast/cache2`, 5 threads): 0
differences, 0 panics everywhere. Star 122 → 73; skill 16 → 15, options 191 → 190, forced 23,
bias 2, inducement 15, inducement_same 4, full 0 (13,612 games). Speed (machine shared with
the other lanes; the plain copy of unchanged sizes alone swung 74-121 ns between two runs): apply_mean
236.8-273.5 ns, FASTPATH 87.5 % (the same per-kind profile), 0 mismatches; sizes unchanged.

## 12-26 The options cluster: overtime, penalty shoot-out, Dedicated Fans, Right Stuff, spiked ball

The end of the game with overtime (`StepEndTurn::push_next_sequence`, bb2025): a draw at the end
of half 2 with OVERTIME starts half 3 (`start_half`, the coin choice in front of the kick-off;
re-rolls, leaders, mascot kept as `StateMechanic` does), the end of half 3 and a half-2 end
without a draw push the end of the game; a half-3 touchdown with OVERTIME_GOLDEN_GOAL (new
option bit `opt::OVERTIME_GOLDEN_GOAL`, bit 24) ends the game at once. StepPenaltyShootout is
ported whole (`end_game::penalty_shootout`: d6 pairs until five penalties scored, the higher
die scores; both coaches confirm; new copied state `Scalars::penalty_score`, -1 = none, in
codec, `state_hash` and the start crate). StepDedicatedFans counts the penalties and runs in
half 3.

StepRightStuff: Pro is listed only for the acting player (`reroll::pro_available`) and
re-rolls no RIGHT_STUFF, so a thrown player's Pro no longer hands back; any command other than
the two re-roll answers runs the step with the team re-roll the offer named, as the engine's
`handle_command` (1121) does.

StepCatchScatterThrowIn with the spiked ball (`handle_failed_catch`): the failed catch or
pick-up stabs the player under the ball (`injury::handle_spiked_ball`, `InjuryTypeStab(true)`
without an attacker, mode CATCHER), drops him when the armour broke (`drop_player_rng`, mode
CATCHER), publishes INJURY_RESULT, and the step ends pushing itself in SCATTER_BALL with
SpikedBallApo (APOTHECARY, mode CATCHER) above it (`seqs::spiked_ball`). The bridge reads a
"stab" result in the mode CATCHER without an attacker.

Runs `m20_<set>` (`--ledger --cache D:/ffb_fast/cache2`, 5 threads, `--agent both`, each set
with its flags as in m18); every recording reconverted (the codec changed): 0 differences, 0
panics everywhere; `--cache-confirm` on inducement_same: 20 confirmed, 0 mismatches. Options
detail run `m23_options_d`: the two OUTs left are BlockChainsaw and the Kick Team-Mate scatter
(other lanes).

| set | games | OUTs m19 | OUTs m20 |
|---|---|---|---|
| full | 13,612 | 0 | 0 |
| bias | 492 | 2 | 2 |
| skill | 862 | 16 | 16 |
| options | 1,000 | 191 | 2 |
| star | 6,560 | 457 | 457 |
| inducement | 200 | 15 | 13 |
| inducement_same | 20 | 4 | 2 |
| forced | 720 | 31 | 31 |

Ledger (`m20_ledger.tsv`): steps 159 / 178, skills 141 / 176, options 48 / 103, stars 63 / 63,
inducements 15 / 17, prayers 16 / 16, kick-off results 11 / 11 (unchanged from m19).
Stand-alone full matrix: 13,612 games, 0 differences, 0 OUTs, 0 panics, 123 stops (the agents'
no-progress loops). Speed (lineman v lineman, seeds 1-20, ×100): fast apply 138.5 / 138.8 ns
per decision, engine / fast apply 533 / 520, fast path 87.5 %, 0 mismatches.

## 12-26 star hand-backs, round 2 (fast-core-ind): the derived FO squares, Swift as the Breeze, Master Assassin, Pump Up the Crowd

Ported: StepSecondMoveFuriousOutburst's squares in derived form (no `MoveSquares::CAP` change,
no new state): one marker entry (dodge `FO_MARK` 0xFF, rush 1 = end zone only) stands for the
radius-3 squares of its square, read again from the board (`fo_squares.rs`, re-exported by
`steps/furious_outburst.rs`); the bridge's converter builds the marker from the engine's list
and the comparison expands it in the engine's order (`convert::furious_outburst_form`,
`expanded_move_squares`). The list is a function of the marker's square, the end-zone flag,
the acting player and the board, all in the position. Also ported: GoForIt's other commands
and the Swift as the Breeze dialogs (`usingModifierIgnoringSkill`, payload word 5); the named
skill re-roll answers (Thinking Man's Troll, Halfling Luck) in MoveDodge and PickUp; Master
Assassin's re-rolled armour on a stab (the alternate context; the bridge reads stab
alternates); A Sneaky Pair in foul and stab without the defender refusal (the modifiers are
the attacker's); Pump Up the Crowd in the apothecary. No new shared numbers.

Still refused: A Sneaky Pair together with an injury modification or Toxin; Old Pro in
HandleDropPlayerContext; Jump's pre-roll skill dialog; BlockChainsaw, InitScatterPlayer,
AnimalSavagery with non-plain defenders, Pass, Foul with chainsaw and modification.

Runs `s1_<set>_N` on the final code (`--ledger --cache D:/ffb_fast/cache2`, 5 threads): 0
differences, 0 panics everywhere. Star 300 → 122; skill 16, options 191, forced 31 → 23,
bias 2, inducement 15, inducement_same 4, full 0 (13,612 games). Speed: apply_mean 132.2 ns
(min 127.8), FASTPATH 87.5 %, 0 mismatches; sizes unchanged (Position 4,512, Machine 3,368,
Ctx 4,640).

## 12-26 star hand-backs, round 1 (fast-core-ind): Furious Outburst, Vicious Vines, Kick 'Em Block, Fury of the Blood God

Ported: the Furious Outburst sequence (`seqs::furious_outburst`, 28 steps as the bb2025
generator; StepInitFuriousOutburst, StepFirstMoveFuriousOutburst, StepSecondMoveFuriousOutburst,
StepEndFuriousOutburst, one file each, helpers in `steps/furious_outburst.rs`; its stab in
StepStab with the NEXT label, injury kind `FO_STAB` = 33, published as STAB); Vicious Vines and
Kick 'Em Block as special blocks (InitSelecting, the bridge's declarations; StepPushback's
grab under Vicious Vines, StepFollowup's pinned no-follow-up, StepEndBlocking's skill mark and
the Kick 'Em early end); the Fury of the Blood God dialog of StepUnchannelledFury (used: the
skill marked, ALLOW_SECOND_BLOCK_ACTION; declined: the failure). New shared numbers: action
`FURIOUS_OUTBURST_SQUARE` = 90, injury kind `FO_STAB` = 33. No new state.

Still refused: StepSecondMoveFuriousOutburst's squares (radius 3, up to 48) above
`MoveSquares::CAP` (24), every Furious Outburst of the star set reaches it (25); the
Furious Outburst stab of an attacker with special-action SPP or Toxin Connoisseur; an
alternate stab result; StepEndFuriousOutburst without a target (JD-006).

Runs `s1_<set>_2` (`--ledger --cache D:/ffb_fast/cache2`, 5 threads): 0 differences, 0 panics
everywhere. Star 457 → 300 (FO 100 + declarations 59 + Pushback/Followup/EndBlocking ~50 +
UnchannelledFury 16 gone; the plain Stab action 28, MoveDodge 31, GoForIt 28,
SecondMoveFuriousOutburst 25 left); skill 16, options 191, forced 31, bias 2, inducement 15,
inducement_same 4, full 0 (13,612 games), as in m19. Speed: apply_mean 202.5 ns (min 192.4),
FASTPATH 87.5 %, 0 mismatches; sizes unchanged (Position 4,512, Machine 3,368, Ctx 4,640).

## 12-26 The foul's injury modification, the declined Pile Driver (Task 2, second piece)

The alternate injury context of a foul (`InjuryContextModification` behind
`modification_aware_handle_injury`): Lone Fouler (`LoneFoulerModification`, re-rolls the
armour when no foul assist helps on either side and the armour held, was a double or the
fouler stalls at the end of the turn; not against Iron Hard Skin) and Savage Mauling
(`SavageMaulingModification`, new injury dice after a broken armour when the injury is no
casualty or its dice are a double). `injury::handle_foul_modified` rolls both results in the
engine's order (original armour, the alternate's armour and injury, the original's injury, the
injury modification); StepFoul leaves the alternate in `Scalars::modified[0]` (with both
results' referee doubles in bits 27-30, inside one run), and StepHandleDropPlayerContext asks
the fouler's coach (used: the alternate, the skill marked used; declined: the original) and
publishes the chosen result's doubles (`FoulDoubles`) for the referee. The bridge loads a
foul's alternate and the doubles into the step (`runner::modified_context`, `foul_doubles`).
Old Pro on a foul still hands back when it may fire (its use is StepPro's sequence).

The declined Pile Driver choice (`SelectPlayer` with the empty id, `act::SELECT_NONE`) was
refused by the dispatcher (`steps::command` lets the empty choice reach only the steps written
for it; StepEndBlocking was missing): every EndBlocking hand-back of the forced set (28).

Runs `m19_<set>` (`--ledger --cache D:/ffb_fast/cache2`, 10 threads, `--agent both`, each set
with its flags as in m18), all warm (100 % hits): 0 differences, 0 panics everywhere;
`--cache-confirm` on inducement_same: 20 confirmed, 0 mismatches.

| set | games | OUTs m18 | OUTs m19 |
|---|---|---|---|
| full | 13,612 | 0 | 0 |
| bias | 492 | 2 | 2 |
| skill | 862 | 42 | 16 |
| options | 1,000 | 198 | 191 |
| star | 6,560 | 514 | 457 |
| inducement | 200 | 15 | 15 |
| inducement_same | 20 | 4 | 4 |
| forced | 720 | 91 | 31 |

Ledger (`m19_ledger.tsv`): steps 159 / 178 native (never reached 6, handed back 13), skills
141 / 176 (never reached 23, handed back 12), options 48 / 103 (55 never reached), stars
63 / 63, inducements 15 / 17, prayers 16 / 16, kick-off results 11 / 11.

The legal agent's two "stopped Empty" cases (self-play): END_TURN in the kick-off Blitz turn
was checked against the engine (StepInitSelecting's END_TURN, StepEndFeeding in BLITZ mode,
StepBlitzTurn's second entry) and is the same; the machine test
`kickoff::tests::end_turn_in_the_kickoff_blitz_turn_goes_on_with_the_kickoff` plays the
kick-off from BLITZ_TURN on with END_TURN at the selection (nobody declared, and a player
declared) to the receiving team's turn without the stack running empty. Not reproduced yet:
the self-play position itself, and the block in a Trickster turn (StepTrickster's commands
are the engine's: any other command runs the step again).

## 12-26 Multiple Block ported (Task 2, first piece)

The bb2025 multiple block (`generator/bb2025/multi_block.rs`, `StepMultipleBlockFork`'s
sequence), in `steps/multi_block.rs`: StepFoulAppearanceMultiple and StepDauntlessMultiple
with the `AbstractStepModifierMultipleBlock` hook (their re-roll dialog ported for its
decline), StepDispatchDumpOff, StepDoubleStrength, StepMultipleBlockFork,
StepBlockRollMultiple (both coaches' die picks, the re-roll sources kept and pruned as the
engine does, the evaluation sequences with their parameters), StepApothecaryMultiple (the
injuries of one team applied together). The declaration (`act::MULTI_BLOCK`, 80, from
`Action::MultiBlock`) at StepInitSelecting, the MultipleBlock dispatch of StepEndSelecting
(`seqs::multi_block`), StepConsumeParameter's block keys, StepEndBlocking's multiple-block
end. New action kinds: `MULTI_BLOCK` (80, a = the pair), `BLOCK_CHOICE_FOR_TARGET` (81,
a = die, b = the target's slot), `RE_ROLL_FOR_TARGET` (82, a = the re-rolled action:
DAUNTLESS 0, FOUL_APPEARANCE 1, any other 2; `Action::UseReRollForTarget` with no source
and no target). The two targets travel as one word, the *pair* (module text of
`multi_block.rs`); no new `Position` state (the payloads hold the step state; the loader
reads the engine's step JSON into them).

Runs `m18_<set>` (`--ledger --cache D:/ffb_fast/cache2`, 10 threads, `--agent both`, each set
with its flags as in m17), all warm (100 % hits): 0 differences, 0 panics everywhere.

| set | games | OUTs m17 | OUTs m18 |
|---|---|---|---|
| full | 13,612 | 0 | 0 |
| bias | 492 | 2 | 2 |
| skill | 862 | 96 | 42 |
| options | 1,000 | 198 | 198 |
| star | 6,560 | 526 | 514 |
| inducement | 200 | 21 | 15 |
| inducement_same | 20 | 4 | 4 |
| forced | 720 | 173 | 91 |

Ledger (`m18_ledger.tsv`): steps 159 / 178 native (never reached 6, handed back 13; was 153,
6, 19), skills 141 / 176, options 48 / 103, inducements 15 / 17. Every multiple-block step is
native now; MultipleBlockFork 28 of 29.

Left of the family: StepApothecaryMultiple's apothecary dialog (`UseApothecaries`), its
keyword question (`availableKeywordsMap` set on load), a loaded pair whose acting team is not
known, Regeneration re-rolls and Pastries there; a Hatred carrier in StepBlockRollMultiple
(the engine lists Hatred when the skill's value, lower case, contains one of the current
defender's keywords as a substring: neither `PlayerData::hates` nor the keyword bits carry
that; needs a player-table field, which the single block's Hatred wants too); the re-roll
commands of StepBlockRollMultiple; a re-roll used in the hook's dialog; the Indomitable
dialog of StepDoubleStrength.

## 12-26 merge: origin/fast-core-start (stand-alone start phase 2) merged

The start's phase 2 (advancement skills and stat increases, drafted rosters, stars on a team,
`--standalone` reading the diff cache, `start_in`) merged with this branch's public `Game`,
`Proto.star`, the generated inducement costs and the hires view. `data25.rs` regenerated
(`fast-bench --gen-data25`). Two joins the merge needed: the pre-game view's Intensive Training
count is computed from the player's proto (`game_start::trainable`, from the generated
`SkillRow::{category, needs, need, conflicts}` and `Proto::categories`), because a player's
count changes with his advancements; and `TeamSpec::roster_kept` (the engine's `Team.roster`
is set for a team file, not for a drafted team), which the roster reductions of the inducement
costs read (a drafted Halfling pays the full Master Chef cost, as the engine). A star on a team
gets the hire view's kind and name (`StarPlayerRow::{name, kind, trainable}`).
`every_star_builds_the_bridges_position` runs in the full suite (every team of the bridge's
tests is built under `jobs::TEAMS`).

Runs `m17_<set>` (`--ledger --cache D:/ffb_fast/cache2`, 10 threads, `--agent both`): every
recording hit (the slow key did not move: the 12-26 `jobs.rs` edit was in its test module,
which the key leaves out). Every number equals the 12-26 final runs (`m16f_*`): bias 492 games
2 OUTs, skill 862 / 96, options 1,000 / 198, star 6,560 / 526, inducement 200 / 21,
inducement_same 20 / 4, forced 720 / 173, full 13,612 / 0 (`m17_full2`); 0 differences, 0
panics. `--cache-confirm` on inducement_same: 20 of 20 confirmed. Stand-alone from the start
(`--standalone --cache`): full matrix 13,612 games 0 differences 0 outs 123 stops; skill_dir
862 games 0 differences, 32 games out; star 6,560 games 0 differences, 266 games out.

## 12-26 merged: fast-core-legal + fast-core-start merged; the skill set fields its squads; Kick, Pile Driver, Lone Fouler / Old Pro fouls, the ask-after kick

`origin/fast-core-ind` (fast-core-legal and fast-core-start in it) merged; then one porting
round. Every run in ledger mode with the cache (`--ledger --cache D:/ffb_fast/cache2`,
7 threads, `--agent both`). "merged" = runs `m16_<set>` (the merge plus the team guard below,
cold: every recording made afresh, because `jobs.rs` and `harness.rs` are slow-key files);
"final" = runs `m16f_<set>` (the code of this section, warm: 100 % cache hits, the fast side
live). The merges: `m16_merge_merged.txt`, `m16_merge_final.txt`.

**The skill set played lineman teams (defect, fixed).** A plain matchup line (no star, no
options, no `@dir`) went through `harness::new_oracle_game`, which reads `FFB_TEAMS_DIR`
(`data/teams`); a `_sk` / `_st` squad is not there, so `make_team` fell back to the lineman
team. 32 of the 44 lines of `skill.txt` (320 of 431 games per agent), two cells of
`forced.txt` and the Pile Driver cell of `options.txt` were lineman games; the other sets
were not affected (bias, star, full: roster names; inducement and the other options cells:
not plain). Fixes: `Side::is_plain` is false for a side with a team directory;
`gen_coverage_matchups.py` writes `@data/teams_skills` on every non-star side (new file
`skill_dir.txt`, the set's file from now on; `skill.txt` stays as the record of the
defect), `forced.txt` and `options.txt` got the directory; the guard
`jobs::not_the_fallback` stops a run when a named team (other than `lineman` /
`teamLinemanParity*`) builds the lineman team (`jobs::is_lineman_team`), and the test
`a_squad_line_fields_its_squad_and_an_unknown_name_stops` holds it. The `FFB_HOME_STAR` race
(fast-core-start's `every_star_builds_the_bridges_position`): `harness::new_oracle_game` now
takes `jobs::TEAMS` like every other team build, and `jobs::make_team` is the locked
`make_team` for tests; the race is closed for every caller that goes through them (the
`#[ignore]` on that test can come off once it calls `jobs::side_team` / `jobs::make_team`).

Before → after for the skill set: with lineman teams (Task 1, `m14_skill_final2`) 7 → 2
OUTs at 100.00 %; with the squads fielded the merge played 862 games at 96.79 % native with
21,021 OUTs (20,802 the converter's "KickoffScatterRoll.kickingPlayerCoordinate is set": every
Kick kick-off, Chaos Ogre / Chaos Troll / Imperial Nobility; then KickoffScatterRoll 62,
EndBlocking 55 + 16 (Pile Driver; Multiple Block), Multiple Block 41, Foul 20, ...), and
**one difference** once the fouls were played (old_world_alliance_ogre_sk seed 31024: Lone
Fouler's LONE_FOULER_DOUBLE_OR_STALLING offer on a broken double, fixed below). Final: 96
OUTs at 99.98 %, 0 differences.

Ported:

- Kick (`canReduceKickDistance`) in StepKickoffScatterRoll: the skill-use question before the
  dice (the kicker's square held as `kickingPlayerCoordinate` while it waits), a d3 when used.
- StepKickoffScatterRollAskAfter (`askForKickAfterRoll`, new module
  `kickoff::scatter_roll_ask_after`): the d8 and d6 first, then the question; any UseSkill
  answers, used = half the d6 rounded up; any other command goes on without Kick.
- Pile Driver: StepEndBlocking's question (MOVING attacker with `canFoulAfterBlock`, regular
  block, a knocked-down player left, no Blitz turn; `SelectPlayer` / `SelectNone`), the
  action becomes FOUL and `seqs::pile_driver` is pushed; new steps StepPileDriver (the
  chainsaw question, the target becomes the defender, USING_CHAINSAW) and
  StepDropActingPlayer (`steps/pile_driver.rs`, `steps/drop_acting_player.rs`).
- The fouler's injury modification (Old Pro, Lone Fouler, ...) no longer refuses the foul
  outright: `handle_foul` refuses after the armour dice only when `armour_may_fire`, after the
  injury dice only when `injury_may_fire`. Lone Fouler's armour gate follows the newest
  revision: an unbroken armour, a broken double, or a possible stalling roll
  (`move_dodge::stalling_roll_at_end_of_turn`).

All final runs have 0 differences and 0 panics.

| set | games | native % merged → final | OUTs merged → final | top hand-backs final |
|---|---|---|---|---|
| bias | 492 | 100.00 → 100.00 | 2 → 2 | BlockChainsaw 1; PickUp 1 |
| skill (`skill_dir.txt`) | 862 | 96.79 → 99.98 | 21,021 → 96 | Multiple Block 57 (BlockRollMultiple 20, declarations 21, EndBlocking.playerIdsHit 16); Foul 17 (modification may fire); CatchScatterThrowIn 6 (Monstrous Mouth); Apothecary 5 (failed Regeneration with a skill / Pro re-roll) |
| options | 1,000 | 99.96 → 99.97 | 300 → 198 | EndTurn 59 (overtime tie); RightStuff 29; DedicatedFans 28; PenaltyShootout 25 ×2; CatchScatterThrowIn 21 |
| star | 6,560 | 99.99 → 99.99 | 548 → 526 | Foul 49; MoveDodge 31; GoForIt 28; Stab 28; ViciousVines 28; FuriousOutburst 25 ×4 |
| inducement | 200 | 99.97 → 99.97 | 25 → 21 | TrapDoor 5; Multiple Block 6 |
| inducement_same | 20 | 99.97 → 99.97 | 4 → 4 | RightStuff 2; TrapDoor 2 |
| forced | 720 | 99.94 → 99.96 | 290 → 173 | Multiple Block 85; EndBlocking 28; Foul 22 |
| full | 13,612 | 100.00 → 100.00 | 0 → 0 | none |

Ledger zeros (merged → final): steps native 150 → 153 of 178 (never reached 6 → 6, handed back
22 → 19); skills 139 → 141 of 176 (never reached 23 → 23, handed back 14 → 12); options 48 of
103; stars 63 of 63; inducements 15 of 17; prayers 16 of 16; kick-off results 11 of 11;
prompts never native 11 → 10 of 86; reports never native 9 of 124. `--cache-confirm` on
inducement_same (final): 20 of 20 confirmed, 0 mismatches. Stand-alone start (`fast-bench
--standalone`, final build): lineman v lineman seeds 1-20, 20 games, 18,885 decisions,
0 differences; the matrix sample (41 team files paired, lineman v human, human v human) seeds
101-103, 129 games, 121,452 decisions, 0 differences, 4 stops (the random agent's Juggernaut
loop).

Tests (final): ffb-fast 1,294 passed, 4 ignored (+ source checks 3); ffb-fast-start 4;
ffb-fast-io 1; ffb-fast-bridge 87 passed, 4 ignored (+ bridge source checks 2). After the
final runs one test-only edit went into `jobs.rs` (the defect assertion of the squad test
read the process environment, which other tests share, and was taken out); `jobs.rs` is a
slow-key file, so the next cached run records afresh.

Speed A/B (`--speed --verify-fastpath`, lineman v lineman, seeds 1-20, reps 100, three
alternating pairs, apply_mean ns): before the merge (`ffb-fast-prev-wt` at 48deada5b)
195.5 / 196.0 / 199.3 (mean 196.9), after 193.3 / 203.0 / 201.9 (mean 199.4): +1.3 %, inside
the 3 % gate; both builds read ~195 on this machine now, so the 130 → 200 ns spread of the
12-25 readings was load. Again with the final build of this section: before 183.3 / 175.5 /
180.9 (mean 179.9), after 176.2 / 186.3 / 184.6 (mean 182.4): +1.4 %; FASTPATH 87.5 %,
0 mismatches. Sizes: Position 4,400 → 4,512 bytes, Machine 3,368 → 3,368, Ctx
4,528 → 4,640.

Still too big for this round: Multiple Block (the engine's multiblock family, ~200 KB), the
injury-modification dialog of StepHandleDropPlayerContext (the alternate context and its
dice: the Foul and `injuryResult.modifiedInjuryContext` hand-backs), overtime and the
penalty shoot-out, Dedicated Fans.

No new entry refusal; new run-time refusals: StepEndBlocking's Pile Driver use without a
target, StepDropActingPlayer's drop that `drop_player` does not hold. No new action code,
injury kind, overlay kind, option bit or state field; new payloads: StepPileDriver (target,
phase / chainsaw bits), StepKickoffScatterRollAskAfter (start, kicker, direction, distance),
StepKickoffScatterRoll's kicker word; StepEndBlocking's `usingPileDriver` bits are now live.

## 12-25 merged: fast-core-ind merged, cache v2, Black Ink, The Flashing Blade, the foul at InitMoving

`origin/fast-core-ind` (the inducement rounds) merged into fast-core; cache v2 (branch
`fast-core-cache`) adopted; then one porting round. Every run in ledger mode with the cache
(`--ledger --cache D:/ffb_fast/cache2`, 7 threads, `--agent both`). "merged" = runs `m14_<set>`
(the merge plus the InitFeeding star port, each set's first, cold run); "final" = runs
`m14_<set>_final` (the code of this section, warm) and `m14_<set>_final2` (recorded afresh
after the key change below; the same OUTs, 0 differences). The merges: `m14_merge_merged.txt`,
`m14_merge_final.txt` (over the `_final2` runs).

The merge: the inducement branch's TREACHEROUS/FOUL_FOR_SPP injury pack collided (both used
the high-bits code 1); TREACHEROUS is now code 3. `PlayerData::star` (codec, convert, the
randomized codec test) carries the star flag the InitFeeding victim-adjacent rule reads.
`cache.rs` records the engine's inducement rows (`INDUCEMENT_ROW`), so a cached game gives the
ledger its inducement rows; `ledger::inducement_rows` sorts them (the engine's inducement set
iterates in a different order in every process, which `--cache-confirm` caught: 20 of 20
mismatches, all that order) and `ledger.rs` joined the slow key's files (`build.rs`
`SLOW_FILES`), so the recordings were made afresh.

Ported:

- StepBlackInk (new `steps/black_ink.rs`, the twin of the Zoat's gaze: the adjacent standing
  or prone opponent, not distracted, is confused; Trickster moves first; the skill marked used),
  its sequence (`seqs::black_ink`), the BLACK_INK declaration and dispatch (StepInitSelecting,
  StepEndSelecting), runner.rs maps the ActivatePlayer declaration.
- The Flashing Blade: the declaration (a special block in StepInitSelecting, runner.rs maps it
  with and without a defender) and StepEndBlocking's move-on after the stab (the action becomes
  Move, the move squares are updated, the blade skill marked used).
- The foul of a Foul Move player at StepInitMoving (new action code 56 `act::FOUL`: the
  dispatch with the defender, goto the end label; a player who has fouled runs the step again).
- Gored by the Bull: the add-block-die skill at the blitz wait of StepInitSelecting.
- Toxin Connoisseur: the stab's alternate injury (`injury::handle_stab_modified`, in
  `Scalars::modified[0]`; StepHandleDropPlayerContext publishes it by its kind).

All runs have 0 differences and 0 panics.

| set | games | native % merged → final | OUTs merged → final | top hand-backs final |
|---|---|---|---|---|
| bias | 492 | 100.00 → 100.00 | 8 → 2 | BlockChainsaw 1; PickUp 1 |
| skill | 862 | 100.00 → 100.00 | 7 → 2 | AnimalSavagery 1; Jump (declared Bounding Leap) 1 |
| options | 1,000 | 99.96 → 99.96 | 293 → 293 | EndTurn 59; KickoffScatterRollAskAfter 44; RightStuff 29; DedicatedFans 28 |
| star | 6,560 | 99.99 → 99.99 | 645 → 548 | Foul 71; MoveDodge 31; GoForIt 28; Stab 28; ViciousVines 28; FuriousOutburst 25 ×4 |
| inducement | 200 | 99.64 → 99.65 | 510 → 503 | BuyInducements 160 ×2; Apothecary 37; Prayer 26 + PlayerChoice 36 |
| inducement_same | 20 | 99.62 → 99.62 | 54 → 54 | BuyInducements 20 ×2; Prayer PlayerChoice 8 |
| forced | 720 | 99.95 → 99.95 | 226 → 226 | Prayer 142 + PlayerChoice 40 + playerId 16; GoForIt 8 |
| full | 13,612 | 100.00 → 100.00 | 0 → 0 | none |

Against the tenth re-run (cov13, before the merge): options 725 → 293, inducement 3,775 → 503,
inducement_same 611 → 54, forced 1,902 → 226 are the inducement branch's; star 698 → 645 the
InitFeeding star port, 645 → 548 this round (BlackInk 48, InitSelecting 34, Stab 15); bias
8 → 2 and skill 7 → 2 this round.

Ledger zeros (merged → final): steps native 149 → 150 of 178 (never reached 6 → 6, handed back
23 → 22); skills 133 → 135 of 176 (never reached 29 → 29, handed back 14 → 12); options 48 of
103; stars 63 of 63; inducements 11 of 17 (cov13: 0); prayers 9 of 16 (cov13: 0); kick-off
results 11 of 11; prompts never native 10 of 84; reports never native 13 of 124.

Cache v2 times (7 threads, wall seconds). The full matrix (13,612 games): cold (recording)
1,470.9 s with the machine to itself, warm 72.5 s (20×); after the `ledger.rs` key change a
second cold run took 2,121.7 s and its warm run 103.3 s, both while another agent's fast-bench
and builds ran. The sets, first cold → warm: bias 50.3 → 4.5, skill 104.8 → 7.1, options
102.5 → 7.6, star 739.1 → 45.7, inducement 23.1 → 1.5, inducement_same 2.0 → 0.2, forced
63.5 → 4.8 (the second cold runs, shared: star 1,088.2, options 154.2, skill 116.4, forced
99.9, bias 75.9, inducement 29.5, inducement_same 3.2). `--cache-confirm` on inducement_same:
20 of 20 confirmed, 0 mismatches (before the sort: 20 mismatches, all the inducement rows'
order).

Speed (`--speed --verify-fastpath`, lineman v lineman, seeds 1-20, reps 100): at the start
(after the merge) apply_mean 136.1 / 129.8 ns (copy+apply 185.7 / 181.4, ratio engine/fast
501.8 / 518.9); at the end 198.3 / 200.3 ns (copy+apply 260.6 / 261.4, ratio 469.9 / 477.1).
The end readings were taken while other agents' builds, a fast-bench and python jobs ran: the
engine side slowed by the same factor (alone_mean ~68 µs at the start, 93.2 / 95.6 µs at the
end), the ratio moved 6-8 %. No A/B was run; a quiet re-measure is owed. FASTPATH 87.5 %,
0 mismatches in every run.

New entry refusals: none. New run-time refusals: StepEndBlocking's blade move-on when the
attacker has more than one CAN_STAB_AND_MOVE_AFTERWARDS skill (`only_skill_with`); the
Toxin Connoisseur alternate when `Scalars::modified[0]` already holds one; the chainsaw foul
stays unmapped. No new hidden-field exclusion. New action code 56 (`act::FOUL`); no new
injury kind, overlay kind, option bit or Scalars field; new state field `PlayerData::star`
(codec and its randomized test). Payload changes: the new Black Ink payload (the Zoat gaze's
fields); StepEndBlocking accepts The Flashing Blade.

## 12-25 tenth re-run: block re-roll skills, Blastin, Treacherous, Blood Lust, the forced set

Every set re-run on the final code live in ledger mode (`--ledger --cache D:/ffb_fast/cache`,
8 threads, runs `cov13_*_final`, the full matrix `cov13_full_ledger`), the merge
`cov13_merge.txt`. What changed:

- StepBlockRoll: Savage Blow (USE_MULTI_BLOCK_DICE, action code 54: one die for each chosen
  index, the others kept, the skill marked used; no index: all the dice afresh) and the
  single-die skill re-rolls (USE_SINGLE_BLOCK_DIE, 53: Lord of Chaos, Unstoppable Momentum,
  Woodland Fury, Working in Tandem, as the Pro arm).
- StepThenIStartedBlastin and StepEndThenIStartedBlastin with their generator, the
  THEN_I_STARTED_BLASTIN declaration and dispatch; the injury kind `injury::kind::BLASTIN` (31,
  `handle_blastin`).
- The Incorporeal and Shot to Nothing declarations (ACTIVATE_SKILL_MOVE, 55: the declared move
  with the skill command, the fired Shot to Nothing with its PASS); Trickster with a target
  (the target slot in bits 2-8 of TRIGGER).
- StepTreacherous (new `treacherous.rs`; payload: the end-turn / end-action flags, the failure
  label) with its generator (`seqs::treacherous`), the TREACHEROUS declaration (the action
  PASS_MOVE) and its dispatch; runner.rs maps the ActivatePlayer Treacherous declaration. The
  stab is the new injury kind `injury::kind::TREACHEROUS` (32: the plain stab's type, packed as
  the code 1 of the two high bits with an attacker and the mode DEFENDER; it never sits in a
  steady-footing context); StepHandleDropPlayerContext publishes it as the plain stab.
- StepEndBlocking and StepEndFouling: the Blood Lust continuation (the defender back in his
  old state, the action changed to the Blood Lust action, the Move sequence; EndFouling clears
  `hasFouled`), was a hand-back.
- StepPlaceBall: the carrier word is slot + 1 (was the bare slot, which could not tell slot 0
  from none: the skill squads' Safe Pair of Hands carriers in slot 0 handed back); an entry
  loaded at or past the offer takes `ballCarrierTeamTurn` from the acting player's team while
  the carrier's side plays; any other command runs the step again in every phase.
- StepJump: a command other than the two answers at the re-roll offer waits on (the engine's
  last arm).
- StepEndPassing: DropDivingTackler publishes PLAYER_ID "" when nobody snatched the ball; the
  engine's EndPassing (`ball_snatcher_id.is_none()`, :430) then leaves the intercepted ball
  where it lies. The fast payload holds the set-but-empty snatcher as the phase bit
  `PH_SNATCHER_SET` (`.written`), and the bridge loads a set Player field of "" as no player.
  Java tests `!ballWasSnatched` there, so this is possibly a Rust-engine deviation from Java;
  the fast core mirrors the Rust engine.
- StepInitSelecting: Bounding Leap sets `jumping` with `jumpsWithoutModifiers` (as
  `set_jumps_without_modifiers` does), which fixed the skill-set difference gnome_sk seed 30878
  decision 386 (acting flags engine 24 vs fast 16).

New: the forced set (`docs/fast/tools/gen_forced_matchups.py`, `forced.txt`): nine cells of
stars and squads whose rules no other set reached (Treacherous, Look Into My Eyes, Multiple
Block, Kick Team-Mate, Quick Bite, Incorporeal, Shot to Nothing, Slashing Nails, Frenzied Rush,
Whirling Dervish, Leader, Strip Ball, Taunt, Pile Driver), 40 seeds a cell from one Rust-only
hunt, fixed at 45001-45360 (the unused upper part of the seed map's `options` block). Run with
`--coverage-bias 1`. The hunt (`cov13_forced_hunt`, the code before the Treacherous and
EndPassing fixes) is its "before".

All runs have 0 differences and 0 panics.

| set | games | native % before → after | OUTs before → after | top hand-backs after |
|---|---|---|---|---|
| bias | 492 | 99.99 → 100.00 | 20 → 8 | Foul at InitMoving 4; InitFeeding.endPlayerAction 2; BlockChainsaw 1; PickUp 1 |
| skill | 862 | 100.00 → 100.00 | 17 → 7 | InitSelecting (Gored by the Bull) 3; AnimalSavagery 1; EndBlocking 1; Jump (Bounding Leap) 1; TheFlashingBlade 1 |
| options | 1,000 | 99.90 → 99.90 | 725 → 725 | Foul 279; EndTurn 59; InitInducement 51 |
| star | 6,560 | 99.98 → 99.98 | 1,001 → 698 | Foul 71; InitFeeding 46; Stab 43; InitSelecting 35 |
| inducement | 200 | 97.43 → 97.46 | 3,816 → 3,775 | UseInducement 805; Foul 553; WeatherMage 397 |
| inducement_same | 20 | 95.69 → 95.69 | 611 → 611 | foulForSpp 181; UseInducement 80; Foul 67 |
| forced (new) | 720 | 99.61 → 99.62 | 1,913 (1 difference) → 1,902 | BuyInducements 400; UseInducement 324; InitInducement 322; WeatherMage 320; foulForSpp 299 |
| full | 13,612 | 100.00 → 100.00 | 0 → 0 | none |

Gone: ThenIStartedBlastin 65 and the single-die / multi-dice block re-roll commands (star),
BloodLust 12 and the EndBlocking / EndFouling Blood Lust continuations 8 (bias), PlaceBall 9
(skill), Treacherous 4 and EndPassing "" 6 plus its difference (forced). The forced set's
other hand-backs are the inducement branch's (star TV gaps buy inducements) and Look Into My
Eyes 2, Multiple Block 2 (not ported: Look Into My Eyes waits on an information dialog whose
state has no JSON key; Multiple Block is the multiblock family).

Ledger (`cov13_merge.txt`, eight runs with the forced set; before = cov12): steps 142 → 145
native of 178 (never reached 9 → 6, handed back 27 → 27: ThenIStartedBlastin,
EndThenIStartedBlastin and Treacherous are native; INIT_LOOK_INTO_MY_EYES, LOOK_INTO_MY_EYES
and MultipleBlockFork are now reached and handed back; still never reached: the four Kick
Team-Mate steps, MULTI_BLOCK_FORK, QUICK_BITE); skills 132 → 132 of 176 (never reached
30 → 29, handed back 14 → 15); options 48 → 48 of 103; stars 63 of 63; inducements 0 of 17;
prayers 0 of 16; kick-off results 11 of 11; prompts never native 16 → 14 of 84; reports never
native 21 of 124.

Speed (`--speed --verify-fastpath`, lineman v lineman, seeds 1-20, reps 100; another agent's
runs on the machine): at the start of this run apply_mean 127.5 / 160.0 ns (copy+apply 184.0 /
218.7), on the final code 130.9 / 134.6 ns (copy+apply 180.0 / 188.6). The final readings lie
inside the start's range, so no A/B was run. FASTPATH 87.5 %, 0 mismatches in every run.

New entry refusals: none. New run-time refusals: StepTreacherous with a skill used this
activation that is not one of the acting flags (the negative-trait table is not held), with
a chainsaw defender or an attacker whose casualties give SPP (`handle_treacherous_stab`), or
without a failure label at the end; the Blood Lust continuations when `change_player_action`
does not hold the change (EndFouling also without an acting player); StepJump's skill answer
and player choice at the offer; StepPlaceBall loaded past the offer without an acting player
or with the other side playing; Savage Blow re-entered without its indexes while the skill is
unused, USE_MULTI_BLOCK_DICE without Savage Blow; ACTIVATE_SKILL_MOVE outside StepInitSelecting
or for a player without the skill; ThenIStartedBlastin's refusals (`then_i_started_blastin.rs`
module doc). No new hidden-field exclusion. New action codes 53, 54, 55; new injury kinds 31
(BLASTIN), 32 (TREACHEROUS); no new overlay kind, option bit or Scalars field. Payload changes:
PlaceBall's carrier (slot + 1), EndPassing's `PH_SNATCHER_SET`, Trickster's target in TRIGGER,
the new Treacherous and Blastin payloads.

## 12-25 inducement round 3: the hires, the player prayers, Igor, the Plague Doctor, Riotous Rookies

Branch `fast-core-ind`, on cache v2 (see "Cache v2" below; build.rs, cache.rs, cache_run.rs and
bin/fast_bench.rs taken from the cache worktree, ledger.rs merged by hand; this branch's cache
is `D:/ffb_fast/cache_ind2`). All runs `--threads 6`, final runs `r3f_*` (the six sets with
`--ledger --cache D:/ffb_fast/cache_ind2`). Another agent's fast-bench ran on the machine during
the full matrix and the star set, so those wall times are not speed figures. What changed:

- StepBuyInducements hires (`add_star_players`, `add_staff`, `add_mercenaries`): the bridge
  maps each hire into the command's path after the purchases (a square (`HIRE_X` 100 + code,
  skill) and a square with the 16-bit position key; codes `hcode::STAR` 1, `STAFF` 2,
  `MERCENARY` 3, `MERCENARY_SKILL` 4). The candidates are built by the conversion at the start
  of the game from the team's roster with the engine's own `Player::from_position` (a mercenary
  with the type MERCENARY, Loner and the extra cost; his extra skill added by `merc_skill` as
  `Player::add_skill` does) and held in the table side (`players::Hires` inside `Raise`, never
  copied with the position, not compared: derived). A hire takes the team's next slot as a
  RESERVE in his box, the table is remade (`Players::remade`), a star / infamous staff member
  gets his `mvp_ineligible` bit. A double hire without `allowStarOnBothTeams` /
  `allowStaffOnBothTeams` removes the other team's player of that type and name (charged all
  the same); the later slots of that team close up (`board::remove_and_close`, new, additive),
  the per-slot masks (`mvp_ineligible`, leaders, zapped, acted) shift with them. The second
  dialog's entry refusal ("the gold the first team spent is not in the stack JSON") no longer
  happens: the fast core now plays the first dialog with hires itself.
- The seven player prayers and the prayer dialog's second run (`prayer.rs`): Stiletto, Iron Man,
  Knuckle Dusters, Bad Habits, Greasy Cleats, Blessed Statue / Blessing of Nuffle
  (`pg::BLESSING_OF_NUFFLE`, a `Pregame::flags` bit 8, now a u16), Intensive Training (the
  player's Intensive Training count per slot, `Hires::trainable_slots`; unknown after a
  mercenary's extra skill → handed back). The player choice is the new action code
  `act::PRAYER_CHOICE` 69. The table is remade for the granted skills (`players::set_remake`).
- Igor: the Mortuary Assistant / Plague Doctor offer after a failed Regeneration
  (WAIT_FOR_IGOR_USE, `apothecary.rs` `igor_answer`), their uses as new `TurnData` fields
  `mortuary_left`, `plague_regen_left` (i8 each, codec + randomized test). The Plague Doctor as
  the apothecary used (`use_apo` with PLAGUE: a plague doctor and a use of the inducement
  spent) is ported too.
- StepRiotousRookies (`riotous_rookies.rs` rewritten): per team with the ADD_LINEMEN
  inducement, d3 + d3 + 1 rookies of the rookie position (`collections_shuffle` of the
  positions of quantity 12 or 16, the first; a d4 gender per rookie), each the engine's
  `from_position` + RiotousRookie + Loner + JOURNEYMAN, a RESERVE in his box (candidates in
  `Hires::rookie`). A value other than 1 (new `pg::ADD_LINEMEN_MORE_HOME` / `_AWAY`, bits 9,
  10) hands back.
- `PlayerData::trainable` is gone (moved to `Hires::trainable_slots`, table side).

All runs have 0 differences and 0 panics.

| Set | before (r2_*) | final (r3f_*) | final wall (cold / warm) |
|---|---|---|---|
| full matrix | 100.00 %, 0 OUTs | 100.00 %, 0 OUTs | 2,538.8 s (cold, shared machine) |
| bias | 99.99 %, 20 | 99.99 %, 20 | 106.2 s / 3.5 s |
| skill | 100.00 %, 17 | 100.00 %, 17 | 173.9 s / 6.0 s |
| options | 99.96 %, 293 | 99.97 %, 251 | 133.4 s (engine side recorded, reconverted) / 6.7 s |
| star | 99.98 %, 1,001 | 99.98 %, 1,001 | 1,309.4 s (cold, shared machine) / 47.4 s |
| inducement | 99.61 %, 562 | 99.93 %, 84 | 31.2 s / 1.3 s |
| inducement_same | 99.62 %, 54 | 99.97 %, 4 | 3.6 s / 0.2 s |

The full matrix warm, with `--ledger` (`r3w_full_ledger`): 91.9 s, 100.00 %, 0 OUTs.
`--cache-confirm` on inducement_same (`r3c_same`): 20 confirmed, 0 mismatches. A first
confirm run found 20 mismatches, all in the order of the itemised inducement rows (the set's
map order, which `ledger::set_counts` now sorts); the two inducement sets were re-recorded
after the fix (their key directories removed). The other recordings of `cache_ind2` keep the
map order of their purchase intervals, and `ledger.rs` is in neither cache key, so a confirm
run of those sets can report the same harmless mismatches until they are recorded again (the
ledger counts are the same either way).

Gone from the inducement sets: the BuyInducements hand-backs and the second dialog's entry
refusal (the games that hire a star, a mercenary or staff), the prayer hand-backs (inducement
26 + 36 + 18, same 8 + 2 in r2), the Apothecary hand-backs (the Plague Doctor used as the
apothecary, 12 + 2 "choice between two results" in the round's mid run). Left in the inducement set (84): fast-core's and other areas' steps
(BloodLust 15, ThenIStartedBlastin 14 + 12, InitFeeding 9 + 4, Bribes' argue state 4, Foul,
EndBlocking, MissedPass, BlockRollMultiple, Tentacles, GettingEven, RightStuff 2) and of this
branch's TrapDoor 5 (the re-roll offers of single-die skills, the mascot, an undecided Pro, and
a Move into the door's wait) and SpecialEffect 2 (a wizard spell's hit on a Stunty with
"proneInjurystunToKo"). inducement_same: RightStuff 2, TrapDoor 2.

Ledger (`r3_led_merge.txt` over `r3w_full_ledger` and the six `r3f_*` runs; before =
`r2_led_merge.txt`): inducements 11 → 15 of 17 (mortuaryAssistant, plagueDoctor,
infamousStaff, starPlayer now native; the two zeros never reached: bugmansXXXXXX and prayers,
as before); prayers 5 → 16 of 16; steps 146 → 146 native of 178 (never reached 9, handed back
23: Prayer 10 → 540 native of 540, Prayers and RiotousRookies handed back 238 → 0, CoinChoice
266 → 28, Apothecary 5,241 → 3,995; no step newly at zero or out of zero); skills 132 → 135 of 176; options 48 of 103; stars 63 of 63;
kick-off results 11 of 11; prompts never native 12 of 84; reports never native 13 → 9 of 123.

Speed (lineman v lineman, seeds 1-20, reps 100, `--verify-fastpath` 0 mismatches, FASTPATH
87.5 %, `position` 4504 → 4512 bytes): at the start 196.3 / 194.2 ns apply mean, ratio
475.2 / 475.5; at the end 196.3 / 193.3 ns, ratio 464.3 / 467.2 (other agents' builds and a
fast-bench were running at the end).

New state: `TurnData::mortuary_left`, `plague_regen_left` (i8 each, 2 bytes per team);
`Pregame::flags` u8 → u16 with `pg::BLESSING_OF_NUFFLE` (bit 8), `pg::ADD_LINEMEN_MORE_HOME`
(9), `pg::ADD_LINEMEN_MORE_AWAY` (10); `PlayerData::star`; the table side `Raise::hires`
(`players::Hires`: the hire candidates, their keys, names, costs, Intensive Training counts,
`hireable`, the mercenary skill cost, the both-teams options, the per-slot Intensive Training
count, kind and name of every player, the rookie candidates) — not in `Position`. All in
codec.rs and its randomized test. New action code `act::PRAYER_CHOICE` 69 (68 BUY_INDUCEMENTS
gets the hire squares); no new option bit, injury kind or overlay kind. New entry refusal: an
inducement of the usage REGENERATION by another name than mortuaryAssistant / plagueDoctor.
New hidden-field exclusions: none (`Raise` is not compared, as before). Payload changes:
StepApothecary (status WAIT_FOR_IGOR_USE 6), StepPrayer (the second run, the player choice),
StepRiotousRookies (rewritten). Not ported: a Riotous Rookies value other than 1, a hire of a
position with a custom keyword the match lacks or into a full team, a hire that raises infected
players into a match where none did, the zap's effect, lightning, the Bretonnian Pastries.

## 12-25 inducement round 2: fast-core's ninth run merged; the purchase, TrapDoor, the prayers

Branch `fast-core-ind` with `fast-core` (ninth run: Baleful Hex, the bombardier's SPP, the
dodge option) merged in. The merge conflicts (injury.rs kinds, special_effect.rs, the two docs)
were resolved keeping both sides; no other collision (option bits: fast-core bit 2, ours 29-31;
injury kinds: BOMB_FOR_SPP 28 fast-core's, FOUL_FOR_SPP 29 and FIREBALL 30 ours; overlay: HEX
3 only; no Scalars field on fast-core's side). The merged code was run first (runs
`D:/ffb_fast/runs_ind/m2_*`, all 0 differences, full matrix 0 OUTs), then the round's ports
(runs `r2_*`, the final code, in ledger mode with `--cache D:/ffb_fast/cache_ind`). All runs
`--threads 6`. What changed after the merge:

- StepBuyInducements plays a purchase that hires nobody (`act::BUY_INDUCEMENTS` 68, the
  purchases as (type, count) squares of the path, `b` = home): the command's set joins the
  team's set as the rules read it, its cost is the team's used gold (new state
  `Pregame::costs`, per `state::ity` type the `inducementCosts` price in thousands, unheld for
  a type the game lacks), the prayers bought are kept apart; the second team's gold adds the
  first team's spend; the leave replaces a bought Josef Bugman and publishes the team values
  with the used gold. New payload words: the used gold of both teams and, in the parallel word,
  the prayers and Josef Bugman bought (hidden from the comparison: the engine keeps them
  outside its JSON). Hires (stars, mercenaries, staff) are still handed back.
- StepTrapDoor in full (rewritten `trap_door.rs`): the entering players (PLAYER_ENTERING_SQUARE,
  a 64-bit set and the last one, hidden from the comparison), the player on a door, the d6 and
  the team re-roll ("Trapdoor"; single-die skills, the mascot and an undecided Pro hand back),
  the fall (`injury::handle_trap_door`: the crowd's injury in the mode TRAP_DOOR, new kind
  `injury::kind::TRAP_DOOR_FALL` 40, the GFI code; "for SPP" with the pusher as the attacker
  under Fan Interaction), the ball scattered, the turnover of the active team, the thrown
  player's square. StepApothecary heals a knock-out of a trap door fall into the reserve. The
  bridge maps "trapdoorFall" / "trapdoorFallForSpp" results.
- StepPrayers pushes the PRAYER steps (home then away, each roll from the team's list of the
  rolls left by `Collections.shuffle` on the collections stream; the hard-coded roll 8 of the
  §U1.5 window as `pg::PRAYER_ROLL_8`). New `prayer.rs` (StepPrayer; payload: roll, team,
  first run): Treacherous Trapdoor, Friends with the Ref, Moles under the Pitch, Fan
  Interaction, Fouling Frenzy, Under Scrutiny (the opponent), Throw a Rock (one rock more),
  Perfect Passing and Dazzling Catching (their SPP teams are not held by `Position` nor read by
  any ported rule), a roll without a prayer. The seven player prayers (Stiletto, Iron Man,
  Knuckle Dusters, Bad Habits, Greasy Cleats, Blessed Statue / Blessing of Nuffle, Intensive
  Training) and the second run hand back.
- The inducement ledger maps the set's ids to the denominator's (`ledger::ledger_id`:
  biasedRef → biasedReferee, bloodweiserBabes → bloodweiserKegs, starPlayers → starPlayer), so
  each type counts once; the roster stars' separate "starPlayer" rows are gone.

All runs have 0 differences and 0 panics.

| Set | before (t2_*) | merged (m2_*) | final (r2_*) |
|---|---|---|---|
| full matrix | 100.00 %, 0 OUTs | 100.00 %, 0 OUTs | 100.00 %, 0 OUTs |
| bias | 99.99 %, 20 | 99.99 %, 20 | 99.99 %, 20 |
| skill | 99.99 %, 33 | 100.00 %, 17 | 100.00 %, 17 |
| options | 99.93 %, 550 | 99.96 %, 295 | 99.96 %, 293 |
| star | 99.98 %, 1,176 | 99.98 %, 1,001 | 99.98 %, 1,001 |
| inducement | 99.51 %, 718 | 99.51 %, 714 | 99.61 %, 562 |
| inducement_same | 99.21 %, 112 | 99.21 %, 112 | 99.62 %, 54 |

Gone from the inducement sets: TrapDoor 113 + 58 → 5 + 2 (TrapDoor.reRollSource 4 + 1 and
the "trapdoorFall" result 1 → 0), BuyInducements 200 + 200 → 160 + 160 and 20 + 20 → 20 + 20
(the games left hire a star, a mercenary or staff, and the second dialog's entry still lacks
the first team's spend). The prayer hand-backs moved: inducement 54 → 26 + 36 + 18, same 10 →
8 + 2 (Prayer at its start, PlayerChoice at Prayer, "Prayer.playerId is set" at the SelectSkill
prompt): the fast core now plays the purchase and StepPrayers, so it reaches more prayers
itself, and what is left are the player prayers (their dialogs and the random ones).

Ledger (`r2_led_merge.txt` over the seven ledger runs; before = `led_merge.txt` of the first
inducement round, the inducement sets of the merge round in `t3_led_merge.txt`): steps 138 →
146 native of 178 (never reached 9 → 9, handed back 31 → 23: the merged steps and PRAYER;
COIN_CHOICE, PRAYERS and RIOTOUS_ROOKIES became native in the inducement sets); skills 131 →
132 of 176; options 48 → 48 of 103; stars 63 of 63; inducements 0 (4 in t3) → 11 of 17 (zero:
mortuaryAssistant, plagueDoctor, infamousStaff, starPlayer handed back; bugmansXXXXXX and
prayers never reached, the prayers bought leave the set); prayers 0 → 5 of 16 (10, 11, 12, 13,
15: a prayer counts native only when the fast core plays its whole interval, and nearly every
batch holds a player prayer); kick-off results 11 of 11; prompts never native 14 → 12 of 84;
reports never native 20 → 13 of 123. The inducement rows have no EXTRA row for a type of the
denominator any more; the EXTRA rows left (extraTeamTraining, mercenaries,
wanderingApothecaries, wizard) are types bb2025_inducements.json does not list.

Speed (lineman v lineman, seeds 1-20, reps 100, `--verify-fastpath` 0 mismatches, FASTPATH
87.5 %): merged code at the start, with the m2 runs on the machine, 185.5 / 186.5 ns apply
mean, ratio 464.5 / 462.6; final code on an idle machine 131.5 / 144.7 ns, ratio 526.5 /
537.8.

New state: `Pregame::costs` (codec.rs and its randomized test), `pg::PRAYER_ROLL_8` (a
`Pregame::flags` bit; the randomized test fills the whole byte). New action code
`act::BUY_INDUCEMENTS` 68; new injury kind `kind::TRAP_DOOR_FALL` 40; no new option bit or
overlay kind. New entry refusal: a TrapDoor step on the stack whose entering players matter
("TrapDoor: the entering players are not in the stack JSON"). New hidden-field exclusions:
StepBuyInducements' used gold words and the parallel word above bit 0; StepTrapDoor's last
entering slot and entering set. Payload changes: StepBuyInducements (used gold, prayers and
Josef Bugman bought), StepTrapDoor (rewritten), StepPrayer (new). Not ported: the hires, the
player prayers, Igor (the Mortuary Assistant / Plague Doctor offer, WAIT_FOR_IGOR_USE 25),
the zap's effect, lightning, Riotous Rookies' linemen, Pastries.

## 12-25 merge round: fast-core merged into fast-core-ind; Throw a Rock, the prayer fouls

Branch `fast-core-ind` with `fast-core` (eighth re-run) merged in. The merged code was run
first (runs `D:/ffb_fast/runs_ind/merge_*`, the full matrix and the six sets, all 0
differences, full matrix 0 OUTs), then the round's ports (runs `t2_*`, the final code). All
runs `--threads 6 --cache D:/ffb_fast/cache_ind`, recorded live (the state changed the keys).
The merge needed no fix: the two sides touch different option bits, injury kinds, codec
fields, interest rows and payload words. What changed after it:

- StepThrowARock (new `throw_a_rock.rs`, payload: the home team) with the ThrowARock generator
  (STEADY_FOOTING_OWN_ACTIVATION and THROW_A_ROCK_SINGLE_INJURY on: THROW_A_ROCK,
  HANDLE_DROP_PLAYER_CONTEXT, PLACE_BALL); StepInitInducement routes the Throw a Rock answer.
  The other team's standing players on the pitch, one rock use, the Collections shuffle, a d6
  (hit 4+) and the d26 of the animation; a hit publishes DROP_PLAYER_CONTEXT of the
  `InjuryTypeThrowARockStalling` result in the mode DEFENDER (`injury::handle_rock`), eligible
  for Safe Pair of Hands. THROW_A_ROCK in the mode DEFENDER packs as code 2 of the both-bits
  injury codes and is never in a steady-footing context.
- The foul of a Fouling Frenzy team (`Scalars::fouling_frenzy`): `InjuryTypeFoulForSpp` (and
  FOUL_FOR_SPP_WITH_CHAINSAW), new injury kind `kind::FOUL_FOR_SPP` 29 (both-bits code 1);
  the bridge maps `foulForSpp`.
- Under Scrutiny (`Scalars::under_scrutiny`): StepReferee spots a broken armour of a fouler of
  that team.
- `sneakyGitBanToKo` (`opt::SNEAKY_GIT_BAN_TO_KO` bit 29): the referee looks at a Sneaky Git's
  armour dice; StepEjectPlayer knocks him out instead of the ban.
- CHAINSAW_TURNOVER allAvBreaks: a foul that breaks armour publishes END_TURN.
- `Scalars::foul_unheld` is now only the FOUL_BREAKS_ARMOUR_WITHOUT_ROLL card: the four entry
  refusals above are gone.
- The coverage ledger counts each inducement bought or used as an `inducement` row (the change
  of the teams' inducement sets in each interval, a star hired as `starPlayer`).
- New state: `Scalars::fouling_frenzy`, `under_scrutiny` ([bool; 2]), in codec.rs and its
  randomized test.
- `kind::FIREBALL` renumbered 28 → 30 (fast-core took 28 for BOMB_FOR_SPP); its packed code,
  the GFI code in the mode SPECIAL_EFFECT, is unchanged.

All runs have 0 differences and 0 panics.

| Set | before (fin_*) | merged (merge_*) | final (t2_*) |
|---|---|---|---|
| full matrix | 100.00 %, 0 OUTs | 100.00 %, 0 OUTs | 100.00 %, 0 OUTs |
| bias | 99.80 %, 684 | 99.99 %, 20 | 99.99 %, 20 |
| skill | 99.99 %, 33 | 99.99 %, 33 | 99.99 %, 33 |
| options | 99.90 %, 732 | 99.90 %, 732 | 99.93 %, 550 |
| star | 99.95 %, 2,312 | 99.98 %, 1,176 | 99.98 %, 1,176 |
| inducement | 98.97 %, 1,520 | 99.27 %, 1,062 | 99.51 %, 718 |
| inducement_same | 97.48 %, 357 | 97.69 %, 327 | 99.21 %, 112 |

The inducement ledger (`t3_led_inducement`, `t3_led_inducement_same`, merged in
`t3_led_merge.txt`, the two inducement sets only): 4 of the 17 types native (bribes,
teamMascot, throwARock, weatherMage; before 0), 8 reached and handed back, 5 never reached.
Every purchase is still handed back (BuyInducements). The set's type ids differ from the
denominator's ids of bb2025_inducements.json for some types (biasedRef / biasedReferee,
starPlayers / starPlayer, bloodweiserBabes / bloodweiserKegs): those count as EXTRA rows.
Speed (lineman v lineman, seeds 1-20, reps 100, `--verify-fastpath` 0 mismatches): merged
code 163.9 / 178.4 ns apply mean, ratio 493.2 / 491.8 (machine under load); final code
115.9 / 119.1 ns, ratio 495.6 / 492.8.

Left in the inducement sets: the purchase (BuyInducements 400 + 40: the gold spent and the
purchase are not held), TrapDoor (113 + 58 + 5: the entering players, the roll and the fall),
the prayers (64), Igor (25), StepSpecialEffect's zap; options: MoveDodge, the bombardier's
SPP and other steps of the fast-core agent's set.

## 12-25 inducement round: the inducement window, Wizard, Weather Mage, Biased Referee, foul bonus

Branch `fast-core-ind`. Every set re-run on the final code with `--threads 6 --cache
D:/ffb_fast/cache_ind` (runs `D:/ffb_fast/runs_ind/fin_*`; the state and bridge changes moved
the keys, so each set recorded live once), the full matrix and the ledger runs live
(`fin_full_ledger`, `led_*`), the merge `led_merge.txt`. What changed:

- StepInitInducement waits when the window offers something and takes the answer
  (`act::USE_INDUCEMENT` 64, `a` = `init_inducement::ty`): no answer or another type leaves the
  phase; Wizard pushes [Wizard, CatchScatterThrowIn], Weather Mage pushes WeatherMage; Throw a
  Rock is still unported. runner.rs maps UseInducement (no card, no players).
- StepWizard (new `wizard.rs`; payload: spell + 1, target square, end-inducement flag, saved
  turn mode + 1, home team): the fireball's 3x3 and the zap's player, one wizard use, the saved
  turn mode restored, the SpecialEffect sequences pushed (`seqs::special_effect_of`); lightning
  (WIZARD_NO_LIGHTNING) and a team without a wizard change nothing. Commands
  `act::WIZARD_SPELL` 67 (`a` = spell key, `b` = packed square), `act::ACKNOWLEDGE` 65.
- StepSpecialEffect plays the fireball (roll 4+, no END_TURN, eligible for Safe Pair of Hands)
  with `injury::handle_fireball` (`InjuryTypeFireball`: the +1 on an armour the dice did not
  break, else on the injury roll); new injury kind `kind::FIREBALL` (packs as the GFI code in
  the mode SPECIAL_EFFECT). The zap's effect is still unported.
- StepWeatherMage (new `weather_mage.rs`, no payload): the mage spent, 2d6, the distinct
  weathers of sum ±0/1/2; one option sets it at once. Command `act::SELECT_WEATHER` 66
  (`a` = weather).
- The Biased Referee in StepReferee (`sneaky_git_behaviour::referee`): an unspotted foul rolls
  a d6 per referee of the team that does not play, spotted on 5+.
- The options `foulBonus` / `foulBonusOutsideTacklezone` (`opt::FOUL_BONUS` bit 30,
  `opt::FOUL_BONUS_OUTSIDE_TACKLEZONE` bit 31): the Foul +1 of `foul_armour_roll` in
  `injury::handle_foul`. Both and SPOT_FOUL left `Scalars::foul_unheld`.
- New state: `TurnData::wizards` (-1 none, else uses left), `rocks`, `biased_refs`, in
  codec.rs and its randomized test.

All runs have 0 differences and 0 panics.

| set | games | native % before → after | OUTs before → after | top hand-backs after |
|---|---|---|---|---|
| bias | 492 | 99.80 → 99.80 | 684 → 684 | Solid Defence playersAtCoordinates 348; PlayerChoice 158; BlitzTurn 88 |
| skill | 862 | 99.99 → 99.99 | 33 → 33 | SpecialEffect 12; PlaceBall 9; InitSelecting 4 |
| options | 1,000 | 99.87 → 99.90 | 980 → 732 | Foul 162 (was 279); MoveDodge 122; SpecialEffect 97 |
| star | 6,560 | 99.95 → 99.95 | 2,312 → 2,312 | EndBlocking 236; InitScatterPlayer coordinateFrom 213; AutoGazeZoat 106 |
| inducement | 200 | 97.14 → 98.97 | 4,248 → 1,520 | Solid Defence playersAtCoordinates 217; BuyInducements 200 + 200; Foul 156; Bribes argue state 116 |
| inducement_same | 20 | 95.49 → 97.48 | 640 → 357 | foulForSpp 181; TrapDoor 58; Foul 23 |
| full matrix (ledger run, live) | 13,612 | 100.00 → 100.00 | 0 → 0 | none |

Gone from inducement: UseInducement 805, WeatherMage 397, Wizard 378, Apothecary "fireball"
144, the InitInducement prompts (start Unported) but 30 left on UseInducement (Throw a Rock),
Foul 553 → 156 (Biased Referee). The remaining Foul hand-backs are Fouling Frenzy / Under
Scrutiny (prayers) and, in options, SNEAKY_GIT_BAN_TO_KO / CHAINSAW_TURNOVER "allAvBreaks".
The ledger zeros after the merge (`led_merge.txt`): step 178 / 138 native / 9 never / 31
handed back (was 136 / 33); skill 176 / 131 / 30 / 15; option 103 / 48 / 55 / 0; star 63 /
63; inducement 17 / 0 / 16 / 1; prayer 16 / 0 / 0 / 16; kick-off result 11 / 11; prompts never
native 14 of 84 (was 18); reports never native 20 of 123 (was 24). The full-matrix ledger run:
13,612 games, 100.00 % native, 0 hand-backs, 0 differences. Speed (lineman v lineman, seeds
1-20, 100 reps, two runs each): before the round fast apply 166.8 / 159.6 ns per decision
(copy + apply 227.5 / 214.8), ratio 463.1 / 485.2; after it 129.7 / 129.9 (copy + apply 181.3
/ 181.4), ratio 526.3 / 512.2 (engine mean 68,265 / 66,558 ns). The common path did not change
in this round (the before runs were on a busier machine); fast-path verify 0 mismatches (87.5 %
on a fast path).

New entry refusals (convert.rs `spell_uses`): "an inducement {type} of the usage {usage}"
(SPELL, THROW_ROCK or CHANGE_WEATHER under another name), "{n} weather mage uses left" (more
than one). At run time unported: Throw a Rock chosen in the window; a Wizard step without a
saved turn mode; a weather or spell key out of range. No hidden-field exclusion added. Not
ported: Throw a Rock's step, the zap's effect, Fouling Frenzy (foulForSpp) and Under Scrutiny,
the prayers, Riotous Rookies, mascot, Plague Doctor, Mortuary Assistant, Pastries,
BuyInducements.

## 12-25 ninth re-run: Baleful Hex, the bombardier's SPP, the dodge option

Every set re-run on the final code live in ledger mode (`--ledger --cache D:/ffb_fast/cache`,
8 threads, runs `cov12_*_final`, the full matrix `cov12_full_ledger`), the merge
`cov12_merge.txt`. What changed:

- StepBalefulHex (new `baleful_hex.rs`; payload: end-turn / end-action flags, failure label,
  chosen player + 1, roll, the re-roll state with the step's own action list ["Baleful Hex"]),
  its generator (seqs.rs `baleful_hex`), the BALEFUL_HEX declaration in StepInitSelecting (the
  Wisdom / Raiding Party / Zoat arm) and its dispatch in StepEndSelecting; runner.rs maps the
  ActivatePlayer BalefulHex declaration. The hex's enhancement (`hasToMissTurn`) is the new
  overlay kind `ov::HEX` (`Position::has_to_miss_turn` reads it beside the table property);
  StepEndTurn's refresh removes it when the player is set active (the table property itself
  still hands back), fastpath.rs `turn_end_players` holds a turn end with a hexed player for
  the machine. The bridge loads a "Baleful Hex" enhancement into the overlay.
- StepSpecialEffect: the bomb that gives its bombardier SPP (`InjuryTypeBombWithModifierForSpp`,
  was a hand-back): the new injury kind `injury::kind::BOMB_FOR_SPP` (28; it packs as the plain
  bomb's code with the bombardier as the attacker), `injury::handle_bomb` takes the bombardier
  and adds his Mighty Blow to the injury roll when he is not distracted; the bridge loads
  "bombForSpp" results with an attacker.
- StepMoveDodge: `standFirmNoDropOnFailedDodge` (a failure in `handle_status` publishes
  END_PLAYER_ACTION and goes on; a declined re-roll still falls; was a hand-back), and a move
  command at the re-roll dialog changes nothing (`handle_command_1121`'s last arm; was a
  hand-back).

All runs have 0 differences and 0 panics. Full matrix (`cov12_full_matrix`, cached, and
`cov12_full_ledger`): 13,612 games, 0 OUTs, 0 differences.

| set | games | native % before → after | OUTs before → after | top hand-backs after |
|---|---|---|---|---|
| bias | 492 | 99.99 → 99.99 | 20 → 20 | BloodLust 12; Foul at InitMoving 4; InitFeeding.endPlayerAction 2 |
| skill | 862 | 99.99 → 100.00 | 33 → 17 | PlaceBall 9; InitSelecting 4 |
| options | 1,000 | 99.87 → 99.90 | 980 → 725 | Foul 279; EndTurn 59; InitInducement 51 |
| star | 6,560 | 99.98 → 99.98 | 1,176 → 1,001 | Foul 71; ThenIStartedBlastin 65; UseSingleBlockDieReRoll 55 |
| inducement | 200 | 97.43 → 97.43 | 3,820 → 3,816 | UseInducement 805; Foul 553; WeatherMage 397 |
| inducement_same | 20 | 95.69 → 95.69 | 611 → 611 | foulForSpp 181; UseInducement 80; Foul 67 |
| full | 13,612 | 100.00 → 100.00 | 0 → 0 | none |

Gone: BalefulHex 62 and its declaration 61 (star; EndTurn 56 → 4), SpecialEffect
(skill 12, options 97) and "bombForSpp" results (skill 3, options 28), MoveDodge 122 (options;
the star set's 31 are other branches and stay).

Ledger (`cov12_merge.txt`, before = cov11): steps 141 → 142 native of 178 (never reached 9 → 9,
handed back 28 → 27: BalefulHex is native); skills 132 → 132 of 176 (never reached 30, handed back
14); options 48 → 48 of 103; stars 63 of 63; inducements 0 of 17; prayers 0 of 16; kick-off
results 11 of 11; prompts never native 16 → 16 of 84; reports never native 22 → 21 of 123.

Speed (`--speed --verify-fastpath`, lineman v lineman, seeds 1-20, reps 100): an A/B against
the build of 48deada5b at the start of this run, interleaved old / new three times: apply_mean
old 115.6 / 114.3 / 112.3 ns, new 116.3 / 116.9 / 114.7 ns (+1.7 %, inside the noise; the
earlier 153-158 ns readings were machine load). On the final code, with another agent's run on
the machine: new 151.4 / 151.0 ns against the old build's 158.0 ns in the same minutes. FASTPATH
87.5 %, 0 mismatches in every run.

The no-progress guard (123 random full-matrix games; here also Kaboom and Saboteur): the random
agent answers every SkillUse prompt with the placeholder `UseSkill { skill_id: Block, use: true
}` (random_agent.rs, AGENT_CONTRACT §7); the engine dispatches a skill command by its skill id
(`skill_behaviour::dispatch::handle_skill_command`), and Block has no modifier for the steps
that ask for Juggernaut, Safe Pass, Kaboom or Saboteur, so the command is unhandled and the same
prompt comes back. The engine's own state stops moving (the guard compares the engine
side), the fast core is not involved; SafePairOfHands was the same case once and got its own
answer in the random agent. A fix belongs in the agent (answer with the prompt's skill), not in
either engine.

New entry refusal: a "Baleful Hex" enhancement that is not `hasToMissTurn` alone (convert.rs
`split_overlay`). New run-time refusals: StepEndTurn's refresh of a player who has the table
property `hasToMissTurn` (not the overlay); StepBalefulHex's offer or source `reroll` does not
decide, move squares not held, a full overlay, no failure label. No new hidden-field exclusion,
no new action code, no new Scalars field; the overlay has one more kind (in the codec's
randomized test).

## 12-25 eighth re-run: Solid Defence, Charge, the blitz turn, the keg, All You Can Eat

Every set re-run on the final code live in ledger mode (`--ledger --cache D:/ffb_fast/cache`,
8 threads, runs `cov11_*_final`), the merge `cov11_merge.txt`. What changed:

- StepApplyKickoffResult: the Solid Defence and Charge choices. The new action
  `act::KICKOFF_CHOICE` (52) carries the PlayerChoice of mode SOLID_DEFENCE (`b` = 0) or
  CHARGE (`b` = 1) with the chosen players in the path; SELECT_PLAYER / SELECT_NONE still
  choose one or none. Payload word 5 is now SELECTED (bit i = the i-th eligible player in slot
  order; the bridge loads `playerIdsSelected` into it, so it is no longer an unset key). Solid
  Defence: the chosen players go to the reserves box and are set up again (PLACE_PLAYER), the
  others lose their activation, END_TURN / CONFIRM_SETUP check the setup (an illegal one keeps
  the mode). Charge: the team's unchosen players on the pitch lose their activation and the step
  goes to GOTO_LABEL_ON_BLITZ. The bridge's entry check of `playersAtCoordinates` skips the
  chosen players in the Solid Defence mode.
- StepBlitzTurn (kickoff.rs `blitz_turn`): the first entry pins the active players in an
  opponent's tackle zone or with `movesRandomly`, sets the BLITZ turn mode, starts the turn and
  pushes itself under a Select sequence; the second restores KICKOFF.
- The keg: StepThrowKeg and StepEndThrowKeg (new `throw_keg_steps.rs`; ThrowKeg payload: target
  + 1, the re-roll state with the step's own action list ["Throw Keg"], the roll; EndThrowKeg:
  end turn), the ThrowKeg generator (seqs.rs `throw_keg`), the KEG_HIT injury through
  `injury::handle_fall`, the THROW_KEG declaration in StepInitSelecting (without a target: the
  pass state reset and the deselect; with one: the general tail, dispatch THROW_KEG with
  TARGET_PLAYER_ID) and its dispatch in StepEndSelecting. Payload word change: EndSelecting's
  END_TURN word holds `endTurn` in bit 0 and `targetPlayerId` + 1 in bits 1-7 (`targetPlayerId`
  is no longer an unset key). runner.rs maps the ActivatePlayer ThrowKeg declaration with and
  without a target.
- All You Can Eat: the declaration with a target (the general tail; the delegate THROW_BOMB is
  dispatched with the target square), StepEndBomb's sent-off roll after the second bomb (was a
  hand-back: the two-bomb flag cleared, StepAllYouCanEat pushed over the step itself) and
  StepAllYouCanEat (bomb_steps.rs `all_you_can_eat`: the 4+ roll, the team re-roll offer,
  BRIBES and EJECT_PLAYER to END_BOMB on a failure).

All runs have 0 differences and 0 panics.

| set | games | native % before → after | OUTs before → after | top hand-backs after |
|---|---|---|---|---|
| bias | 492 | 99.80 → 99.99 | 684 → 20 | BloodLust 12; Foul at InitMoving 4; InitFeeding.endPlayerAction 2 |
| skill | 862 | 99.99 → 99.99 | 33 → 33 | SpecialEffect 12; PlaceBall 9; InitSelecting 4 |
| options | 1,000 | 99.87 → 99.87 | 980 → 980 | Foul 279; MoveDodge 122; SpecialEffect 97 |
| star | 6,560 | 99.97 → 99.98 | 1,475 → 1,176 | Foul 71; ThenIStartedBlastin 65; BalefulHex 62 |
| inducement | 200 | 97.17 → 97.43 | 4,206 → 3,820 | UseInducement 805; Foul 553; WeatherMage 397 |
| inducement_same | 20 | 95.49 → 95.69 | 640 → 611 | foulForSpp 181; UseInducement 80; Foul 67 |
| full | 13,612 | 100.00 → 100.00 | 0 → 0 | none (123 random games stopped by the no-progress guard: Juggernaut 115, SafePass 8) |

Ledger (`cov11_merge.txt`, before = cov10): steps 137 → 141 native of 178 (never reached 9 → 9,
handed back 32 → 28); skills 132 → 132 of 176; options 48 → 48 of 103; stars 63 of 63;
inducements 0 of 17; prayers 0 of 16; kick-off results 11 of 11; prompts never native 16 → 16 of
84; reports never native 24 → 22 of 123.

Speed (`--speed --verify-fastpath`, lineman v lineman, seeds 1-20, reps 100): before apply_mean
139.3 / 132.1 ns, ratio 503.3 / 502.2; after 158.4 / 158.4 / 152.9 ns, ratio 475.9 / 451.4 /
459.9; FASTPATH 87.5 %, 0 mismatches in every run. Another agent's fast-bench was running during
every measurement after the change. The only common-path code changes are one compare in
`activate` and `acting::delegate` in `declare_targetless`. The rise also shows on InitSelecting <-
Move and InitMoving <- EndPlayerAction, which run neither, so it is probably layout or load. Not
proven: there was no A/B against the old build.

New entry refusals: "ApplyKickoffResult: more players chosen for the Solid Defence than allowed";
`ApplyKickoffResult.playerIdsSelected` with a player who is not eligible (or the 17th eligible
player or later). New hidden-field exclusion: StepAllYouCanEat writes no JSON, so its re-roll
word is left out of the comparison and a waiting one is loaded with the state of its only wait
(`all_you_can_eat::waiting`). New run-time refusals: a placement of an eligible player who was
not chosen for the Solid Defence (before the choice or in the mode), more players chosen than
allowed, a KICKOFF_CHOICE of the other mode or result or before the step ran; a keg thrower
with several `canThrowKeg` skills or a temporary grant, a keg offer or source `reroll` does not
decide, a keg hit `handle_fall` does not hold, a keg with a target selection left; All You Can
Eat's player who is not the acting player, its undecided offer or source. No new state fields.

## 12-25 seventh re-run: the Zoat's gaze, Bullseye, Putrid Regurgitation, the added block die

Every set re-run on the final code live in ledger mode (`--ledger --cache D:/ffb_fast/cache`,
runs `cov10_*_final`; bias, skill and star at 12 threads, the rest at 8), the merge
`cov10_merge.txt`. The loader change (new `FieldKind::Square9`) moved the cache keys. What
changed:

- StepAutoGazeZoat (new `auto_gaze_zoat.rs`; payload: end-turn / end-action / trickster-handled
  flags, failure label, chosen player + 1, the old player state with `PH_OLD`), its generator
  (seqs.rs `auto_gaze_zoat`), the AUTO_GAZE_ZOAT declaration in StepInitSelecting (the Wisdom /
  Raiding Party arm) and its dispatch in StepEndSelecting (Select sequence, then the gaze
  sequence with the acting player's state); runner.rs maps the ActivatePlayer AutoGazeZoat
  declaration. A Trickster target pushes TRICKSTER (STAR_PLAYER_RULE, a target) over the step,
  which `trickster.rs` still hands back (a step built with TARGET_PLAYER_ID).
- StepInitScatterPlayer: Bullseye on a throw scatter (the reduction question on an accurate
  throw, a re-roll question per roll while Bullseye is unused, the answers by USE_SKILL).
  Payload word change: THROWN holds the thrown slot + 1 in bits 0-6 and `coordinateFrom` in bits
  7-15; SCATTER_COUNT holds the count in bits 0-1, `reRolling` bit 2, `coordinateTo` bits 3-11,
  the Swoop result bits 12-13. Squares are nine-bit words (`steps::sq9_word` / `word_sq9`, the
  pitch and one step off it), loaded by the new `FieldKind::Square9`; `coordinateFrom`,
  `coordinateTo` and `reRolling` are no longer unset fields.
- StepEndBlocking: Putrid Regurgitation (the question after a regular block of a BLOCK-kind
  action with a blockable opponent next to the attacker; used: PUTRID_REGURGITATION_BLOCK, the
  selection cleared, a Block sequence publishing its defender; a blitzer with it unused moves on
  as PUTRID_REGURGITATION_MOVE); MAXIMUM_CARNAGE and the three Putrid actions pass the gate.
- StepBlockRoll: the target selection's `canAddBlockDie` skill adds a die to a block of one or
  two dice and is marked used then (was a hand-back).

All runs have 0 differences and 0 panics.

| set | games | native % before → after | OUTs before → after | top hand-backs after |
|---|---|---|---|---|
| bias | 492 | 99.80 → 99.80 | 684 → 684 | Solid Defence playersAtCoordinates 348; Charge / Solid Defence PlayerChoice 158; BlitzTurn 88 |
| skill | 862 | 99.99 → 99.99 | 33 → 33 | SpecialEffect 12; PlaceBall 9; InitSelecting 4 |
| options | 1,000 | 99.87 → 99.87 | 980 → 980 | Foul 279; MoveDodge 122; SpecialEffect 97 |
| star | 6,560 | 99.95 → 99.97 | 2,312 → 1,475 | ThrowKeg declaration 90 (+64 with a defender); AllYouCanEat 80; Foul 71; ThenIStartedBlastin 65; BalefulHex 62 |
| inducement | 200 | 97.14 → 97.17 | 4,248 → 4,206 | UseInducement 805; Foul 553; WeatherMage 397 |
| inducement_same | 20 | 95.49 → 95.49 | 640 → 640 | foulForSpp 181; UseInducement 80; Foul 67 |
| full matrix | 13,612 | 100.00 → 100.00 | 0 → 0 | none |

Gone from star: AutoGazeZoat 106 (+106 action kind), InitScatterPlayer coordinateFrom 213,
InitScatterPlayer 105 → 10, EndBlocking 236 → 19, BlockRoll 100 → 0. The ledger zeros after the
merge: step 178 / 137 native / 9 never / 32 handed back (was 136 / 33); skill 176 / 132 / 30 /
14 (was 131 / 15); option 103 / 48 / 55 / 0; star 63 / 63; inducement 17 / 0 / 16 / 1; prayer
16 / 0 / 0 / 16; kick-off result 11 / 11; prompts never native 16 of 84 (was 18); reports never
native 24 of 123. Speed (lineman v lineman, seeds 1-20, 100 reps, two runs at the end): fast
apply 114.1 / 120.8 ns per decision (copy + apply 165.4 / 173.0), ratio 535.1 / 532.1 to the
engine alone (engine mean 61,041 / 64,277 ns); at the start 127.9 / 163.6 ns (engine 64,713 /
79,160: a loaded machine); fast-path verify 0 mismatches (87.5 % on a fast path).

New run-time refusals: AutoGazeZoat with the property on several skills or a temporary grant, a
failure label of none; Bullseye with the property on several skills, a throw scatter starting
off the pitch, a Bullseye answer for another skill / a used Bullseye / nothing open; Putrid
Regurgitation's property on another skill or as a temporary grant; two used `canAddBlockDie`
skills in the target selection. New entry refusal: a `coordinateFrom` / `coordinateTo` further
than one step off the pitch. No hidden-field exclusion added. Not ported: Shot to Nothing /
Incorporeal declarations (IncorporealMove 28), Baleful Hex at EndTurn, the bias set's Solid
Defence / Charge and BlitzTurn, the block re-roll skills (Lord of Chaos, Savage Blow,
Unstoppable Momentum, Woodland Fury, single / multi die re-roll commands).

## 12-25 sixth re-run: Wisdom of the White Dwarf, Raiding Party, the blitz target's skill grant

Every set re-run with `--threads 12 --cache D:/ffb_fast/cache` (runs `cov9_*`; the state and
bridge changes moved the keys, so each set recorded live once), the ledger runs
`cov9_*_ledger` live, the merge `cov9_merge.txt`. What changed:

- Skills granted by others (the convert.rs refusal "acting player has skills granted by
  others"): BB2025's one form, `{Wisdom of the White Dwarf: [acting, target]}`, is held as
  `Acting::wisdom_target` (new state field, codec.rs and its randomized test). The granted skill
  is a prebuilt table per (player, gain-able skill) (`players::Grants::wisdom`,
  `Players::grant_wisdom` / `unwisdom` / `wisdom` / `wisdom_base_player`); codec.rs writes it
  with the table (tag 3), cache.rs loads it, the diff compares it.
  `acting::cleanup_granted_skills_on_deselect` (util_server_steps.rs) runs in
  `change_acting_player`: a player who did not act loses his own Wisdom enhancement and gives
  back his ledger. StepEndFeeding and StepEndTurn remove the grant where they handed back. The
  fast paths `plain_end` / `action_tail` reach the clean-up through
  `change_player_action_to_none`; `same_position` compares the grant tables.
- StepWisdomOfTheWhiteDwarf (new `wisdom_of_the_white_dwarf.rs`; payload: player + 1, skill +
  1) and StepRaidingParty (new `raiding_party.rs`; payload: end-turn / end-action flags, failure
  and success labels, player + 1, square + 1, saved turn mode + 1; the PICK_UP sequence after the
  move), the Raiding Party generator (seqs.rs `raiding_party`), NextStepAndRepeat, the two
  declarations in StepInitSelecting and their dispatch in StepEndSelecting. New commands
  `act::SELECT_SKILL` (50), `act::RAIDING_PARTY_TARGET` (51); runner.rs maps SelectSkill and
  RaidingPartyTarget and the two ActivatePlayer declarations.
- StepSelectBlitzTarget: CLIENT_USE_SKILL of a skill that is no special keeps the used skill
  (JSON `skill`, no longer an unset field; payload word change: `confirmed` is bit 0 of word 4,
  the skill + 1 bits 1-8); the selection adds it to the target selection and grants Frenzied
  Rush's Frenzy / Slashing Nails' Claws through the tracked-enhancement table.

All runs have 0 differences and 0 panics.

| set | games | native % before → after | OUTs before → after | top hand-backs after |
|---|---|---|---|---|
| bias | 492 | 99.80 → 99.80 | 684 → 684 | Solid Defence playersAtCoordinates 348; Charge / Solid Defence PlayerChoice 158; BlitzTurn 88 |
| skill | 862 | 99.99 → 99.99 | 33 → 33 | SpecialEffect 12; PlaceBall 9; InitSelecting 4 |
| options | 1,000 | 99.87 → 99.87 | 980 → 980 | Foul 279; MoveDodge 122; SpecialEffect 97 |
| star | 6,560 | 99.93 → 99.95 | 3,417 → 2,312 | EndBlocking 236; InitScatterPlayer coordinateFrom 213; AutoGazeZoat 106; InitScatterPlayer 105; BlockRoll 100; ThrowKeg 90; EndTurn 56 (was 160) |
| inducement | 200 | 97.14 → 97.14 | 4,252 → 4,248 | UseInducement 805; Foul 553; WeatherMage 397 |
| inducement_same | 20 | 95.49 → 95.49 | 640 → 640 | foulForSpp 181; UseInducement 80; Foul 67 |
| full matrix | 13,612 | 100.00 → 100.00 | 0 → 0 | none |

Gone from star: skills granted by others 250, WisdomOfTheWhiteDwarf 216, RaidingParty 172,
SelectBlitzTarget.skill 66. The ledger zeros after the merge: step 178 / 136 native / 9 never /
33 handed back (was 133 / 36); skill 176 / 131 / 30 / 15; option 103 / 48 / 55 / 0; star 63 /
63; inducement 17 / 0 / 16 / 1; prayer 16 / 0 / 0 / 16; kick-off result 11 / 11; prompts never
native 18 of 84 (was 20); reports never native 24 of 123 (was 25). The full-matrix ledger run:
13,612 games, 100.00 % native, 0 hand-backs, 0 differences. Speed (lineman v lineman, seeds
1-20, 100 reps, two runs): fast apply 140.1 / 156.8 ns per decision (copy + apply 197.1 /
213.8), ratio 502.6 / 490.1 to the engine alone (engine mean 70,438 / 76,822 ns, up as much as
the fast core against the last page's 65,251: a busier machine); fast-path verify 0 mismatches
(87.5 % on a fast path).

New entry refusals: "acting player has skills granted by others (...)" for any ledger other than
`{Wisdom: [acting, target]}`; "Wisdom of the White Dwarf grants of two players"; "a Wisdom of the
White Dwarf grant the fast core does not hold (...)"; "a Wisdom of the White Dwarf grant out of
range"; "a tracked skill enhancement and a Wisdom of the White Dwarf grant". At run time unported: another CAN_GRANT_SKILLS_TO_TEAM_MATES skill, a second
Wisdom grant, a grant the table does not hold; Raiding Party with a success label, more than 24
squares; a special's skill and an enhancement other than Frenzied Rush / Slashing Nails at
SelectBlitzTarget. No hidden-field exclusion added. Not ported: InitSelecting's Shot to Nothing /
Incorporeal declarations (IncorporealMove 28 OUTs), Bullseye's InitScatterPlayer coordinateFrom,
EndBlocking's modification, Baleful Hex at EndTurn, the bias set's Solid Defence / Charge and
BlitzTurn.

## 12-25 fifth re-run: tracked skill enhancements, the star players' secret weapons, the blitz block question

Every set re-run with `--threads 12 --cache D:/ffb_fast/cache` (runs `cov8_*`; the bridge
changes moved the keys, so each set recorded live once; star `cov8_star2`), the ledger runs
`cov8_*_ledger` live, the merge `cov8_merge.txt`. What changed:

- Tracked skill enhancements (the convert.rs refusal "a tracked skill enhancement"): the player
  table names the enhancement (`players::Grant`: slot and skill) and leads to the table without
  it (`TableX::build_granted`, `Players::ungrant`); the bridge builds both from the engine's
  player (`player_split`: one enhancement of Frenzied Rush, Slashing Nails, Shot to Nothing or
  Incorporeal, the base by `remove_enhancements(skill name)`), codec.rs writes it with the table
  (randomized test), the diff compares it. `end_feeding::remove_tracked_effects` is
  `mark_skills_tracked_outside_of_activation_and_remove_effects`: StepEndFeeding (always) and
  StepRemoveTargetSelectionState (not retaining) switch to the base table and mark the skill
  used when the player has acted. The fast paths `plain_end` / `action_tail` leave a granted
  table to the machine. The grants themselves (SelectBlitzTarget's skill use, InitSelecting's
  Shot to Nothing and Incorporeal) are still handed back.
- StepEndTurn: `playerIdsArgued` / `playerIdsFailedBribe` were a bit a team slot in one word,
  which did not reach the star players (team slot 16 and up). Payload word change: up to three
  players a word, team slot + 1 in five bits each (`end_turn::set_word` / `set_bits`); the
  bridge's `FieldKind::TeamSet` loader packs the same way and refuses a fourth player.
- StepInitSelecting `blitz_block_skill_pending` (in no JSON): inferred exactly
  (`blitz_block_skill`: a selected target and a CAN_ADD_BLOCK_DIE skill unused by the player and
  the acting player); a declined skill runs the plain block, a selection runs the step again; the
  use of the skill (the extra die) stays handed back.

All runs have 0 differences and 0 panics. (A first star run, `cov8_star`, had 67 differences in
games whose action ended through the fast paths with a granted table: the fast paths did not
remove the enhancement. Fixed by leaving those to the machine; `cov8_star2` and the ledger run
are on the fixed code.)

| set | games | native % before → after | OUTs before → after | top hand-backs after |
|---|---|---|---|---|
| bias | 492 | 99.80 → 99.80 | 684 → 684 | Solid Defence playersAtCoordinates 348; Charge / Solid Defence PlayerChoice 158; BlitzTurn 88 |
| skill | 862 | 99.99 → 99.99 | 46 → 33 | SpecialEffect 12; PlaceBall 9; InitSelecting 4 |
| options | 1,000 | 99.87 → 99.87 | 980 → 980 | Foul 279; MoveDodge 122; SpecialEffect 97 |
| star | 6,560 | 99.91 → 99.93 | 4,407 → 3,417 | skills granted by others 250; EndBlocking 236; WisdomOfTheWhiteDwarf 216; InitScatterPlayer coordinateFrom 213; RaidingParty 172; EndTurn 160 (was 389); InitSelecting 37 (was 329); SelectBlitzTarget.skill 66 (the grant) |
| inducement | 200 | 97.13 → 97.14 | 4,269 → 4,252 | UseInducement 805; Foul 553; WeatherMage 397 |
| inducement_same | 20 | 95.49 → 95.49 | 640 → 640 | foulForSpp 181; UseInducement 80; Foul 67 |
| full matrix | 13,612 | 100.00 → 100.00 | 0 → 0 | none |

The ledger zeros after the merge: step 178 / 133 native / 9 never / 36 handed back; skill 176 /
131 / 30 / 15; option 103 / 48 / 55 / 0; star 63 / 63; inducement 17 / 0 / 16 / 1; prayer 16 /
0 / 0 / 16; kick-off result 11 / 11; prompts never native 20 of 84 (was 21); reports never
native 25 of 123. The full-matrix ledger run: 13,612 games, 100.00 % native, 0 hand-backs, 0
differences. Speed (lineman v lineman, seeds 1-20, 100 reps): fast apply 127.9 ns per decision
(min 123.4; copy + apply 184.8), ratio 510.2 to the engine alone (engine mean 65,251 ns);
fast-path verify 0 mismatches (87.5 % of the decisions on a fast path).

What is left in star of this work: the grants (SelectBlitzTarget's skill, `SelectBlitzTarget.skill
is set` 66; InitSelecting's Shot to Nothing / Incorporeal declarations); the use of a
CAN_ADD_BLOCK_DIE skill at the blitz block (InitSelecting on UseSkill true); EndTurn 160 (the
argue phases and the end of a drive with a secret weapon still met); "acting player has skills
granted by others" 250 (Wisdom / Raiding Party grants, not a tracked enhancement). New entry
refusals: "a tracked skill enhancement ([...])" for more than one or a skill outside the four,
"tracked skill enhancements of two players", "a tracked skill enhancement out of range"; at run
time, the removal in a table a raise led to is unported. No hidden-field exclusion added.

## 12-25 fourth re-run: the block's injury modification and its question

Every set re-run with `--threads 12 --cache D:/ffb_fast/cache` (runs `cov7_*`; the state and
bridge changes moved the keys, so each set recorded live once), the ledger runs `cov7_*_ledger`
live, the merge `cov7_merge.txt`. What changed:

- injury.rs `handle_block_modified` / `block_with_modification`: the whole
  `modification_aware_handle_injury` for `InjuryTypeBlock` with the attacker's modification
  (Old Pro, Crushing Blow, Ram, both Scourges, Slayer, Krump and Smash, Brutal Block, Savage
  Mauling): `block_armour` (the literal `armour_roll` with the modifier set: Claws, Mighty Blow,
  the defender's chainsaw, the skill's own modifier), `modify_armour` with each modification's
  gates and its own dice, the alternate's armour and injury roll, the original's injury roll,
  `modify_injury` (the +1 that changes the injury, Savage Mauling's new dice) and the alternate's
  casualty dice, in the engine's order. The Claws, the Scourge's keyword and the injury-side
  conditions are no longer refused for the block. `handle_block` (every other caller) still
  refuses an alternate.
- `Scalars::modified` (new state field, codec and its randomized test): the alternate result of
  the defender's (index 0) and the attacker's (1) context, from StepDropFallingPlayers to
  StepHandleDropPlayerContext; StepSteadyFooting's `succeed` drops it with its context.
- StepHandleDropPlayerContext: the SkillUse question to the result's attacker
  (INJURY_DIALOG_TO_ATTACKER), the answer (used: the skill marked used, the alternate played,
  `end_turn` false; declined: the original); the use of Old Pro (StepPro) is still unported.
- Bridge: `modified_context` reads `modifiedInjuryContext` (a block alternate with the result's
  players and mode, else refused); the StepSteadyFooting contexts fill `Scalars::modified`
  (`StackView::modified`); the waiting StepHandleDropPlayerContext loads `dropPlayerContext`
  (new `FieldKind::DropPlayerContext`), `playerId` and `skill` (new `FieldKind::Skill`).
  Hidden-field exclusion: StepApothecary's loader passes over
  `injuryResult.modifiedInjuryContext` (the engine reads it there for the reports only).

All runs have 0 differences and 0 panics.

| set | games | native % before → after | OUTs before → after | top hand-backs after |
|---|---|---|---|---|
| bias | 492 | 99.80 → 99.80 | 684 → 684 | Solid Defence playersAtCoordinates 348; Charge / Solid Defence PlayerChoice 158; BlitzTurn 88 |
| skill | 862 | 99.99 → 99.99 | 46 → 46 | InitSelecting 17; SpecialEffect 12; PlaceBall 9 |
| options | 1,000 | 99.87 → 99.87 | 980 → 980 | Foul 279; MoveDodge 122; SpecialEffect 97 |
| star | 6,560 | 99.90 → 99.91 | 4,718 → 4,407 | tracked skill enhancement 554; EndTurn 389; InitSelecting 329 (DropFallingPlayers 170 → 0, `HandleDropPlayerContext.dropPlayerContext is set` 163 → 0, `Apothecary.injuryResult.modifiedInjuryContext` 16 → 0) |
| inducement | 200 | 97.10 → 97.13 | 4,312 → 4,269 | UseInducement 805; Foul 553; WeatherMage 397 |
| inducement_same | 20 | 95.49 → 95.49 | 640 → 640 | foulForSpp 181; UseInducement 80; Foul 67 |
| full matrix | 13,612 | 100.00 → 100.00 | 0 → 0 | none |

The ledger zeros after the merge: step 178 / 133 native / 9 never / 36 handed back; skill 176 /
131 / 30 / 15; option 103 / 48 / 55 / 0; star 63 / 63; inducement 17 / 0 / 16 / 1; prayer 16 /
0 / 0 / 16; kick-off result 11 / 11; prompts never native 21 of 84 (was 27: `SkillUse`
KrumpAndSmash, CrushingBlow, SavageMauling, DwarvenScourge, Ram and Slayer are now native; OldPro
1 of 11 native, the declined ones); reports never native 25 of 123. Speed (lineman v lineman,
seeds 1-20, 100 reps): fast apply 129.7-154.5 ns per decision over two runs, ratio 508-513 to
the engine (the machine was noisier than for the 549 of the third re-run: the engine's own mean
moved from 78.6 to 66.6 µs between the two runs); fast-path verify 0 mismatches.

What is left of the injury modifications in star: about 37 hand-backs where a StepSteadyFooting
context carries a modified context of a type that is still refused (the foul: Lone Fouler, Dirty
Player armour modifiers, the chainsaw; `injuryResult.modifiedInjuryContext: ...`), 3
StepHandleDropPlayerContext contexts of mode ATTACKER refused by the loader
(`dropPlayerContext.dropPlayerContext`, a context the fast core does not make), the use of Old
Pro (StepPro, 1 `Pro`). Still refused at the injury: BlockProne / BlockStunned with a
modification that may fire (JD-007: the alternate's injury dice, the original's
interpretation), stab, foul, vomit, chainsaw, savagery with a modification valid for the type,
Dwarfen Grit, two candidate modifications, a Ball & Chain defender with a modification that may
fire.

## 12-25 third re-run: injury modifications gated, Leader re-roll at a knock-out

Every set re-run with `--threads 12 --cache D:/ffb_fast/cache` (runs `cov6_*`), the ledger runs
`cov6_*_ledger` live, the merge `cov6_merge.txt`. All have 0 differences and 0 panics. What changed:

- injury.rs `unused_modification` (`Player.getUnusedInjuryModification` with each bb2025
  modification's `valid_types`, the attacker-side `.filter(!applies_to_defender)`) replaces the
  blanket `has_modification_skill` refusal in every modification-aware injury type. Block
  (`handle_block`), BlockProne / BlockStunned: the modification's gates
  (`armour_may_fire` / `injury_may_fire`: teams, tacklezones, Pro available, the +1 that
  helps or not, casualty, Big Guy) are evaluated; a modification that gives no alternate context
  is played natively, one that may give one is still refused (after the dice). Stab, foul,
  vomit, chainsaw, savagery: refused only when the attacker brings a modification valid for the
  type. TTMLanding, Sabotaged, BreatheFire: no modification but Dwarfen Grit lists them, so the
  refusal is gone.
- `injury::apply` / `regenerate`: the Leader re-roll is redone through
  `kickoff::update_player_state_dependent_properties` (the active leaders are held in
  `Scalars::leaders`); only a partner property is still refused.

| set | games | native % before → after | OUTs before → after | top hand-backs after |
|---|---|---|---|---|
| bias | 492 | 99.80 → 99.80 | 684 → 684 | Solid Defence playersAtCoordinates 348; Charge / Solid Defence PlayerChoice 158; BlitzTurn 88 |
| skill | 862 | 99.99 → 99.99 | 46 → 46 | InitSelecting 17; SpecialEffect 12; PlaceBall 9 |
| options | 1,000 | 99.87 → 99.87 | 986 → 980 | Foul 279; MoveDodge 122; SpecialEffect 97 |
| star | 6,560 | 99.88 → 99.90 | 5,856 → 4,718 | tracked skill enhancement 554; EndTurn 389; InitSelecting 329 (DropFallingPlayers 656 → 170, Apothecary 627 → 20) |
| inducement | 200 | 97.05 → 97.10 | 4,378 → 4,312 | UseInducement 805; Foul 553; WeatherMage 397 |
| inducement_same | 20 | 95.49 → 95.49 | 640 → 640 | foulForSpp 181; UseInducement 80; Foul 67 |
| full matrix | 13,612 | 100.00 → 100.00 | 0 → 0 | none |

The ledger zeros after the merge are unchanged: step 178 / 133 native / 9 never / 36 handed
back; skill 176 / 131 / 30 / 15; option 103 / 48 / 55 / 0; star 63 / 63; inducement 17 / 0 / 16
/ 1; prayer 16 / 0 / 0 / 16; kick-off result 11 / 11; prompts never native 27 of 84; reports
never native 25 of 123. Speed (lineman v lineman, seeds 1-20, 100 reps): fast apply 121.8 ns per
decision, ratio 549 to the engine; fast-path verify 0 mismatches.

What is left of the injury modifications: a modification that fires (star `DropFallingPlayers`
170, and `HandleDropPlayerContext.dropPlayerContext is set` 163 where the engine waits on the
SkillUse prompt of the modified context; `Apothecary.injuryResult.modifiedInjuryContext` ~16
after a declined one). The next step is the alternate context itself: computing it, carrying it
to `HandleDropPlayerContext`, its SkillUse prompt and the bridge loaders for
`modifiedInjuryContext`.

## 12-25 second re-run: Secure the Ball, MVP, kick-off placements, keg ported

Every set re-run with `--threads 12` on the code with: the SECURE_THE_BALL declaration
(the general ActivatePlayer arm: it dispatches itself, no target); the MVP nominations of up to
`MVP_NOMINATIONS` = 6 players (the nominees travel in the MVP action's path); ApplyKickoffResult's
PLACE_PLAYER in the High Kick mode (`setup_player`) and in the Quick Snap mode (the transformed
square, the moved count, the Trap Door + Apothecary push, the end at the cap or with no active
player left); the KEG_HIT injury kind (`InjuryTypeKegHit`, DEFENDER, no attacker; packed as
SABOTAGED's code without an attacker). The cached runs are `cov5_*`, the ledger runs
`cov5_*_ledger` (live), the merge `cov5_merge.txt`. All have 0 differences and 0 panics.

| set | games | native % before → after | OUTs before → after | top hand-backs after |
|---|---|---|---|---|
| bias | 492 | 97.96 → 99.80 | 6,940 → 684 | Solid Defence playersAtCoordinates 348; Charge / Solid Defence PlayerChoice 158; BlitzTurn 88 |
| skill | 862 | 99.99 → 99.99 | 46 → 46 | InitSelecting 17; SpecialEffect 12; PlaceBall 9 |
| options | 1,000 | 99.87 → 99.87 | 986 → 986 | Foul 279; MoveDodge 122; SpecialEffect 97 |
| star | 6,560 | 99.87 → 99.88 | 6,556 → 5,856 | DropFallingPlayers 656; Apothecary 627; tracked skill enhancement 554 (kegHit 707 → 0) |
| inducement | 200 | 95.58 → 97.05 | 6,571 → 4,378 | UseInducement 805; Foul 553; WeatherMage 397 |
| inducement_same | 20 | 93.64 → 95.49 | 902 → 640 | foulForSpp 181; UseInducement 80; Foul 67 |
| full matrix | 13,612 | 100.00 → 100.00 | 0 → 0 | none |

The ledger zeros after the merge are unchanged but for the reports: step 178 / 133 native / 9
never / 36 handed back; skill 176 / 131 / 30 / 15; option 103 / 48 / 55 / 0; star 63 / 63;
inducement 17 / 0 / 16 / 1; prayer 16 / 0 / 0 / 16; kick-off result 11 / 11. Prompts never
native: 27 of 84; reports never native: 25 of 123 (was 27).

What is left of the groups (split with `FFB_FAST_OUT_DETAIL=1`, runs `cov5_bias_detail3` and
`cov5_star_detail1`): the kick-off hand-backs are Solid Defence and Charge after the coach chose
players (`playersAtCoordinates` / `playerIdsSelected` do not fit the six payload words) and the
Charge's BlitzTurn; star `DropFallingPlayers` is a block whose attacker has an injury
modification skill (Crushing Blow, Brutal Block, Old Pro, ...: `modification_aware_handle_injury`
is not ported); star `Apothecary` is a knock-out or casualty with a Leader on a team
(`apply`: "leader or partner at a knock-out or casualty", the state-dependent Leader re-roll is
not held).

## 12-25 re-run: Saboteur and Chomp ported

Every set re-run on the code with the Saboteur hook of `DropFallingPlayers` and the whole
Chomp mechanic (`StepChomp`, the `ChompRemovalObserver` in the board setters, the chomp release
of Trickster, the CHOMP action through InitSelecting and EndBlocking) ported, with
`--threads 12`. The cached runs are `cov4_*` (they recorded under the new key), the ledger runs
`cov4_*_ledger` (live), and the merge is `cov4_merge.txt`. All have 0 differences and 0 panics.

| set | games | native % before → after | OUTs before → after | top hand-backs after |
|---|---|---|---|---|
| bias | 492 | 97.96 → 97.96 | 6,940 → 6,940 | SecureTheBall 4,580; Mvp PlayerChoice 968; ApplyKickoffResult 708 |
| skill | 862 | 99.94 → 99.99 | 350 → 46 | InitSelecting 17; SpecialEffect 12; PlaceBall 9 (chomped 275 → 0) |
| options | 1,000 | 98.88 → 99.87 | 8,565 → 986 | Foul 279; MoveDodge 122; SpecialEffect 97 (DropFallingPlayers 7,585 → 6) |
| star | 6,560 | 99.82 → 99.87 | 9,004 → 6,556 | kegHit 707; DropFallingPlayers 656; Apothecary 626 (chomped 2,333 → 0) |
| inducement | 200 | 82.74 → 95.58 | 25,749 → 6,571 | SecureTheBall 1,618; UseInducement 805; Foul 553 (DropFallingPlayers 19,267 → 89) |
| inducement_same | 20 | 93.64 → 93.64 | 902 → 902 | SecureTheBall 207; foulForSpp 181; UseInducement 80 |
| full matrix | 13,612 | 100.00 → 100.00 | 0 → 0 | none |

The ledger zeros after the merge: step 178 / 133 native / 9 never / 36 handed back; skill
176 / 131 / 30 / 15; option 103 / 48 / 55 / 0; star 63 / 63; inducement 17 / 0 / 16 / 1;
prayer 16 / 0 / 0 / 16; kick-off result 11 / 11. Prompts never native: 27 of 84 (`SkillUse
Saboteur` is now native, 26,617 times); reports never native: 27 of 123. The remaining
`DropFallingPlayers` hand-backs are the Saboteur residue (a modifying skill on the attacker or
defender, an injury for SPP, a fall from a rush, no defender). The 7 and 18 "stopped" games of
the options and inducement sets are still the random agent's Saboteur `UseSkill` loop, now
played natively.

The sections below are the first run and are kept as they were.

## 12-26 Quick Bite ported, the harness-forced actions, zap fixed (start lane, step 4, second hand-back)

**The needs-a-forced-action list.** No agent plays these rules, whatever `--coverage-bias` or
option is set: Zap (the Random agent's coverage spell, `random_agent.rs:1815-1833`, is always a
Fireball; the heuristic agent casts no spell), the Josef Bugman purchase, the Bretonnian
Pastries purchase (its maximum is also 0 unless `inducementBretonnianPastriesMax` is set: the
engine sets 5 for local games only, `util_server_start_game.rs:52-55`), Riotous Rookies with a
count of 2 or more (`COVERAGE_INDUCEMENTS` buys one), and Dwarfen Wisdom's player choice (the
agents answer it with an empty SelectPlayer, which `StepDwarfenWisdom::handle_command` does not
take: the game stalls with no prompt).

**The harness-side forced action** (`crates/ffb-fast-bridge/src/forced.rs`, no engine edit): a
matchup line's option `harnessForce=zap+bugman+pastries+rookies2@3` (the names, then
`forced::VERSION`, which moves whenever a rewrite changes: `forced.rs` is not in the cache keys,
the option value is in a recording's identity) makes the bridge rewrite the
agent's action at the right prompt; everything else is the agent's own. The rewritten action is
the one the live engine plays and the one the fast core is handed, so parity holds. `zap`: the
Fireball becomes a Zap on the same square. `bugman` / `pastries` / `rookies2`: the purchase
adds one Josef Bugman / one Bretonnian Pastries / Riotous Rookies up to 2 when offered and the
gold left pays for it; with `bugman` the Dwarfen Wisdom choice picks the first eligible player
and the re-setup puts him back on his square (the step's `playersAtCoordinates`; an away square
mirrored as `setup_player` reads it) before the agent's EndTurn (the agents only end it, and a
setup short of him is refused, forever); with `pastries` the pastries offered for a knock-out
(the dialog's `knockoutReserveInducement`) are used (the agents answer UseApothecary, which takes
nothing when the pastries are offered alone).
The option is filtered out of the ledger's option count. forced2 has three such cells
(`gen_forced_matchups.py` `FORCED2`): human v orc 46601-46640 (zap), dwarf v human 46641-46660
(Bugman, pastries, `inducementBretonnianPastriesMax=1`), snotling v ogre 46661-46680 (two
Rookies, Bugman). They reach Zap (SpecialEffect ZAP natively in most games), Josef Bugman and
Dwarfen Wisdom (the step is the OUT `DwarfenWisdom`), the pastries purchase, and the Riotous
Rookies count of 2 (the OUT `RiotousRookies`).

**Zap, two fixes it exposed** (0 differences after): a zapped player's casualty is BADLY HURT
after the casualty dice (bb2025 `RollMechanic` :145-147; `injury::casualty_roll`); and an EndTurn
entered at its argue / bribe gate (converted from the engine) with a zapped player in the game
now drops out (`drive_end_unheld`: the unzap is not held), as the step does when it runs itself.

**Quick Bite**: `StepQuickBite` (`steps/quick_bite.rs`: the candidates, the SkillUse / QUICK_BITE
player-choice answers, `InjuryTypeQuickBite` as `injury::handle_quick_bite` with the injury kind
`QUICK_BITE` = 41, the ball to the biter or the touchback); `seqs::quick_bite`; the end of
`catch_scatter_throw_in` pushes the sequence (a used Quick Bite no longer counts, as the engine
asks for an unused one) — the hunk is that branch (`has_unused_prop`, publish CATCHER_ID, push,
`Flow::Next`), its module doc lines and its test.

Runs (`D:/ffb_fast/runs_start/r1_*`, 0 differences in every set): full 13,612 games, 0 OUTs;
bias 2, skill_dir 16, options 191, star 457, inducement 9, inducement_same 3, forced 30 OUTs;
forced2 (`r1_forced2_d`, now with the forced cells) 1,188 OUTs, most of them the newly reached
DwarfenWisdom (720), the pastries in the Apothecary step (~200), Riotous Rookies 2 (40) and the
zap drive end (EndTurn 97); no Quick Bite OUT is left (the 20 CatchScatterThrowIn OUTs are
Monstrous Mouth catchers); options2 483. Ledger merge (`r1_ledger2`): steps 160 / 178, skills
145 / 176, options 102 / 103, inducements 16 / 17. Speed: ratio 459, fastpath 87.5 %, 0
mismatches.

**The search_api test** (`cached_games_step_as_the_runner_and_their_forks_hash_by_their_state`)
reads its recordings as the runner does (`Cache::replay_of`: a recording of another conversion
key is played again and stored, as `--diff` does), records 40 fixed games when its key has
fewer, and fails when it reads none.

## 12-26 The never-reached rules, classified (start lane, step 4)

The ledger's zeros after the merged runs (m19 + the start lane's forced2 / options2: options
102 / 103, steps 159 / 178, skills 144 / 176, inducements 15 / 17), each with the proof of its
class. `forced2.txt` / `options2.txt` are written by `docs/fast/tools/gen_forced_matchups.py
--second`; forced2 has the Quick Bite cell (nurgle + Guffle Pusmaw mirror, seeds 46401-46500,
the step was reached at seed 46492).

| Class | Rule | Proof |
|---|---|---|
| dead | the Kick Team-Mate chain (4 steps) | only bb2016 pushes `KickTeamMate::build_sequence` (bb2016 `step_end_selecting.rs:300-304`, `step_end_moving.rs:289`, `step_init_moving.rs:331`); bb2025 `step_end_selecting.rs:423-431` routes the kick into Throw Team-Mate with `is_kicked` |
| dead | Lightning | `mixed/step_wizard.rs:96-109` and `:116-121`: the bb2025 wizard offers Fireball and Zap only |
| dead | the `BugmansXXXXXX` skill row | bb2025 `step_buy_inducements.rs:105-114` is skipped by the return at `:98-104` under DWARFEN_WISDOM |
| dead | the "prayers" inducement row | `step_buy_inducements.rs:416-417` removes it before the purchase |
| dead | Insignificant | a `SkillDef` only (`ffb-mechanics skills/mod.rs:163`), no rule reads it |
| dead | `MULTI_BLOCK_FORK` | a name mismatch: the step runs as `MultipleBlockFork` (28 games native) |
| dead | the pregame-only steps, reports and stat increases | before the first decision the fast core can enter |
| needs another agent | the Josef Bugman buyer | the agents never buy him; the `bugmansXXXXXX` row only exists through `replace_bugman_inducement` (`:117-128`) |
| needs another agent | the Bretonnian Pastries buyer | no agent buys them |
| needs another agent | Riotous Rookies with a count of 2 or more | the agents buy one at most |
| reachable by forced matchups | Quick Bite, Look Into My Eyes, Bounding Leap, the fireball on a Ball & Chain player, zap, the Trap Door re-roll offers, I'll Be Back, the overtime kick-off results, 54 / 55 options (rulesVersion: n/a) | forced2 / options2 reach them; ported one by one in this step |
| telemetry-blind but exercised (19) | Accurate, Cannoneer, Strong Arm, Extra Arms, Two Heads, Claw, Dirty Player, Break Tackle, Drunkard | read through `all_skill_ids` in the modifier factories, which do not touch the skill |
| | Frenzied Rush, Slashing Nails | `step_select_blitz_target.rs:358-400` |
| | Incorporeal, Shot to Nothing, Whirling Dervish, Swift as the Breeze, I'll Be Back (`step_end_turn.rs:477`), Leader, Taunt, Steady Footing, Fumblerooski | read by property or by a direct `has_skill` |

Ported in this step (first hand-back, runs `D:/ffb_fast/runs_start/r1_*`): the overtime
kick-off choice (`KickoffResultRoll` with the four `overtimeKickOff` values and the
`KickOffResultChoice` action, `act` 100); the fireball on a Ball & Chain player (the
"SpecialEffect on Stunty" hand-backs were fireballs, not zaps: `handle_injury` breaks his armour
before the type, the injury roll takes the +1); zap (`SpecialEffect` ZAP: `zap_player` makes the
frog through `Players::remade`, `Raise::zap_plain` marks the slots whose engine player has no
temporaries, the only ones held; not reached by the sets yet); the answer to the Trap Door
re-roll offer (`trap_door::command` was never dispatched by `command_bare`). forced2 OUTs 84 →
69 (SpecialEffect 6, TrapDoor 7 gone), options2 574 → 483 (KickoffResultRoll 69, the
KickOffResultChoice action 16, TrapDoor 4, SpecialEffect 2 gone), 0 differences everywhere.

## 12-26 Dwarfen Wisdom and the Bretonnian Pastries (start lane, second hand-back)

**Dwarfen Wisdom** (`steps/kickoff.rs` `dwarfen_wisdom`, a full port of `StepDwarfenWisdom`):
the receiving-team switch, the use dialog (`UseInducement` dwarfenWisdom / none, the
acknowledge), the eligible players (on the pitch; the off-pitch reserves PRONE while the step
runs), the d3 of players allowed, the `PlayerChoice` DWARFEN_WISDOM answer (new action kind
`act::DWARFEN_WISDOM_CHOICE` = 101, the slots in the path), the re-setup in turn mode
DWARFEN_WISDOM (placements, `EndTurn`, `check_setup`), and the leave (PRONE back to RESERVE,
the locked players active again). `playersAtCoordinates` is not held: the step refuses a
placement of an eligible player who was not chosen and a choice of more players than allowed,
so `validDwarfenWisdom` always holds; the bridge (`view.rs` `wisdom_coordinates`) checks the
engine map instead (the eligible players, on their squares). `init_inducement::ty`
DWARFEN_WISDOM = 7.

**Bretonnian Pastries** (`steps/apothecary.rs`): offered for a knock-out in the apothecary
dialog (WAIT_FOR_APOTHECARY_USE) or on their own (new status WAIT_FOR_PASTRIES_USE = 7);
USE_PASTRIES / DO_NOT_USE_PASTRIES are the codes RESULT_CHOICE / DO_NOT_USE_APOTHECARY held
with `request` false; the answer `UseInducement` bretonnianPastries naming the injured player
(the bridge maps a one-player `UseInducement` to `b` = slot + 1), the d6 (2+ RESERVE), the
offer reset. `ind::KNOCKOUT_RESERVE` holds one use: new refusals, more than one use left at
the conversion (`convert.rs`) and more than one bought (`buy_inducements.rs`).
`init_inducement::ty` BRETONNIAN_PASTRIES = 8.

Runs (`D:/ffb_fast/runs_start/r2_*`, 0 differences, 0 panics everywhere): forced2 1,188 → 233
OUTs (DwarfenWisdom 720, the Apothecary pastries 195, Apothecary 30, Bribes argue 6, TrapDoor
entering 4 gone), options2 483 → 483; full 13,612 games 0 OUTs; bias 2, skill_dir 16, options
191, star 457, inducement 9, inducement_same 3, forced 30. Ledger merge (`r2_ledger.txt`):
steps 160 / 178, skills 145 / 176, options 102 / 103, inducements 16 / 17. Speed: ratio 457,
fastpath 87.5 %, 0 mismatches.

## 12-26 The unzap at the drive end, Riotous Rookies 2 and 3 (start lane, third hand-back)

**The unzap** (`StepEndTurn`'s `getFaintingCount` unzap): the zap keeps the player before the
zap in the table it makes (`players::Raise::zap_slot` / `zap_orig`, `ZAP_HELD` = 2 entries;
`Raise::with_zapped`); at the drive end `end_turn::unzap_players` puts every original back
(`Players::unzapped`: the table of before, the slot marked `zap_plain` again, so a game that
was zapped and unzapped reads the same table as one that never was). Where it lives: in the
static table the position refers to (`Position::players`, one pointer). A zap makes a new
table and moves only that position's pointer, so a fork (`Game::copy_from`, a `Position` copy)
carries the zap and a sibling fork keeps its own table; the state hash reads the table's
address (`Players::identity`), the codec writes the entries with the table, the start crate's
tables start with none (`Raise::NONE`). Test:
`ffb-fast-start` `a_zap_in_one_fork_never_reaches_its_sibling`. The cap: only the wizard zaps
(`StepWizard`, one spell a wizard, one wizard a team by default, more with
`inducementWizardsMax`) and every drive end unzaps, so a third zapped player at once is
unported (`zap_player`), not assumed. The bridge converts the engine's zapped players into the
entries (`convert::zap_entries`; a zapped player with something temporary, or more than two,
leaves `drive_end_unheld`). `Raise::changed` now marks an added player (a hire, a rookie) plain.

**Riotous Rookies** with a value of 2 and 3 (a batch each: the count, the position drawn again,
the genders); new `pg` bits `ADD_LINEMEN_THIRD_*` (11, 12) and `ADD_LINEMEN_BEYOND_*` (13, 14:
above 3, unported), `pg::add_linemen_bits` / `add_linemen_value`.

forced2 231 → 93 OUTs (EndTurn 97 → 6, RiotousRookies 40 → 0, SpecialEffect 13 → 6), 0
differences. The 6 SpecialEffect OUTs are zaps of players with a prayer's temporary skill or
stat (the frog keeps them); the 6 EndTurn OUTs are, by their state (`drive_end_unheld`), those
games re-entered with the zapped player the bridge cannot hold.

Runs (`D:/ffb_fast/runs_start/r3_*`, after the merge of fast-core; 0 differences, 0 panics
everywhere): full 13,612 games 0 OUTs; bias 2, skill_dir 16, options 2, star 122, inducement 7,
inducement_same 1, forced 22, forced2 93, options2 170. Ledger merge (`r3_ledger.txt`): steps
164 / 178, skills 149 / 176, options 102 / 103, inducements 16 / 17. Speed: ratio 478,
fastpath 87.5 %, 0 mismatches.

## 12-26 Strong Passing Game, the named mascot, Pro for non-acting players, the pastries counter (start lane, fourth hand-back)

- **Monstrous Mouth** (CatchScatterThrowIn): bb2025 Monstrous Mouth gives no CATCH re-roll
  source (it is a pushback/chomp rule only), so its catcher catches like anyone else. The refusal
  is gone; Consummate Professional stays unported.
- **MoveDodge**: a command that names the Team Mascot is recorded as "Team Mascot". It uses the
  code of The Ballista, which never re-rolls a dodge (`SRC_TEAM_MASCOT`). The bridge test checks
  the engine's JSON name.
- **Shadowing / Tentacles**: Pro belongs to the acting player only (`reroll::pro_available` is
  `Some(false)` for anyone else), so a Pro shadower's or tentacler's failed roll stands.
- **GettingEven**: an accept that names the mascot spends it (`use_team` spends the named source
  first), so the mascot refusal is gone.
- **Strong Passing Game** (Pass): the thrower's unused ST is added to a failed pass roll's result
  when that changes the outcome. This covers both the dialog with the skill alone and the dialog
  after a re-roll was declined or used. The `usingModifyingSkill` state is held in the
  `SAFE_THROW_USED` word (`MOD_SHIFT`). A dump-off with the skill in play is unported.
- **Intensive Training**: a drawn player with fewer than `TRAINABLE_SURE` skills to learn now
  gets the dialog when he has nothing temporary (`Raise::zap_plain`), because his count is then
  exact. A player with something temporary stays unported.
- **Bretonnian Pastries**: new `TurnData::pastries_left` holds the uses left. It is in the codec,
  in the state hash (one more word per team) and in its test. The start crate starts it at 0
  (`BLANK`). A purchase sets it. `StepApothecary` spends a use and clears
  `ind::KNOCKOUT_RESERVE` with the last one, so a failed roll offers the pastries again while a
  use is left. The purchase and the conversion no longer refuse a second use. The conversion
  refuses a KNOCKOUT_RESERVE inducement of another name, or a second one.

forced2: 93 → 52 OUTs (CatchScatterThrowIn 20 → 0, GettingEven 5 → 0, Pass 7 → 0, MoveDodge 18
→ 15, Tentacles 7 → 4). Of the 52:
- 17 are the PassBlock-mode MoveDodge/Tentacles OUTs of the fast-core lane.
- 12 are zaps of players with temporaries (EndTurn 6, SpecialEffect 6).
- 8 are MissedPass Blast It and 4 are Prayer Intensive Training.
options2 stays at 170: 160 of them are a first-team purchase the step refuses, likely more than
one Team Mascot.

Runs (`D:/ffb_fast/runs_start/r4_*`; 0 differences and 0 panics everywhere):

| Set | Games | OUTs |
|---|---|---|
| full | 13,612 | 0 |
| bias | | 2 |
| skill_dir | | 10 |
| options | | 2 |
| star | | 113 |
| inducement | | 5 |
| inducement_same | | 1 |
| forced | | 21 |
| forced2 | | 52 |
| options2 | | 170 |

Ledger merge (`r4_ledger.txt`): steps 164 / 178, skills 150 / 176, options 102 / 103,
inducements 16 / 17.

Speed: ratio 471, fastpath 87.5 %, 0 mismatches.

## 12-26 The frog's temporaries, the zap of a prayed-for player, Blast It (start lane, fifth hand-back)

- **What a frog gains while zapped (the reported hole).** In fast play nothing is lost at the
  unzap. Every in-game temporary a frog can gain is one of two kinds:
  - A grant table (Wisdom of the White Dwarf, tracked enhancements). While a grant is held,
    `Players::unzapped` is `None` and the drive end is unported. The turn start removes the
    Wisdom grant first.
  - An overlay entry. Baleful Hex survives the unzap, as the engine's `restore_original`
    keeps the live player's temporaries. Dodgy Snack cannot hit a frog: the spells come only
    at the end-of-turn windows, never at a kick-off. Getting Even applies only to SI players,
    and a frog's casualty is BH.

  A player raised after the zap makes the unzap refuse. Test:
  `what_a_frog_gains_while_zapped_is_never_lost_at_the_unzap` (end_turn.rs).

  The bridge had two real holes, both fixed in `convert.rs`:
  - `zap_orig` came from the engine's zap-time copy, which carried stale temporaries (for
    example a Wisdom grant removed since). It is now built as `restore_original` builds it:
    the original, plus the live player's temporary collections.
  - The `zap_plain` derivation counted overlay and grant temporaries. That made a converted
    table differ from the fast-played one, so the hashes disagreed. It is now root-based
    (`temp_code`).
- **The zap of a player with a prayer's temporaries** (`players::Raise::temps`, `players::temp`).
  - Each slot carries a code of the prayers' enhancements: Stiletto (Stab), Iron Man (AV+1),
    Greasy Cleats (MA-1), Knuckle Dusters (Mighty Blow), Bad Habits (Loner 2), Blessed Statue
    and Blessing of Nuffle (Pro), and one Intensive Training skill.
  - Writers: `prayer.rs` (`Raise::with_temp`) and the bridge (`temp_code` from the engine
    player's temporary collections).
  - `special_effect::zap_player` makes the frog `temp::apply(zapped(p), code)`, which keeps
    the temporaries as the engine's `add_zapped_player` does. The unzap puts back the
    original, temporaries included.
  - Sound for forks: the code lives in the immutable, shared, content-deduplicated table. A
    converted game and a fast-played game get equal content, so the same table and the same
    hash (bridge test
    `a_zapped_player_is_held_with_his_prayers_and_his_original_as_the_unzap_gives_him`).
  - Still unported: a player whose temporaries are not known (code 0 and not `zap_plain`), an
    overlay entry on the zapped player, and a zap of a frog (`with_zapped` refuses a slot held
    already; the engine pushes a second `ZappedPlayer` whose original is the frog).
- **Blast It** (MissedPass, CatchScatterThrowIn).
  - New `Scalars::using_blast_it: bool` = `Game.using_blast_it == Some(true)`. `Some(false)` (the
    "never use" answer, which no agent sends, and the catch step's clearing) reads as `None`:
    the missed pass's own tri-state starts `None` with the step. It is in the codec and the
    state hash (one flag bit of the existing flags word, 0 bytes of hash cost) and in both flip
    tests. In `Position` it costs 8 bytes (1 byte of data plus alignment: 4,512 → 4,520). The start crate takes it
    from `BLANK` (false).
  - It is reset by `StepInitPassing`, as the engine resets it at the pass sequence's push.
  - `missed_pass` plays the dialog. After each roll of a Hail Mary whose acting player has the
    skill (unused and not answered yet, or used on this pass), the step waits. The answer
    (`act::USE_SKILL` naming a skill with CAN_RE_ROLL_HMP_SCATTER) re-rolls the direction (the
    skill marked used, the pass state holds Blast It) or keeps it. The payload now holds the
    engine JSON at the dialog: rolls / directionArray as counts, doRoll, reRolling, roll in
    word 0; the three squares as `sq9` words; the direction.
  - The catch modifier "Blast It!" -1 applies to a catcher of the active team in CATCH_SCATTER
    and CATCH_MISSED_PASS. `bounce_ball` and the final failure of a catch clear it.
  - The bridge's "blast it pass state" refusal is gone.
  - Still unported: several skills with the property, or the property held through a temporary
    property; a thrower who is not the acting player at the dialog.
  - Tests: `a_missed_hail_mary_scatters_unless_blast_it_is_asked`,
    `blast_it_rolls_the_scatter_again` (the engine's `handle_command_use_skill_*` tests),
    `blast_it_makes_the_scatter_catch_one_easier`.

forced2: 52 → 33 OUTs (zaps 12 → 1, MissedPass 8 → 0). Of the 33:
- 17 are the PassBlock-mode MoveDodge/Tentacles OUTs of the fast-core lane.
- 4 are Prayer Intensive Training.
- The one zap left (`human v orc opts=harnessForce=zap@3`, heuristic seed 46626) is the home
  team's zap after the away team's zap of the same window. Its cause is not determined.
  Candidates: a frog zapped again, or a player whose temporaries are not known.

The star set's 6 Blast It OUTs are gone (113 → 105). inducement went 5 → 1.

Runs (`D:/ffb_fast/runs_start/r5_*`, `--threads 5 --cache D:/ffb_fast/cache2 --ledger`; 0
differences and 0 panics everywhere):

| Set | Games | OUTs (r4 → r5) |
|---|---|---|
| full | 13,612 | 0 → 0 |
| bias | 492 | 2 → 2 |
| skill_dir | 862 | 10 → 10 |
| options | 1,000 | 2 → 2 |
| star | 6,560 | 113 → 105 |
| inducement | 200 | 5 → 1 |
| inducement_same | 20 | 1 → 1 |
| forced | 720 | 21 → 21 |
| forced2 | 760 | 52 → 33 |
| options2 | 280 | 170 → 166 |

Ledger merge (`r5_ledger.txt`): steps 164 / 178, skills 150 / 176, options 102 / 103,
inducements 16 / 17.

Speed (`--speed --verify-fastpath`, lineman v lineman, seeds 1-20): ratio 504.9 (apply), fastpath
87.5 %, 0 mismatches. `Position` grew from 4,512 to 4,520 bytes (`using_blast_it` plus padding).

## 12-26 Catch of the Day, Star of the Show, the mercenary's Intensive Training count, the zap of a snacked player (start lane, sixth hand-back)

- **The last zap OUT (forced2, `human v orc opts=harnessForce=zap@3`, heuristic seed 46626).**
  Cause: the zapped player had a Dodgy Snack overlay entry. The snack is a kick-off event, so
  it can come before the zap (last round's note that a snack cannot hit a frog was about the
  order the other way round). Overlay entries are keyed by slot and applied on top of the
  table, so the snack (MA-1, AV-1) and the Baleful Hex stay on the frog as the engine keeps the
  live player's temporaries. `special_effect::zap_player` now refuses only a gained Hatred
  (`ov::HATRED`). Test: `the_zap_makes_the_frog` (snack kept, Hatred unported).
- **Catch of the Day** (new `steps/catch_of_the_day.rs`, `seqs::catch_of_the_day`). It is
  declared like Baleful Hex: the action becomes MOVE and the skill's action is dispatched with
  `forceGotoOnDispatch` (`init_selecting`, the bridge's ActivatePlayer arm). EndSelecting then
  pushes the Select sequence and the activation, with CATCH_OF_THE_DAY labelled END and the
  failure label END_SELECTING. The step does the following:
  - Without the unused skill and not re-rolling: the next step.
  - The end of the turn or of the action: the action and the skill are marked used, then the
    failure label.
  - On a first pass, `mark_action_used` and the skill are marked used.
  - A moving ball within three steps: d6 3+, and the ball rests on the player. A failed first
    roll offers the team re-roll (`reroll::offer_with`). A declined or failed source means the
    next step.
  - Tests are derived from the engine's: the skill, end of turn, success, failure, ball not
    moving, out of range, offer, decline and accept. There is also an EndSelecting test.
  - Not ported: the CLIENT_USE_SKILL / CAN_GET_BALL_ON_GROUND dispatch (not met).
- **Star of the Show** (end_turn.rs). On a touchdown by a player with the skill unused, the
  step stores the touchdown and waits. `command` takes the answer (`act::USE_SKILL` naming
  StarOfTheShow); any other command asks again. An accepted skill is marked used. The team
  whose turn ended gets `rerolls + 1` and `reroll_show_star_one_drive + 1` just before
  `start_turn`, or after the new half's start when a half starts. One case stays unported: an
  accepted Star of the Show at a drive end whose secret-weapon gates wait. The second pass does
  not know `isHomeTurnEnding`; the existing `command` guard refuses it. Test:
  `star_of_the_show_asks_at_a_touchdown_and_grants_a_drive_re_roll` (accept, decline, accept
  on the half's last turn).
- **Intensive Training of a mercenary hired with an extra skill.** New `Hires::merc_drop` and
  `merc_keep` (per candidate, `SkillSet`) hold the skills whose addition lowers the candidate's
  count by exactly one or leaves it. They are worked out by the bridge
  (`convert::merc_trainable`: `trainable` of the candidate with the skill added as
  `Player::add_skill` adds it). The start crate takes them from the generated tables
  (`PositionRow::hire_merc_drop/keep`, `data25.rs` regenerated). Any other skill still gives
  `TRAINABLE_UNKNOWN`. Codec: two new fields. Conversion key changed, so recordings are
  reconverted. Tests: `hiring_mercenaries_with_an_extra_skill`, and the bridge's
  `the_hire_candidates_are_the_players_the_engine_hires` (every mercenary skill checked
  against `trainable`).

Not done from the list: Look Into My Eyes (INIT_LOOK_INTO_MY_EYES, LOOK_INTO_MY_EYES and the
Trickster step are all unported, two steps of work), the Tentacles re-roll (the whole
re-roll path of the step, not a conversion), PickUp, Throw a Rock, Kick 'Em, the Trap Door
mascot branch, EndPassing.

Results:
- star: 105 → 93 (the CatchOfTheDay activation 8 → 0, EndTurn 4 → 0).
- forced2: 33 → 28 (Prayer 4 → 0, SpecialEffect 1 → 0).
- No other set changed.

Runs (`D:/ffb_fast/runs_start/r6_*`, `--threads 5 --cache D:/ffb_fast/cache2 --ledger`, one at a time;
0 differences and 0 panics everywhere; every recording was reconverted because the
conversion key changed):

| Set | Games | OUTs (r5 → r6) |
|---|---|---|
| full | 13,612 | 0 → 0 |
| bias | 492 | 2 → 2 |
| skill_dir | 862 | 10 → 10 |
| options | 1,000 | 2 → 2 |
| star | 6,560 | 105 → 93 |
| inducement | 200 | 1 → 1 |
| inducement_same | 20 | 1 → 1 |
| forced | 720 | 21 → 21 |
| forced2 | 760 | 33 → 28 |
| options2 | 280 | 166 → 166 |

Ledger merge (`r6_ledger.txt`): steps 165 / 178 (CatchOfTheDay), skills 151 / 176, options
102 / 103, inducements 16 / 17.

Speed (`--speed --verify-fastpath`, lineman v lineman, seeds 1-20, on a shared machine):
ratio 454.5 (apply; 504.9 last round, the engine side and the fast side both measured
under the integration run's load), fastpath 87.5 %, 0 mismatches. `Position` stays at
4,520 bytes (the new `Hires` fields live in the shared players table).

## 12-26 Look Into My Eyes, the Tentacles re-roll (start lane, seventh hand-back)

- **Look Into My Eyes** (new `steps/look_into_my_eyes.rs`: `init_look_into_my_eyes` and
  `look_into_my_eyes`; `seqs::look_into_my_eyes`).
  - The declaration works like Baleful Hex's: the action becomes MOVE, and LOOK_INTO_MY_EYES
    is dispatched with `forceGotoOnDispatch` (`init_selecting`, the bridge's ActivatePlayer
    arm).
  - EndSelecting then pushes the sequence alone, with PUSH_SELECT and no end label. The
    sequence is the activation, INIT_LOOK_INTO_MY_EYES, FOUL_APPEARANCE (failure END),
    TRICKSTER (STAR_PLAYER_RULE; TRICKSTER_GAZE is on), and LOOK_INTO_MY_EYES (END).
  - The init step clears the defender. An adjacent opponent who holds the ball and can be
    blocked becomes the defender.
  - The step rolls a d6 (2 or more). A success puts the ball on the player's square and ends
    the action. A failed first roll offers the team re-roll (`reroll::offer_with`).
  - Every other leave marks the skill used and shows the information dialog. The step then
    waits for any command (`PH_ACK`); with PUSH_SELECT it pushes the Select sequence after
    that.
  - The end of the turn or of the action, success, and no defender all go through
    `cancelPlayerAction` and then EndPlayerAction (no feeding). Blitz, gaze and keg clear the
    stack and restore the turn mode. KTM, TTM and foul set their turn flags.
  - Two fields have no JSON key, and the bridge works them out:
    - PUSH_SELECT comes from the end label (`load_push_select`). StepEndSelecting's push has
      none; StepSelectBlitzTarget's special has its own label (that path is unported in fast).
    - The dialog wait is told apart from the offer by the re-roll state and the used skill
      (`waiting_in_dialog`). The offer is made before the skill is marked used.
  - Tests are derived from the engine's tests:
    - init: defender choice, prone, far, team-mate, no acting player.
    - step: no skill, the dialog with and without PUSH_SELECT, end of turn, blitz cancel,
      success, no defender, failure, offer, accept, decline, a failed re-roll.
    - The sequence shape, the EndSelecting arm, and the declaration.
  - The unported examples in `game.rs`, `rules.rs` and the bridge's loader test now use
    KickTeamMate.
- **The Tentacles re-roll.** A failed first roll offers the re-roll to the Tentacles player
  (`ask_for_reroll_if_available_for(defender, "TENTACLES")`).
  - A team re-roll is listed for him only on the re-roll team, which in PASS_BLOCK is the
    thrower's team. The step records TENTACLES and the source "TRR", keeps `usingTentacles`
    true, and waits.
  - The answers run the hook again. A declined offer, or a team re-roll that does not work
    (`use_source_of` for the Tentacles player), lets the mover go. Otherwise a new d6 decides.
  - The JSON's re-roll fields are now loaded (no longer `UNSET`).
  - Still unported:
    - A single-die skill of the Tentacles player.
    - Pro.
    - A Team Mascot of either team. This is the same gap as Trap Door's mascot branch. The
      remaining forced2 OUT (seed 46408, decision 37, PASS_BLOCK) is one of these three; the
      mascot is the likely one under `--inducement-cash 2000000`, but this is not verified.
  - Test: `a_failed_roll_offers_the_tentacles_players_team_re_roll` (accept and hold, accept
    and fail, decline, outside the window, mascot).

Runs (`D:/ffb_fast/runs_start/r8_*`, forced and forced2 as `r8b_*`; `--threads 5 --cache
D:/ffb_fast/cache2 --ledger`; conversion key `f8b7266eced94a18`, unchanged). There were
0 differences and 0 panics everywhere.

| Set | Games | OUTs (r7 → r8) |
|---|---|---|
| full | 13,612 | 0 → 0 |
| bias | 492 | 1 → 1 (BlockChainsaw) |
| skill_dir | 862 | 1 → 1 (Jump) |
| options | 1,000 | 1 → 1 (BlockChainsaw) |
| star | 6,560 | 19 → 19 |
| inducement | 200 | 1 → 1 (TrapDoor) |
| inducement_same | 20 | 1 → 1 (TrapDoor) |
| forced | 720 | 7 → 5 (LookIntoMyEyes 2 → 0) |
| forced2 | 760 | 9 → 5 (LookIntoMyEyes 2 → 0; Tentacles 4 → 1) |
| options2 | 280 | 5 → 5 |

The forced2 PassBlock OUT comes from the Tentacles refusal inside a PASS_BLOCK window. After
an OUT the core enters again at the next decision. That entry loads a stack that holds the
PassBlock step, and the thrower's old state is not in its JSON. So each Tentacles OUT in a
window brings one PassBlock refusal:
- r7 had it in seed 46064.
- In r8 it is most likely seed 46408, the mascot game. The eighth hand-back (below) ports the
  mascot, and the PassBlock OUT goes away together with that Tentacles OUT; nothing else
  changed for that set.

(An earlier version of this note put the r8 refusal in seed 46064 for certain. That was not
established.)

What is left, ranked (`FFB_FAST_OUT_DETAIL=1`):

- **forced2:**
  - TrapDoor (seed 46653, `mascot [8, 0]`: the mascot branch).
  - Tentacles (seed 46408, PASS_BLOCK; mascot, single-die skill or Pro).
  - EndPassing on `UseReRoll true` (seed 46064).
  - Jump (seed 46130, star lane).
  - PassBlock old state (fast-core lane).
- **inducement:** TrapDoor (seed 40607, `mascot [0, 8]`: the mascot branch again).

So one change, the mascot offer for a non-acting player's roll (Trap Door, Tentacles), would
clear three OUTs across the sets.

Engine self-play (`--legal-engine-selfplay`, `f1_matchups18`, random): 720 games, 155,505
decisions, 0 differences, 698 over, 22 class B, 0 class A. This is the same as r7.

Speed (`--speed --verify-fastpath`, lineman v lineman, seeds 1-20). The machine was shared
with two other lanes' fast-bench runs.
- apply 290.8 ns, against 230.9 in r7.
- engine 128,215 ns, against 113,271 in r7.
- ratio 440.9.
- fastpath 87.5 %, 0 mismatches.
- `Position` stays at 4,520 bytes.

Both the engine side and the fast side are slower under the load. LIME and Tentacles add
nothing to the lineman path.

## 12-27 The Team Mascot for a non-acting player's roll, the rock on a chainsaw or Ball & Chain player (start lane, eighth hand-back)

- **The Team Mascot offer for a non-acting player's roll** (Trap Door, Tentacles).
  - New `reroll::other_offer(pos, slot) -> Offer`. It is
    `ask_for_reroll_if_available_for(slot, action)` for an action no skill re-rolls:
    1. An unused single-die skill of the player gives `Unknown`.
    2. The team re-roll or the Team Mascot of the re-roll team (`team_offer_any`) gives
       `Asked`.
    3. Pro is listed for the acting player only.
  - The engine raises the mascot offer with the source "TRR", the same as a team re-roll
    (`re_roll_offer` :1004-1016). So the step records TEAM:
    - An accept that names the mascot spends it in `reroll::use_team`: the mascot roll (4 or
      more), then the new roll.
    - A bare accept with no team re-roll left finds none, and the roll stands.
  - `StepGettingEven` already did this. Trap Door and Tentacles had refused it.
  - Tests:
    - trap_door: named mascot 4 (escapes), named mascot 3 (falls), bare accept (falls, no die).
    - tentacles: the same three cases in a PASS_BLOCK window, plus a single-die skill
      (unported).
  - **Where this meets the star lane's `reroll::other_choice(pos, slot) -> Choice`** (single-die
    skill, then team, on its branch):
    - `other_offer` is the one function both steps call.
    - Its first term (the single-die skill → `Unknown`) is what `other_choice` decides.
    - At the merge, `other_offer` should call `other_choice` for that term and keep the
      team/mascot term (`team_offer_any`, recorded "TRR") and the Pro term as they are.
    - `trap_door.rs` and `tentacles.rs` need no change beyond that.
- **The rock on a chainsaw or Ball & Chain player** (`injury::handle_rock`; options2 goblin
  seeds 47042 and 47057, a Looney and a Fanatic among the targets).
  - The type's `armour_roll` is a plain `do_armor_roll`, so a chainsaw adds nothing.
  - The type places a failed armour prone, so `handle_injury` breaks a Ball & Chain player's
    armour first. He rolls no armour dice and no Dwarfen Grit. A stun becomes a knock-out, and
    a knocked-out chain player gets no apothecary (`evaluated_converting`, as for a fall).
  - Still refused:
    - Lucky Charm and the modification blockers (`ball_and_chain_props`).
    - An unused Dwarfen Grit on a rolled, broken armour.
  - The same function serves the stalling rock (`StepStallingPlayer`).
  - Tests:
    - `the_rock_takes_no_chainsaw_and_breaks_a_ball_and_chain_players_armour`.
    - `stalling_player::a_rock_on_a_ball_and_chain_or_dwarfen_grit_player`. It replaces the
      test that expected the Ball & Chain staller to be unported.
- **OUT detail** (bridge `unported_facts`): new arms for Tentacles (the re-roll terms of every
  Tentacles player and the mascot bits) and ThrowARock (the targets that are not plain).
- **EndPassing on `UseReRoll true`** (forced2 seed 46064, decision 337): still open. The
  PassBlock entry that this game was thought to reach afterwards does not show up any more (see
  the correction in the seventh hand-back).
  - The remaining forced2 OUTs are EndPassing and Jump; there is no PassBlock OUT now.
  - The fast core has no `command` arm for EndPassing; the engine's `handle_command` is
    `execute_step`. Why the engine's decision has EndPassing as the current step is not yet
    traced. That is the next item.

Runs: `D:/ffb_fast/runs_start/r9_*`, with `--threads 5 --cache D:/ffb_fast/cache2 --ledger`
and conversion key `f8b7266eced94a18`. There were 0 differences and 0 panics everywhere.

| Set | Games | OUTs (r8 → r9) |
|---|---|---|
| full | 13,612 | 0 → 0 |
| bias | 492 | 1 → 1 (BlockChainsaw) |
| skill_dir | 862 | 1 → 1 (Jump) |
| options | 1,000 | 1 → 1 (BlockChainsaw) |
| star | 6,560 | 19 → 19 |
| inducement | 200 | 1 → 0 (TrapDoor) |
| inducement_same | 20 | 1 → 0 (TrapDoor) |
| forced | 720 | 5 → 5 (PassBlock old state 3, InitSelecting 2) |
| forced2 | 760 | 5 → 2 (TrapDoor, Tentacles, PassBlock → 0; left: EndPassing, Jump) |
| options2 | 280 | 5 → 3 (ThrowARock 2 → 0; left: ApothecaryMultiple 2, DropFallingPlayers) |

- Self-play (`--legal-engine-selfplay`, 720 games): 155,505 decisions, 0 differences, 698 games
  over, 22 class B. This is unchanged from r8.
- SPEED (lineman, seeds 1-20, 100 reps): apply 139.2 ns, engine 69,606 ns, ratio 500.1,
  fastpath 87.5 %.
- Tests:
  - ffb-fast lib: 1448 passed, 4 ignored.
  - source_checks: 3.
  - ffb-fast-bridge: 99 passed, 5 ignored.
  - bridge_source_checks: 2.
  - ffb-fast-start: 6.
  - ffb-fast-io: 1.

## 12-27 EndPassing with a ball snatcher, the Re-record list (start lane, ninth hand-back)

**EndPassing with a ball snatcher** (forced2 seed 46064, decision 337).
- What happens in the game:
  - A PASS_BLOCK window is open. An away pass blocker moves, and home_04's Tentacles holds him;
    the Tentacles re-roll is declined.
  - The pass is then caught (CATCH, team re-roll accepted). The engine's stack is
    CatchScatterThrowIn (waiting), then ResetToMove(endPassing), then EndPassing.
  - EndPassing holds `playerId` = "home_04", the ball snatcher: the PLAYER_ID that the
    Tentacles path published.
  - So after the re-roll the fast EndPassing started with a snatcher set and refused. That was
    the "EndPassing on UseReRoll" OUT. The engine is not waiting in EndPassing; the command
    goes to the catch, and EndPassing then runs in the same apply.
- What the engine does with a snatcher (`step_end_passing.rs`):
  - :309-348 and :430 are the statistics (not held) and the interception's ball placement
    (already ported through `PH_SNATCHER_SET`).
  - :457-462 is the only rule effect: with a snatcher that is not "", the stored `catcherId`
    (if that player exists), not the player under the ball, is the catcher for the thrower's
    turnover check.
- Ported exactly that in `steps/end_passing.rs`. The snatcher refusal is removed.
- Tests:
  - New: `a_ball_snatcher_makes_the_stored_catcher_decide_the_turnover`. A team-mate catcher
    keeps the turn with the ball under an opponent; an opponent or no catcher ends it with the
    ball under a team-mate; without a snatcher the ball under an opponent ends it.
  - The snatcher line in `the_unported_branches_and_the_parameters` is gone.
- forced2: OUTs 2 → 1 (Jump).

Runs: `D:/ffb_fast/runs_start/r10_*`, with `--threads 5 --ledger --cache D:/ffb_fast/cache2`
and conversion key `f8b7266eced94a18`. There were 0 differences and 0 panics everywhere.
- OUTs:
  - full 0, bias 1, skill_dir 1, options 1, star 19
  - inducement 0, inducement_same 0
  - forced 5 (PassBlock 3, InitSelecting 2)
  - forced2 2 → 1 (Jump)
  - options2 3
- Every set other than forced2 is unchanged from r9.
- Tests:
  - ffb-fast 1449 + 4 ignored, source_checks 3.
  - bridge 99 + 5 ignored, bridge_source_checks 2.
  - start 6, io 1.
- SPEED: apply 154.5 ns, engine 82,618 ns, ratio 534.7, fastpath 87.5 %. The machine was
  shared.

**The forced set's 3 PassBlock "old player state" OUTs.**
- (a) Why the fast core re-enters there: each one is a re-entry after an earlier OUT in the
  same game, namely the StepInitSelecting CLIENT_PASS refusal (the parked thrower's throw).
  This lane does not have that port; it is the forced set's "InitSelecting 2". The star set's
  "InitSelecting 1" is probably the same; that was not checked.
- The m28 section of the integrated fast-core (`git show origin/fast-core:...`) says so:
  "the three forced PassBlock OUTs were re-entries after that refusal and are gone with it".
  m29 lists forced as LookIntoMyEyes 2 only, and those were ported in the seventh hand-back.
- So after the merge the forced set should have 0 PassBlock OUTs. The loader below is still
  needed for a re-entry inside a window for any other reason.

### Re-record list

Items that need the engine's side of a recording to carry more facts. Each one changes the slow
key (`view.rs`, `stack_convert.rs` or `cache.rs` are in `SLOW_FILES`; an engine edit is in the
engine group), so they should go in together, with one full re-record.

1. **The StepPassBlock window's instance fields** (refusal `runner.rs` :2534-2544, "PassBlock:
   the thrower's old player state is not in the stack JSON").
   - Engine fields (`step/mixed/pass/step_pass_block.rs` :54-63, none written by
     `json_fields`):
     - `old_acting_player_state: Option<PlayerState>`. Saved at :285 under
       PASS_BLOCK_KEEPS_OLD_PLAYER_STATE, restored at :205.
     - The dump-off window only (DUMP_OFF_PASS_BLOCK, :276-278, restored :185-201):
       - `old_acting_player: Option<ActingPlayer>`
       - `old_defender_id: Option<String>`
       - `old_target_selection_state: Option<TargetSelectionState>`
   - Reaching them: the bridge cannot. `GameState` keeps the stack private, and `dyn Step` has
     no Debug and no downcast. So this item needs one read-only engine accessor, which is
     outside this lane's rules (ffb-engine is not edited here). The proposal:
     - A `Step` trait method `fn bridge_fields(&self, _obj: &mut Map<String, Value>) {}`,
       defaulting to nothing.
     - `StepPassBlock` implements it with four keys:
       - `oldActingPlayerState`: the PlayerState id, or null.
       - `oldActingPlayer`: the ActingPlayer as `Game::to_json_value` writes `actingPlayer`, or
         null.
       - `oldDefenderId`: a string or null.
       - `oldTargetSelectionState`: as the field model writes it, or null.
     - `GameState::step_stack_bridge_json()` returns those objects in the order of
       `step_stack_json`.
     - Java's JSON and `json_fields` stay unchanged, so the engine's parity is not touched.
   - `stack_convert.rs` `raw_stack`: merge each step's bridge object into its JSON under one
     key `"_bridge"`. Recordings keep the step JSON as strings, so `cache.rs` needs no format
     change; the slow key moves because `stack_convert.rs` and the engine change.
   - `runner.rs`:
     - `pass_block_states` grows into a `pass_block_save(os, map)` that also reads `_bridge`:
       - `old_acting_state = PState::to_word(id)`
       - `old_acting` through the ActingPlayer conversion `convert.rs` already does for
         `Position::acting`, applied to the parsed object
       - `old_defender` as a slot through the SlotMap
       - `old_target` through the `TargetSel` conversion of `position_of`
     - `StackView::pass_block` carries the whole `PassBlockSave`.
     - `enter_view` writes it into `pos.pass_block`.
     - `compare_view` compares it whole, not only `states`: the newly loaded fields must be
       compared, not masked.
     - The refusal at :2534-2544 goes.
   - Test: an engine game held inside a window (forced, the PASS_BLOCK cells), loaded at every
     decision of the window, with 0 differences.
2. **MoveDodge: the Arm Bar dialog bit** (the 5 DECIDER mismatches of `--legal` skill_dir).
   - The decider at a MoveDodge that waits on the Arm Bar question needs to know whether the
     engine's dialog is open. Neither the position nor the step JSON says so.
   - Record per view: `game.dialog_parameter.map(|p| p.to_json_value(rules))`. Both are public
     in ffb-model, so no engine edit is needed.
   - `view.rs` `facts()` gets a `dialog: Option<Value>` field. `cache.rs` `ViewRec` gets
     `dialog: Option<u32>`, a string index like the step JSON, and `script_facts` reads it back.
   - The legal and decider code reads the dialog's id and its player.
3. **BlockRoll: the defender's-die dialog bit.** The same recorded dialog (item 2). At a
   BlockRoll whose dialog is the defender's die choice, the deciding coach is the defender's.
4. **ApothecaryMultiple: the keyword question** (OUT "ApothecaryMultiple.availableKeywordsMap
   is set", options2).
   - The step JSON writes `availableKeywordsMap` keyed by the index into `injuryResults`
     (`step_apothecary_multiple.rs` :959-964), and "-1" when the player has no result there.
     So the player of the open SELECT_KEYWORD question is not named.
   - The recorded dialog (item 2) names him: `show_getting_even_dialog(game, defender_id,
     keywords)`.
   - With it, `runner::loaded` can load the step waiting on the question: the player from the
     dialog, the keywords from the map.
5. **Skill-touch telemetry for the 19 invisible skills.** The ledger counts a skill only where
   the engine calls `ffb_model::skill_touch` (`cache.rs` :611-639, :921-949). Passive skills,
   and skills read outside the touch hooks, stay at 0 even when they are played. Two ways:
   - (a) A `skill_touch::touch(SkillId)` at each read site of those skills in the engine group
     (ffb-model / ffb-mechanics / ffb-engine). This is the engine owner's edit, and the slow key
     moves with it.
   - (b) Bridge only: count them from the roll-modifier names of the report stream that a
     recording already keeps per interval. That needs no re-record, but only for skills that
     appear as a modifier.
   - (a) is the exact one. Do it with items 1-4 so there is one re-record.
6. **WeatherMage: the sum payload word** (legal lane q1, 12-27). `steps/weather_mage.rs` keeps
   the 2d6 sum in `e.p[SUM]` so that `legal()` lists only the weathers the dialog offers
   (`weather_mage::offered`). The engine's step JSON has no sum field, so a loaded WeatherMage
   step has the word at 0 and `runner.rs` `compare_view` masks it (`p[weather_mage::SUM] = 0`).
   - Once the recorded dialog of item 2 lands (fast-core's re-record), load the word from it:
     the `DialogSelectWeatherParameter` that the engine's step opens carries `options` (weather
     name to a roll value, the weathers the sum offers), so `runner::loaded` can set
     `e.p[SUM]` from it (or set the offered bitset straight from the names).
   - Then the mask in `compare_view` goes, and the word is compared like every other.
   - Until then a WeatherMage loaded from a view lists ACKNOWLEDGE plus all weathers (the
     `None` arm of `offered`), as before q1.

### What `legal.rs` must list for Look Into My Eyes (audit lane; legal.rs is not edited here)

1. **The declaration.**
   - `act::ACTIVATE` with `a` = the player's slot and `b` = `PlayerAction::LookIntoMyEyes as
     i16`, the bare form (there is no composite target form).
   - Only for a player who has `SkillId::LookIntoMyEyes`.
   - This needs two edits:
     - `PlayerAction::LookIntoMyEyes` in the declarable list (next to `BalefulHex`, about line
       1097).
     - `PlayerAction::LookIntoMyEyes => SkillId::LookIntoMyEyes` in `skill_action_skill`.
   - The fast core turns the declaration into MOVE plus a dispatch with forceGoto (like Baleful
     Hex). So it is a "tried" declaration (`try_kind`), as the other skill declarations are.
2. **The re-roll offer.**
   - When: the step `LookIntoMyEyes` waits with `reRolledAction` = "Look Into My Eyes" and a
     source set, after a failed d6.
   - What: the answers of `rerolls()`, which are `DECLINE_RE_ROLL`, the bare `USE_RE_ROLL`, and
     the named sources (TEAM_RE_ROLL, DRIVE_BONUS, TEAM_MASCOT, the Pro compositions, the
     players' skill sources).
   - The default arm (`_ =>`) lists them today, so this already holds. A dedicated arm must keep
     them.
3. **The information dialog.**
   - When: the step `LookIntoMyEyes` waits with `PH_ACK` (phase bit 1). That is after every
     leave that is not an end (no skill, a used skill, the skill marked used before the
     dialog).
   - What: `act::ACKNOWLEDGE` (`l.try_kind(act::ACKNOWLEDGE, 0, 0)`).
   - The step takes any command there, as the engine's dialog does. ACKNOWLEDGE is the command
     the whitelist in `steps/mod.rs` lets through to it, and the default arm does not list it.
   - With PUSH_SELECT the answer pushes the Select sequence; otherwise it is the next step.
4. **InitLookIntoMyEyes never waits.** It needs nothing.

The same gap exists for the Tentacles re-roll. The `Shadowing | Tentacles` arm (about line
1737) lists only `SHADOW_CHOICE`. A Tentacles step that waits on its re-roll offer (`usingTentacles`
1, `reRolledAction` "Tentacles") needs the answers of `rerolls()` too. `about()` already holds
the Tentacles player as the defender.

## How to reproduce

```
python -I docs/fast/tools/gen_coverage_matchups.py D:/ffb_fast/runs/matchups
fast-bench --diff --matchups D:/ffb_fast/runs/matchups/bias.txt --agent both --threads 4 --coverage-bias 1 --ledger --out D:/ffb_fast/runs/cov_bias
fast-bench --diff --matchups D:/ffb_fast/runs/matchups/skill_dir.txt --agent both --threads 4 --ledger --out D:/ffb_fast/runs/cov_skill
fast-bench --diff --matchups D:/ffb_fast/runs/matchups/options.txt --agent both --threads 4 --ledger --out D:/ffb_fast/runs/cov_options
fast-bench --diff --matchups D:/ffb_fast/runs/matchups/star.txt --agent both --threads 4 --ledger --out D:/ffb_fast/runs/cov_star
fast-bench --diff --matchups D:/ffb_fast/runs/matchups/inducement.txt --agent both --threads 4 --coverage-bias 1 --inducement-cash 2000000 --ledger --out D:/ffb_fast/runs/cov_inducement
fast-bench --diff --matchups D:/ffb_fast/runs/matchups/inducement_same.txt --agent both --threads 4 --coverage-bias 1 --inducement-cash 2000000 --hire-same-star --ledger --out D:/ffb_fast/runs/cov_inducement_same
fast-bench --diff --matchups D:/ffb_fast/runs/matchups/full.txt --agent both --threads 4 --ledger --out D:/ffb_fast/runs/cov_full_ledger
fast-bench --ledger-merge D:/ffb_fast/runs/cov_bias,... --out D:/ffb_fast/runs/cov_merge.txt
```

Matchup syntax: `HOME[+star.X][@dir] AWAY[+star.Y][@dir] A-B [opts=k=v,..]`. A name ending in
`_sk` loads from `data/teams_skills/bb2025`, `_st` from `data/teams_stats/bb2025`, `@dir` from
a directory under the repository root; `opts=` sets game options on top of the harness baseline.
Plain lines are the old jobs: same game, same cache path and identity.

**Correction (12-26): until 12-26 the `_sk` / `_st` rule above held only on a line that also had
a star, options or `@dir`.** A line with none of them was a plain job built by
`harness::new_oracle_game`, which reads `FFB_TEAMS_DIR` (data/teams) whatever the name and
silently fell back to the lineman team for a squad name. So the 32 plain squad lines of
`skill.txt` (320 of its 431 games per agent; the 12 star lines were fine), the two squad cells of
`forced.txt` (80 games) and the Pile Driver cell of `options.txt` (10 games) played lineman v
lineman in every differential run before 12-26; the skill set's results below and the "2 OUTs"
of the 12-25 runs are mostly lineman games. The inducement and option cells with `opts=` or run
with `--inducement-cash` were not affected (not plain), nor bias, star and full (race names the
harness finds). Since 12-26: the skill set is `skill_dir.txt` (the squad directory named on
every side without a star), `forced.txt` and `options.txt` name the directory too, the runner
treats a `_sk` / `_st` name as not plain (`jobs::Side::is_plain`), and every game fails loudly
when a side whose name is not `lineman` is fielded as the lineman fallback
(`jobs::not_the_fallback`).

## Results per set

| set | cells | games | decisions | native % | differences | panics | stopped | top hand-backs |
|---|---|---|---|---|---|---|---|---|
| bias (`--coverage-bias 1`, 123 mirrors) | 123 | 492 | 339,903 | 97.95 | 0 | 0 | 8 | SecureTheBall activation 4,580; Mvp PlayerChoice 968; ApplyKickoffResult 708 (+348 players at coordinates, 158 PlayerChoice) |
| skill (`_sk`/`_st` mirrors + star hire) | 44 | 862 | 641,730 | 99.94 | 0 | 0 | 5 | chomped players on the field 275; DropFallingPlayers 17; InitSelecting 17 |
| options (one option off its default per cell; 12-25 re-run `cov_options_r2`, confirmed on the final code by `cov_options_r3`, the bomb options, `allowBrawlerOnBothBlocks` and `swoopDistance` held) | 50 | 1,000 | 762,126 | 98.88 (was 85.56) | 0 | 0 | 8 | DropFallingPlayers 7,447 (Saboteur, 7,434 of them in the 8 stopped games); Foul 279 (foul_unheld options); InitInducement 51; KickoffScatterRollAskAfter 44; Referee 43; bombardier SPP (SpecialEffect / bombForSpp) ~130 |
| star (all bb2025 cells of starjobs w1-3) | 1,640 | 6,560 | 4,994,937 | 99.82 | 0 | 0 | 68 | chomped players 2,333; DropFallingPlayers 727; kegHit injury 707; Apothecary 626; tracked skill enhancement 554 |
| inducement (bias 1, 2,000,000 cash; 12-25 re-run `cov_inducement_r4` on the final code, was 115,757 decisions, 87.04 %, **78** differences) | 10 | 200 | 149,218 | 82.74 | 0 | 0 | 20 | DropFallingPlayers 19,267 (Saboteur, almost all in the 18 Saboteur-stopped games); SecureTheBall 1,618; UseInducement 805; Foul 553; WeatherMage 397; Wizard 378; Bribes argue state 372; Mvp PlayerChoice 360 |
| inducement_same (+ `--hire-same-star`) | 1 | 20 | 14,177 | 93.22 | 0 | 0 | 0 | SecureTheBall 207; foulForSpp injury 181; UseInducement 80 |
| full matrix (`full.txt`; 12-25 re-run `od12_final` on the final code, was 213 hand-backs) | 3,403 | 13,612 | 10,310,090 | 100.00 (0 hand-backs) | 0 | 0 | 123 | none |

The full matrix gives the verdicts of f91789c5c unchanged: 13,612 games, 10,310,090 decisions,
213 hand-backs, 0 differences.

"stopped" games are the random agent's no-progress stops (1000 decisions on one state, mostly
the Juggernaut / Saboteur / Kaboom / Safe Pass `UseSkill` loop); 4 star games ended with "the
engine has no prompt and the game is not finished". Neither is a difference.

## The one difference: the Team Mascot use after half time (78 games) — fixed 12-25

Fixed on the port branch (the half-time refresh of the mascot bit); the 12-25 re-run of the
inducement set (`cov_inducement_r2`) has 0 differences. The record below is kept as it was.

All 78 games of the inducement set (no other set) differ in one way: at the first decision of
the second half the fast core's `TurnData.inducements` lacks bit `ind::MASCOT` (value 8,
104 vs 96) for every team that bought a mascot. The old engine gives the conditional re-roll
inducements back at the start of each half (`mechanic/bb2025/state_mechanic.rs`, `start_half`:
"resets inducements (conditional re-rolls) at half <= 2"); the fast core does not refresh the
bit. Not fixed here (rules belong to the port branch).

First difference, `human_sk v human_sk agent=heuristic seed 40601 decision 259`
(re-run: `FFB_FAST_TRACE=257-259 FFB_COVERAGE_BIAS=1 FFB_INDUCEMENT_CASH=2000000 fast-bench
--diff --matchups human_sk:human_sk --seeds 40601-40601 --agent heuristic --threads 1`):
decision 258 is `UseInducement bribes` at `endTurn` with `newHalf: true`; at 259 (`TeamSetup`)

```
turn data home: engine TurnData { ..., flags: 2, inducements: 104, ... chefs: 1, bribes: 1, bribes_used: 1, ... }
              | fast   TurnData { ..., flags: 2, inducements: 96,  ... }
turn data away: engine inducements: 104 | fast inducements: 96
```

Seeds (agent h = heuristic, r = random), first differing decision in `cov_inducement/summary.txt`:
human_sk mirror h 40601 40602 40603 40605 40606 40608 40610; snotling_sk mirror h 40621-40629,
r 40622 40623 40625 40626 40627 40629; human_sk v orc_sk h 40631 40635
40639 40640; halfling_sk v snotling_sk h 40641-40646 40649, r 40641 40643 40644 40648 40649
40650; dwarf_sk v elf_sk h 40651-40658 40660, r 40651-40660; goblin_sk v chaos_dwarf_sk h and r
40691-40700. The ogre_sk, necromantic_sk, khemri_sk and vampire_sk cells have no difference.

## Ledger zeros (all runs merged)

`fast-bench --ledger-merge` over the seven runs above (`D:/ffb_fast/runs/cov_merge.txt` and
`.tsv`). A row is native when the decision interval it was counted in was played by the fast
core, handed back when the interval went back to the old engine; "zero" = never native.
Denominators: bb2025 rows of `java_step_dispatch.tsv`, `RULESET_SKILL_NAMES` (bb2025), the
"read live" options of `options.md`, `data/star_players/bb2025.json`,
`data/inducements/bb2025_inducements.json`, prayers 1-16, kick-off results 2-12.

| kind | denominator | native | never reached | reached, all handed back |
|---|---|---|---|---|
| step | 178 | 132 | 9 | 37 |
| skill | 176 | 131 | 30 | 15 |
| option (off its default) | 103 | 41 | 55 | 7 |
| star | 63 | 63 | 0 | 0 |
| inducement | 17 | 0 | 16 | 1 (see the note) |
| prayer | 16 | 0 | 0 | 16 |
| kick-off result | 11 | 11 | 0 | 0 |

Steps never reached (9): the Kick Team-Mate chain (`INIT_KICK_TEAM_MATE`, `KICK_TEAM_MATE`,
`KICK_TM_DOUBLE_ROLLED`, `END_KICK_TEAM_MATE`), `INIT_LOOK_INTO_MY_EYES`, `LOOK_INTO_MY_EYES`,
`MULTI_BLOCK_FORK`, `QUICK_BITE`, `TREACHEROUS`.

Steps reached but always handed back (37): the pregame steps `INIT_START_GAME`, `WEATHER`,
`PETTY_CASH`, `SPECTATORS`, `BUY_INDUCEMENTS` (played before the first decision: engine total
only); the inducement steps `WIZARD` 434, `WEATHER_MAGE` 437, `THROW_A_ROCK` 30, `PRAYER` 540;
the star / special actions `AUTO_GAZE_ZOAT` 123, `WISDOM_OF_THE_WHITE_DWARF` 131,
`RAIDING_PARTY` 100, `NEXT_STEP_AND_REPEAT` 100, `THROW_KEG`/`END_THROW_KEG` 73,
`BALEFUL_HEX` 61, `THEN_I_STARTED_BLASTIN`/`END_...` 53, the Furious Outburst chain 25 each,
`BLACK_INK` 24, `ALL_YOU_CAN_EAT` 20, `CATCH_OF_THE_DAY` 8; `BLITZ_TURN` 268, `HAIL_MARY_PASS`
55, `KICKOFF_SCATTER_ROLL_ASK_AFTER` 44; and the small ones `APOTHECARY_MULTIPLE` 6, `PRO` 5,
`BLOCK_ROLL_MULTIPLE`, `DAUNTLESS_MULTIPLE`, `FOUL_APPEARANCE_MULTIPLE`, `DISPATCH_DUMP_OFF`,
`DOUBLE_STRENGTH` 3 each, `PILE_DRIVER`, `DROP_ACTING_PLAYER` 2 each.

Skills never touched (30): Accurate, the five stat increases, BreakTackle, BugmansXXXXXX,
Cannoneer, Claw, DirtyPlayer, Drunkard, ExtraArms, FrenziedRush, Fumblerooski, IllBeBack,
Incorporeal, Insignificant, Kick, Leader, QuickBite, ShotToNothing, SlashingNails,
SteadyFooting, StripBall, StrongArm, SwiftAsTheBreeze, Taunt, TwoHeads, WhirlingDervish (a
skill touch counts only where the engine asks for the skill, so passive skills such as the stat
increases, and skills read outside the touch hooks, stay at zero even when fielded).
Touched but only in handed-back intervals (15): ExcuseMeAreYouAZoat 246, MightyBlow 148,
GoredByTheBull 111, TastyMorsel 56, ASneakyPair 33, ViciousVines 28, PileDriver 17,
MasterAssassin 13, LethalFlight 11, StarOfTheShow 8, KickEmWhileTheyReDown 6,
StrongPassingGame 6, EyeGouge 4, TheFlashingBlade 2, BoundingLeap 1.

Options: never off their default (55): the 47 `inducement*Cost`/`*Max` numbers, `rulesVersion`,
`turntime`, `maxPlayersOnField`, `maxPlayersInWideZone`, `minPlayersOnLos`, `mvpNominations`,
`overtimeKickOffResults`, `inducementDummy` (the options set flips the booleans and a few
values only). Off their default but always handed back (7): `allowBrawlerOnBothBlocks`,
`swoopDistance` and the five bomb options (`bomberPlacedProneIgnoresTurnover`,
`bombTeamMateKnockDownCausesTurnover`, `bombUsesMb`, `catchWorksForBombs`,
`bombBouncesOnEmptySquares`): the fast core refused them. (12-25: no longer refused: the four
bomb options that change bb2025 play and `allowBrawlerOnBothBlocks` are option bits, `opt::*`,
`swoopDistance` is `Scalars::swoop_distance`, and `bombUsesMb` changes nothing in bb2025, the
modifier sets ignoring `set_use_all`. The merged ledger above predates this.)

Prayers: all 16 results rolled (20-42 each), all handed back (the `Prayer` step is not ported).

Prompts never native (29 of 84 kinds), largest: `SkillUse Saboteur` 16,018 (mostly the random
agent's no-progress loop), `UseInducement` 977, `WizardSpell` 434, `InformationOkay` 267,
`SelectWeather` 220, `SkillUse Bullseye` 213, `SelectSkill` 154, `BlitzBlockSkill` 137,
`RaidingParty` 100, `BlastinTarget` 63, `SkillUse KrumpAndSmash` 53, `FuriousOutburstSquare`
50, `SkillUse CrushingBlow` 44, `SkillUse SavageMauling` 36, `SkillUse LoneFouler` 20, and
`SkillUse` BlastIt, DwarvenScourge, FuryOfTheBloodGod, MasterAssassin, OldPro,
PutridRegurgitation, Ram, Slayer, StarOfTheShow, StrongPassingGame, `PickUpChoice`,
`MultiBlockTargets`, `BlockRollsForTargets`, `ReRollForTargets` (1-11 each).

Reports never native (32 of 123 ids), largest: `prayerRoll` 540, `weatherMageRoll`/`Result`
437, `wizardUse` 434, `biasedRef` 394, `inducement` 1,247, `kickoffSequenceActivations*` 941,
`penaltyShootout` 160, `riotousRookies` 100, `raidingParty` 100, `thrownKeg` 77,
`balefulHex` 62, `chompRoll`/`chompRemoved` 99, `thenIStartedBlastin` 53, `saboteurRoll` 52;
`fanFactor` and `freePettyCash` appear in the pregame only.

Note on the inducement row: it counts the `inducement` report's `inducementType` (an
inducement being used), which names only `extraTeamTraining` 862, `wanderingApothecaries` 360
and `mortuaryAssistant` 25 in these runs; the other inducements report through their own
reports (`wizardUse`, `weatherMageRoll`, `biasedRef`, `throwAtPlayer`, `prayerRoll`, ...) and
steps, listed above, and purchases are not itemised by any report. So the inducement zeros say
"no report of this type", not "never bought". Itemising purchases is open.

## Cache v2 (branch `fast-core-cache`)

A recording now survives changes to the fast core. Two keys (`build.rs`, `cache.rs`):

- **The slow key** (in the recording's path `KEY16/...` and identity) covers only the engine's
  side: the engine group (ffb-model, ffb-mechanics, ffb-engine, ffb-protocol, ffb-parity,
  ffb-client: sources, manifests, build scripts), `data/`, `Cargo.lock`, the root manifest,
  the bridge's manifest and `build.rs`, the bridge files that build the games and read the
  engine (`harness.rs`, `jobs.rs`, `view.rs`, `stack_convert.rs`, `cache.rs`, as text without
  their test module), the compiler, target, profile and features, and the engine's `FFB_*` /
  `PARITY_*` environment (`FFB_FAST_*` left out; paths inside the checkout written relative to
  it). Nothing of `crates/ffb-fast`, nothing of `convert.rs` / `codec.rs` / `runner.rs`. Text is
  hashed with CRLF read as LF, so checkouts with other line endings agree.
- **The conversion key** (stored inside the recording) covers what `convert.rs` makes of the
  engine's game and the recording stores: `convert.rs`, `codec.rs`, `enum_maps.rs` and the
  fast-core types they name, to the closure (`state.rs`, `board.rs`, `players.rs`, `props.rs`,
  `enums.rs`, `geom.rs`, `pstate.rs`, `lib.rs`, the crate manifest), and the trap-door / named
  re-roll constants.

What a recording holds, in engine terms: game over, dice counts, the agent's action, the apply
result, the step stack as the engine's JSON, the collections stream, the pushback lock, the
coaches' settings, and per interval the engine's step runs, skill touches, prompt and reports
(raw report JSON) plus the pregame's. In fast-core terms (the conversion key's): slot maps,
converted positions and their tables (`codec.rs`), the kick-off check. The step JSON is still
turned into fast-core entries at replay by the build's own code.

How a run uses it (`cache_run.rs`):

- same slow key, same conversion key: **hit**, only the fast core plays;
- same slow key, other conversion key (a change of `convert.rs`, `codec.rs` or a position
  type): **reconverted**: the engine plays the recorded actions again (no agent; the step JSON,
  collections and settings come from the recording), the build converts its game, and every
  dice count, game-over answer, side and apply result is checked against the recording (any
  difference is a miss, played live and recorded again). The new conversion is stored when the
  game ran without a difference, so the next run is a hit;
- otherwise a miss: played live and recorded.

`--ledger` now goes through the cache: the coverage ledger counts the recorded engine work of
each interval with the replay's native decisions (`ledger::account`, shared with the live
ledger game).

Confirming: `--cache-confirm` plays every game answered from a recording live as well and
compares the ledger and the engine's answers state by state (dice counts, actions, apply
results, step JSON, collections, settings, the interval's work; hash-ordered JSON lists sorted).
Any disagreement is counted in `CACHE ... mismatches=` (the live verdict is kept) and printed on
stderr. Without it a replay that ends with a difference is still confirmed live. The `CACHE`
line now also shows `conv=`, `reconverted=` and `engine_side_pct=` (hits + reconverted).

Checked on this branch (`--threads 2`, cache `D:/ffb_fast/cache_v2`, runs under
`D:/ffb_fast/runs_cache/`):

| run | what | games | hits / reconverted / recorded | OUTs | differences | wall s |
|---|---|---|---|---|---|---|
| skill_record | live, recorded | 862 | 0 / 0 / 862 | 17 | 0 | 259.9 |
| ind_record | inducement_same, recorded | 20 | 0 / 0 / 20 | 611 | 0 | 7.5 |
| skill_rules_change | harmless change to `ffb-fast/src/rules.rs` | 862 | 862 / 0 / 0 | 17 | 0 | 7.1 |
| ind_rules_change | same | 20 | 20 / 0 / 0 | 611 | 0 | 0.2 |
| skill_confirm | `--cache-confirm` | 862 | 862 hits, confirmed 862, mismatches 0 | 17 | 0 | 250.4 |
| ind_ledger_cache | `--ledger --cache` (ledger.tsv identical to the live `--ledger` run) | 20 | 20 / 0 / 0 | 611 | 0 | 0.3 (live 3.9) |
| skill_ledger_cache | `--ledger --cache` (ledger.tsv identical to `cov12_skill_final`) | 862 | 862 / 0 / 0 | 17 | 0 | 9.7 |
| skill_state_change | harmless change to `ffb-fast/src/state.rs` (conversion key moves) | 862 | 0 / 862 / 0 | 17 | 0 | 125.1 |
| skill_state_change2 | the run after it | 862 | 862 / 0 / 0 | 17 | 0 | 7.4 |
| ind_state_change | same change | 20 | 0 / 20 / 0 | 611 | 0 | 3.5 |

The full matrix cold (record) and warm (hit) wall times are still to be measured. A hit costs
about 1/35 of a live game on the skill set (7.1 s vs 259.9 s), a reconvert about 1/2 (125 s).

Unit tests: `a_recording_of_another_conversion_is_converted_again` (a re-run that leaves the
recording is a miss), `a_ledger_game_from_a_recording_counts_as_the_live_one`,
`confirm_finds_a_recording_that_is_not_the_engine` (a changed interval step count passes a plain
replay and is a mismatch under confirm), `the_keys_cover_the_engine_side_and_the_conversion_apart`.

Adopted on `fast-core` 12-25 (with the merged inducement branch): build.rs, cache.rs,
cache_run.rs and fast_bench.rs copied whole, ledger.rs hand-merged (the interval/accounting
refactor plus the inducement branch's itemised rows `set_counts` / `inducement_rows` /
`ledger_id`). One addition to `cache.rs`: the itemised inducement rows (bought and used, read
from the inducement sets, not from reports) are kept in a recording as reports named
`INDUCEMENT_ROW` with the ledger id as their JSON, and `engine_work` turns them back into
`inducement` rows, so a `--ledger --cache` run counts them as the live ledger game does. New
cache dir `D:/ffb_fast/cache2`; the old-format key dirs under `D:/ffb_fast/cache` deleted.
fast-core-ind had made the same addition its own way (`ledger::INDUCEMENT_ROW` "~inducementRow",
read back by `ledger::report_rows`); at its third merge (12-26) fast-core's form was kept: the
rows are computed and sorted in `cache.rs` (the slow key's file), `ledger.rs` only counts them
and is in neither key, so ledger's duplicate `set_counts` sort and its report arm were dropped.

## Cache

Plain matchup lines keep their cache path (`KEY16/HOME-AWAY/AGENT-SEED.rec`) and identity
(`key|home|away|agent|seed`); a line with a star, a directory or options gets
`HOME-AWAY~TAG` (FNV-1a of the spec) and the spec appended to the identity (unit test
`a_plain_job_keeps_its_recording_and_a_spec_job_lies_apart`). Checked on the full matrix with
this branch's binary: a recording run into a fresh directory (`--cache D:/ffb_fast/cache_runs`,
`cov_full_record`: 13,612 recorded, verdicts as above) and then `--cache-only`
(`cov_full_hit`): hits 13,612, hit_pct 100.00, the same verdicts, 90.6 s.

The recordings under key `c7c71e05af2d7d78` in `D:/ffb_fast/cache` (made by the `fast-core`
worktree's binary) are not hit from the `ffb-fast-runs-wt` worktree, before or after this
change: the build key hashes the raw bytes of the keyed source files, and the two worktrees
check those out with different line endings (CRLF here, LF there; git sees no change), and the
runtime key holds `FFB_TEAMS_DIR`, a path inside the worktree. The same binary of the
`fast-core` worktree still hits them (`one.txt`: 2 of 2).
