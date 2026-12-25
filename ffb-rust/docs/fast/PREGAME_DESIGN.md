# Starting and playing the pregame in ffb-fast (BB2025): design

Status 2026-12-25: design only, nothing implemented. Written read-only against the `fast-core`
checkout in `ffb-fast-cache-wt` (state of the 12-25 ninth coverage re-run). Backlog items:
F12.1-F12.4, F12.21-F12.27 of `docs/FAST_CORE_SPEC.md` §15; F12.27 is the goal. All paths are
relative to `crates/` unless they start with `docs/` or `data/`. "Not verified" marks claims I
did not read in the code.

## 1. Goal and boundary

F12.27 (`docs/FAST_CORE_SPEC.md:1541-1544`): a game starts in the fast engine from two team
specifications, options and a seed, with no existing-engine object in the process, and the
game equals the bridged game at every decision on D(mirror25).

Today ffb-fast has no start of its own. Every position it plays comes from the bridge
(`ffb-fast-bridge/src/convert.rs:425` `position_of(Game)`) or from a test; the only start-like
code is `steps/end_turn.rs:1277` `start_game(pos)`, the START_GAME branch of `StepInitKickoff`
on a position that already exists (`docs/fast/RAISE_DEAD_DESIGN.md:112-115` records the same
gap). The oracle game is always built by the engine: `ffb-fast-bridge/src/harness.rs:15-19`
`new_oracle_game` and `ffb-fast-bridge/src/jobs.rs:245-258` `new_oracle_game_with`, both ending
in `GameState::new_full_pregame` (`ffb-engine/src/step/driver.rs:1238-1270`).

