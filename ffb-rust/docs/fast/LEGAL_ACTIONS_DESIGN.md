# Legal actions at every decision in ffb-fast (BB2025): design

Status 2026-12-25: design only, nothing implemented. Written read-only against the `fast-core`
checkout in `ffb-fast-cache-wt`. Backlog: F13.1-F13.11 of `docs/FAST_CORE_SPEC.md:1546-1577`,
spec §7 (:482-523), §8 (:527-579), §12 (:752-811); consumer: `docs/ALPHA_BACKLOG.md` (A2.3
action index, A3 search; its §F needs at :494-500). Paths are relative to `crates/` unless they
start with `docs/`. "Not verified" marks claims I did not read in the code.

## 1. Goal

For every decision of a BB2025 game, a function

```rust
fn legal(pos: &Position, m: &Machine<Action>, out: &mut LegalBuf) -> Legal
```

returns every action the engine accepts there and nothing it rejects, in a fixed canonical
order, with no allocation, in 100-500 ns without routes (spec §12.1, :760-770), and a second
level that expands one player's targets (spec §7.4) in 1-3 µs, with routes 3-6 µs (§12.4).

"Accepts" means the existing engine's step at that decision applies the command and does not
answer with an unchanged wait. The truth is the engine's step code, not an agent's list.

## 2. Where legal actions come from today

| Source | What | Exact? |
|---|---|---|
| `ffb-engine/src/legal_actions/mod.rs` | the agents' helpers: `legal_activate_player_actions` (:20), `eligible_players_for_activation` (:954), `legal_move_targets` (:1041, adjacent empty squares + jump targets, capped at MA+GFI, sorted by (x,y)), `jump_move_targets` (:1072), `legal_blitz_move_targets` (:1117, a BFS), `bfs_path` (:1178), `legal_block_targets` (:1214), `legal_handoff_receivers` (:1256), `legal_throw_team_mate_targets` (:1285), `legal_pass_receivers` (:1330), `dump_off_receivers` (:1376), `legal_foul_targets` (:1444), `legal_kickoff_targets` (:1481, the opponent half), `legal_inducement_purchases` (:1514, power set of single units, cap 20), `legal_skill_choices` (:1551), `canonical_setup_action` (:1580, the one scripted formation) | no: built for the Java ParityRunner's contract, `HashSet` / `VecDeque` / `Vec`; single units of inducements only; setup gives one action |
| The prompt's payload (`ffb-model` `AgentPrompt`, 60 variants live in BB2025: `docs/fast/prompts.md:93-174`) | eligible players, squares, dice, candidate lists | partly: the list the step offers; the answer space around it (re-roll yes/no, skill use, pass vs hail mary) is implied |
| `ffb-engine/src/agent/random_agent.rs:486` `act` (one arm per prompt, through about :2238) and `heuristic_agent.rs` (uses the helpers above, e.g. :4113, :4180, :4277, :4571) | one action per prompt | no: a choice, not a list |
| `ffb-parity/src/decision_record.rs:86` `turn_options` | per player the categories MOVE, BLOCK, BLITZ, PASS, HANDOFF, FOUL, SECURE + specials (:49-56) for BC records | categories only |
| `ffb-parity/src/replay/mde.rs:344` `reach_of`, :359 `find_routes` | per square the routes of one player (BC labels) | exact for the BC labels it defines (§6) |
| ffb-fast | none: the fast engine takes an `Action` (`ffb-fast/src/rules.rs:16-206`) and applies it; a refused one is a step result, not a list | - |

None is a sound and complete list, so F13 builds its own, and tests it against the steps.

## 3. Decisions in the fast engine

A decision is `Halt::Decision` (`ffb-fast/src/machine.rs:309-311`): the current entry waits for
a command (`Machine::at_decision`, :337-339). The entry's `StepId` and its payload (phase words,
`stack.rs` `Entry`) plus the position decide the prompt; the fast engine has no prompt object.
The generator therefore dispatches on (waiting `StepId`, phase), one arm per pair, the same arms
the bridge's runner reaches through the engine's prompt (`ffb-fast-bridge/src/runner.rs:1123`
`action_of` maps every engine action to a fast `Action`).

## 4. Prompt kinds live under BB2025 and their action sets

