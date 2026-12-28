# Fast BB2025 core: certification report (m36, 2026-12-27)

This report is for sign-off. It says what was compared, how, what came out, what is not
covered, and how fast the fast core is. The machine-readable record is
[`docs/fast_cert_manifest.json`](../fast_cert_manifest.json); the run-by-run detail is in
[COVERAGE_STATUS.md](COVERAGE_STATUS.md) ("m36" and the sections below it) and
[SPEED.md](SPEED.md).

**Build certified:** `D:/ffb_fast/m36.exe` (`fast-bench`, profile `fast`), frozen from branch
`fast-core` at the commit named in the manifest.
**Oracle:** the existing Rust engine in the same tree (`crates/ffb-engine`, last changed by
`ffe455631`, a behaviour-neutral accessor change). Java was never run (decision N6), so there
is no Java figure anywhere in this report.

## 1. What "parity" means here

The fast core (`crates/ffb-fast`) is a second BB2025 simulation. It is at parity with the
existing engine when, for the same teams, options, seed and actions:

- the same dice are drawn in the same order, on both random streams;
- the game stops for a decision at the same moments, with the same prompt;
- the state at every decision is the same, field by field.

"The state" is the fast `Position` (players, board, ball, turn data, scalars, the step stack
with every step's fields, the open dialog and prompt) built from the existing engine at every
decision (`ffb-fast-bridge/src/convert.rs`) and compared with the fast engine's own
(`runner::compare_view`). Nothing in that comparison is skipped, masked or inferred any more
(m34 removed the last five skipped fields and three inferences). A field the fast state has
no home for makes the bridge refuse the game (an "OUT"), never pass it silently.

Each set is played by the differential runner (`fast-bench --diff`): one process, both
engines, one agent choosing on the existing engine's state, the action applied to both. The
slow engine's side is recorded once per source key (`--cache D:/ffb_fast/cache2`) and replayed
in later runs; a recording is decoded and compared at the time it is made.

## 2. Coverage and results

Eleven sets, both agents (random and the scripted heuristic agent), 24,966 games, 18,814,890
decisions, all played from the cache on the frozen build:

| set | what it holds | games | decisions | differences | OUTs | panics | stops |
|---|---|---|---|---|---|---|---|
| full | every BB2025 roster against every roster (the matrix) | 13,612 | 10,310,090 | 0 | 0 | 0 | 123 |
| star | every one of the 63 star players, hired | 6,560 | 4,994,937 | 0 | 0 | 0 | 68 |
| options | the game options flipped | 1,000 | 762,361 | 0 | 0 | 0 | 8 |
| skill_dir | squads fielding each skill | 862 | 655,604 | 0 | 0 | 0 | 38 |
| forced2 | forced rare actions with inducement cash | 760 | 534,282 | 0 | 0 | 0 | 15 |
| forced | forced rare actions | 720 | 497,443 | 0 | 0 | 0 | 8 |
| bias | the agent biased to rare actions | 492 | 339,903 | 0 | 0 | 0 | 8 |
| forced3 | more forced actions, inducement cash | 460 | 328,688 | 0 | 0 | 0 | 14 |
| options2 | options with inducement cash | 280 | 228,187 | 0 | 0 | 0 | 22 |
| inducement | inducement purchases | 200 | 149,218 | 0 | 0 | 0 | 20 |
| inducement_same | both teams hire the same star | 20 | 14,177 | 0 | 0 | 0 | 0 |

"Stops" are games the runner ends after 1,000 identical decisions: the existing engine's random
agent answers some skill prompts with the wrong skill and loops (section 3). Both engines agree
up to the stop.

**Coverage ledger** (what ran natively in the fast core, merged over the sets):

| kind | native / total |
|---|---|
| live BB2025 step kinds | 168 / 178 |
| BB2025 skills | 167 / 176 |
| options read on a live path | 102 / 103 |
| star players | 63 / 63 |
| inducements | 16 / 17 |
| prayers | 16 / 16 |
| kick-off results | 11 / 11 |
| prompt kinds never native | 0 of 88 |
| report kinds never native | 2 of 126 |

**Other checks on the frozen build:**

- *Legal actions* (`--legal`, skill_dir and full): every code the agents chose was in the list
  (0 misses), no listed code was refused by the existing engine (0 sound refused), 0 bad codes.
- *Legal-action oracle* (`--legal-oracle`, skill_dir): 655,160 lists compared with the list the
  existing engine accepts, code by code; 655,153 equal, 0 missing, 0 extra refused, 7 extra
  "unported" (a pass-move hand-off the fast list tries and cannot finish; counted, listed).
- *Dialog rule* (`--legal-dialog`, k1_scope, skill_dir, star slice 300): 0 listed codes outside
  what the Java client can send at the open dialog.
- *Engine self-play* (`--legal-engine-selfplay`, three sets of 720 games): every listed code put
  to the existing engine; 0 differences, 0 out of sync; 151,930 / 153,699 / 152,579 decisions;
  the two stops are JD-002 (section 3).
- *Fast paths* (`--speed --verify-fastpath`, lineman, a skill mirror, star games): every fast
  path answer equal to the machine's.
- *Unit tests* (debug and release): `ffb-fast` 1,514 passed (plus 3 source checks that keep
  allocations and strings out of the hot path), `ffb-fast-bridge` 109, `ffb-fast-io` and
  `ffb-fast-start` 10; 0 failed. The unit-test ledger
  (`UNIT_TEST_LEDGER.md`) maps the engine's own tests to fast tests.
- *Stand-alone start*: the full matrix played from two team specifications with no
  existing-engine object, 0 differences (run on m34; m35 and m36 changed no start code).

## 3. What is not covered

- **Never native in any set** (unit tests are their only proof):
  - steps: the Kick Team-Mate chain (`INIT_KICK_TEAM_MATE`, `KICK_TEAM_MATE`,
    `KICK_TM_DOUBLE_ROLLED`, `END_KICK_TEAM_MATE`) and `MULTI_BLOCK_FORK`, never reached; the
    pregame steps `INIT_START_GAME`, `WEATHER`, `PETTY_CASH`, `SPECTATORS`, `BUY_INDUCEMENTS`,
    which run before the first decision (the runner enters after them; the stand-alone start
    plays them and is compared at the first decision);
  - skills: the five stat increases (passive: no hook asks for them), Bugman's XXXXXX,
    Insignificant, Swift as the Breeze, Whirling Dervish;
  - the option `rulesVersion`, the inducement "prayers" as a purchase, two report kinds.
- **The one kept refusal:** a BuyInducements step with an inducement already in a team's set.
  The recording does not hold the set's per-inducement use. No set reaches it (0 OUTs).
- **The random agent's 123 stops** on `full` (324 over all sets, table above): the existing
  engine's `RandomAgent` answers the Juggernaut, Safe Pass, Saboteur, Kick and Kaboom skill
  prompts with `UseSkill { Block }`, and the game loops (on `options2`, 10 of the 22 stops are
  a setup the agent confirms again and again). Only random-agent games stop; the scripted
  agent's never do. The games agree up to the stop but what they would have covered after it
  is not covered. Fixing the agent is a change to the slow key and needs a re-record.
- **The 4 star games that end with no prompt** (necromantic+Gretchen v snotling+Ripper seed
  587; black_orc+Morg v chaos_troll+Bilerot 2311; chaos_troll+Grashnak v snotling+Morg 5643;
  nurgle+Guffle v goblin+Morg 7296): the same wrong-skill answer to the Bullseye prompt; both
  engines end with an empty stack (defect 3 below).
- **JD-002** (a recorded Java defect, `docs/JAVA_DEFECTS.md`): a foul on a prone Ball & Chain
  player reaches the Sneaky Git referee hook with no armour roll; Java throws, the Rust engine
  waits (behind `defect_fixes.referee_survives_missing_armour_roll`, default off), the fast
  core waits in the same state. Two engine self-play games stop there.
- **Three suspected defects of the existing engine** (reported, not fixed; the fast core
  follows the engine in each; none verified against Java by a run, since Java is not run):
  1. *The block re-roll decline does not show the dialog again.* After the attacker declines
     the team re-roll and the dice count is negative, Java re-runs `executeStep`, which shows
     the block dialog to the defender (`StepBlockRoll.java` bb2025 lines 192-196, 349-355). The
     Rust engine raises the right prompt but leaves `game.dialog_parameter` naming the
     attacker (`crates/ffb-engine/src/step/bb2025/block/step_block_roll.rs`
     `after_team_reroll_prompt`, line 433). Fast core: `crates/ffb-fast/src/steps/block_roll.rs`
     (`declined_half`, `PH_DEFENDER_DIE`) follows the prompt. Effect: a server routing by the
     dialog hands the defender's die to the attacker.
  2. *A stored pass result stands at the next pass.* `crates/ffb-engine/src/step/bb2025/pass/step_pass.rs`
     loads `pass_result` from the pass state (line 490) and evaluates a fresh roll only while
     it is unset (lines 713-714), so after a pass blocker's own pass the new die is drawn but
     the old result stands. Java evaluates on every fresh roll (`StepPass.java` bb2025 line
     222). Fast core: `crates/ffb-fast/src/steps/pass_steps.rs` `pass::run`, test
     `a_result_left_in_the_pass_state_stands`.
  3. *A skill answer for another skill ends the game with an empty stack.* At the Bullseye
     prompt of a team-mate throw, `crates/ffb-engine/src/step/bb2025/ttm/step_init_scatter_player.rs`
     `handle_bullseye` (lines 128-137) returns Continue for a skill that is not the offered
     one, and the stack then runs empty with no prompt. Fast core:
     `crates/ffb-fast/src/steps/init_scatter_player.rs` `bullseye_command`. A real client
     sends only the offered skill; the engine's random agent does not.
- **Stated limit: at most 8 zaps a game** (m37 round 11, an option gate). The fast state holds
  `players::ZAP_HELD` = 8 zapped players (the position may not grow). Only the wizard zaps, at
  most once per wizard bought; `inducementWizardsMax` has no maximum in the engine (default 1).
  A game that could zap a ninth time is refused at its start (`entry::zaps_possible`) and at the
  purchase that would go above 8; a converted position with more than 8 zapped players is
  refused at the drive end (`drive_end_unheld`). Every game with at most 8 wizards is inside it.
  `SEARCH_API.md` Guarantees states the same. (m37 r15: a converted position marked
  `drive_end_unheld` is now refused at entry, `entry::class_c`.)
- **Stated limit: a raising team is held up to 31 players; the board holds 32 per team** (m37
  r15, a size gate). The engine caps no team's size (`inducementMercenariesMax` has no maximum
  by default), the fast state has 32 slots a team, and a raise from the dead takes the slot
  after the team's players. A team that can still raise with 32 players is refused at entry
  (`entry::raise_unheld`); a hire or riotous rookies that would bring it to 32 are refused
  (`buy_inducements::remake_with`); a team above 32 is refused by the conversion
  (`SlotMap::of`), the start (`game_start::Slots::of`) and the hire (`add_player`). Tests:
  `entry::tests::each_gate_refuses_and_a_plain_game_passes`,
  `buy_inducements::tests::a_hire_that_fills_a_raising_team_is_refused`. Fired 0 times over
  every verification set (m37 lane T r15). `SEARCH_API.md` Guarantees states the same.