`ffb-fast` has no dependencies at all, on purpose (`ffb-fast/Cargo.toml`: "No dependencies on
purpose (FAST_CORE_SPEC §3.1)"). That rules out reading team JSON or calling `ffb-model` from
inside the crate, and decides most of section 5.

## 2. The engine's start sequence for BB2025

### 2.1 Construction (`new_full_pregame`, `ffb-engine/src/step/driver.rs:1245-1270`)

| # | What | Where | Dice |
|---|---|---|---|
| 0a | `Game::new(home, away, Bb2025)`; every option of the job set as a string | driver.rs:1247-1248 | none |
| 0b | `UtilBox::box_all_players_at_game_start`: every player RESERVE, on a dugout square | driver.rs:1254 | none |
| 0c | `DriverGameState::from_game(game, seed)`: main stream `GameRng::new(seed)`, collections stream `JavaRandom(seed ^ XOR)` | driver.rs:1256; mirrored by `ffb-fast/src/dice.rs:110-118` `SeededDice::new` | none |
| 0d | push `bb2025::StartGame::build_sequence()`, run to the first wait | driver.rs:1258-1264 | none (InitStartGame waits) |
| 0e | apply `Action::StartGame { home: true }`, then `{ home: false }` | driver.rs:1267-1268 | see below |

The options of a job are `ffb-parity/src/runner.rs:31` `BASELINE_SETUP_OPTIONS` followed by
the job's own (`jobs.rs:255-257`).

### 2.2 The StartGame sequence (`ffb-engine/src/step/generator/bb2025/start_game.rs:13-28`)

Order: INIT_START_GAME, SPECTATORS, WEATHER, PETTY_CASH, BUY_INDUCEMENTS. (F12.1 lists
"INIT_START_GAME, WEATHER, SPECTATORS"; the BB2025 generator puts SPECTATORS first, as
`ffb-engine/src/step/sequences.rs:45-59` also notes for BB2020+. The fast port follows the
generator.)

| Step | Engine file | What it does | RNG, in order |
|---|---|---|---|
| INIT_START_GAME | `step/game/start/step_init_start_game.rs` | waits until both StartGame commands set `game.started` (:63-95, :105-108); `leave_step` sets `status = Active` (:118-119), logs | none |
| SPECTATORS | `step/mixed/start/step_spectators.rs` (driver.rs:94, :104) | `fan_factor = dedicated_fans + d3`, home then away (:17-23) | main: `d3` home, `d3` away |
| WEATHER | `step/game/start/step_weather.rs` | `roll_weather` (2 x d6, `ffb-model/src/util/rng.rs:213` per `docs/fast/dice.md:35-36`), `interpret_roll_weather`, sets `field_model.weather` (:25-31) | main: `d6`, `d6` |
| PETTY_CASH | `step/mixed/start/step_petty_cash.rs` (driver.rs:85, :269) | `game_result.*.team_value = max(.., team.team_value)`; `petty_cash_from_tv_diff` of the underdog = the TV difference (:21-56) | none |
| BUY_INDUCEMENTS | `step/bb2025/start/step_buy_inducements.rs` | see 2.3 | none in the step |

### 2.3 BUY_INDUCEMENTS (`step/bb2025/start/step_buy_inducements.rs`)

- `init` (:217-256): option INDUCEMENTS off or USE_PREDEFINED_INDUCEMENTS → DONE. Otherwise the
  overdog (the team without petty cash) is asked first; with equal team values the phase is
  HOME and `parallel` when spending on equal CTV is allowed or `freeInducementCash > 0`, else
  DONE with both golds 0.
- `get_available_gold` (:261-297), `show_dialog` (:301-311): a dialog only when
  `minimum_inducement_cost(game, team) <= available`; `swap_team` (:315-331) to the other team.
- The prompt `AgentPrompt::BuyPrayersAndInducements` (:335-363): inducement types with a cost
  option and availability > 0 (not `card`), prayers apart, the roster's stars, mercenaries, the
  mercenary skill cost, infamous staff.
- `handle_command` (:775-801) → `apply_purchase` (:394-462): the purchase set into
  `turn_data.inducement_set` (prayers leave the set and become `prayers_bought_*`, :416-419);
  `add_star_players` (:473-524, a star the other team already fields is removed from it unless
  ALLOW_STAR_ON_BOTH_TEAMS), `add_staff` (:532-580), `add_mercenaries` (:588-627; Loner plus an
  optional skill); every hired player appended to the team list, RESERVE, boxed.
- `leave_step` (:645-709): pushes, in this order, the opening kick-off
  (`sequences::opening_kickoff_sequence_for` + `apply_ask_for_kick_after_roll` +
  `apply_dwarfen_wisdom`), two AFTER_INDUCEMENTS_PURCHASED inducement windows (`first_home` =
  `new_tv_home > new_tv_away`), RIOTOUS_ROOKIES, PRAYERS; bookkeeping of treasury and petty cash
  (not read by any rule: `ffb-fast/src/steps/buy_inducements.rs:19-20`);
  `grant_special_rule_inducements` (Bribery and Corruption, Bugman, :79-117); publishes TV_HOME,
  TV_AWAY, PRAYERS_BOUGHT_HOME/AWAY. The step's own RNG use is none.

The last sequence pushed runs first (the engine's stack, as Java's), so after BUY_INDUCEMENTS
the order is: PRAYERS, RIOTOUS_ROOKIES, the second window, the first window, the kick-off. The
fast `buy_inducements.rs:139-163` already pushes the same five in the same order and is equal on
the matrix, which confirms it.

### 2.4 After the purchase

| Step | Engine file | RNG |
|---|---|---|
| PRAYERS | `step/bb2025/start/step_prayers.rs:48-160`: bought prayers plus `|tv_away - tv_home| / inducementPrayersCost` for the underdog (capped at 16 - bought); per prayer one `collections_shuffle` of the 16 rolls and the first taken (:169-196), home team's prayers first, each team from the full list | collections stream, one shuffle per prayer |
| PRAYER (one per prayer) | `step/bb2025/step_prayer.rs` (driver.rs:75, :242) and the handlers under `inducements/bb2025/prayers/` | main stream, per handler (e.g. Bad Habits `d3`, `docs/fast/dice.md:50`); may prompt (PlayerChoice, SelectSkill: `docs/fast/prompts.md:155`, :159) |
| RIOTOUS_ROOKIES | `step/phase/inducement/step_riotous_rookies.rs` (driver.rs:327) | main: `roll_riotous_rookies` (2 x d3, rng.rs:235); adds players |
| INIT_INDUCEMENT window x2 | `step/bb2025/inducements/step_init_inducement.rs` | none unless an inducement is used (prompt UseInducement) |
| Opening kick-off | `sequences.rs:81-139`: COIN_CHOICE, RECEIVE_CHOICE, INIT_KICKOFF, SETUP x2, (DWARFEN_WISDOM x2), KICKOFF, KICKOFF_SCATTER_ROLL(_ASK_AFTER), SWARMING x2, KICKOFF_RETURN, KICKOFF_RESULT_ROLL, APPLY_KICKOFF_RESULT, KICKOFF_ANIMATION, CATCH_SCATTER_THROW_IN, TOUCHBACK, CATCH_SCATTER_THROW_IN, END_KICKOFF (no APOTHECARY in BB2025, :135-139) | coin: one `range(2)` draw on the main stream (`ffb-fast/src/steps/coin_choice.rs:1-9`); then the kick-off's own dice |

The first decision of a game (decision 0 of the runner and of the cache) is therefore the first
BuyPrayersAndInducements dialog when one is shown, else a prayer prompt if a prayer asks, else
CoinChoice. Everything before it runs inside `new_full_pregame`.

## 3. What ffb-fast holds today

From `ffb-fast/src/steps/mod.rs:478-623` (the `wired!` list; `ported()` is `def().is_some()`,
:625-627) and the ledger of `docs/fast/COVERAGE_STATUS.md:51-54`, :590-591:

| Step | Wired | Ported paths | Ledger |
|---|---|---|---|
| InitStartGame, Spectators, Weather, PettyCash | no | - | reached, engine only (before decision 0) |
| BuyInducements | yes | `BUY_NOTHING` at a HOME/AWAY dialog, `leave_step` with nothing bought (`buy_inducements.rs:68-87`, :139-163); `start` (INIT) is `Unported` (:64-66) | reached, handed back (start) |
| Prayers | yes | the count; zero prayers → next (`prayers.rs:1-10`) | prayers 0 of 16 native |
| Prayer | no | - | PRAYER 540 handed back |
| RiotousRookies | yes | no team with ADD_LINEMEN → next (`riotous_rookies.rs:19-24`) | - |
| InitInducement / EndInducement | yes | windows that offer nothing (`init_inducement.rs:1-12`) | UseInducement 805 handed back (inducement set) |
| MasterChef, CoinChoice, ReceiveChoice, InitKickoff, Setup, DwarfenWisdom, Kickoff, KickoffScatterRoll, Swarming, KickoffReturn, KickoffResultRoll, ApplyKickoffResult, BlitzTurn, KickoffAnimation, Touchback, EndKickoff | yes | whole or nearly (kick-off results 11 of 11) | native |
| KickoffScatterRollAskAfter | no | - | 44 handed back |
| Wizard, WeatherMage, ThrowARock | no | - | handed back (inducement set) |

Inducement purchases: 0 of 17 native; stars 63 of 63 native in play (hired by the harness, not
bought: `COVERAGE_STATUS.md:52-53`).

## 4. State the fast engine must build itself

Everything below is built by the bridge today from the engine's `Game`. A stand-alone start
needs a native builder for each.

| State | Built today by | Inputs a native builder needs |
|---|---|---|
| `Players` / `TableX` (`players.rs:246`): `PlayerData` per slot (`state.rs:270`: stats with modifiers, base AG/ST, skills, temporary properties, keywords bits, Mighty Blow / Blood Lust / Loner values, niggling, `lineman`, `thrall`, `can_pass`, getting-even / hatred / animosity bits, secret-weapon penalty) | `convert.rs:1198-1322` `player_data` from `ffb_model::Player` | per player: position (stats, skills with values, keywords, type), extra skills from the team file, niggling injuries; per match: the custom-keyword order (`SlotMap::customs`, convert.rs:48-68) |
| `Raise` + the raise tables | `convert.rs:909` `raise_of`, `TableX::build` (`players.rs:307`) | Masters of Undeath / `allowsRaisingLineman`, the roster's Lineman-keyword positions in `InjuryMechanic::raise_positions` order (convert.rs:41-45) |
| `Grants` (tracked enhancements, Wisdom) | `players.rs:176` `build_grants`, from the table alone | nothing new (already native) |
| Slot order, `id_rank` | `SlotMap::of` (convert.rs:48), `id_rank` (:118-128: rank of the id string) | the player ids the engine would give (`home_01`.., star `<team>S<n>`, staff `<team>I<n>`, mercenary `<team>M<n>`, raised `<id>R1`, rookies: not verified) |
| `Scalars` fixed per game: options bits `opt::*` (`state.rs:463-518`), `max_players_*`, `swoop_distance`, `chainsaw_turnover`, `swarming_team`, `masters_of_undeath`, `mvp_nominations`, `mvp_ineligible`, cheerleaders, assistant coaches, team re-rolls, apothecaries, `team_players` | `position_of` (convert.rs:505-700) | the option strings of the job; team header fields; special rules |
| `Scalars` rolled in the pregame: `fan_factor`, `weather` | the engine's steps | the fast Spectators and Weather steps |
| `Scalars::pregame` (`state.rs:555-584`): team value, treasury, `petty_cash_from_tv_diff`, `min_inducement_cost`, `free_cash`, `prayers_cost`, `pg::*` flags | `convert.rs:366-422` `pregame` | team value and treasury from the team file; `minimum_inducement_cost` (engine `step/game/start/util_minimum_inducement_cost.rs`, to port); the fast PettyCash step for the petty cash |
| `TurnData` inducement fields (`state.rs:104-149`: `ind::*` bits, chefs, bribes, bribes_used, argue_bonus, bribery_left, add_cheerleaders/coaches, ko_recovery_bonus) and `extra_rerolls` / `extra_apothecaries` / `extra_plague_doctors` | `convert.rs:154` `turn_data`, :253 `inducement_bits`, :654-700 | the purchase (17 inducement types of `data/inducements/bb2025_inducements.json`: usage, value) and `grant_special_rule_inducements` |
| Board: every player boxed with an arrival stamp | `convert.rs:466-482` (`Board::load`) | the box order of `UtilBox::box_all_players_at_game_start` (dugout squares: not verified, to read) |
| Step stack and dice | the engine | the fast StartGame sequence and `SeededDice::new(seed)` |

## 5. Team data without ffb-model at run time

Decision: **generated tables in ffb-fast, a thin loader outside it.**

1. **Generated data module** `ffb-fast/src/data25.rs`, written by a bridge generator in the
   way `props.rs` is written by `fast-bench --gen-props` (spec Log 12-23, "checked pair by
   pair"). Per BB2025 roster (36, `data/rosters/bb2025/`), star (63 stars, 66 positions,
   `data/star_players/bb2025.json`) and staff position (`docs/fast/data.md:11-17`): id, type,
   quantity, cost, MA ST AG PA AV, skills with values as `SkillId` + value, keywords (official
   index or custom name), roster flags (apothecary, undead, necromancer, special rules as bits,
   raised position, re-roll cost), the 17 inducement types (cost option id, max, usages,
   availability). The generator reads the engine's own loader (`ffb-model` `bb2025_rosters`,
   used by `ffb-parity/src/runner.rs:1598-1605`), so the data is the engine's after its own
   parsing, never re-parsed by hand.
