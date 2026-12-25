# Search API: copy, step and hash a fast game

For a search (MCTS / AlphaGo-style, `docs/ALPHA_BACKLOG.md`) on the fast core. Two modules of
`crates/ffb-fast`, re-exported from `lib.rs`:

- `ffb_fast::game`: `Game`, `Status`, `Decision`, `Stop`. Copy a game, apply an action with
  dice, read where the game stands.
- `ffb_fast::state_hash`: `state_hash(pos, machine, path) -> u64` (also `Game::hash`), the
  transposition hash. It ignores the dice.

`crates/ffb-fast-bridge/src/search_api.rs` gives you a mid-game `Game` from a game of the
existing engine (`game_at`). Its tests also check the API against the differential runner.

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
g.machine() -> &Machine<Action>  // ditto (legal(pos, machine, out) on fast-core-legal)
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
let (root, _) = ffb_fast_bridge::search_api::game_at(7, "lineman", "lineman",
    AgentKind::Heuristic { temp_scale: 1.0 }, 100)?;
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

## Getting a mid-game `Game` today

Until the stand-alone start is done, a game starts in the existing engine. The engine plays the
pregame and the turns before, and the fast core enters at a decision as the differential runner
does:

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
| `Position` | `target`, `folded_blitz_target`, `acting` (8 fields), `used` of every slot that holds a player, `move_squares` (in order: trickster reads the first), `pass_block` (6 fields), players' table identity (raise cells, tracked grant, Wisdom grant) | the root table and its candidates and grants (d); `used` of a slot with neither square nor state (c) |
| `Scalars` | all of them (about 110 fields, `overlay` entries and `pregame` included) | none |
| `TurnData` | 24 of 26 fields (`flags` without `TURN_STARTED`) | `blitzing` (c), the `TURN_STARTED` bit (c) |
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
  - the flip test: 160 hashed flips each change the hash, and all of them give distinct
    hashes; 9 skipped flips leave the hash unchanged;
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

## What is missing

- **Legal actions**: not here. `legal(pos, machine, out)` is built on branch `fast-core-legal`
  (`LEGAL_ACTIONS_DESIGN.md`). Until it merges, a search can only replay agent actions or
  build `Action`s by hand.
- **Stand-alone start**: on branch `fast-core-start` (`PREGAME_DESIGN.md`). It will return a
  `Game` through `Game::new` / `Game::start`. Until then use `game_at`, which needs the
  existing engine (the bridge crate).
- **Unported rules** hand back `Status::Unported(step)`. The game cannot go on natively; drop
  that node (or, in the bridge, finish it in the engine). The share of native decisions per
  matchup is in `COVERAGE_STATUS.md`.
- No exact hash with the dice (spec §4.6 "exact hash"). Add the dice words to `state_hash`'s
  words if you ever need one.