- **Hash-order sites**: `docs/fast/nondeterminism.md` lists the engine's iterations over hash
  maps that may reach dice or prompts; none showed in any run (the runs are repeatable), but
  they are not proved order-free.

## 4. Speed

One thread unless said; the existing engine timed on the same decisions in the same run
(`alone_mean`); `fast-bench`, profile `fast`; frozen m36 build. Other people's jobs shared the
machine during these runs, so each figure was taken back to back with m35 and the ratio is
the figure to read (SPEED.md "State at m36").

| measure | lineman v lineman | k1_scope (the search team) |
|---|---|---|
| fast apply per decision, engine-agent mix (`--speed`) | 133.1 ns (m35 in the same pair: 131.9) | 142.1 ns |
| existing engine, same decisions | 65,553 ns | 72,211 ns |
| **ratio** (existing / fast apply) | **493×** | **508×** |
| state copy (fork) | 44 ns | 43 ns |
| self-play decision with `legal()` (start + legal + pick + apply) | 10.5-11.9 µs | 12.1 µs |
| `legal()` per decision (`legal_hot_ns`) | 5.4-6.6 µs (m35 on a quiet machine: 4.5) | 7.3 µs (m35 quiet: 7.5) |

The fast engine is about 500 times faster than the existing engine at applying a decision.
With `legal()` (the full list of legal actions, each checked) a decision costs 10-12 µs, so
self-play runs at about 400 games a second on one thread.