2. **`PlayerData` built in ffb-fast** from a position row plus extra skills
   (`PlayerData::new` exists; the rest of `player_data_with_enhancements`, convert.rs:1233-1322,
   is moved into ffb-fast as a function of the row). The bridge test: for every position of
   every roster, star and staff member, and every extra skill of every squad of
   `data/teams_skills/bb2025` and `data/teams/bb2025`, the fast `PlayerData` equals
   `convert::player_data(Player::from_position(..))` field for field.
3. **Team specification** `ffb_fast::spec::TeamSpec`: plain data (roster index, team id, team
   value, treasury, re-rolls, apothecaries, cheerleaders, assistant coaches, dedicated fans,
   special rules, players as (nr, position index, extra skills, niggling)). The team value is an
   input, as in the engine's team files (`ffb-parity/src/runner.rs:1686` `spec.team_value`);
   the roster-only teams compute it (`runner.rs:1844`), which a helper reproduces.
4. **Loader** in a new small crate `ffb-fast-io` (serde_json only, no ffb-model): reads the same
   team files as `make_team_from_file` (`runner.rs:1591-1631`) into `TeamSpec`. The bridge test:
   the `TeamSpec` of every team file gives the same `SlotMap`, `id_rank`, table and `Scalars`
   as the engine's `Team`.

