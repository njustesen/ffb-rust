# Search API: copy, step and hash a fast game

For a search (MCTS / AlphaGo-style, `docs/ALPHA_BACKLOG.md`) on the fast core. Two modules of
`crates/ffb-fast`, re-exported from `lib.rs`:

- `ffb_fast::game`: `Game`, `Status`, `Decision`, `Stop`. Copy a game, apply an action with
  dice, read where the game stands.
- `ffb_fast::state_hash`: `state_hash(pos, machine, path) -> u64` (also `Game::hash`), the
  transposition hash. It ignores the dice.

The one entry for a search:

1. **Start a game**: `ffb_fast_start::start_game(home, away, options, seed) -> Result<(Game, Slots), String>`
   (crate `crates/ffb-fast-start`, `STANDALONE_START.md`). Two team specs, the options and a
   seed become a `Game` at its first decision (the coin toss when no team can buy an
   inducement), with no existing engine involved. `Slots` maps the fast slots to player ids.
2. **Fork / apply / hash** that `Game` (this document): `clone` / `copy_from`, `apply_seeded`,
   `hash`, `status`.
3. **Mid-game entry** (positions the stand-alone start cannot build, or a game from the
   existing engine): `crates/ffb-fast-bridge/src/search_api.rs` `game_at` enters a running
   game of the existing engine at a decision. Its tests also check the API against the
   differential runner.

Nothing here allocates. Nothing panics on a game state (an unported rule is a status). No
dependency was added.

## API

```rust
use ffb_fast::game::{Game, Status, Decision, Stop};
use ffb_fast::machine::Fx;
use ffb_fast::rules::{Action, act};
use ffb_fast::dice::{Dice, SeededDice};

pub struct Game<D: Dice = SeededDice> { /* Machine<Action>, Ctx<D> (pos, dice, path), last halt */ }

// Construction
Game::new(pos: Position, m: Machine<Action>, path: Path, dice: D) -> Game<D>
Game::at_decision(pos, stack: Stack, current: Entry, path, dice) -> Game<D>
Game::from_ctx(m: Machine<Action>, ctx: Ctx<D>) -> Game<D>   // the runner's bundle
Game::start(pos, stack: Stack, dice, fx: &mut Fx) -> (Game<D>, Status)  // runs a pushed sequence
                                                         // to the first decision (stand-alone start)
g.into_parts() -> (Machine<Action>, Ctx<D>)
g.with_dice::<E>(dice: E) -> Game<E>

// Copy
g.clone()                       // Clone for D: Clone (SeededDice is Copy): a memory copy
node.copy_from(&g)              // a fork into a node you already hold; copies only the live stack

// Step
g.apply(a: Action, fx: &mut Fx) -> Status                    // rolls on the game's own dice
g.apply_seeded(a, seed: u64, fx) -> Status                   // Game<SeededDice>: dice := SeededDice::new(seed)
g.apply_with(a, dice: &mut D, fx) -> Status                  // rolls on your dice, hands them back advanced
g.run(fx) -> Status                                          // a machine that has steps to run

// Read
g.status() -> Status
g.pos() -> &Position             // for the encoder and the legal-action generator
g.machine() -> &Machine<Action>  // ditto
g.ctx() -> &Ctx<D>               // position, dice and path together (legal::legal's input)
g.legal(buf, scratch), g.apply_code(code, buf, seed, fx)   // fast-core-legal, see below
g.waiting() -> Option<&Entry>
g.path() -> &Path
g.dice() -> &D,  g.dice_mut() -> &mut D
g.parts_mut() -> (&mut Machine<Action>, &mut Ctx<D>)
g.score() -> [i16; 2]            // home, away
g.half() -> i8                   // 1, 2, 3 = overtime
g.turns() -> [i16; 2]            // TurnData.turn_nr per team
g.turn() -> i16                  // turn number of the playing team
g.home_playing() -> bool         // the engine's active_side
g.turn_mode() -> TurnMode
g.is_over() -> bool
g.hash() -> u64

pub enum Status {
    Decision(Decision { home: bool, step: StepId, phase: u8 }),
    Over { score: [i16; 2] },
    Unported(StepId),            // drop the game: a rule the fast core does not play yet
    Stopped(Stop::Empty | Stop::Overflow),
}
```

`Decision.home` is the side the next action is applied for, as the engine names it
(`DriverGameState::active_side` = `Game.home_playing`). The bridge test checks it against the
engine at every decision. `(step, phase)` is the compact id of the prompt. The legal-action
generator dispatches on it (`LEGAL_ACTIONS_DESIGN.md` §3).

`Fx` is the step scratch buffer (about 2.6 KB). Keep one per thread: `Box::new(Fx::new())`.

Determinism: the same game, action and seed give the same game (`apply_seeded`), whatever dice
the game held before. Unit test: `game::tests::applies_are_deterministic_by_seed_and_by_dice`.

### Example

```rust
let mut fx = Box::new(Fx::new());
// A new game, no existing engine (crate ffb-fast-start):
let home = ffb_fast_start::TeamSpec::lineman("home", "lineman");
let away = ffb_fast_start::TeamSpec::lineman("away", "lineman");
let (root, _slots) = ffb_fast_start::start_game(&home, &away,
    ffb_fast_start::data25::BASELINE_OPTIONS, 7)?;
// Or a mid-game position from the existing engine (crate ffb-fast-bridge):
// let (root, _) = ffb_fast_bridge::search_api::game_at(7, "lineman", "lineman",
//     AgentKind::Heuristic { temp_scale: 1.0 }, 100)?;
let mut node = root.clone();
let mut table = HashMap::<u64, Stats>::new();
for k in 0..64 {
    node.copy_from(&root);                         // fork
    let a = pick(&node);                           // legal actions: branch fast-core-legal
    match node.apply_seeded(a, k, &mut fx) {       // a chance outcome per seed
        Status::Decision(d) => { table.entry(node.hash()).or_default().visit(d.home); }
        Status::Over { score } => backup(score),
        Status::Unported(_) | Status::Stopped(_) => {} // not playable natively: drop
    }
}
```

## Getting a `Game`

### A new game: the stand-alone start

`ffb_fast_start::start_game(home: &TeamSpec, away: &TeamSpec, options: &[(&str, &str)], seed: u64)`
builds the match as the existing engine's `GameState::new_full_pregame` does and runs the
BB2025 start sequence (InitStartGame, Spectators, Weather, PettyCash, BuyInducements) on the
fast core's own steps to the first decision. `options` are all the options in order (the
parity harness gives `data25::BASELINE_OPTIONS`, then a job's own). The dice are
`SeededDice::new(seed)`, the same two streams as the engine's game of that seed: the
differential check of `STANDALONE_START.md` plays such games whole against the engine with 0
differences. `start` (the same, returning the machine and context apart) and
`Started::into_game` are the lower-level forms. Unit test:
`ffb-fast-start` `game_start::tests::the_started_game_is_a_search_game`.

**The purchase as a start input (12-30).** `ffb_fast_start::start_game_bought(home, away,
options, seed, buys: [Option<&Action>; 2])` is `start_game` with each team's purchase given:
`buys[0]` home, `buys[1]` away, each an `act::BUY_INDUCEMENTS` command in
`buy_inducements`' path form (`b` 1 for home; the inducement counts, then the hires), `None`
for the empty purchase. The hires are checked first on the pre-game position
(`buy_inducements::buy`). Each BuyInducements dialog is then answered by its team's
purchase through the step's own command, which makes Java's checks (gold included). The game
is returned at the coin toss. `Err` means a refused purchase, a purchase for a team the start
never asks, or a start error. The BuyInducements decision has no legal list (Unsupported):
this input is the purchase. Unit test: `game_start::tests::the_purchases_are_the_starts_input`.