Scaling (self-play decisions per second, lineman, m35 build; the cores are an i7-10700KF,
8 cores / 16 threads): 1 thread 119,125; 2: 223,525; 4: 426,520; 8: 674,820; 16: 891,996
(efficiency 1.00 / 0.94 / 0.90 / 0.71 / 0.47). Separate processes lose the same share as
threads (2 processes 0.87, 8 processes 0.74), so the loss above 4 threads is the hardware
(shared caches, hyper-threads), not the code. A PGO build (`docs/fast/tools/pgo_build.py`)
gives another 4-10 % (SPEED.md round 5).

**Targets not met.** The `legal()` targets of 3 µs (lineman) and 5 µs (k1_scope) per decision
are not met (table above). The reason: most of the list's time is trials, runs of a candidate
code on a copy to see whether the existing engine would accept it or stop at an unported
branch. A trial could stop at its first die (after that the code is accepted unless something
unported follows), but in the kinds that cost most the work after the die is injury,
apothecary, scatter and landing chains, and `Flow::Unported` is reachable from about 1,000
sites in them. So an exact exclusion of unported codes needs the run after the die; stopping
early would turn an exact list into one that only counts its unported codes. Reductions that
stay exact were taken instead (kick-off sets and team-mate throw squares by class, activation
masks, the throw's snapshot); SPEED.md rounds 4-5 and "State at m36" give the figures.

## 5. Search API

How a search copies, steps and hashes a fast game, starts one from two team specifications,
or enters a running game of the existing engine: [SEARCH_API.md](SEARCH_API.md).

## 6. What follows (F17) and the user's decisions

- **F17, replacing the existing engine for BB2025** (`FAST_CORE_SPEC.md` §14, §15 F17): the
  model view, the `GameEngine` adapter, the agents and tools on the fast engine, the server
  switch, shadow mode, and the gate that makes `fast` the BB2025 default. Not started.
- **Decisions for the user:**
  1. Sign-off of this certification (F14.4 is a GATE: "the user's word").
  2. The three suspected engine defects (section 3): fix in the existing engine (against Java)
     or keep; either way the fast core is changed to match and the sets re-recorded.
  3. The random agent's wrong-skill answers: fix (answer with the prompt's skill), which
     changes the slow key and needs one re-record of every set.
  4. The `legal()` targets: revise them to what an exact list costs, or accept an inexact list
     (unported codes counted, not excluded) for speed.
  5. Starting F17.