Rejected: building `PlayerData` through `ffb-model` at construction (simplest, but the process
then holds existing-engine objects, which F12.27 excludes, and every stand-alone start pays for
`Player` construction); hand-written roster tables (drift).

Tables are `&'static TableX` (`players.rs:406`). The bridge leaks one per distinct content
(`convert.rs:1005` `keep_table`). A stand-alone process interns tables by content in a
process-wide map, so self-play of one match-up makes its tables once; a purchase, rookie or raise
that changes a team makes new ones. Memory grows with distinct team contents only.

## 6. The fast start

```rust
pub fn start(home: &TeamSpec, away: &TeamSpec, opts: &Options, seed: u64) -> Result<Game, Unported>
```

1. `Options` from the job's option strings (`BASELINE_SETUP_OPTIONS` + job options), parsed by a
   generated option table (`docs/fast/options.md`: 136 options, 103 read live) into `opt::*`
   bits, the int options and `Pregame` fields. Unknown or unheld values → `Unported` at start.
2. Slots, `id_rank`, customs, tables (with `Raise`, `Grants`), `Scalars` fixed fields,
   `TurnData::BLANK`, status STARTING, turn mode START_GAME, every player boxed.
3. `SeededDice::new(seed)`.
4. Push the StartGame sequence (new `seqs::start_game`), run the machine to the first decision.
   The two StartGame commands of `new_full_pregame` are applied by `start` itself (they are not
   decisions); INIT_START_GAME's port is "both flags set → Active, next".