What it does not build yet (it returns `Err`): players with advancement skills; see
`STANDALONE_START.md` for the teams and options it holds. A purchase is played by the fast
core, hires included (step 7). A hire the fast core does not play is refused (`Err` from
`start_game_bought`; the step's command turns it away and the game is unchanged).

### A mid-game position from the existing engine

The engine plays the pregame and the turns before, and the fast core enters at a decision as
the differential runner does:

- `ffb_fast_bridge::search_api::game_at(seed, home, away, agent, decision) -> Result<(Game, usize), String>`:
  plays the matchup with the agent for both coaches. It enters at the first decision from
  `decision` on where the fast core can, and returns that decision's index. The game's dice
  continue the engine's two streams (`SeededDice::resume`).
- In the crate, `search_api::game_of(runner::Fast) -> Game` turns the runner's bundle into a
  game.

That plays a live engine game up to the decision, about as slow as a live `--diff` game (a full
skill-set game averaged 0.6 s in release on 2 threads). Do it once and fork from the result.

## The transposition hash

`state_hash` covers every field a later rule reads. It skips the dice, fields derived from
hashed fields, fields no rule reads, and the match's fixed tables. The full table, with the
reason for each skip, is the module doc of `crates/ffb-fast/src/state_hash.rs`. In short:

| Struct | Hashed | Skipped (class: a dice, b derived, c not read, d fixed per match) |
|---|---|---|
| `Ctx` | `path` | `dice` (a: xoshiro state, `calls`, Java stream, `java_calls`) |
| `Machine` | `current`, waiting, `forwarded`, stack length and every live `Entry` (step, label, flags, phase, p[0..6]) | `bad_gotos` (c), stack slots above the length (b), stack `seg`/`nseg`/`mark` (b) |
| `Position` | `target`, `folded_blitz_target`, `acting` (8 fields), `used` of every slot that holds a player, `move_squares` (in order: trickster reads the first), `pass_block` (6 fields), players (raise cells and raise slots, tracked grant, Wisdom grant, the table's address `Players::identity`, which a game keeps to its end, and m37 r18 the key of each slot that reads another form than his own table player's behind a mask word: a raise, a grant, a zap, a prayer's temporaries, a hire, a rookie, a removal; the zap entries) | the tables' contents, raise and hire candidates (`players::Hires`) and grants (d: a table is never written; a changed table is another table); `used` of a slot with neither square nor state (c) |
| `Scalars` | all of them (about 117 fields: `penalty_score`, `overlay` entries, `fouling_frenzy`, `under_scrutiny`, `trap_doors`, `using_blast_it` (12-26), and `pregame` with its `flags`, a u16 since the third inducement round (`pg::PRAYER_ROLL_8`, `BLESSING_OF_NUFFLE`, `ADD_LINEMEN_MORE_*` included), and the inducement costs `costs`) | none |
| `TurnData` | 29 of 31 fields (`flags` without `TURN_STARTED`; `wizards`, `rocks`, `biased_refs`, `mortuary_left`, `plague_regen_left` included) | `blitzing` (c), the `TURN_STARTED` bit (c) |
| `PlayerData` (the match's tables) | the table's identity only (see `Position`) | every field, `star` included (d: a table is never written) |
| `Board` | per slot: coordinate, state and whether there is one; the order of arrival on a square two players share; `chomps` | arrival stamps as numbers and `arrival_counter` (b), `id_rank` (d), `top`/`count`/`tz`/`occ`/`busy` (b) |

Totals: 1 class-(a) field, 4 class-(b) groups, 4 class-(c) fields and 2 class-(d) groups are
skipped. Everything else is hashed.

Doubtful, and why the choice is safe:

- `TurnData::blitzing` and `td::TURN_STARTED` are skipped. A grep of `crates/ffb-fast/src`
  finds only writes to them. If a later port reads one, it must move to the hashed side (the
  flip test lists the skipped fields: `a_flip_of_any_hashed_field_changes_the_hash_and_of_a_skipped_one_does_not`).
- Arrival stamps. `player_at` orders players on one square by `(arrival, id_rank)`. The hash
  keeps each shared slot's rank (how many on the square arrived earlier), so equal stamps tie.
  `id_rank` is fixed per match, so a tie orders the same way in every game of the match.
- `used` of a slot with no square and no state is skipped. No rule finds such a slot: rules
  reach players by square, by state, or through a slot another hashed field names.
- `Machine::forwarded` is hashed, though it is always `None` at a decision.
- A stale stack entry's payload, and fields fixed for the game, are hashed. That can split one
  game into two nodes (it costs work, not correctness). It never merges two different games.

Construction: the hash reads each field through its own type, never as bytes (no `unsafe`), so
padding and unused array slots cannot enter it. Words are packed field by field into a
four-lane multiply-rotate accumulator, then folded by nested SplitMix64 (`mix64`). Each step
is a bijection in its input word, so a change of one word always changes the hash.

Tests:

- `state_hash::tests`, unit tests:
  - equal games hash equal;
  - the flip test: 173 hashed flips each change the hash, and all of them give distinct
    hashes; 9 skipped flips leave the hash unchanged (12-25, after the merge of the inducement
    and start branches: the wizard and rock uses, the Biased Referees, Fouling Frenzy, Under
    Scrutiny and the inducement costs were added to the hash, with their flips; 12-26, after
    the third inducement round: the regeneration uses left and the high pregame flag bits, and
    the table's address, which a test build cannot flip: its positions own their tables, so
    `Players::identity` is 0 there and the address is covered by the bridge's cached-game test);
  - shared-square order counts and the size of a stamp does not;
  - unused stack, move-square and path slots do not count, and a fork into a used buffer
    hashes the same;
  - no byte view in the source;
  - spread over the pitch.
- `search_api::tests`, bridge tests over real games, live and cached. At each decision they
  fork the game 6 times and apply the agent's action on 6 seeds. For every pair of forks:
  canonical equality (every field but the skipped ones, compared directly) implies equal hashes,
  and canonical difference implies different hashes. Along the way the runner's bundle and the
  `Game` are stepped side by side and checked equal after every action: position, machine, dice,
  path and status, plus the side against the engine. Results on 2026-12-25:
  - live, 2 games: 1,471 decisions stepped; 20,608 equal fork pairs (all with different dice)
    hash equal; 1,427 different pairs hash apart; 0 merges;
  - cache, 40 recordings from `D:/ffb_fast/cache_v2` (any matchup; set `FFB_SEARCH_API_CACHE`
    and `FFB_SEARCH_API_GAMES` to change): 29,450 decisions stepped; 135,558 equal pairs hash
    equal; 11,682 different pairs hash apart; 0 merges.
  - 12-26, after the merges (the default directory is now `D:/ffb_fast/cache2`, whose
    recordings carry the build's key): 40 games, 30,428 decisions stepped; 139,431 equal pairs
    (all with different dice) hash equal; 12,759 different pairs hash apart; 0 merges.

## Sizes and costs

Sizes: `Game` 7,904 bytes, `Position` 4,400, `Machine<Action>` 3,368, `SeededDice` 48.

Measured on 2026-12-25 with `search_api::tests::search_api_costs` (release, `cargo test
--release -p ffb-fast-bridge search_api_costs -- --ignored --nocapture`). Positions are every
native decision of lineman v lineman, seeds 1-4, each with the action the agent took there.
The machine's CPU was at 100 % from other jobs, so treat the numbers as upper bounds; they move
by about ±25 % between runs.

| ns per call | random agent (3,768 positions) | heuristic agent (1,949) |
|---|---|---|
| `copy_from`, hot (the same game 50 times) | 70-80 | 64-78 |
| `copy_from`, cold (all positions in turn, 15-30 MB) | 350-700 | 210-725 |
| `apply_seeded` after `copy_from`, hot | 210-245 | 1,670-2,090 |
| `hash`, hot | 350-425 | 307-395 |
| `hash`, cold | 830-1,250 | 620-1,260 |

`fast-bench --speed --matchup lineman,lineman --seeds 1-20` on the same machine, `fast` profile:
copy 72 ns, apply 346 ns mean (random agent).

The hash misses the 100 ns target, by about 3-4x on this loaded machine. Its parts
(`state_hash::tests::parts_cost`, the best of 400 batches, a synthetic position):

| part | ns |
|---|---|
| scalars (about 30 words) | 26-36 |
| two turns | 15-23 |
| board, 3 players / 30 players | 78-110 / 190-260 |
| pass-block window | 17-25 |
| machine (a 2-entry stack) | 13-21 |
| whole, 3 players | 130-210 |

The board dominates. The cost is one 64-slot pass for the slots with a square, then per player
a word, his used skills and the shared-square test. To get well under 100 ns, the board and
the used sets would need an incremental (Zobrist-style) key kept by `Board`'s setters. That
edits `board.rs` and `state.rs`, which this change keeps out of. It is the next step if the
search finds the hash on its profile.

(m37 r18, the strict split) The players' part, now that every player change is the position's.
`ffb-fast-start` `game_start::tests::probe_hash_cost` (release, best of 400 batches, lineman v
lineman at its start; the machine shared, so read the numbers as relative):

| position | before r18 step 7 | after step 8 |
|---|---|---|
| plain (every slot his own table player, no zap) | 397.7 ns | 396.6 ns |
| one player with a prayer's temporary | 447.2 ns | 447.7 ns |
| one zapped player | 431.6 ns | 465.0 ns |

- The plain case is one word (a block compare of the 64 forms against the identity, then
  `0xF0F0`). In 36 drafted games without inducement cash (10 races, legal-list play), 128,000
  of 128,000 decisions took it; no game read another form. Only a raise, a grant, a zap, a
  prayer, Intensive Training, a hire, a rookie or a removal leaves it, and then the hash adds a
  mask word and the changed slots' keys, two to a word (plus three words while a zap is held).
- Interleaved A/B (`fast-bench --speed` and `--selfplay --kinds 2`, lineman v lineman, medians
  of 5 rounds): self-play hash 415 ns before the split (s1), 426 ns after step 5, 431 ns after
  step 8; copy+apply 298.7 ns before, 309.7 ns after (+3.7 %).
- Sizes after the split: `Position` 3,696 bytes, `Players` 216. (m38) Tested on the build a
  search uses (`ffb-fast-start/tests/position_size.rs`: the real `size_of`, the ten fields
  summing to 3,690 plus 6 bytes of alignment, `Game` 7,200).

## Legal actions on a `Game` (branch fast-core-legal)

The generator (`LEGAL_ACTIONS.md`) is reached through two methods on `Game`, defined in
`crates/ffb-fast/src/legal.rs` (so `game.rs` does not depend on the generator; `game.rs` only
gained the accessor `g.ctx() -> &Ctx<D>`):

```rust
use ffb_fast::legal::{LegalBuf, Scratch, Status as Legal, Code};

g.legal(&self, buf: &mut LegalBuf, s: &mut Scratch) -> legal::Status   // Listed / Unsupported(step) / Overflow / NoDecision
g.apply_code(&mut self, code: Code, buf: &LegalBuf, seed: u64, fx: &mut Fx) -> game::Status   // Game<SeededDice>: decode + apply_seeded
g.apply_code_own(&mut self, code: Code, buf: &LegalBuf, fx: &mut Fx) -> game::Status          // decode + apply on the game's own dice
```

### Guarantees (12-27, the merged engine, round q1; updated for the m37 certificate, 12-29)

At m37 (certified source `886f5ca35`, `CERTIFICATION.md`), in short:
- `legal()` stops each trial at its first die **by default** (the early stop, below);
- action code **92** `RE_ROLL_MODIFIER_CHOICE` (the jump re-roll with a modifier option, Swift
  as the Breeze) is in the code table;
- at the BlockRoll wait where the attacker's re-roll and the defender's die share one state,
  give BLOCK_CHOICE to the coach `prompt().block.chooser_home` names, not to `decider()`;
- a player-set code always rolls in rising slot order ("One order for player sets");
- the stated limits: at most 8 zaps a game, a raising team up to 31 players, the class-c entry
  gates (below and `CERTIFICATION.md` §3).

What a search may rely on, and where each is checked. "Verification sets" are the live runs of
`LEGAL_ACTIONS.md` (skill_dir, forced, forced2, the full matrix, the star slice, k1_scope) and
the three engine self-play sets; their numbers for this round are in `COVERAGE_STATUS.md`.

**`legal()`**

- *Sound*: every listed code is accepted by the fast core: applied on a copy, the state
  changes (no `Refused`, no `Unported`). Checked at every decision of the verification sets
  (`sound_refused` 0) and by the engine self-play (every listed code it plays is played by the
  existing engine too: 0 turned away, 0 position differences).
- *Complete for dialog answers*: every command the existing engine's dialogs send at the wait
  is listed, with the exceptions named in "Wider and narrower" below. Checked as "every answer
  the agents gave is listed" (`agent_miss`); the misses left are named in `COVERAGE_STATUS.md`.
- *Dialog-bound*: at every wait the audit covered, the list holds only what the wait's dialog
  (the Java client's state for that prompt) sends for the coach who is asked
  (`fast-bench --legal-dialog`, `LEGAL_ACTIONS.md` "The dialog rule").
- *Exact with the early stop* (m37): a trial (a candidate code run on a copy) stops at its
  first die and counts as accepted, because no site left after a die can refuse or leave the
  code unported (`UNPORTED_SITES.md`: 0 blocking post-die sites, `legal/early_stop.rs`
  `EARLY_STOP_ALL` = true; every site is class a, c asserted at entry, or d). The list is the
  same as with every trial run to its end: debug builds run the full trial and assert the same
  verdict, `--legal-early` counts differing verdicts (0 over every certification set of both
  lanes, about 9.5 million stopped trials), and `--legal-oracle` compares with the existing engine (missing 0,
  extra 0). Nothing to switch on; `Scratch` takes it by default.
- *Deterministic*: the list is a function of the game (`Machine`, `Position`, the path); the
  dice are not read (trials run on copies). Two calls on equal games give the same codes in
  the same order.
- *One order for player sets* (m37 r19): a player-set code (`Form::Players`: Pick-me-up, MVP,
  the kick-off choices, Argue, Bribes, Dwarfen Wisdom) names a set, and `decode` lists its players in rising
  slot order. Where the order matters (Pick-me-up rolls one d6 per chosen player in the
  command's order, `steps/pick_me_up.rs`; the MVP die picks among the nominees in order), a
  game played from codes therefore always uses rising slot order. The existing engine keeps the
  Pick-me-up players in a list built from a Rust `HashSet` (`step_pick_me_up.rs:78-103`), whose
  order changes from process to process. Java builds the list with `Collectors.toSet()`
  (a `HashSet<String>`, ordered by the ids' `String.hashCode`, the same in every JVM). The fast
  core keeps only the set (`FieldKind::PlayerSet`). A diff game replays the engine agent's command
  with its own order (`Action::path`), so both engines roll in that order and the comparison
  of the set is order-free.
- *Indexed player sets* (12-29): a set of five or more players spread over both slot 0-11 and
  slot 20-31 has no plain code (low, high and sparse forms). It gets the indexed form
  (`legal::PLAYERS_INDEXED`: bits 21 and 22 both set, a combination no other form uses; bits
  0-19 an index into the list's side table `LegalBuf::sets`, `n_sets` long, which holds the
  set's mask; team in bit 23 and `b` in bit 20 as in the other forms). Decode it with
  `legal::decode(code, &buf)` as any code; `legal::encode_in(&action, &buf)` gives it back
  (`encode` without the buffer gives `None` for it), `legal::is_indexed(code)` names it and
  `legal::list_key(code, &buf)` compares two lists' codes. The table is filled in listing
  order, which within one set of subsets is rising mask value; an index is never past the
  table (the table holds `CAP` sets; the lister refuses one more). It appears only for such
  sets: a team of at most 20 players (no slot past 19: every fixed roster with no
  inducements) never sees one (`a_roster_of_twenty_has_no_indexed_set`); it needs a roster
  past 20 (inducements, Raise Dead, the kick-off and MVP sets of a 21+ player team). Every
  existing code decodes bit for bit as before
  (`the_indexed_form_leaves_every_existing_code_unchanged`).
- *Never partial, with one marked exception*: a wait the generator cannot list whole is
  `Unsupported(step)` (the purchase at BuyInducements, a game-start input) or `Overflow` (more
  codes than `CAP`, or more than the trial budget), never a silently cut list. The exception
  (12-29): `LegalBuf::truncated()` is true only at Mvp with more than 17 eligible players
  (C(18, 6) > `CAP`). There the list holds the first `CAP` sets of the size asked in the set
  order (rising mask value), every listed code is legal, and any unlisted set of that size is
  also legal. The MVP choice moves star player points only, never the match result. A
  certification run takes a truncated list only at Mvp (`truncated=` in `LEGAL-COVERAGE`; a
  `LEGAL-TRUNCATED` line at any other step fails it). Test:
  `an_mvp_nomination_over_twenty_eligible_lists_the_first_sets_truncated`.
- *Codes are list-relative*: a code is valid with the buffer of the list it came from (a move
  names a square and a route length of that list's route table).
- `NoDecision` with an empty list on a game that is over, stopped or unported.

**Wider and narrower than the dialog** (each named, each measured):

- Wider: the BlockRoll defender's die while an attacker's re-roll is open, the MoveDodge Arm
  Bar choice after a declined re-roll (one fast state for two dialogs; see below), Weather Mage
  on a converted stack (every weather), RightStuff's USE_SKILL (kept: the star lane's real answers), a PASS_MOVE
  thrower's pass to a team-mate while suffering Animosity (the animosity condition is not read).
- Narrower: a blitz target reachable only by a jump (the reach rule is the walk alone, MA + 1
  or + 2 with Sprint, `blitz_reach`); the purchase (Unsupported). (12-29: a player set of five
  or more players spread over both slot 0-11 and slot 20-31 is listed, indexed form above; an
  MVP nomination lists only the dialog's size, k = min(nominations, eligible), truncated past
  17 eligible.)

**`decider()`** names the coach the existing engine prompts at the wait (the server's
`bot::addressee`), checked against the engine at every decision of the live runs (0 mismatches
on k1_scope; the MoveDodge Arm Bar wait is the one family left, see Known gaps). `status()`'s
`Decision.home` stays the playing team.

**`prompt()`** is read from the waiting entry and the position on call: what is asked, of
whom, the roll and minimum when the step holds them, the block dice (count, faces, chooser,
checked against the engine's block dialog: 0 mismatches). It allocates nothing and stores
nothing on the `Game`.

**Terminal states**: `Status::Over { score }` (the game ended; `legal()` is `NoDecision`),
`Status::Unported(step)` (a rule the fast core does not play: drop the game; never reached by a
listed code in the verification sets), `Status::Stopped(Empty | Overflow)` (the machine ran out
of stack or of room: also never reached by a listed code there, except the engine's own stalls,
class B in `COVERAGE_STATUS.md`, where the existing engine stops too).

**Stated limit: at most 8 zaps a game** (m37 round 11). The fast state holds the players a
wizard zapped in `players::ZAP_HELD` = 8 entries (m37 r18 step 3b: the position's
`Players::zap` entries, each a slot and his form before the zap without his grants; the slot
reads his frog form, which the table holds for every player from the start, with his grants). Only the wizard zaps; a use is never given back, so a game zaps at most once per wizard
bought, and `inducementWizardsMax` has no maximum in the engine (default 1). A game that could
zap a ninth time is refused when it starts (`entry::zaps_possible`: the wizard uses left plus
the entries held above 8) and at the purchase that would go above 8; a converted position with
more than 8 zapped players is marked `drive_end_unheld` and refused at the drive end. This is
an option gate, not a rule the fast core plays differently: within 8 zaps (every game with at
most 8 wizards) the zap, a frog zapped again, the frog's Wisdom grant and the drive-end unzap
are played as the engine plays them. (m37 r15) A converted position marked `drive_end_unheld`
(more than 8 zapped players, or a zapped player whose temporaries the conversion does not read)
is now refused at entry (`entry::class_c`).

**Stated limit: a raising team is held up to 31 players; the board holds 32 per team** (m37
r15). The engine has no cap on a team's size (`inducementMercenariesMax` defaults to no
maximum; stars, riotous rookies and journeymen add more), but the fast state has 32 slots a team
(the position may not grow), and a raise from the dead (Masters of Undeath, a player who raises
infected players) puts the raised player in the slot after the team's players. So a team that
can still raise is held with at most 31 players: a game where such a team has 32 is refused at
entry (`entry::raise_unheld`), and a hire or riotous rookies that would bring it to 32 is
refused (`buy_inducements::set_raise_slots`). A team above 32 players is not held at all: the
conversion refuses it (`SlotMap::of`, "above 32 slots"), so does the start
(`game_start::Slots::of`), and a hire past the 32nd slot is refused (`add_player`). Every game
whose raising teams stay at 31 players or fewer, and whose other teams stay at 32 or fewer, is
inside it.

**Determinism**: a game is a function of its start (teams, options, seed) and the sequence of
(action, seed) pairs applied (`apply_seeded`; `apply_code` = decode + `apply_seeded`). The same
game, action and seed give the same game whatever dice it held before
(`game::tests::applies_are_deterministic_by_seed_and_by_dice`). No global state is read on the
apply path except the shared player-table store below, whose content is fixed per table.

**Thread safety**: `Game` is `Send` and `Sync` (`Position` holds the players as a reference to
an immutable table in the process-wide store, `&'static TableX`; everything else is plain data).
Each thread keeps its own `Fx`, `LegalBuf` and `Scratch`. The store
(`ffb_fast_start::game_start::keep_table`, a `Mutex<HashMap<content hash, tables>>`) is reached
when a game starts; a game keeps its table to its end (m37 r18, the strict split): a raise, a
zap, (step 4) a grant, (step 5) a prayer's enhancement or Intensive Training's skill and (step 7)
a hire, a rookie or a double hire's removal are the position's own (the form per slot, the raise
slots). A kept
table holds, made once with it, every variant form its game can reach (`players::Variants`: a
tracked holder's grant, and for a team with a granter each player's and frog's Wisdom grants;
none in a game with neither). (Step 5) A player's temporaries (the prayers' enhancements and
the trained skill, `players::temp` codes) are appended in the pre-game to the table's form
store (`ffb_fast_start::game_start::append_forms`, `players::set_append`, a
`Mutex<HashMap<table, store>>`): his form, his frog's and his grants' with them, each key
(base form, grant code, temporaries) once per table. (Step 7) A hired player or a rookie is a
virtual base of the store (`players::Players::hire`, `players::origin`: the candidate, a
mercenary's extra skill), appended once per origin with his frog and the variants his slot can
reach (a hired granter: his team's Wisdom variants); a removal moves the later slots' forms down
(`Players::remove_shift`), the last slot reading the empty virtual base. A virtual base's number
is given by the store under its lock, once per origin, so it is the same for every position and
thread of the process (the hash already holds the table's address, so it was never meant to be
the same across processes); the codec writes the origin. The store only grows; a full block is
copied into a new one and the old one is left as it is, so a position made before an append
reads its forms for ever, and the read path takes no lock (`legal`, `apply` past the pre-game
and a copy never reach the store). The state hash and the codec read a slot's key, never the
place of an appended form. The store is behind its mutex, keeps one table per content and
never frees one, so two threads that make the same table get the same reference and a game's
hash does not depend on which thread made it. Two threads may start and step two games at
once; one game must not be stepped from two threads at once (`apply` takes `&mut self`). Unit
tests: `ffb-fast-start` `game_start::tests::two_threads_step_two_games_at_once_as_each_alone`
(two drafted matchups, 1,500 legal-list decisions each, the same hash sequence on two threads
as alone; a game moved to another thread keeps its hash) and
`two_threads_pray_on_one_table_as_one` (two threads give 22 players the same temporaries in
opposite orders with appends of their own between: the same players and the same hash; a copy
made before the appends reads what it read) and (step 7) `hires_and_rookies_are_the_positions`
(two threads hire the same star and rookie: the same keys and hash; metadata by origin; the
zap and unzap of a hired rookie; a removal moves players and temporaries down; a copy made
before is unchanged).

**The waits wider than their dialog, in detail** (12-26, round n1):

- *Not* a promise that every code is a rules-legal play. Where the dialog itself offers
  something the rules would not, the list follows the dialog:
  - **Weather Mage** (closed in the q1 follow-up): `weather_mage.rs` keeps the 2D6 sum in
    payload word 0. The list holds the dialog's weathers (sum, ±1, ±2) or the acknowledgement
    of a single option. A stack converted from the engine at that wait has no sum and still
    lists every answer.
  - **SelectBlitzTarget** (12-27): the blitzer and the opposing players who can be blocked and
    are next to him or reachable on foot (`canBeBlitzed`; a target only a jump reaches is left
    out).
  - **MoveDodge, two or more Arm Bar players, a re-roll open**: the offer and a declined
    offer's Arm Bar choice have the same fast state, so the list holds the re-roll answers and
    SELECT_PLAYER of each Arm Bar player and SELECT_NONE. At a real offer SELECT_PLAYER(x) is a
    decline plus the opponent's Arm Bar choice of x, and SELECT_NONE a decline plus the Arm Bar
    cancelled, both made by the dodging coach. SELECT_NONE stays because the opponent's
    "nobody" at a declined offer's Arm Bar wait must be listed (completeness). **Exploitable**:
    a search will prefer SELECT_NONE to DECLINE_RE_ROLL at the offer; treat SELECT_NONE /
    SELECT_PLAYER at this wait as the other coach's answers (mask them for the dodging coach),
    until a step bit in `move_dodge.rs` tells the two waits apart. Players without Arm Bar are
    no longer listed at any MoveDodge wait.
  - **BlockRoll, the defender's die (`NR_OF_DICE < 0`) while an attacker's re-roll is open**:
    the engine asks the attacker's re-roll dialog (re-rolls only), then the defender's die
    dialog (BLOCK_CHOICE only). The fast state is the same for both (a fast DECLINE changes
    nothing), so the list holds both, and `decider()` names the attacker. Taken literally, the
    attacker could pick the defender's die (BLOCK_CHOICE = decline + the die of his choice).
    A search must treat BLOCK_CHOICE at this wait as the defender's answer: give it to the
    other coach (`prompt().block.chooser_home`), not to `decider()`. This needs a step bit in
    `block_roll.rs` to close; the design is in `LEGAL_ACTIONS.md` (it goes in with the
    certification re-record, as does the MoveDodge bit).
  - (Closed in round 2: FOLLOWUP is no longer listed at the Fend / Taunt question, nor
    USE_SKILL at the Pass re-roll offer.)

A code is valid with the buffer of the list it came from (a move code names a square and a
route length of that list's route table). `buf.prob(code)` is a move's route success
probability. `Game::legal` on a game that is over, stopped or unported is `NoDecision` with an
empty list.

The reference loop (`crates/ffb-fast/src/legal/selfplay.rs`, `play_random`):

```rust
let mut fx = Box::new(Fx::new());
let mut buf = Box::new(LegalBuf::new());
let mut s = Box::new(Scratch::new());
let (mut g, _) = ffb_fast_start::start_game(&home, &away, data25::BASELINE_OPTIONS, seed)?;
while let game::Status::Decision(_) = g.status() {
    match g.legal(&mut buf, &mut s) {
        Legal::Listed => {
            let code = buf.as_slice()[rng.below(buf.n)];
            g.apply_code(code, &buf, rng.next(), &mut fx);
        }
        Legal::Unsupported(StepId::BuyInducements) => { g.apply_seeded(Action::new(act::BUY_NOTHING, 0, 0), rng.next(), &mut fx); }
        _ => break,
    }
}
```

Action kinds (`ffb_fast::rules::act`, code kind = top byte) the 12-26 merge added, each with a
list rule since round 5 (`LEGAL_ACTIONS.md`):

| Kind | Name | Code form | Listed at |
|---:|---|---|---|
| 80 | `MULTI_BLOCK` | Wide (a: two 7-bit slot+1 fields, bit 14 Stab for the first; b 0) | the declared MultipleBlock player's selection |
| 81 | `BLOCK_CHOICE_FOR_TARGET` | Small (die, target slot) | StepBlockRollMultiple |
| 82 | `RE_ROLL_FOR_TARGET` | Small (target 0-2) | StepBlockRollMultiple, StepDauntlessMultiple, StepFoulAppearanceMultiple |
| 90 | `FURIOUS_OUTBURST_SQUARE` | SquareA | StepFirstMoveFuriousOutburst, StepSecondMoveFuriousOutburst |
| 92 | `RE_ROLL_MODIFIER_CHOICE` | Small (a = `SkillId` of the one modifier skill, b 0) | StepJump: the failed jump's re-roll offer that holds a modifier option (Swift as the Breeze; added m37 round 11, additive: no existing code or order changed) |
| 100 | `KICKOFF_RESULT_CHOICE` | Small (result 2-12) | StepKickoffResultRoll (overtime choice) |

`fast-bench --selfplay` plays such games (`crates/ffb-fast-bridge/src/legal_selfplay.rs`) and
prints how they ended and the end-to-end speed; results in `LEGAL_ACTIONS.md` (Self-play).

## Who decides, and what is asked: `Game::decider`, `Game::prompt` (12-26)

Both live in `crates/ffb-fast/src/legal/prompt.rs`. They are computed on call from the waiting
step entry and the position. The `Game` holds nothing for them, so a game that never calls
them pays nothing (the apply path is unchanged).

```rust
use ffb_fast::legal::prompt::{Prompt, PromptKind, BlockDice, ReRollSources};

g.decider(&self) -> bool          // true: the home coach answers the current decision
g.prompt(&self)  -> Prompt        // plain Copy struct, no allocation
// free forms: prompt::decider(&Machine<Action>, &Position) -> bool,
//             prompt::prompt(&Machine<Action>, &Ctx<D>) -> Prompt

pub struct Prompt {
    pub kind: PromptKind,                  // None, Activation, Action, Setup, Kick, KickoffEvent,
                                           // Touchback, CoinChoice, ReceiveChoice, BlockDice, Pushback,
                                           // FollowUp, ReRoll, SkillUse, Interception, Apothecary,
                                           // Bribe, Mvp, Other
    pub step: StepId,                      // the waiting step, for finer cases
    pub home: bool,                        // = decider()
    pub subject: Slot,                     // acting player / thrower / injured player; NO_SLOT if none
    pub rerolled_action: Option<&'static str>,  // the engine's name ("Dodge", "Rush", "Block", ...)
    pub sources: ReRollSources,            // { team: bool, pro: bool, skill: Option<SkillId> }
    pub roll: Option<i16>,                 // the roll the decision follows, when the step holds it
    pub minimum_roll: Option<i16>,         // the step's minimum; for a rush, the rules' (minimum_roll_gfi)
    pub fumble: bool,                      // a pass decision after a fumbled throw
    pub block: Option<BlockDice>,          // { n: u8, faces: [u8; 5], chooser_home: bool, attacker_chooses: bool }
}
```

`Decision.home` (`status()`) stays what it was: the engine's `active_side`, the playing team.
`decider()` is the coach the existing engine prompts. The derivation follows `ffb-server`
`bot::addressee`: a prompt without a dialog goes to the playing coach, and a dialog goes to the
team or player it names. The cases that differ from `home_playing`:

| Step | Decider |
|---|---|
| BlockRoll, defender's choice (`NR_OF_DICE < 0`) | the defender's coach, once no re-roll of the block is open to the attacker (team re-roll, Pro, Brawler on a Both Down outside a blitz); while one is, the attacker's (the engine asks the re-roll first). The list at that wait holds both answers. |
| Touchback | the receiving coach (`!home_playing`) |
| Intercept | the coach who does not own the thrower |
| Apothecary | the injured player's coach |
| ReceiveChoice | the coin toss's winner (`choosingTeamId`) |
| Mvp | home while home has nominations open, then away |
| Pushback | the pushed player's coach for his Stand Firm and Side Step questions, and for the square once he side-steps; else the attacker's (Grab, the plain push). Grab cancels the Side Step question only where the step's `grab_cancels` does (not in a blitz without the option, not for an attacker whose properties void Grab) |
| Followup | the defender's coach while his Fend or Taunt question is open; else the attacker's |
| BlockDodge, DumpOff, InitPassing in the DumpOff turn mode | the defender's (thrower's) coach |
| Wrestle | the attacker's while he has Wrestle and has not answered, then the defender's |
| DropFallingPlayers (Saboteur) | the side `drop_falling_players::asked_side` names |
| Shadowing, Tentacles, DivingTackle, PickMeUp, the Trickster question | the other coach |
| CatchScatterThrowIn re-roll | the catcher's coach |
| CatchScatterThrowIn, the Diving Catch choice | the acting team in ASK_ACTIVE, the other team in ASK_PASSIVE (the step phase; the step asks the acting team first, then the other, each only when it has a diver or the player under the ball) |
| MoveDodge, the Arm Bar choice (several Arm Bar players) | the other coach, where the wait can only be that choice: a re-roll was used, or no re-roll offer is open (see Known gaps) |
| Apothecary, the RAISE_DEAD position choice (`PH_RAISE_ASKED`) | the raising team, the dead player's opponents |
| HandleDropPlayerContext, the injury modification question | the coach of the player the step asks (`playerId`) |
| BuyInducements | the team of the step's phase (HOME / AWAY) |
| EndTurn (argue the call, bribes) | away, home, then away, home (`secret_weapon_gates`) |

Re-roll offers, the follow-up choice, kick-off events, the pass block and set-up go to the
playing coach. The engine switches `home_playing` for set-up, kick-off events, the pass block
and the Trickster turn, and the fast core does the same.

Verification: `fast-bench --diff --legal` on a live engine game (without `--cache`) now
compares, at every decision, `decider()` with `ffb_fast_bridge::decider_ref::addressee`, a copy
of the server's `addressee` on the engine's game. At each block-dice choice it also compares
`prompt().block` (count, faces, chooser) with the engine's `BlockChoice` prompt. The report has
`DECIDER ...` and `BLOCKDICE ...` lines in `legal.txt`. A cached run cannot do this check: a
recording keeps the prompt's name but not its dialog, and adding the dialog would change the
slow key (a re-recording of the cache). Unit tests: `legal::prompt::tests` (one per family).

Results (12-26, live, `D:/ffb_fast/runs_legal/k1_dec_*`, exe `k1_dec6.exe`):

| Set | Games | Decisions checked | Mismatches | Block dice checks / mismatches |
|---|---:|---:|---:|---:|
| the search team's scope (human v human, `k1_scope20.txt`; run with an earlier exe) | 20 | 29,869 | 0 | 594 / 0 |
| skill set `skill_dir.txt` (every skill fielded) | 862 | 655,603 | 5 (all MoveDodge Arm Bar) | 12,867 / 0 |
| star slice `k1_star300.txt` (first 150 lines of `star.txt`, 300 seeds, both agents) | 600 | 458,802 | 2 (all MoveDodge Arm Bar) | 9,156 / 0 |
| forced set `forced.txt` (360 seeds, both agents) | 720 | 545,348 | 0 | 11,379 / 0 |

On the skill set the count went 7,051 → 96 → 31 → 5. The star slice and the forced set
turned up three more families, now fixed: the RAISE_DEAD position choice at Apothecary (2 + 2),
the injury modification question at HandleDropPlayerContext (1), and the Side Step question
at Pushback when the attacker blitzes with Grab (8).

### Known gaps

What is left, until it reaches 0:

- **MoveDodge, the Arm Bar choice after a declined re-roll** (5 of 8 on the skill set, 2 of 5
  on the star slice). A failed dodge with two or more opposing Arm Bar players next to the
  square left waits for the other coach to pick the Arm Bar player. Once the dodge re-roll is
  declined, this wait has the same payload as the re-roll offer (DODGE re-rolled, no source, no
  re-roll used, `ARM_BAR_CHOICE` clear), and the position is the same too. `decider()` gives the
  other coach only where the wait cannot be the offer: a re-roll was used, or
  `reroll::offer` has no offer open. That covers 3 of 8 and 3 of 5. A declined offer with a
  re-roll still open stays the acting coach's, which is wrong.
  - Bit needed: "the Arm Bar choice is open", one bit set where `fail_dodge` returns
    `Continue` (several Arm Bar players) and cleared by the SELECT_PLAYER / SELECT_NONE answer.
    It fits in the `ROLL` word (bits 12-15 are free above the roll, `ARM_BAR_CHOICE` and the
    7-bit player), so it needs no new Position bytes. It is a `move_dodge.rs` edit, which is
    outside this lane.
  - The engine's step JSON does not hold it either. `StepMoveDodge` writes `armBarPlayerId` and
    `armBarChoice` but not `armBarPlayers`, and before a decline and after one its re-roll state
    is the same. Only the game's dialog parameter (PLAYER_CHOICE, mode ARM_BAR) tells the two
    apart. The bridge could load the bit from a live game. A cached recording does not keep the
    dialog, so loading it there changes the slow key (a re-recording).
  - **What each answer does at either wait (12-26, from the code).** The fast core's `move_dodge::command` and the engine's `handle_command_1121` take every answer at both waits, and they agree:
    - A re-roll answer at the Arm Bar wait: `plain` holds, so it is accepted. USE_RE_ROLL spends the re-roll and rolls the dodge again; the engine's CLIENT_USE_RE_ROLL arm does the same. DECLINE falls again and waits again.
    - SELECT_PLAYER / SELECT_NONE at the re-roll offer: accepted as a decline plus the Arm Bar answer. The engine sets `armBarChoice`, the dodger falls, and the named player is used without any check that he has Arm Bar or is adjacent.
    - So no answer changes state differently from the engine: **not a fast-vs-engine parity hole**. It is a Java quirk, though, and the legal list does hold it. `legal()`'s default arm lists `players(SELECT_PLAYER)` and SELECT_NONE at every MoveDodge wait.
    - At a plain re-roll offer the acting coach can answer SELECT_NONE: the re-roll is declined *and* the opponents' Arm Bar is cancelled. He can also answer SELECT_PLAYER(x): Arm Bar is applied with any player x, even when nobody adjacent has Arm Bar.
    - A search will find SELECT_NONE better than DECLINE_RE_ROLL whenever an Arm Bar player stands next to the square left. Mask these answers if the search should play the GUI's rules.
    - **Narrowed in the list (round n1)**: `legal()` no longer lists a non-Arm-Bar SELECT_PLAYER at any MoveDodge wait, nor SELECT_NONE / SELECT_PLAYER where there are fewer than two Arm Bar players; the re-roll answers are dropped where the wait can only be the choice. At the ambiguous wait the union stays (see "What `legal()` guarantees").
- The other two cases from the first report are closed:
  - **The Diving Catch choice**: the step phase tells who is asked (ASK_ACTIVE for the acting
    team, ASK_PASSIVE for the other). The step asks the acting team first and the other team
    second, and each only when it has a candidate, so the phase is enough and the divers'
    identities are not needed.
  - **The BlockRoll defender's choice**: Brawler is never offered in a blitz
    (`evaluateBrawlerAvailability`). The open-re-roll test now has that condition.

Also in `legal::prompt`:
- `skill_name(SkillId) -> &'static str`: the engine's `SkillId::display_name` (Java
  `Skill.getName()`, bb2025 spelling). The bridge test
  `decider_ref::tests::the_skill_names_are_the_engines` checks all 204 skills against the
  engine.
### Odds helpers: `legal::odds` (12-27)

Thin wrappers over the functions the steps themselves roll against (now all public), so a
helper's number is the step's number in the same position. `legal()` computes none of them (it
lists codes and tries the rest; it never reads a target number), so they are separate calls
and cost nothing unless called; no allocation, nothing on the apply or list path.

```rust
use ffb_fast::legal::odds;
odds::block_dice(pos, defender) -> i32          // the acting player's block dice against defender
                                                // (ServerUtilBlock::total_block_dice, no Dauntless):
                                                // n > 0 the attacker chooses of n, n < 0 the defender of -n
odds::pass_minimum(pos, thrower, to) -> Option<i32>   // the d6 an accurate pass needs; None out of
                                                // range; Some(0): no passing ability (fumbles)
odds::catch_minimum(pos, catcher, accurate) -> i32    // AG + catch modifiers, at least 2
                                                // (accurate pass: Diving Catch; else a hand-off)
odds::foul_armour_target(pos, fouler, victim) -> i32  // the 2D6 total that breaks armour: AV - net
                                                // foul assists (breaks on this or more)
odds::p_skill_roll(minimum) -> f64              // a 6 always, a 1 never; 0 for minimum 0
odds::p_2d6_at_least(target) -> f64
```

Left out (each a choice or a step's own flow): re-rolls, Pro, Brawler, the modifying-skill
questions, Dauntless and Horns-like changes at the block, interceptions, Dirty Player / Sneaky
Git and the referee at a foul. `block_dice` reads the acting player: for another attacker, set
`acting.slot` on a copy. A route's success probability is `buf.prob(code)` (the dodge, rush and
pick-up odds along it). Unit test: `legal::odds::tests::the_odds_helpers_read_the_steps_numbers`.

### Player cost: not on the shared table

Not added. The shared player table (`PlayerData`, `players::TableX`) lives in `state.rs` and
`players.rs`, both in the differential cache's conversion key (`cache.rs`
`FFB_CACHE_KEY_CONV`): a new field there makes every recording convert again, and it changes
the table identity (`TableX::same`, the content hash the store keys on). That is a
certification-time change, not a free one. The cost is at hand where a game is built:
`ffb_fast_start::team::position(i).cost` (`PositionRow::cost`) for a `PlayerSpec` with
`Pos::Roster(i)`, and `start_game` returns the slot of each player (`slots`), so a search can
keep a `[i32; 64]` cost table per game root, outside the `Game`, at no cost to the copy.

## Answers to the search agent (12-26)

**1. Route probability through the ball square.** Yes, the route probability includes the
pick-up roll, by design. The legal lists set `Routes::through_ball = true`
(`legal.rs` `Lister::moves`, also before `jump_search`), because the engine plays a path over a
loose ball: the player picks it up and moves on. The step onto the ball square multiplies in
`max(1/6, (7 - min)/6)`, with `min` from `steps::pick_up::minimum_roll` (AG, or 2 for Secure
the Ball; +1 in Pouring Rain unless the player ignores weather; +1 per opponent tackle zone on
the ball unless he ignores them for pick-ups; -1 Extra Arms). See `routes.rs` `run`.

The probability is the product, per step, of:
- the dodge, when the square left is in an opponent's tackle zone and the player does not
  ignore tackle zones when moving. `DodgeTable::prob`: AG + the zones on the target that count
  for dodging, +1 if a `MAKES_DODGING_HARDER` opponent (Prehensile Tail) marks the square left,
  -1 Two Heads, -1 Titchy, minimum 2;
- the rush, from `moves::minimum_roll_gfi` (weather included), on each step past MA. Sprint's
  extra rushes add layers;
- the pick-up, on the ball square;
- for a jump, the jump's own probability from the step.

It does not cover:
- re-rolls of any kind (team, Dodge, Sure Feet, Sure Hands, Pro);
- Diving Tackle, Break Tackle, Tentacles, Shadowing;
- the activation negatraits (Bone Head, Really Stupid, Animal Savagery and the others: rolled
  at declaration, before the route);
- interceptions, the catch, and the turnover itself.

A natural 1 always fails, so a step is at most 5/6. Without `through_ball` (the policy form,
`mde::find_routes`) the ball square ends a route instead.

**2. Square frames.** `KICK_BALL` is always in the home frame: the kicking coach names the
square as if he were the home team, and `kick::command` mirrors it (`Coord::transform`, across
the centre line) when the away team kicks (`steps/kickoff.rs`). Per kind
(`rules.rs` `act`):
- Home frame (mirrored by the step for the away side):
  - `KICK_BALL` (kicking team);
  - `PLACE_PLAYER`, at set-up and at the kick-off placements (Quick Snap, Solid Defence, High
    Kick), by the placed player's team (`setup::setup_player`, `apply_kickoff_result`);
  - `THROW_TEAM_MATE` (thrower's team, `init_throw_team_mate`);
  - `PUNT` (punter's team, `punt_steps`);
  - `SWOOP` (thrown player's team, `swoop`);
  - `WIZARD_SPELL` (the casting team, `wizard`).
- Absolute (board coordinates, not mirrored):
  - `MOVE` / `BLITZ_MOVE` route squares;
  - `PUSH_TO`, `PASS`, `HIT_AND_RUN`, `TRICKSTER_MOVE`, `PLACE_BALL_SQUARE`,
    `RAIDING_PARTY_TARGET`, `FURIOUS_OUTBURST_SQUARE`.
- `decode` gives each code back in its own frame. `buf.prob` and the routes are absolute.

**3. Serialising a `Game`.** There is no public or stable byte format.
- `ffb-fast-bridge` `codec.rs` writes a `Position` and the player tables, but it is
  `pub(crate)`, has no `Machine` or dice, and its layout belongs to one build (it is part of
  the differential cache's key).
- (m38) Format version. Every position and table buffer begins with `codec::FORMAT`: the
  magic `FFC` and the version byte `codec::FORMAT_VERSION` (now 1). Decoding a buffer without
  this build's header (an m37 recording's position had none, or another version byte) returns
  `CodecError::Version` before any field is read: a saved state of another format is an
  error, never a wrong read (`codec::tests::another_format_version_is_the_version_error`).
  Bump rule: raise `FORMAT_VERSION` by one on any layout change of `Position`, `Players` (its
  position-owned part), `Table` / `Raise` / `PlayerData`, or the form keys (`base_desc`,
  `put_desc`, the meaning of a form number). The version is hashed into `cache::conv_key`,
  so a differential recording (which stores codec bytes) of another version is reconverted
  from its engine side.
- In one process, `Game` is a plain value: `Clone` / `copy_from` copy its parts (7,200 bytes,
  m38 measured and tested).
  `Position` points to the match's `&'static` player table.
- (m37 r18) A caller cannot build a `Position`'s players from bytes. `Players` has private
  fields. It is made only by `Players::shared`, where every slot reads its own table player,
  and it is changed only by the steps (and by the bridge's checked `set_grants` /
  `with_zaps` / `set_state`). Each slot's form goes through one checked setter: below the
  number of forms the position reads (the table's 148, step 4: or its variant forms). The read
  of a form never leaves those forms, and a form out of range is never written. `Game::new` /
  `at_decision` take a `Position` made that way, by `start_game`, by the bridge's conversion,
  or by a copy. (Step 3b) The one path that takes form bytes from outside, the codec's
  `position_of_bytes` (crate-private, the differential cache), reads them through
  `Players::set_state`: a form out of range, a frog form the table does not hold, a zap
  entry's slot or form out of range, a raise cell past the candidates, (step 4) a grant out
  of range or one the table holds no variant for, (step 5) or temporaries on an empty slot or
  a code `temp::apply` refuses returns an error, never a wild read
  (`codec::tests::bad_bytes_are_errors`). (Step 5) The bytes hold each slot's base form and
  temporaries, not the place of his form: the forms are found or appended again on reading.
  (Step 7) And the raise slots; a base form of the table is one byte, a virtual base (a hired
  player, a rookie, the empty slot a removal leaves, or its frog) an escape byte and its origin
  (`codec::put_desc`), made again from the table's candidates on reading.
- To resume, use the seed and the actions: `start_game(home, away, BASELINE_OPTIONS, seed)`,
  then replay. The replay is exact, dice order included. `apply_seeded(a, s)` / `apply_code(c,
  buf, s)` reset the dice to `SeededDice::new(s)` before each apply (`game.rs`), so keep each
  apply's seed. `apply_code_own` / `apply` go on from the game's own dice, so a replay from the
  start, in the same order, is just as exact.
- Store `Action`s (`legal::decode(code, &buf)`), not codes: a move code names a route of the
  list it came from, an indexed player set an entry of its side table. Determinism is tested (`game::tests::applies_are_deterministic_by_seed_and_by_dice`).

**4. Set-up without `legal()`.** Yes, the caller can skip `legal()` at set-up.
- Every non-move code but an indexed player set (12-29, section 1) decodes without the
  buffer: `decode` reads `buf` only for routes and the indexed sets' table, and
  `legal::encode(&Action::new(act::PLACE_PLAYER, slot, sq.pack()))` builds the code directly.
  You can also skip codes and call `g.apply(Action::new(act::PLACE_PLAYER, slot,
  home_frame_sq.pack()), &mut fx)`, then `act::CONFIRM_SETUP`. Placements roll no dice.
- An illegal placement does nothing and the game keeps waiting at Setup
  (`setup::setup_player`): a player of the team not setting up, an occupied square, or
  `NO_SLOT`. A square in the other half, or a bad formation, is not refused at placement (as
  in the engine). `CONFIRM_SETUP` then runs `check_setup`. On a bad formation the step resets
  `END_SETUP` and waits again ("the coach tries again"): the list leaves `CONFIRM_SETUP` out
  there.
- There is no whole-formation command. 11 placements plus a confirm cost about 12 applies at
  about 156 ns each (scope set, `--kinds`), against one Setup `legal()` of about 3.9 µs (2,376
  codes, one trial: the confirm).
- A `legal_count` would be trivial at set-up (reserve players × free squares of the half, plus
  the board's placed players, plus the confirm) but is not added: the list format is unchanged,
  and skipping `legal()` at set-up is cheaper than counting.

**5. Edge cases.**
- `Unported(step)`: a leaf. The fast core does not play that rule and the game cannot go on
  natively. It is a truncated game with no result. Their reading is right.
- `Stopped(Overflow)`: a fixed buffer is full (stack or effects; `machine.rs` `Halt::Overflow`,
  "a defect of the caps, never a game state"). Treat it as a leaf too. It was never seen in the
  runs below.
- `Stopped(Empty)`: terminal, but not a finished game. The step stack ran out with the game not
  over, and the engine does the same there (no prompt, not over; `LEGAL_ACTIONS.md`
  "Fast-core findings", class B). It comes from END_TURN inside a kick-off Blitz turn or a
  Trickster turn. The score at that point is a mid-game score: treat it as a terminal node
  scored by your own evaluation, not as the match result. Its share in the random 18-matchup
  self-play was 16/720 = 2.2 %. In their scope it was 0: the engine self-play
  (`--legal-engine-selfplay`, `D:/ffb_fast/runs_legal/k1_scope.txt`, 200 games, 44,547
  decisions) gave 200 over, 0 out of sync, 0 differences, 0 Unported, 0 Stopped. The stand-alone
  `--selfplay` of the same 200 games also ended 200 over, with 0 refused codes.
- A length or repetition cap is needed. Both engines can circle (`UseSkill Block` repeated,
  and Trickster's three answers each change the step's payload), and self-play caps at 20,000
  decisions.
- Team load: `ffb_fast_io::parse_team(text, side)` then
  `ffb_fast_start::start_game(&home, &away, data25::BASELINE_OPTIONS, seed)` is right.
- `ffb_fast_io::team()` was a defect, now fixed: a missing or unreadable team file silently
  gave a team drafted from the roster (or the lineman team). `team` now returns `Err` naming the
  file. The old behaviour is `ffb_fast_io::team_or_drafted`, which the bridge's
  stand-alone-start check uses to match the harness. Test:
  `ffb-fast-io` `tests::an_unreadable_team_file_is_an_error`.

## What is missing

- **Legal actions**: on branch `fast-core-legal` (above); the purchase dialog has no list yet
  (`Unsupported(BuyInducements)`).
- **Stand-alone start**: merged (`ffb_fast_start::start_game`, above). Not yet: players with
  advancement skills, hires of stars and mercenaries at BuyInducements (`STANDALONE_START.md`).
- **Unported rules** hand back `Status::Unported(step)`. The game cannot go on natively; drop
  that node (or, in the bridge, finish it in the engine). The share of native decisions per
  matchup is in `COVERAGE_STATUS.md`.
- No exact hash with the dice (spec §4.6 "exact hash"). Add the dice words to `state_hash`'s
  words if you ever need one.
- **Memory of tables and form stores (m37 r18, a stated limit).**
  - Player tables (`TableX`) are interned for the life of the process, one per content, and so are their form stores (`ffb_fast_start::game_start::append_forms`). Nothing frees them.
  - Memory grows with the number of distinct team tables and distinct form combinations, not with the number of games.
  - Measured by `the_form_store_does_not_grow_with_the_games`, 16,000 games of one match with 0 to 3 random prayers or a trained skill each:
    - 634 forms after 2,000 games; the same 2,000 games again append nothing;
    - 772 forms after 4,000 games, 936 after 8,000, 1,216 after 16,000;
    - 338 KB, then 726 KB after one doubling.
  - One form costs 1,144 bytes (the player plus his key). A new prayer combination appends at most 16 forms, about 18 KB. The blocks given up when a store doubles cost at most the live size again.
  - Cap: 65,535 forms per table. Past it, the prayer refuses loudly (`Status::Unported`), never silently.
  - A process that plays an unbounded variety of rosters or purchases grows without bound.
  - A "drop all tables when no `Position` is alive" call is a possible later addition.
  - Self-play from the stand-alone start buys nothing yet (purchases are not ported), so its games append no forms: `FORM-STORES tables=0` after 3,000 games.
