# Standalone start of a fast-core game (F12.27)

Date: 2026-12-25. Branch fast-core-start, merged into fast-core on 12-25 (with the public Game
API, `SEARCH_API.md`, and the inducement purchase of fast-core-ind). Items P1-P10 of
`PREGAME_DESIGN.md`; the purchases (P11-P13) with their hires are played since 12-26.

**For a search: `ffb_fast_start::start_game(home, away, options, seed) -> Result<(Game, Slots), String>`**
returns the public `ffb_fast::game::Game` at the first decision; fork, apply and hash it as
`SEARCH_API.md` says. Mid-game positions come from the bridge (`search_api::game_at`).

`ffb_fast_start::start(home, away, options, seed)` makes the fast core's game of
`GameState::new_full_pregame(home, away, Bb2025, seed, options)` at its first decision, with no
existing engine involved: the teams are boxed, then the bb2025 start sequence (InitStartGame,
Spectators, Weather, PettyCash, BuyInducements) runs on the fast core's own steps, then on into
the kickoff sequence it pushes (coin toss first).

## API

```rust
use ffb_fast::dice::SeededDice;
use ffb_fast::machine::{Fx, Halt};
use ffb_fast::rules::{Action, Bb25};
use ffb_fast_start::{data25, start, start_game, TeamSpec};

// Team files: ffb_fast_io::team("human", "home", Path::new("data/teams")) (a TeamSpec).
let home = TeamSpec::lineman("home", "lineman");
let away = TeamSpec::lineman("away", "lineman");
// All the game's options, in order: the parity harness gives its base list, then a job's own.
let (game, slots) = start_game(&home, &away, data25::BASELINE_OPTIONS, 7)?;  // the search's form
let mut fx = Box::new(Fx::new());
let mut node = game.clone();
let status = node.apply_seeded(action, 42, &mut fx);   // ffb_fast::game::Status
// The parts form:
let mut g = start(&home, &away, data25::BASELINE_OPTIONS, 7)?;   // Result<Started, String>
// g.m: Machine<Action>, waiting at the first decision; g.ctx: Ctx<SeededDice> (position, dice,
// path); g.slots: player ids by slot, custom keywords, raise positions.
let halt = g.m.apply::<Bb25<SeededDice>>(&mut g.ctx, action, &mut fx);
```

- `ffb_fast_start::start_game(&TeamSpec, &TeamSpec, &[(&str, &str)], u64) -> Result<(Game, Slots), String>`:
  the public `ffb_fast::game::Game` (`SEARCH_API.md`) at the first decision. Test
  `game_start::tests::the_started_game_is_a_search_game` (same position and machine as
  `start`, equal hashes for the same seed, a fork steps apart from its source).
- `ffb_fast_start::start_in(.., seed, &mut Fx)`: `start` with the caller's effect buffer (the
  one its game goes on with; saves the buffer's allocation).
- `ffb_fast_start::start(&TeamSpec, &TeamSpec, &[(&str, &str)], u64) -> Result<Started, String>`;
  `Started { m: Machine<Action>, ctx: Ctx<SeededDice>, slots: Slots }`, the parts form;
  `Started::into_game(self) -> (Game, Slots)`.
- `ffb_fast_start::build(&TeamSpec, &TeamSpec, &Options) -> Result<Built, String>`: the position
  before the start sequence runs (status STARTING, turn mode START_GAME, every player a RESERVE
  in his reserve box), the sequence inputs (dedicated fans, purchase option bits) and the slots.
- `ffb_fast_start::Options::new(&[(&str, &str)])`: the stored options as `Game::new` + `set`
  hold them, read as the engine reads them (`is_option_enabled`, `get_int_option`, the factory
  defaults from `data25::OPTIONS`).