5. Return position, machine, dice: the same triple the runner has after entering at decision 0.

New steps: InitStartGame, Spectators, Weather (with `interpret_roll_weather`), PettyCash. Each
is short and dice-light; the weather table is the only data.

## 7. Playing the pregame natively

Ordered by what the comparison sets reach (`COVERAGE_STATUS.md:43-44`: the inducement sets have
UseInducement, WeatherMage, Wizard, Prayer as their largest hand-backs):

- **BuyInducements `start` (INIT).** `init` with the `Pregame` fields; the dialog as a decision.
  Needs only what `Pregame` holds plus the INDUCEMENTS / USE_PREDEFINED / equal-CTV options.
- **Purchases.** A purchase action (see `LEGAL_ACTIONS_DESIGN.md`: counts per inducement type
  as a small vector, star / mercenary / staff positions as indices into the roster's offer list,
  mercenary skill) and `apply_purchase`: the `TurnData` fields and `ind::*` bits from the
  inducement usages, `Scalars::extra_*`, prayers bought, hired players appended
  (`add_star_players` / `add_staff` / `add_mercenaries` semantics, including the double-hire
  removal) with a new table. The bookkeeping fields no rule reads stay out
  (`buy_inducements.rs:19-20`).
- **Prayers > 0** (F12.22) with the collections shuffle (`ffb-fast/src/dice.rs:226`
  `collections_shuffle` exists and matches the JVM), the PRAYER steps and the 16 handlers
  (F12.23, F12.24), including Treacherous Trapdoor (`trap_door.rs` holds the squares already).
- **Riotous Rookies** with the same append as the raise.
- **The use windows** (Wizard, Weather Mage, Throw a Rock, F12.15-F12.19) are play, not
  pregame, but come with any purchase; listed for order.

## 8. How to test

- **Unit tests from the engine's tests** (ledger `docs/fast/UNIT_TEST_LEDGER.md`):
  `step_init_start_game.rs:174-312`, `step_weather.rs:64-126`, `mixed/start/step_spectators.rs`
  tests, `mixed/start/step_petty_cash.rs` tests from :95, `bb2025/start/step_buy_inducements.rs` tests
  from :847 (phases, overdog first, underdog gold, hires, double hire, prayers bought, leave
  pushes; names at :847-1376), `bb2025/start/step_prayers.rs` tests from :267, `generator/bb2025/start_game.rs:39-68`,
  `sequences.rs:586` (kick-off order).
- **Data equality** (bridge, no game played): section 5 tests 2 and 4.
- **Decision-0 differential from the cache, no engine run.** A recording holds the engine's view
  at every state, decision 0 included (`ffb-fast-bridge/src/cache.rs:10-20`: position, dice
  count, collections stream, step stack). For every cached game: `start(spec, opts, seed)` and
  compare its position, stack and dice with the recorded view at decision 0 using the existing
  `convert::diff` and stack comparison. Sets: the full matrix (13,612 games), bias, skill,
  options, star, inducement, inducement_same (`COVERAGE_STATUS.md:37-45`). The cache key does not
  change (nothing recorded changes).