From `docs/fast/prompts.md:99-174` (raisers) and the fast `act::*` kinds
(`ffb-fast/src/rules.rs:43-206`). "Reads" is the fast state the list needs. Canonical order is
always: kind, then slot ascending, then square by (x, y) ascending (the engine helpers' order,
`legal_actions/mod.rs:1041`), then argument ascending, unless stated.

| Group | Prompts (prompts.md #) | Action set | Reads | Notes |
|---|---|---|---|---|
| Activation | ActivatePlayer (7), ConfirmEndAction (68), BombRethrow (39), BlitzBlockSkill (42) | per eligible player each declarable `PlayerAction` (`act::ACTIVATE`), with a target where the declaration carries one (`ACTIVATE_WITH_TARGET`: gaze, keg; `runner.rs:1137-1160`); end turn; deselect / confirm | `Players`, board, `turn`, `used`, `Acting`, `Scalars` (blitz/pass/foul/handoff used, stalling) | the largest set; two-level (players x actions first) |
| Move and target squares | Move (8), PuntTarget (10), SwoopTarget (11), HitAndRun (13), FuriousOutburstSquare (14), PlaceCarriedPlayer (15), RaidingParty (16), TricksterMove (18), PlaceBallSquare (19), Pushback (20), FollowUp (12), Touchback (35) | one square each (Move: one step, a target with its route, or a whole route; §5), follow-up yes / no | board, tackle zones (`moves.rs` `adjacent_with_tacklezones`), `MoveSquares` (`state.rs`, cap 24) for Move, pushback squares from the step payload | Pushback squares are the step's; Move is the only one needing search |
| Player targets | BlitzTarget (2), ReBlockTarget (1), MultiBlockTargets (53), BlastinTarget (17), Interception (26), DumpOffTarget (40), ThrowTeamMateTarget (9), PlayerChoice (54), SwarmingPlayers (71), KickoffReturn (36) | one slot each (multi-block: up to 2; PlayerChoice: per reason one slot or none) | board, `Players`, the step's candidate words | PlayerChoice has 25 raisers (`prompts.md:155`); each reason is its own arm |
| Dice and re-rolls | BlockChoice (3), BlockSkillReRoll (4), ReRollOffer (21), ReRollForTargets (22), BlockRollsForTargets (66), KickOffResult (63) | block die index (distinct faces only, §8); re-roll source or none; per target order | step payload (dice), `turn` re-rolls, `used`, skills | |
| Skill and yes / no | SkillUse (23), BlockKind (43), KickSkill (41), PuntToCrowd (64), PickUpChoice (65), BloodlustAction (70), InformationOkay (69) | use / do not use, or the step's two to three options | `used`, skills, step payload | SkillUse: 40 raisers; the answer set is always {use, decline} for the named skill |
| Apothecary and raise | ApothecaryChoice (27), UseApothecary (28), UseApothecaries (29), RegenerationReRolls (57), SelectPosition (55), SelectKeyword (56) | yes / no; subset of players; one raise position (`Raise` candidates, `players.rs:43-59`, `RAISE_CANDIDATES = 3`) | `Scalars` apothecaries, `Raise` | |
| Kick-off and setup | CoinChoice (33), ReceiveChoice (34), KickBall (37), TeamSetup (30), SwarmingPlacement (31), KickoffEventPlacement (38) | heads / tails; receive / kick; kick square (opponent half, `legal_actions/mod.rs:1481-1498`, 182 squares); placements | board, setup zones, options (`max_players_*`) | Setup and placements are not searched (ALPHA C5, `docs/ALPHA_BACKLOG.md:140-143`); the list is still provided, two-level |
| Inducements and fouls | BuyPrayersAndInducements (46), UseInducement (49), WizardSpell (50), IllegalSubstitution (51), SelectWeather (59), SelectSkill (58), ArgueTheCall (60), Bribes (61), BriberyAndCorruption (62) | purchase vectors; use / not, inducement type; spell square; weather; skill id; subsets of players (`act::ARGUE_PLAYERS`, `act::BRIBE_PLAYERS`, `runner.rs:1116-1121`) | `TurnData` inducement fields, `Pregame`, gold | purchases not searched (C5); the purchase list is offered for the BC policy and for tests |

Every row above is a "not yet built" list; no arm exists today. The 14 prompts with no live
raiser (`prompts.md:101-173`: BlockTarget, GazeTarget, BlockChoiceProperties, PilingOn,
DefenderAction, SetupError, BuyCards, BuyInducements, PettyCash, WinningsReRoll, Journeymen,
ConcedeGame, StartGame, GameStatistics) get no arm. Concede is outside the rules list (not
verified whether §A needs it).

## 5. Representation

### 5.1 Size of the existing type

`Action { kind: u8, a: i16, b: i16, path: Path }` (`rules.rs:16-40`) with `Path { n: u8, sq:
[Coord; 32] }` and `Coord` two `i8` (`geom.rs:31-41`): 70 bytes. A list of 256 is 18 KB per
decision, which alone would cost more than the 500 ns target to write and to read.

### 5.2 Decision: a compact 32-bit code in the list, decoded on apply

```rust
#[repr(transparent)] pub struct Code(u32);       // kind 8 | slot 6 | square 9 | arg 9 (spec §7.1)
pub struct LegalBuf { codes: [Code; CAP], n: u16, lists: [u8; LCAP], ln: u16 }
fn decode(c: Code, buf: &LegalBuf, ctx: &RouteCtx) -> Action;
```

- `kind` is the `act::*` kind (1-52, `rules.rs:43-206`); `slot` 0..63; `square` 0..389 or
  0x1FF for none (`geom.rs:11` `SQUARES = 390`); `arg` a small argument (player action, die
  index, skill index, raise candidate, inducement type).
- The 18 live Action kinds that do not fit (`prompts.md` §(c): lists, strings) put their list
  in `lists` and `arg` is the offset. Player subsets (argue, bribes, apothecaries) are a 64-bit
  mask in `lists` (8 bytes); purchase vectors (17 counts + up to two hired positions + a skill)
  fit in 24 bytes.
- A route is never in the list. A Move with route is (`MOVE_TO`, slot, target square, route
  index); `decode` asks the route search for the path (§6). This is ALPHA A2.3's MOVE_TO /
  MOVE_SHORT (`docs/ALPHA_BACKLOG.md:527`).
- The code is also the policy-head index basis: a `Code` maps to a fixed index by a table, so
  the network never sees `Action`.

Rejected: a fixed array of `Action` (size, §5.1); a variable-length byte stream (no random
access for the search's child index).

### 5.3 Capacities

No maximum is measured today; the numbers below are bounds from the rules, to be replaced by
measured maxima (item L2) before the caps are fixed.

| List | Bound from rules | Proposed cap |
|---|---|---|
| ActivatePlayer, first level | 16 players x about 10 declarable actions + end turn (not verified per player) | measure; 256 provisional |
| Move, one step | 8 adjacent + jump / leap squares (2-square ring 16) | 24 |
| Move, targets of one player | reachable squares with MA + 2 or 3 rushes: at most 390 | 390 (one per square) |
| Kick square | 182 (`legal_actions/mod.rs:1485-1496`) | 182 |
| Setup, first level | 16 players x 195 squares | two-level: players, then squares; 195 |
| PlayerChoice / targets | 32 | 32 |
| Purchase vectors | product of counts per type under the budget: can exceed thousands | enumerate on demand by an iterator, never as one list |

`Overflow` is a defect, as for the machine (`machine.rs:318-319`): a debug assertion, and the
measurement run reports it.

## 6. Route searches in array form

Search inventory: `docs/fast/routes.md` (F2.8). The searches a rule uses and the one the BC
labels use:

| Id | Engine | Used by | Fast need |
|---|---|---|---|
| a1 | PathFinderWithPassBlockSupport (A*), `path_finder_with_pass_block_support.rs:325/340/363/377` | the stalling check, `stalling_extension.rs:129` | already re-expressed as a BFS in `ffb-fast/src/select.rs` (`is_considered_stalling`) and equal on the matrix |
| a3 | PathFinderExtension / jump validity, `ffb-mechanics/src/bb2025/jump_mechanic.rs:58` | jump validity | `is_valid_jump` exists in ffb-fast (moves.rs and others) |
| b | `mde::find_routes` (`ffb-parity/src/replay/mde.rs:359-429`), `reach_of` (:344) | BC labels: model_agent.rs:277/551/619, decisions.rs:1099, `decision_record.rs:18`, :824 (per routes.md) | the route list for Move targets: **to build** |
| b2 | `mde::find_all_paths` | BC data | later |
| c | `path_probability::find_all_paths` | tests only | none |

Search b is the one F13 needs: it defines what MOVE_TO with a route index means. Its algorithm
(mde.rs:359-429): a layered BFS by number of steps from the player's square; the frontier of a
layer sorted by (x, y); the eight directions in a fixed `DIRS` order; per step the dodge
probability from `DodgeModifierFactory` and the rush probability; a route dominates another to
the same square when its probability is higher by more than 1e-12; a square with a loose ball
ends the route; probabilities in `f64`. The result is `Routes`, layers of `HashMap` (:290-324)
with `options`, `safest`, `shortest`, `path`.

Array form, same algorithm (D5, spec §8):

- Layers as arrays indexed by square (390), each cell `(prob: f64, parent: u16, rushes: u8,
  steps: u8)`; the frontier as a square list kept in (x, y) order by construction (scan squares
  in order with a layer bitboard, not a sort).
- The `HashMap` iteration the BC code exposes (`options`) is replaced by square order. Any place
  where mde.rs reads a `HashMap` in its own iteration order must be found first: if the BC
  labels depend on that order, the fast form reproduces the label, not the order (not verified;
  item L6 reads it).
- Dodge probability: from `moves.rs` (`update_move_squares` computes dodge and rush minima;
  `adjacent_with_tacklezones` is a bitboard) and the dodge modifiers the move steps already
  use. Equal `f64` values need the same formula and the same order of operations as the
  engine's factory; compare bit-for-bit in the route differential.
- Shared with `fastpath.rs` (the plain-square and plain-end fast paths): the "no tackle zone,
  no rush" test per square, so a route through plain squares needs no dodge evaluation.
- Cache (spec §8.4): per (position hash of the mover's neighbourhood, slot) the last route
  table; debug builds recompute on every hit and assert equality.
- Prefilter: squares beyond MA + rushes in Chebyshev distance are never expanded.

Target (spec §12.3): reach of one player 1-2 µs (today about 20 µs), one route under 1 µs.

## 7. Two levels

Level 1 (`legal`): every action that needs no route: activations as (slot, PlayerAction), end
turn, every non-move prompt's full list, and for a moving player the one-step squares plus one
MOVE_TO per reachable target square (the target set is the reach bitboard, which needs the
layered search's reachability but not its per-route probabilities; a cheaper flood fill with
the same rules gives the same set: to prove in L7).

Level 2 (`expand(slot)` / `routes(slot, target)`): the routes to one target, the per-target
probabilities for the policy features, a player's block / foul / pass targets after
declaration when the search wants them before declaring (spec §7.4).

## 8. Block-dice outcome classes

`ffb-fast/src/block_class.rs` groups block faces into classes (Push faces merged, Stumbles with
Pow or Push, Both Down with Skull under conditions); measured 4.1 / 10.5 / 16.8 outcomes for 1 /
2 / 3 dice, equal on 13.16 M comparisons (spec Log). Two uses:

- **Chance nodes** (the roll): ALPHA A3.3 (`docs/ALPHA_BACKLOG.md:560`) finds outcome classes
  by enumeration; `block_class.rs` is a cross-check only. Not part of `legal`.
- **Decision nodes** (BlockChoice): the legal list offers one die index per distinct face, the
  lowest index first. Two dice showing the same face are one action: the engine's result does
  not depend on which index of equal faces is chosen (to prove per face in L9 by applying both
  and comparing positions). This shrinks 2- and 3-dice choices without losing an outcome.

## 9. Tests

| Test | How | Source of truth |
|---|---|---|
| Soundness | for every listed code at a decision: clone, `decode`, apply; the step must not refuse (no unchanged re-wait, no `Unported` beyond today's) | the fast steps, which equal the engine on 10.31 M decisions (`docs/fast/COVERAGE_STATUS.md`) |
| Completeness against the agents | the engine's chosen action at each cached decision (`ffb-fast-bridge/src/cache.rs:10-20` keeps the agent's action) mapped with `action_of` (`runner.rs:1123`) must be in the list | the cache: 13,612 games, 10.3 M decisions, no engine run |
| Completeness against the helpers | where `legal_actions/mod.rs` gives a list (move targets, block, foul, pass, hand-off, TTM, kick), each of its entries is in the fast list; the reverse differences are listed and explained | the helpers |
| Completeness by perturbation | per decision, every code of the full code space for that prompt kind not in the list is applied to a clone and must be refused | the fast steps; run on a sample, it is slow |
| Order | the list is sorted by the canonical key; same position, same list, across runs and builds | - |
| Route differential | for each Move decision in the cache: fast `reach` vs `mde::reach_of` on the converted game: same target set, same route count per square, same paths, `f64` bit-equal | mde.rs (bridge test, engine linked) |
| Allocation | a counting allocator in the test binary: zero allocations in `legal` and `expand` | - |
| Speed | fast-bench: ns per `legal` over the matrix positions, p50 / p99 | spec §12.1 |

The coverage sets of `COVERAGE_STATUS.md:37-45` (bias, skill, options, star, inducement, full)
are the inputs; each prompt arm counts its decisions so an arm never reached is reported.

## 10. Items

| # | Item | Size | Depends on |
|---|---|---|---|
| L1 | `Code`, `LegalBuf`, `decode`, the side list; canonical key; dispatch skeleton on (StepId, phase) | M | - |
| L2 | Measurement run: per prompt arm the maximum list size and the distribution over the full matrix; caps fixed from it | S | L1 + first arms |
| L3 | Simple arms: yes / no, coin, receive, skill use, re-roll offer, apothecary, information, raise position, weather, player choice reasons | M | L1 |
| L4 | Activation arm (players x actions, end turn, targets carried by declarations) | L | L1 |
| L5 | One-step move, squares prompts (pushback, follow-up, touchback, punt, swoop, hit and run, trickster, place ball, raiding party, outburst, carried player), kick square | M | L1 |
| L6 | Route search b in array form, `reach` bitboard, route differential vs `mde` | L | - |
| L7 | MOVE_TO targets in level 1, routes in level 2, route cache with debug recheck | M | L5, L6 |
| L8 | Target arms: blitz, re-block, multi-block, blastin, interception, dump-off, TTM, swarming players, kick-off return; level-2 block / foul / pass targets | M | L4 |
| L9 | Block-dice arms with distinct-face reduction and its proof test | S | L3 |
| L10 | Inducement arms: use inducement, wizard spell, bribes, argue, B&C, purchase iterator | M | L3 |
| L11 | Setup and placement arms (two-level) | M | L1 |
| L12 | Soundness + completeness tests over the cache (all sets), order test, allocation test | M | L3-L11 |
| L13 | Speed: fast-bench row, p50 / p99 per arm; tune to 100-500 ns (level 1 without routes) | S | L12 |

Counts: 13 items: 3 S, 8 M, 2 L. The critical path for ALPHA A2/A3 is L1, L3, L4, L5, L6,
L7, L8, L9, L12, L13; setup, placements and purchases (L10 purchase part, L11) are not searched
(C5) and can trail.

## 11. Risks

- **The engine accepts more than the prompt says.** Steps take commands the prompt payload does
  not list (e.g. a different square at a Move prompt). Soundness against the fast steps catches
  lists that are too large; only perturbation (§9) catches lists that are too small. Cost: the
  perturbation test is slow and runs on a sample.
- **Activation legality spread over many steps.** What can be declared is decided in
  `step_init_selecting.rs` and the skill behaviours; the fast port of that step is partly
  refused today for some declarations (`runner.rs:1128-1133`). The list must not offer what the
  fast engine would hand back.
- **`f64` route equality.** The dodge and rush probabilities must match the engine's to the bit
  for route dominance (1e-12) to pick the same parent. A different operation order changes the
  BC labels silently; the route differential must compare bits.
- **`HashMap` order in mde.rs.** If any BC label reads `Routes` in map order, the fast form
  cannot reproduce it except by matching the label definition; may need a fix on the BC side
  (outside ffb-fast). Not verified.
- **Capacities unmeasured.** The activation and target lists' maxima are guesses until L2.
- **Equal-face reduction** is only valid if no step reads the chosen index beyond its face
  (e.g. a report or a re-roll that names the die). Proven per decision in L9, else dropped.
- **Purchase space** is combinatorial; an iterator keeps it allocation-free but not small; not
  searched (C5).
- **Not verified:** the per-player action count bound; whether the engine's BlockChoice reads
  the die index past its face; the HeuristicAgent's own enumeration; a1 / a2 internals (only
  the fast stalling BFS was read).