- `TeamSpec { id, roster: Option<u16>, roster_kept: bool, players: Vec<PlayerSpec>, rerolls,
  apothecaries, cheerleaders, assistant_coaches, dedicated_fans, team_value, treasury,
  special_rules }` (`roster_kept`: the engine's `Team.roster` is set, as `make_team` sets it for a
  team file and not for a drafted team; the inducement costs' roster reductions read it);
  `PlayerSpec { id, nr, pos: Pos::Roster(u16) | Pos::Lineman | Pos::Star(u16), extra_skills:
  Vec<(String, Option<String>)> }` (advancements by name and value, as the team file writes
  them); `TeamSpec::lineman(side, name)` is `make_lineman_team`, `TeamSpec::drafted(name, side)`
  is `make_team_from_roster`, `team.hire_star(side, squad, "star.x")` is `stars::apply_star`.
- `ffb_fast_io::team(name, side, &[dirs], star) -> Result<TeamSpec, String>`: `make_team`: the
  lineman names; else the first `<dir>/bb2025/team_<name>.json` (with the hired star); a missing
  or unreadable file gives the drafted team, an unknown roster the lineman team (serde_json
  only, no engine crate).
- Advancements: `game_start::with_advancements(proto, &[(skill, value)])` adds each skill not
  held yet, runs the stat increases (`raise_stat`: the bb2025 player modifiers) and reads the
  skill values of the whole list (Mighty Blow, Blood Lust, the secret-weapon penalty, Loner);
  `team::skill_by_name` is `SkillId::from_class_name` (tables `SKILL_EXACT`, `SKILL_PLUS`,
  `SKILL_KEYS`, `SKILLS` in data25).

## What is where (P1-P10)

| Item | What | Where |
|---|---|---|
| P1 | data25: the 30 bb2025 rosters, every position's player (team build and raise build), the raise positions per roster, the synthetic lineman, every option's kind and factory default, the option names, the CHAINSAW_TURNOVER values, the cost options of `minimum_inducement_cost`, the base options, the three server-revision switches the start reads. Generated from the engine's own loader and factories. | `crates/ffb-fast-start/src/data25.rs` (generated), `crates/ffb-fast-start/src/tables.rs` (row types), `crates/ffb-fast-bridge/src/start_gen.rs` (`fast-bench --gen-data25`; test `the_checked_in_table_is_current`) |
| P2 | Options as the engine stores and reads them | `crates/ffb-fast-start/src/options.rs` |
| P3 | Team specs and the team-file loader | `crates/ffb-fast-start/src/team.rs`, `crates/ffb-fast-io/src/lib.rs` |
| P4 | PlayerData, the TableX with the raise candidates and the Grants, built from data25 | `game_start.rs`: `player_data`, `raise_of`, `shared_players` |
| P5 | Slots: player ids by slot, custom keywords, id rank, raise positions | `game_start.rs`: `Slots` |
| P6 | Scalars and Pregame of the new game; the dugout boxing (home then away, list order, first free row of the reserve column, RESERVE) | `game_start.rs`: `build`, `option_bits`, `pregame` |
| P7 | InitStartGame (the game goes ACTIVE; both CLIENT_START_GAME taken as given) and the bb2025 StartGame sequence | `crates/ffb-fast/src/steps/init_start_game.rs` |
| P8 | Spectators (home d3, then away d3, on the dedicated fans in the entry payload) | `crates/ffb-fast/src/steps/spectators.rs` |
| P9 | Weather (two d6) and PettyCash (the TV difference, no dice) | `crates/ffb-fast/src/steps/weather.rs`, `petty_cash.rs` |
| P10 | BuyInducements `init`: the phase from petty cash, even CTV and the options; the first dialog (overdog spending, free cash + treasury, the cheapest inducement); `swap_team`; the leave with nothing bought (kickoff with the coin choice, the two inducement windows, Riotous Rookies, Prayers, bribes for Bribery and Corruption) | `crates/ffb-fast/src/steps/buy_inducements.rs` (`start`, `init_bits`; one step with the purchase since the merge) |

The option bits of the purchase step's `init` (INDUCEMENTS / USE_PREDEFINED_INDUCEMENTS, the
even-CTV treasury option, overdog spending) travel in the BuyInducements entry's `phase` high
bits (`INIT_*`), cleared when the step starts; the dedicated fans travel in the Spectators
entry's payload. No new state field, no codec change.