- **Whole game from the stand-alone start:** the runner with its entry at decision 0 replaced by
  `start`, then as today (play natively, compare at every decision with the recording). F12.27
  is done when the full matrix and D(mirror25) give 0 differences this way.
- **Purchases and prayers:** the inducement and inducement_same sets (cash 2M, bias 1) and the
  options set's buy / prayers cells; differences counted as today.

## 9. Items

| # | Item | Size | Depends on |
|---|---|---|---|
| P1 | `data25.rs` generator and table (rosters, stars, staff, inducement types) + `--check` | M | - |
| P2 | `PlayerData` from a position row in ffb-fast; bridge equality on every position and squad | M | P1 |
| P3 | `TeamSpec`, `ffb-fast-io` loader; slots, ids, `id_rank`, customs; team value helper; equality with `SlotMap` / `Team` | M | P1 |
| P4 | Option table and parser (`opt::*`, ints, `Pregame` fields) from `options.md`; equality with `position_of` on every options cell | M | - |
| P5 | Match build: tables + `Raise` + `Grants`, fixed `Scalars`, `Pregame` with a port of `minimum_inducement_cost`; interning arena | M | P2, P3, P4 |
| P6 | Initial position: box all players (port of `box_all_players_at_game_start`), status, turn mode | S | P5 |
| P7 | Steps InitStartGame, Spectators, Weather, PettyCash; `seqs::start_game`; unit tests from the engine's | S | - |
| P8 | `ffb_fast::start` and BuyInducements `start` (INIT, no purchase) | S | P6, P7 |
| P9 | Decision-0 differential over the cache, every set | M | P8 |
| P10 | Whole-game run from `start` (runner entry swapped); F12.27 gate on matrix + mirror25 | M | P9 |
| P11 | Purchases: action, `apply_purchase`, stars / mercenaries / staff appended, double hire, new tables (F12.4, F12.21, F12.20) | L | P5, P8, legal-actions L10 |
| P12 | Prayers > 0, PRAYER step, the 16 handlers (F12.22-F12.24) | L | P8 |
| P13 | Riotous Rookies with players added (F12.13) | M | P11 (append) |
| P14 | `play(spec, spec, opts, seed, agent)` without the bridge for §A arena games | S | P10 |

Counts: 14 items: 4 S, 8 M, 2 L. P1-P10 are the stand-alone start
for games without purchases (the arena set of `docs/ALPHA_BACKLOG.md` A1.2 asks for equal team
values, so this is enough for §A); P11-P13 open the inducement sets.

## 10. Risks

- **Dugout boxing order** (P6): `box_all_players_at_game_start` decides box squares and arrival
  stamps, which tie-breaks read (`id_rank`, arrival). Not read for this design; must be ported
  literally and is covered by the decision-0 diff.
- **Player ids** decide `id_rank`. Engine ids depend on the harness (`format!("{side}_{:02}")`,
  `runner.rs:1617`) and on the hire functions; a stand-alone game that names players
  differently is a different game. The spec builder must produce the engine's strings.
- **Team value and treasury** are inputs; a mismatch moves petty cash, the purchase order and
  the prayer count. The team-file path takes `team_value` from the file; the roster path
  computes it (`runner.rs:1844`). Both must be reproduced.
- **Hash-order sites in the purchase:** `docs/fast/nondeterminism.md` lists
  `inducement_set.rs` first-with-usage as a hash-order site (spec Log 12-23). A team with two
  inducements of one usage may read a map in unordered order; such a purchase stays `Unported`
  until the engine order is pinned.
- **Double-hired star removal** removes a player from the other team's list; if it is not the
  last one, later slots shift. Refuse (Unported) unless the removed player is last.
- **Interned tables grow** with distinct purchases in self-play with random purchases. Bound the
  map or key it by team spec; C5 of `ALPHA_BACKLOG.md` keeps purchases out of search, which
  limits this.
- **Revision:** the fast engine implements the newest server revision only (spec Log 12-23);
  `prayers_cost` and the prayer roll depend on revision switches (`step_prayers.rs:59-65`,
  :126-130). A job with an older revision is refused.
- **Not verified:** where MASTER_CHEF runs in the BB2025 pregame; the RNG use of each prayer
  handler beyond Bad Habits; the Riotous Rookies player ids; the exact dugout squares.