## The purchase seam

The purchase step is a no-op (DONE at once, the leave with nothing bought, no dialog) when:

- INDUCEMENTS is off, or USE_PREDEFINED_INDUCEMENTS is on; or
- the team values are equal, `freeInducementCash` is 0 (or unset) and
  INDUCEMENTS_ALLOW_SPENDING_TREASURY_ON_EQUAL_CTV is off (the defaults).

The lineman matchup is the second case. With different team values (every matrix pair but a
mirror), the step waits at the first team's purchase dialog (BUY_INDUCEMENTS); the fast core
plays BUY_NOTHING and a purchase that hires nobody (`act::BUY_INDUCEMENTS`, the inducement
round 2 of fast-core-ind). Since the merge (12-25) `buy_inducements.rs` is the one
StepBuyInducements: `start` (`init`, from this branch), the commands, `swap_team` and the leave
(from the inducement branch); `buy_inducements_start.rs` is gone.

Since the third inducement round's merge (12-26) the purchase hires too (stars, staff,
mercenaries with and without an extra skill), and the start builds what it reads as the bridge
does: the table's pre-game view `players::Hires` (each player's Intensive Training count, kind
and name; each roster position's hire candidate and riotous rookie with their counts; the
mercenary costs and the both-teams options; `game_start::hires_of`, from the generated
`PositionRow::{team_kind, team_trainable, hire_kind, hire, hire_trainable, rookie,
rookie_trainable}`, `RosterRow::positions` and `LINEMAN_TRAINABLE`), the pregame flag
`pg::BLESSING_OF_NUFFLE`, and `shared_players` is the fast core's table maker
(`players::set_remake`) for a table the pre-game remakes. So the standalone start plays
unequal team values with purchases and hires. What is missing for a game with purchases is on
the agent's side: the fast core has no action generator of its own for the purchase dialog
(the legal-action worktree's), and the parts of the purchase the fast core does not play
(`buy_inducements.rs` "Unported": a hire into a full team, a candidate with a custom keyword
the match lacks, a plague-ridden hire into a match without one, a Riotous Rookies value other
than 1, and the purchases' own refusals) hand back.

## Supported inputs

- bb2025 only; the lineman team, every team file of `data/teams/bb2025`, `data/teams_skills`
  and `data/teams_stats` (advancement skills and stat increases), a team drafted from a roster
  (a name without a team file, the harness's aliases), any of the 63 catalogue stars hired by a
  squad that may hire it.
- Any options (any key and value; the factory defaults and the engine's readings are generated).
- Refused (an `Err`): an advancement skill whose name `from_class_name` resolves but that is in
  no data file and none of the skill's own names (the alias table is read from the candidates,
  not parsed); an advancement with a Hatred or Animosity value (`canRerollSingleSkull`,
  `hasToRollToPassBallOn`: none in the squads); the hire gate (`FFB_INDUCEMENT_CASH` with
  `FFB_COVERAGE_BIAS` > 0: stars offered at the purchase prompt, the purchases are not ported);
  more than 32 players a team; values out of the fast core's ranges; a plague-ridden player in a
  revision without PLAGUE_RIDDEN_BLOCK_ONLY; a star not hireable by the squad (as the harness).
- Where the bridge reads a team: a plain job without options is `harness::new_oracle_game`,
  which reads `FFB_TEAMS_DIR` whatever the name, so a plain `human_sk` job is the lineman team
  in the engine and in the start alike (no `human_sk` file in `data/teams`). A job with a star,
  options or `@dir` builds its sides with `jobs::side_team`, which reads `_sk` from
  `data/teams_skills` and `_st` from `data/teams_stats`. The skill set's plain lines
  (`D:/ffb_fast/runs/matchups/skill.txt`) therefore play the lineman fallback in the existing
  differential runs too; `D:/ffb_fast/runs_start/matchups/skill_dir.txt` names the directory.

## Verification

Tables and the built position (bridge tests, `crates/ffb-fast-bridge/src/start_run.rs`):

- `the_checked_in_table_is_current` (`start_gen.rs`): `data25.rs` is what the generator writes now.
- `every_position_builds_the_bridges_player_data`: all 198 positions of the 36 bb2025 rosters,
  each as a team player and as a raise candidate, built from data25 = `convert::player_data` of
  the engine's player (keywords resolved against a match holding the roster's custom keywords).
- `the_built_position_is_the_bridges`: 42 matchups (lineman, and every team file against the
  team seven places on) x 5 option sets (base; free cash; inducements off with overtime, a
  chainsaw turnover and 10 players on the field; prayer cost 0 with prayers for the underdog off,
  a foul bonus and the spiked ball; grab-sidestep off with an extra MVP and two nominations):
  the slot ids, custom keywords, raise positions and id rank equal `SlotMap::of`, and the
  position before the start sequence equals `convert::position_of` of the engine's game at the
  same point (`convert::diff` empty: scalars with every option bit and int, pregame, board with
  the boxed players and their arrival stamps, player table and grants; the raise candidates
  compared on their own). Phase 2 added the squads of `data/teams_skills` and `data/teams_stats`
  (through `@dir`), drafted rosters (names without a team file, the aliases), 339 built
  positions in all.
- `every_advancement_builds_the_bridges_player_data`: every position x every skill of the
  table x 4 values, and stacked stat increases, against `apply_player_modifiers_from_behaviours`
  (over 100k checks).
- `skill_names_resolve_as_the_engines`: every generated name resolves to the skill
  `from_class_name` gives.
- `every_star_builds_the_bridges_position`: every catalogue star hired by each squad that may
  hire it, and a human + star game. (In the full run since the 12-26 merge into fast-core:
  every team of the bridge's tests is built under `jobs::TEAMS` — `jobs::make_team`,
  `jobs::side_team`, `harness::new_oracle_game` — so `FFB_HOME_STAR`, which `side_team` sets
  for the time it builds a side, is never seen by another build.)
- `trainable_counts_are_the_bridges`: `game_start::trainable` (Intensive Training's count,
  from the generated `SkillRow::{category, needs, need, conflicts}` and `Proto::categories`)
  of every position's team player, hire candidate and rookie, the lineman and every star's
  player is `convert::trainable`'s; `every_advancement_builds_the_bridges_player_data` checks
  it with every advancement too (a player's count changes with his advancements, and the start
  computes it from his proto, not from the position's row).
- `the_standalone_game_reads_the_diff_cache`: a standalone game recorded once, answered from the
  recording the second time.

Decision 0 and whole games (`runner::diff_game_from`: the fast game from `start` is compared
with the engine at decision 0 and at every later decision and at the end; it is never entered
from the engine; position, dice calls, collections stream, waiting step and stack):

| Run | Games | Decisions | Differences | Outs | Stops |
|---|---|---|---|---|---|
| lineman v lineman, random, seeds 1-20 | 20 | 18,885 | 0 | 0 | 0 |
| matrix sample (41 team files paired, lineman v human, human v human), random, seeds 101-103 | 129 | 121,452 | 0 | 0 | 4 |
| lineman and 7 matrix pairs, heuristic, seeds 201-205 | 40 | 21,399 | 0 | 0 | 0 |
| bridge test `standalone_games_match_the_engine` (lineman, human v orc, dwarf v lineman, two `@dir` squad games, plain `_sk`, a drafted roster game) | | | 0 | 0 | 0 |
| **full BB2025 matrix** `D:/ffb_fast/runs/matchups/full.txt`, both agents (F12.27 done-criterion) | 13,612 | 10,310,090 | **0** | 0 | 123 |
| the same from the cache only (`--cache-only`, 13,612 hits, 134 s against 3,683 s live) | 13,612 | 10,310,090 | 0 | 0 | 123 |
| skill set `runs_start/matchups/skill_dir.txt`, both agents | 862 | 602,271 | 0 | 194 (97 games) | 18 |
| star set `D:/ffb_fast/runs/matchups/star.txt`, both agents | 6,560 | 4,878,323 | 0 | 768 (382 games) | 68 |
| after the merge into fast-core (12-26, `--cache D:/ffb_fast/cache2`): full matrix | 13,612 | 10,310,090 | 0 | 0 | 123 |
| the same: skill set `D:/ffb_fast/runs/matchups/skill_dir.txt` | 862 | 643,288 | 0 | 64 (32 games) | 38 |
| the same: star set | 6,560 | 4,913,412 | 0 | 536 (266 games) | 68 |

The stops are the runner's own "no progress: 1000 decisions" stop (the random agent answers the
same engine question, Juggernaut / Saboteur / SafePass, the same way 1,000 times); every
decision before them matched. An out is a decision at a step the fast core does not port yet:
a standalone game cannot be re-entered from the engine, so it ends there. Skill set: KickoffScatterRoll 47,
EndBlocking 15, Foul 10, MultipleBlock 9, Apothecary 5, CatchScatterThrowIn 5, InitSelecting 3,
Jump, AnimalSavagery, TheFlashingBlade 1 each. Star set: Foul 56, InitSelecting 34, Stab 34,
InitFeeding 33, MoveDodge 28, GoForIt 24, BlackInk 24, FuriousOutburst 21, ViciousVines 21,
Apothecary 15, InitScatterPlayer 10, AnimalSavagery 9, and fewer. These are fast-core port gaps,
not start gaps. Outputs: `D:/ffb_fast/runs_start/{full_both,full_both_cached,skill_both,star_both}/summary.txt`.

Speed (`fast-bench --standalone --matchups lineman:lineman --seeds 1-20 --reps 20`, fast
profile, one thread): the fast core alone from `start`, replaying each game's random-agent
actions. Phase 1: 2,894 games/s, 345 us a game, `start` 61 us. After tuning (options borrowed,
no allocation; `start_in` reuses one `Fx`): 3,924 games/s, 254.9 us a game (270 ns an action),
`start` 15.1 us.

The bridged speed check (`--speed --verify-fastpath --matchup lineman,lineman --seeds 1-20
--reps 100`), 18,885 decisions, 0 differences, fast paths 87.5 % with 0 mismatches each time:
phase-2 baselines apply_mean 324.2 / 296.2 ns (copy+apply 401.2 / 377.0); at the end 197.6 /
197.6 ns (copy+apply 261.6 / 262.4). This work changes no apply code, so the gap is the
machine's load (the baselines ran beside other worktrees' runs).

Commands:

```
fast-bench --gen-data25
fast-bench --standalone [--matchups FILE|H:A,H:A] [--seeds A-B] [--agent random|heuristic|both]
           [--cache DIR [--cache-only]] [--out DIR] [--scale F] [--threads N] [--reps N]
```

`--standalone` runs the whole-game differentials and prints `STANDALONE-DIFF` (and
`STANDALONE-OUT` lines for the steps where games went out). `--matchups` takes a matchup file
of the differential runs (`home away [@dir] [star=...] [opts]` lines) or a comma list.
`--cache DIR` answers the engine side from the differential cache (a miss is recorded once,
then replayed; the recording is keyed as the differential runs key it, so their recordings
answer standalone runs too); `--cache-only` fails a missing game instead of playing it.
`--out DIR` writes `summary.txt`. With `--reps N` it times the fast core alone on the clean
games and prints `STANDALONE-SPEED`. The random policy is the engine side's random agent,
recorded during the differential: the fast core has no action generator of its own on this
branch (that is the legal-action worktree's).

## Known gaps

- An action generator for the purchase dialog (the legal-action worktree's); the unported
  purchases of `buy_inducements.rs`; the hire gate is refused.
- The refused inputs listed under Supported inputs.
