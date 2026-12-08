# Fast BB2025 core: specification and backlog (§F)

Status: **specification only, nothing implemented** (written 2026-12-07, against engine commit
`50706ee0f` on `cert13`). Web rendering of this document: see the link in the session that wrote
it; figure: `docs/img/fast_core_architecture.png`.

This document specifies `ffb-fast`, a second BB2025 game simulation written for search. It plays
the same game as the existing Rust engine, die for die, and is built so that an AlphaGo-style
algorithm can fork, step and evaluate millions of positions per second.

Sections 1–13 are the specification. Section 14 is an optional later step: how the fast core
attaches to the rest of the pipeline, so a full BB2025 server can be hosted on it. Section 15 is the ordered backlog, in the form of
`FINISH_BACKLOG.md`, so a `/loop` can work it.

---

## RESUME HERE

Nothing is started. The first open item is **F0.1**. F0 and F1 only measure and read; they can
start while `FINISH_BACKLOG` §R is still changing the engine. F2 and later should start from an
engine commit that has a published cert, because the fast core is certified against one named
commit (§11.6).

## Decisions (user, 2026-12-07)

| # | Decision |
|---|---|
| D1 | A new core module, BB2025 only, with a light state and optimised step procedures. |
| D2 | Parity with the existing Rust engine is **bit-exact per seed**: same dice, same decision points, same canonical state (§1.3). |
| D3 | Scope is **all of BB2025 including pregame** (inducement purchase, prayers, stars, weather, coin toss) and the end-of-game sequence. |
| D4 | Only the **game simulation** is made fast. Networking, the Java GUI connection, `ffb-server`, `ffb-client` and `ffb-protocol` stay on the existing engine and are not touched. |
| D5 | **Pathfinding behaves exactly as in the existing Rust engine** (and so as in Java). The BC model learns from-square and to-square from FUMBBL data, so the route between them must be the same in the fast core. |
| D6 | The plan is exhaustive and the engine is to be **as fast as possible**; parity is the constraint. |
| D7 | Bermell's `botbowl_rust` is inspiration only; it is not fully rule compliant. |
| D8 | The engine is designed for parallel search (AlphaGo style). |
| D9 | (2026-12-08) The specification includes an **optional** step that makes the fast core **attachable** to the rest of the pipeline (server, GUI connection, agents, replay tools), so a full BB2025 server can be hosted on it (§14, backlog F14). This is not a replacement: the existing engine stays. It is not part of the main plan and starts only on the user's word. |

---

## 1. Goals, boundaries, definitions

### 1.1 Goals

1. Fork a running game in tens of nanoseconds (a plain memory copy).
2. Advance a game from one decision to the next in well under a microsecond for decisions that
   need no route search.
3. Give a complete, ordered list of legal actions at every decision, from one function.
4. Let search control chance: sample dice, replay a dice tape, or stop at a roll and enumerate
   its outcomes.
5. Scale linearly across cores: no shared mutable data, no locks, no allocation on the hot path.
6. Stay bit-exact with the existing engine on every BB2025 game the existing engine can play.

### 1.2 Boundaries

| Inside | Outside |
|---|---|
| Every BB2025 rule the existing engine resolves: pregame, kick-off, all actions, 176 skills, 63 stars, 17 inducements, 16 prayers, end of game | BB2016 and BB2020 |
| Legal-action generation and the three existing path searches | `ffb-server`, `ffb-client`, `ffb-protocol`, command decoding, model-change lists, sync, timers, database |
| Chance control, hashing, observation encoding, a vector environment, a search layer | Report text, JSON save and resume format, replay files |
| A recorder that can reproduce the event and report *kinds* for parity runs | A simulation on the GPU (§9.8 gives the reason) |

The existing engine stays the reference implementation and the only engine behind the server.
The fast core does not replace it; it is a second implementation certified against it. In the
main plan (F0–F13) it serves search only. §14 describes the optional step that lets the server
and the other tools run on it as well, as a choice of engine.

**Relation to the 1:1 rule in `CLAUDE.md`.** The existing engine is a file-for-file port of Java
and stays that way. The fast core is deliberately not 1:1 in structure. Its rule is different:
*every piece of fast-core logic cites the Rust step, generator or mechanic it re-expresses, and
is closed only by a differential match against that code.* Java remains the truth through the
existing engine: Java → Rust engine (certified) → fast core (certified against the Rust engine).

**Java defects.** The fast core mirrors the existing engine exactly, including behaviour the
engine mirrors from Java defects. Where the engine does not reproduce a Java defect
(`docs/JAVA_DEFECTS.md`, for example JD-003), the fast core follows the engine.

### 1.3 What bit-exact means

The two engines use different data structures, so "bit-exact" is defined on behaviour. For the
same seed, the same teams and options, and the same sequence of decisions:

1. **Dice.** Both engines make the same draws, with the same number of sides, in the same order,
   on **both** random streams: the main stream (`GameRng`, xoshiro256** with rejection sampling,
   `ffb-model/src/util/rng.rs:53`, `:150`) and the Java-compatible collections stream
   (`Game.collections_rng`). Checked by comparing the call counter and the values of each stream.
2. **Decision points.** Both engines stop at the same moments, for the same coach, with the same
   prompt kind and the same canonical prompt payload (§7.2).
3. **Canonical state.** At every decision point each engine is converted to one shared canonical
   byte string, and the two strings are equal (§11.2). The canonical form is at least as wide as
   the present state hash (`ffb-model/src/util/state_hash.rs:156`) plus the step-stack digest.
4. **Routes.** For the same state, mover and target, the route returned is the same square by
   square (D5, §8).
5. **Events.** With the recorder on, the fast core produces the same sequence of event kinds and
   report kinds, with the same key fields (player, roll, target, modifier names). Text is not
   compared because the fast core has none.

Outside the definition: memory layout, the legal-action *encoding* (a mapping is specified
instead, §7), and timing.

### 1.4 Terms

| Term | Meaning |
|---|---|
| Decision | A point where the engine waits for a coach (an `AgentPrompt` in the existing engine). |
| Step | One unit of rule logic between decisions (a `StepId`). |
| Slot | A fixed player index in the fast state, replacing the `String` player id. |
| Route | The list of squares a move action follows from a start square to a target square. |
| Player embedding | The per-player input vector of the policy network. |

---

## 2. Baseline: the existing engine

### 2.1 Measured

All from `docs/HEURISTIC_AGENT.md` §18 (release build, one core, BB2025 lineman v lineman).

| Quantity | Value | Source |
|---|---|---|
| Engine time per game | 36–80 ms | §18.2, lines 3238–3245 |
| Decisions per game | 331–901 (depends on the agent) | §18.2 |
| Engine time per decision | about 99 µs to execute | line 3614 |
| Engine-only games per second | 12–28 per core | derived from the first row |
| Heuristic agent time per game | 680–1,150 ms (93–95 % of the total) | §18.2 |

Not measured anywhere yet: steps per decision, the cost of one step, the cost of a `Game` clone,
the cost of one route search inside the engine. F0 measures them.

### 2.2 Why it is slow (read from the code)

| # | Cost | Where |
|---|---|---|
| 1 | No board grid. `player_at` scans a `HashMap<PlayerId, FieldCoordinate>` and clones a `String` per match. | `ffb-model/src/model/field_model.rs:314` |
| 2 | Player ids are `String`; `Game::player` and `Team::player` are linear string compares. | `ffb-model/src/model/player.rs:49` |
| 3 | Each pushed sequence allocates one `Box<dyn Step>` per entry (13–43 per action), with `String` labels. | `ffb-engine/src/step/driver.rs:945` |
| 4 | Step parameters are a 200-variant enum with owned strings, cloned to each receiving step by walking the stack. | `driver.rs:992`, `step/framework.rs:161` |
| 5 | The injury result is cloned back to every holder after each step. | `driver.rs:1010` |
| 6 | `drive()` reads environment variables and clones id strings on every step, whether or not tracing is on (12 `env::var_os` sites in `driver.rs`). | `driver.rs:2191` onward |
| 7 | Skill and property queries are linear scans with string equality. | `player.rs:519` |
| 8 | Game options are a `HashMap<String, String>` parsed on each query. | `ffb-model/src/model/game_options.rs` |
| 9 | Skill hooks walk the whole registry and allocate at each of 51 call sites. | `ffb-engine/src/skill_behaviour/dispatch.rs:21` |
| 10 | Roll-modifier factories are rebuilt per roll with strings and boxed closures. | `step/bb2025/move_/step_move_dodge.rs` |
| 11 | Reports (`Box<dyn IReport>`) and events are always built and never cleared during a game. | `ffb-model/src/report/report_list.rs` |
| 12 | Path search uses `Rc<RefCell<..>>` nodes in a `BinaryHeap`, and is rebuilt per stalling check. | `ffb-model/src/util/pathfinding/` |
| 13 | A running game cannot be cloned at all: the stack holds trait objects, the RNG holds a boxed die source. The only fork is a JSON round trip. | `driver.rs:1027`, `:1258`, `:1355` |
| 14 | There is no single legal-action list; prompts, `legal_actions/mod.rs` and each agent compute parts of it. | `ffb-engine/src/legal_actions/mod.rs` |

None of this is a defect of the port. It is what a faithful translation of an object-oriented,
network-facing Java server looks like. It is also why patching the existing engine cannot reach
search speed: items 1–5 and 13 are its architecture.

### 2.3 Size of the BB2025 rule surface

| Item | Count |
|---|---|
| StepIds dispatched under BB2025 | 178 of 197 (`step/java_step_dispatch.tsv`) |
| of which shared with other editions behind edition gates | about 40 % |
| Skills, including star specials | 176 |
| Rosters | 36 (30 official, 6 derived) |
| Star players | 63 |
| Inducements | 17 |
| Infamous coaching staff | 20 |
| Prayers | 16 |
| Kick-off events | 11 |
| Team special rules | 13 |
| Skill hook call sites | 51 |
| Prompt kinds (all editions) | 72 |
| Live BB2025 step, generator, skill and mechanic code | on the order of 100,000 lines |

This is the real cost of the project. The architecture below is small; the rule surface is not.

### 2.4 Bermell's `botbowl_rust`

Read from the repository on 2026-12-07 (default branch `master`, crate `botbowl-engine`). Parts
of this came from summaries of long files; F0.5 confirms it by building and running the code.

| Aspect | What it does | Use here |
|---|---|---|
| Players | Fixed slots, index is identity | Adopt |
| Board | Grid of one byte per square (slot + 1) | Adopt, plus bitboards |
| Skills | `u64` bitset (43 skills) | Adopt, widened to 176 |
| Procedures | An enum of procedures on an inline `SmallVec` stack, no trait objects | Adopt the idea; go further with static sequence tables |
| Step result | `NeedRoll` / `NeedAction` returned to the caller | Adopt: this is how search takes control of chance |
| Dice | Modes: roll, fixed queue, register rolls, dice policy | Adopt as a compile-time parameter |
| Legal actions | One `AvailableActions` per decision, paths computed once | Adopt |
| Hash | Hand-written, with the rule "hash a field if and only if equality compares it", tested both ways | Adopt the rule and the tests |
| Path search | Probability-ordered search with dominance pruning | **Not adopted for routes** (D5); the Java algorithms are kept |
| Fork | Clone only; no undo | Same choice (§9.1) |
| Rule coverage | Targets the 2025 rules but lacks apothecary, argue the call, inducements, several skills (Safe Pass, Strong Arm, Always Hungry, Disturbing Presence, big-guy traits), kicker's target choice; stock role classes instead of rosters | The reason parity with our engine is the requirement |
| Speed | No published numbers; a random-game bench exists | Measure as an outside reference (F0.5) |

---

## 3. Architecture

See `docs/img/fast_core_architecture.png`.

### 3.1 Crates

| Crate | Content | Depends on |
|---|---|---|
| `ffb-fast` | State, step machine, dice, legal actions, routes, hash, recorder trait. No heap use on the hot path, no I/O, no environment reads. | nothing from this workspace at run time; `data/` at build time |
| `ffb-fast-bridge` | `Game` + driver → fast state and back, canonical form, differential runner, event comparison | `ffb-fast`, `ffb-model`, `ffb-engine`, `ffb-parity` |
| `ffb-search` | Tree, chance nodes, batching, vector environment, observation encoder, inference back ends, Python binding | `ffb-fast` |

`ffb-fast` must not depend on `ffb-model`. Sharing types would pull the string ids and maps back
in. Enum numbering that must agree (for example `PlayerState` bits, `SkillId` order) is generated
from the same source data and checked by a bridge test.

### 3.2 Three tiers of data

| Tier | Lifetime | Content | Cost to fork |
|---|---|---|---|
| `Rules25` | Compile time (`build.rs` from `data/`) | Skill → property bitsets, skill values, rosters, star players, inducement and prayer tables, block-dice table, range ruler, injury tables, neighbour masks, Zobrist keys, sequence tables | none |
| `MatchStatic` | One match | Both teams as fielded: base stats, base skill sets, id rank (§4.2), position, cost; typed options; names kept only for the bridge | none (shared by reference) |
| `State` | One position | Everything that changes during a match | one memory copy |

### 3.3 Compile-time parameters

The step machine is generic over two traits, so each use gets its own machine code and pays
nothing for the others:

- `Dice` (§6): seeded, taped, or chance-stopping.
- `Sink` (§5.7): `NoSink` (search) or `RecordingSink` (parity runs).

---

## 4. State layout

### 4.1 Budget

`State` is plain data: `Copy`, no pointers, no `Vec`, no `String`, no padding that the hash or
equality could read. It is split in two so that most steps touch few cache lines.

| Part | Content | Estimated bytes |
|---|---|---|
| Hot: players | Per slot: square (`u16`), `PlayerState` (`u32`, existing bit layout), flags (`u16`), used-once skill mask (`u32`), 4 spare = 16 bytes × 2 × 24 slots | 768 |
| Hot: board | 26 × 15 grid of slot + 1 (`u8`) | 390 |
| Hot: bitboards | Per team: occupied, standing, exerts tackle zone (7 × `u64` each) | 336 |
| Hot: turn | Acting player block, turn data, re-rolls, ball, turn mode, half, weather, score | about 160 |
| Hot: stack | Up to 32 frames of 8 bytes, plus depth | about 260 |
| Hot: contexts | Typed context blocks for the running sequences (§5.3) | about 400 |
| Cold | Current-stat deltas, temporary-skill table, injuries, inducement and prayer state, result counters (SPP, casualties, completions), shared-square overflow, both random streams, Zobrist | about 600 |
| **Total** | | **about 2.9 KB; hard cap 4 KB (one page)** |

These are estimates. F0.3 measures the true maxima (slots per team, stack depth, shared squares,
live contexts) and F2.3 fixes the layout. A compile-time assertion holds the cap.

### 4.2 Players

- **Slots.** Home players occupy slots `0..N`, away players `N..2N`, in the order of
  `Team.players` in the existing engine, so "iterate the team" visits players in the same order.
  `N` is the measured maximum of roster, stars, mercenaries, journeymen, raised players and
  swarming reserves, rounded up.
- **Id rank.** The existing engine breaks some ties by comparing id strings (for example
  `player_at` on a shared square). `MatchStatic` stores each slot's rank in the lexical order of
  the ids, so every such tie-break is reproduced by comparing two bytes.
- **Skills.** A base skill set per slot lives in `MatchStatic` as a 192-bit set (3 × `u64`). The
  state holds only a small table of temporary additions and removals, and one flag bit per player
  "has an overlay". `has_skill` is one bit test plus one flag test in the common case.
- **Properties.** The existing engine asks "does the player have a skill with property P" by
  string. `Rules25` holds, for each property, the set of skills that carry it under BB2025
  (`properties_for(Bb2025)` in `ffb-model/src/enums/skill_id.rs`), so the query is an AND of two
  192-bit sets.
- **Skill values** (Loner 4+, Mighty Blow +1, Dirty Player +1, Animosity targets) are in
  `MatchStatic` side arrays indexed by slot.
- **Used skills.** Only skills that are tracked as used get a bit in a 32-bit mask per slot; the
  list is generated in F1.6.
- **Stats.** Current stats are base stats plus small deltas (injuries, prayers, temporary
  modifiers) in the cold part.

### 4.3 Board

- A grid of one byte per square gives "who is here" in one load.
- **Shared squares.** The existing model allows two players on one coordinate for a short time
  and resolves `player_at` by latest arrival, then by id. The grid holds the winner; a small
  overflow list in the cold part holds the others with their arrival counters. The winner is
  recomputed when a player leaves. F0.3 measures how many can share at once.
- **Bitboards.** With 390 squares, a bitboard is 7 × `u64`. Per team: occupied, standing, and
  exerting a tackle zone. Tackle-zone counts on a square are `popcount(neighbours[sq] & zones)`.
  Assists, guard, and "adjacent standing opponent" tests use the same masks. Bitboards are
  maintained by the same setters that maintain the grid and the hash.
- **Off-pitch boxes.** Reserves, knocked-out, casualty and sent-off boxes are encoded in the
  `u16` square outside the 390 pitch values, mirroring the existing coordinates of those boxes so
  the canonical form needs no table.

### 4.4 Everything else

- **Ball**: square, in play, moving, holder slot; bombs and thrown players in the pass context.
- **Turn data** for both teams: turn number, re-rolls and their kinds, apothecaries, blitz, pass,
  hand-off, foul used, first-turn-after-kick-off, flags. `acted_player_ids` becomes a bit in the
  player flags.
- **Acting player**: slot, action, current move, used rushes, and the roughly 25 flags of
  `ActingPlayer`, packed.
- **Inducements and prayers**: fixed arrays indexed by inducement and prayer id.
- **Options**: resolved once into typed fields of `MatchStatic`; no option is read by name.
- **Result counters**: only what the rules read later (score, casualties, SPP-relevant events
  for the MVP and end-of-game steps, fan factor, winnings).
- **Random streams**: the 32 bytes of xoshiro256**, its call counter, and the state of the
  Java-compatible stream. A copy of the state is therefore a fork of the dice too.

### 4.5 Setters and invariants

All mutation goes through a small set of inlined setters (`set_square`, `set_player_state`,
`set_ball`, ...). Each one updates grid, bitboards, overflow list and Zobrist together. A debug
build recomputes all derived data after every step and asserts equality. Direct field writes
outside the setter module are refused by a source check (F2.6).

### 4.6 Hash and equality

- A 64-bit Zobrist value is maintained by the setters (keys in `Rules25`). A 128-bit variant is
  a feature flag for very large trees.
- Rule from Bermell: a field is hashed if and only if equality compares it. Tested both ways.
- Two hashes exist. The **position hash** excludes the random streams and is used for
  transpositions in search. The **exact hash** includes them and is used by the parity runner as
  a cheap first comparison before the canonical bytes.

---

## 5. Step machine

### 5.1 Steps

`StepId` is a `u8`. A step is a plain function

```rust
fn step_xxx<D: Dice, S: Sink>(st: &mut State, ms: &MatchStatic, d: &mut D, s: &mut S, f: &mut Frame) -> Flow
```

dispatched by one `match` in `run()`. `Flow` is a small `Copy` enum: `Next`, `Goto(label)`,
`Repeat`, `Push(seq)`, `PushThenRepeat(seq)`, `NeedAction`, `NeedRoll` (chance mode only),
`EndSequence`, `ClearStack`, `GameOver`. It carries no heap data.

Rare steps (pregame, kick-off events, end of game) are marked `#[cold]` and kept out of line, so
the hot loop of move, block and injury stays small.

### 5.2 Sequences

In the existing engine a generator builds a `Vec<SequenceStep>` and the driver boxes one step
object per entry. In the fast core:

- Each generator becomes one or more **constant tables** of `(StepId, label, static args)` in
  `Rules25`. Where a generator adds steps conditionally, either the table has variants chosen at
  push time or the step carries a skip predicate; F1.2 decides per generator from the code.
- A **frame** is 8 bytes: sequence id, cursor, context slot, step-local scratch. Pushing a
  sequence writes one frame. Advancing increments the cursor.
- **Labels** are small integers. `goto_label` inside a sequence sets the cursor from a table.
  A goto that leaves the sequence pops frames until one contains the label, as the existing
  driver pops entries (`driver.rs:971`).
- `Repeat`, `push_self`, `re_pushed`, `clear_stack` and `cleanup_to_label` each get an exact
  counterpart; F1.3 lists every use.

The step-stack digest the parity runner compares today (step ids and labels) is reproduced by
expanding frames back to the entries the existing stack would hold.

### 5.3 Parameters become typed contexts

The existing engine passes values between steps by publishing `StepParameter`s that walk the
stack until a step consumes them (`driver.rs:992`). The fast core replaces this with **typed
context blocks**, one per sequence family (move, block, pass, foul, injury, kick-off, ...),
stored in a fixed arena in the state. A step reads and writes fields of its sequence's context;
a nested sequence gets a link to its parent's context where the existing engine would publish
across the boundary.

This is the largest semantic risk of the design, because publish/consume order is implicit in
the existing code. It is retired by F1.1: a generated table, taken from the existing source, of
which step publishes which parameter, which steps accept it, and which consume it. The context
layout is derived from that table, and every field cites the parameter it replaces.

Step-local fields (the fields of each Java step class that survive a `Repeat` or a wait for a
command) go into the frame scratch or the context; F1.4 inventories them per step.

### 5.4 Skill hooks

For each of the 51 hook call sites, `Rules25` holds a constant list of `(skill, function)` in
the existing priority order, and the union of those skills as a 192-bit mask. At run time the
site ANDs the mask with the skill sets of the players involved; in the common case the result is
zero and the site costs a few instructions.

### 5.5 Roll modifiers

A modifier factory in the existing engine builds a list of named modifier objects. The fast core
computes the same result as an integer sum, and records which modifiers applied as a bitmask over
the modifier ids of that roll type. The mask is passed to the sink, so a recording run can
reproduce the modifier names in the report stream (they are the only place passive skills are
visible).

### 5.6 The driver loop

```rust
loop {
    let f = &mut st.stack[st.depth - 1];
    let id = SEQ[f.seq][f.cursor].id;
    match dispatch(id, st, ms, dice, sink, f) {
        Flow::Next => advance(st),
        Flow::NeedAction => return Status::Decision,
        Flow::NeedRoll => return Status::Chance,
        ...
    }
}
```

No allocation, no environment reads, no dynamic dispatch. `apply(action)` writes the action into
the waiting step's context and calls the loop.

### 5.7 Sink

```rust
trait Sink { fn event(&mut self, e: Event); fn roll(&mut self, r: RollRecord); }
```

`NoSink` has empty inlined methods, so recording code vanishes in search builds. `RecordingSink`
appends compact `Copy` events to a buffer; the bridge maps them to the event and report kinds of
the existing engine for comparison (§11.4).

---

## 6. Dice and chance

### 6.1 Interface

Every random draw in `ffb-fast` goes through `Dice`. It has one method per draw shape the
existing engine uses (single die of n sides, block dice, scatter direction, 2D6 sums as two
draws, random pick from a list on the collections stream), each tagged with a `RollKind` so
search knows what is being rolled.

| Implementation | Behaviour | Used by |
|---|---|---|
| `SeededDice` | The two streams exactly as the existing engine: same generator, same seeding, same rejection sampling, same call counters | Certification, self-play |
| `TapeDice` | Reads draws from a tape; reports exhaustion | Replaying a recorded line, tests |
| `ChanceDice` | Returns "stop" at each roll and exposes the roll's kind, sides and target; search supplies the value and resumes | Chance nodes |
| `PolicyDice` | Forces a pass or fail on named roll kinds, samples the rest | Analysis, curricula |

### 6.2 Rules

- No step may touch a generator directly; a source check enforces it (F2.6).
- The certified behaviour is `SeededDice`. The other three are sound because they sit behind the
  same interface: the rule code cannot tell where a value came from.
- **Outcome classes.** Many rolls have fewer distinct consequences than faces (a 3+ dodge has
  "fail" and "pass", with natural 1 and 6 where the rules single them out). In chance mode a
  step may report classes with probabilities so search expands 2 children, not 6. A class
  declaration is accepted only with a property test: every face in a class leads to the same
  exact hash after the roll is resolved (F12.2).

---

## 7. Actions and legal actions

### 7.1 Encoding

An action is one `u32`: kind (8 bits), slot (6), square (9), argument (9). The kinds cover the
live BB2025 subset of the existing `Action` enum (about 81 variants, `ffb-engine/src/action/`)
and of the prompt kinds. A move carries its route in the move context, not in the `u32`.

For policy heads, a fixed **action index** maps each action to a stable integer; the layout is
set together with the observation encoder (§9.6) so that the present BC model's outputs map
onto it without retraining.

### 7.2 Decisions

At each decision the fast core exposes: the coach to act, the prompt kind, and a canonical
payload (the same content the existing `AgentPrompt` carries, with slots for ids). The bridge
converts both engines' prompts to one form and compares them; this is part 2 of bit-exact.

### 7.3 One generator

```rust
fn legal(st: &State, ms: &MatchStatic, out: &mut ActionBuf)
```

returns the complete list in a fixed order (by kind, then slot, then square). `ActionBuf` is a
fixed array on the caller's stack. The generator replaces the split between prompts,
`legal_actions/mod.rs`, `decision_record::turn_options` and per-agent code.

Two properties are tested (§11.5): every listed action is accepted by the existing engine in
that state, and every action any existing agent takes is in the list.

### 7.4 Move granularity

- **Route action (certified).** A move action carries a list of squares, as today.
- **Target action (search and BC).** "Move slot p to square t" expands to the route the route
  search returns for (p, t) (§8). This is the action the BC model already learns.
- **Step action.** Single-square moves remain legal, as in the existing engine, for agents that
  want them (the random parity agent moves this way).

Because routes are expensive compared with everything else, the generator is **two-level** for
search: listing the activatable players and their action types needs no route search; the
targets of one player are produced on demand when that player is chosen.

---

## 8. Route search (D5)

### 8.1 Requirement

For a given state, mover and target square, the fast core returns exactly the route the existing
Rust engine returns, and therefore the route Java returns. Routes are inside bit-exact parity.
The BC model is trained on from-square and to-square pairs from FUMBBL replays; if the fast core
chose a different route for the same pair, search and the model would be playing different moves.

### 8.2 Consequence: no new algorithm

The three existing searches are re-expressed with the **same expansion order, the same cost and
comparison rules, and the same tie-breaks**. Only the data structures change.

| Search | Existing code | Role |
|---|---|---|
| Java `PathFinderWithPassBlockSupport` and multi-jump | `ffb-model/src/util/pathfinding/` (8 files) | The client's route for a clicked target; also used inside the rules by the stalling check and by jump |
| Java AI `PathProbabilityFinder` | `ffb-parity/src/replay/mde.rs:359` `find_routes` | Route source of the model agent and of the replay decision records |
| Path probability | `ffb-mechanics/src/mechanics/path_probability.rs` | Probability of a given route |

F1.8 pins, per use, which search produces the route the BC data contains, by reading the code
that writes the decision records.

### 8.3 What changes

- Nodes live in a fixed array indexed by square (and by the extra state each algorithm keeps);
  the open list is an index heap with the **same ordering predicate, including insertion order
  for ties**. No `Rc`, no `RefCell`, no allocation per call.
- "Who is on this square" and "tackle zones on this square" come from the grid and bitboards.
- The work area is a per-thread scratch buffer, not part of `State`.

### 8.4 Speed-ups that cannot change a result

- **Unreachable pre-filter.** A bitboard flood fill bounds the squares reachable with the
  movement left. A target outside it is rejected without running the search. Used only where the
  search would also return "no route".
- **Exact-input cache.** A per-thread cache keyed by every input the search reads (mover slot,
  movement state, occupancy and zone bitboards, the relevant skill bits, ball square). Debug
  builds recompute on every hit and compare, as Bermell's memo does.
- **On demand.** Routes for a player are computed when that player's targets are needed, not for
  all players at every decision (§7.4).

### 8.5 Test

A differential test compares routes square by square for every mover and every target, on
positions sampled from parity games and from the 2,224 FUMBBL replays (F9.4). The stalling and
jump uses are also covered by the ordinary differential runner, since they change dice and state.

### 8.6 What this costs

Because the algorithm is fixed, the gain here is a constant factor from data structures, not an
algorithmic one. The estimate is 10–30× (§12.3). Route search will be the largest single cost in
search, which is why §7.4 and §8.4 keep it off the path of decisions that do not need it.

---

## 9. Search support

### 9.1 Fork by copy

With a state of about 3 KB, a copy costs tens of nanoseconds, which is less than an undo journal
would cost in bookkeeping on every mutation. The fast core therefore has **no undo**. Search
copies the parent state and applies an action to the copy. A delta journal is specified as an
alternative to measure in F11.4 only if profiles show copying above 10 % of search time.

### 9.2 The game as search sees it

- BB2025 without cards is a perfect-information game with chance. There is no hidden state, so
  no determinisation is needed.
- A turn is long: up to 16 activations, each with several decisions. Depth in decisions per turn
  is often 30–80.
- Activations in a different order often reach the same position. The position hash (§4.6)
  detects this, so the tree can be a graph within a turn.

### 9.3 Tree

- Nodes in per-thread arenas (64 bytes per node, structure of arrays for the statistics the
  selection loop reads), children as index ranges, no per-node allocation, huge pages.
- Decision nodes and chance nodes. Chance nodes are either enumerated (with outcome classes,
  §6.2) or sampled (open-loop), chosen per roll kind.
- **Where states are stored.** Storing a state in every node costs about 3 GB per million nodes.
  The design stores states in a separate slab for a bounded number of nodes (the root, turn
  boundaries, and the most visited) and rebuilds others by replaying actions and recorded dice
  from the nearest stored ancestor. F12.5 measures the trade-off and sets the default.
- Parallelism: root-parallel and tree-parallel with virtual loss; lock-free statistics with
  atomics; a Gumbel root option for small simulation budgets.

### 9.4 Batched evaluation

- Worker threads never wait on the network one position at a time. Each worker runs many
  searches or games as state machines, parks a search when it reaches a leaf, and writes the
  leaf's observation directly into a slot of a shared, pinned batch buffer.
- One or two inference threads take full batches (or partial ones after a short deadline),
  run the network, and write policy and value back to the slots.
- Batch size and worker count are tuned by measurement (F12.7).

### 9.5 Inference back ends

| Back end | Use |
|---|---|
| In-process ONNX Runtime with a GPU provider | Self-play and arena at full speed, no Python in the loop |
| Python binding (`pyo3`, zero-copy `numpy` views of the batch buffer) | Research, training loops, quick experiments |
| The existing JSON policy server (`ml/game_bc/serve.py`) | Compatibility check only |

### 9.6 Observation encoder

- Written in Rust inside `ffb-search`, writing straight into the batch tensor: the player
  embeddings' inputs (stats, skills, state, square), global features, and the legal-action mask.
- It must produce **the same numbers as the present pipeline** (`decision_record::state_json`
  followed by `ml/game_bc/gfeatures.py`), so the trained BC model can be used as the prior
  without retraining. This is checked value for value (F12.3).
- Mirror and side-swap augmentations are encoder options.

### 9.7 Vector environment

`VecEnv` holds N games per thread and exposes `reset`, `step(actions)`, `observe(buffer)`,
`legal(buffer)`. It serves self-play, supervised data generation and RL baselines with the same
buffers the search uses.

### 9.8 Why not a GPU simulation

Engines that run on the GPU work for games whose step is one regular tensor operation. A Blood
Bowl step is a deep, data-dependent branch over 178 step kinds with a dynamic stack. On a GPU
every game in a batch would pay for every branch. A CPU core at the speeds below already
outruns the network by an order of magnitude, so the simulation is not the bottleneck to remove.

### 9.9 Relation to `docs/MCTS_SEARCH_SPEC.md`

That document designs search on the existing engine: no stored states, replay from the root,
dice discovered by re-running, about 100 µs per step assumed. The fast core makes those
workarounds unnecessary. F12.8 rewrites that document to point here.

---

## 10. Build and low-level tuning

| Measure | Note |
|---|---|
| `lto = "fat"`, `codegen-units = 1`, `panic = "abort"` for the search binaries | Separate profile; the workspace default is unchanged |
| `target-cpu=native` for local binaries | Bitboard popcounts and wide moves |
| Profile-guided optimisation from a self-play run | Typically the largest single compiler gain for branchy code |
| `#[cold]` and out-of-line rare steps | Keeps the hot loop in the instruction cache |
| Hot and cold halves of `State` | Fewer cache lines touched per step |
| No allocation: fixed buffers, per-thread scratch | Checked by a counting allocator in tests (F11.2) |
| No bounds checks in proven-safe hot paths | Only after profiles show them; each one justified |
| Prefetch of child statistics in the selection loop | Search layer only |
| Huge pages for node arenas | Search layer only |
| No environment reads, no formatting, no tracing in `ffb-fast` | Diagnostics live in the bridge |

Every tuning item in F11 is closed against a benchmark number, and none may change behaviour: the
differential smoke runs after each.

---

## 11. Parity and tests

`docs/TEST_STRATEGY.md` is binding. The fast core uses the same three tools and adds no fourth.

### 11.1 Unit tests

Each fast step gets Rust unit tests derived from the unit tests of the step it re-expresses,
citing that file. The existing tests cite Java, so the chain to Java stays visible.

### 11.2 Canonical form

A function in the bridge on each side produces the same bytes:

- everything in the present state hash (score, ball, flags, acting player, weather, turn mode,
  every player's coordinate, state and stats);
- plus what the hash is known to be blind to and the fast core must still get right: players
  beyond number 11, used and temporary skills, temporary stat changes, turn-data counters,
  re-rolls, inducement and prayer state, result counters;
- plus the step-stack digest (step ids and labels);
- plus both random streams' call counters.

### 11.3 Differential runner (the parity match suite for the fast core)

One process holds both engines. For each seed it builds the game in the existing engine, converts
it to a fast state, and then loops: compare prompt, canonical form and dice counters; ask the
agent for an action (the existing `RandomAgent` or `HeuristicAgent`, acting on the existing
engine's state); apply it to both. At the first difference it stops and writes both canonical
forms, the last steps of each engine and the dice of each stream.

- No JVM is involved, so a game costs about what the existing engine costs: roughly 0.1–1 s with
  the agents in use. A group of 1,000 games is minutes on a few cores.
- Sizes follow the house budget: the existing cells (mirror, cross, star, skill) at their fixed
  sizes, about 1,000 games per group, **fresh seeds from `scripts/seed_alloc.py`**, fixed seeds
  only to reproduce a red cell. No sweeps.
- Heavy runs only inside the machine hours (weekdays 16:00–08:00, at most 70 % of the cores).
- A mid-game entry mode converts the existing engine's state at a random decision and continues
  in the fast core alone to the end, to prove the conversion is complete in both directions.

### 11.4 Events and reports

With `RecordingSink`, the fast core's event stream is mapped to the existing `GameEvent` kinds
and report kinds and compared in order, with key fields. This is what proves passive skills
(visible only as modifier names) are applied by both.

### 11.5 Legal actions

- **Soundness:** on sampled decisions, every action in the fast list is applied to a copy of the
  existing engine and must be accepted and lead to the same canonical form.
- **Completeness:** every action taken by the existing agents during the suites must be in the
  fast list at that decision; and the fast list must equal `turn_options` where that function
  defines the model's options.

### 11.6 Replay parity

The 2,224 replays are compared at model level today. They join the fast core's tests in two
ways: as a source of positions for the route test (§8.5), and fully once the rules-level
follower of `REPLAY_PARITY_PLAN.md` exists (F13.3).

### 11.7 Keeping in step with the engine

- The fast core is certified against a named engine commit, recorded in
  `docs/fast_cert_manifest.json`.
- Any later engine commit that changes BB2025 behaviour reopens the cells it touches; the
  differential smoke (about 25 games) is added to the engine's own item check.
- A generated table maps each engine step file to the fast function that cites it, so a diff of
  the engine lists the fast code to re-read.

---

## 12. How fast it can get

All figures below are **estimates** unless marked measured. Each names the backlog item that
replaces it with a measurement. Ranges are floor / expected / stretch.

### 12.1 Reasoning

- **Fork.** Copying 3–4 KB of plain data is one wide memory move: 30–100 ns.
- **Step.** A step is a jump through one `match`, a handful of loads and stores into one or two
  cache lines, and sometimes a draw from xoshiro (about 1–2 ns). Estimated 5–30 ns.
- **Decision.** The existing engine spends about 99 µs per decision (measured). The number of
  steps per decision is not measured yet; from the sequence lengths (13–43 steps per action) a
  typical value is 5–30. At 5–30 ns per step that is 25–900 ns, plus legal-action generation
  without routes at 100–500 ns.
- **Game.** 331–901 decisions per game (measured) at 0.2–2 µs is 0.1–2 ms.
- **Cores.** Games share nothing but read-only tables, so throughput scales with cores until
  memory bandwidth, which a 3 KB state does not approach.

### 12.2 Targets

| Quantity | Today | Floor | Expected | Stretch | Measured by |
|---|---|---|---|---|---|
| Fork a running game | not possible | 100 ns | 50 ns | 30 ns | F2.7 |
| One decision without routes | 99 µs (measured) | 2 µs | 0.5 µs | 0.2 µs | F3.6 |
| Random game, step moves, one core | 12–28 games/s (measured, engine only) | 500 | 2,000 | 6,000 games/s | F3.6, F11.1 |
| Speed-up of the simulation | 1× | 30× | 100× | 300× | F11.1 |
| Across cores | one process per game | linear | linear | linear | F11.5 |

The floor of 30× is also the go/no-go gate of the spike (F3.7): if a faithful slice of move and
block does not reach it, the design is revised before the bulk of the rules are written.

### 12.3 Routes

| Quantity | Today | Target | Measured by |
|---|---|---|---|
| Reach of one player (all targets) | about 20 µs (derived from the 220 µs per activation prompt quoted in `HEURISTIC_AGENT.md` §9; to be measured) | 1–2 µs (10–20×) | F0.4, F9.5 |
| One route to one target | not measured | below 1 µs | F0.4, F9.5 |

### 12.4 Search

| Quantity | Estimate | Why |
|---|---|---|
| Expansion without routes (copy, apply, legal list, encode) | 1–3 µs → 300,000–1,000,000 per core per second | sum of the parts above plus a 0.5–2 µs encode |
| Expansion that needs one player's routes | 3–6 µs → 150,000–300,000 per core per second | adds one reach |
| Expansion that needs every player's routes | 15–30 µs → 30,000–60,000 per core per second | avoided by the two-level generator (§7.4) |
| Network evaluations | tens of thousands per second per GPU for a small network, batched | set by the model, not the engine |
| **Search with a network** | **bound by the network**; the simulation keeps a 5–10× margin on a handful of cores | F12.7 measures the balance |

So the honest summary is: the simulation becomes about a hundred times faster and forkable, and
after that the network is the bottleneck, as it is in AlphaGo-style systems for other games.
Engine speed still matters beyond that point for anything without a network in the loop:
rollouts, endgame solving of a turn, data generation, and tests.

### 12.5 What could make these wrong

- Steps per decision could be much higher than 30 (F0.2 tells).
- The typed contexts could need more copying than assumed if parameter flow is less regular than
  it looks (F1.1 tells).
- Routes could dominate more than expected if the model needs many players' targets per
  decision (F12.7 tells).

---

## 13. Risks

| Risk | Effect | Mitigation | Retired by |
|---|---|---|---|
| The rule surface is large (§2.3) | Long tail of rare rules | Vertical slices, each gated by the differential runner; rare rules marked cold; no fallback path is needed at the end, but until F10 unsupported states are refused loudly by the bridge | F4–F10 |
| Parameter flow is implicit | Subtle state differences | Generated publish/consume table; contexts derived from it | F1.1 |
| Shared squares and id tie-breaks | Wrong `player_at` | Overflow list with arrival order; id rank | F2.3, F3 |
| Hash-map iteration order in the existing engine | The existing engine itself is nondeterministic in a spot, so no fast core can match it | Inventory every iteration over a map or set on a live BB2025 path; fix the engine first (a known class: `feedback_flaky_gate_hashmap`) | F1.7 |
| Two random streams | Dice drift on the collections stream | Both streams in the state; both counters in the canonical form | F2.5 |
| The engine keeps changing (§R) | Certified against a moving target | Named commit, reopen rule, step-to-fast map | §11.7, F13.2 |
| Conditional generators | Wrong sequence shape | Per-generator decision and a test that expands frames to the existing stack digest | F1.2 |
| Outcome classes merge faces wrongly | Search explores a wrong game | Property test on the exact hash | F12.2 |
| Encoder differs from the Python features | The BC prior misreads positions | Value-for-value check | F12.3 |
| Effort is spent before the speed is proven | Sunk cost | Spike and gate at 30× | F3.7 |

---

## 14. Optional: attaching the fast core to the rest of the pipeline

This section is optional (D9). Nothing in F0–F13 depends on it. Its aim is that the fast core
can be **plugged in wherever the existing engine sits today** (the server and its GUI
connection, the agents, the parity and replay tools), so a complete BB2025 server can be hosted
on the fast core. It is a choice of engine per game, not a replacement:

- The existing engine stays, stays the default, and stays the file-for-file port of Java.
- BB2016 and BB2020 games always run on the existing engine.
- Nothing is deleted, no test is moved, and the 1:1 rule of `CLAUDE.md` is untouched.
- D4 still holds for the simulation itself: nothing server-related enters `ffb-fast`.

### 14.1 What the pipeline needs that the fast core does not have

After F13 the fast core plays every BB2025 game, but the rest of the pipeline speaks to the
existing engine through things the fast core does not keep.

| Consumer | What it uses today | What the fast core lacks |
|---|---|---|
| `ffb-server` and the Java GUI | The `Game` model, model changes, dialogs, full reports, sounds, timers | No `Game` model, no report fields beyond the key ones, no text |
| Server persistence | Save and resume in Java's JSON format | No serialised form |
| Agents | `RandomAgent`, `HeuristicAgent`, `ModelAgent` read `Game` | They cannot read the fast state |
| Parity harness against Java | State hash, step-stack digest, report stream | Certified against the Rust engine, one step removed from Java |
| Replay tools | `ffb-replay`, the decision records | Same as the agents |

### 14.2 Principle: one simulation, an adapter, and views

The simulation stays exactly as specified. A new crate, `ffb-fast-host`, sits beside it and
makes it look like the existing engine to everything else. It has three parts.

**The engine seam.** One trait that the server, the agents and the tools talk to, in place of
the concrete `DriverGameState`:

```rust
trait GameEngine {
    fn game(&self) -> &Game;                      // the model the GUI and agents read
    fn current_prompt(&self) -> Option<&AgentPrompt>;
    fn apply(&mut self, side: TeamSide, action: Action) -> Result<Vec<GameEvent>, String>;
    fn take_reports(&mut self) -> ReportList;
    fn state_hash(&self) -> String;
    fn step_stack_digest(&self) -> String;
    fn save(&self) -> Vec<u8>;
    // plus the constructors: new game from two teams and a seed, load from a save
}
```

The existing `DriverGameState` implements it by forwarding to the methods it already has
(`ffb-engine/src/step/driver.rs:1239`, `:1497`). Introducing the trait changes no behaviour of
the existing engine.

**The adapter.** `FastEngine` implements the same trait on top of a fast `State`. Incoming
actions are mapped to fast actions (§7.1); outgoing prompts are mapped back (§7.2).

**The views.** What the fast core does not keep is computed from it, outside the hot path:

- The **model view** is a `Game` kept in step with the fast state. The bridge already converts a
  fast state to a `Game` (F2.4). The first version rebuilds it after each action; a later one
  updates only what the recorder says changed.
- The **full recorder** is a third `Sink` that keeps every field of every report and event, so
  the existing report and event types are rebuilt exactly, with their text.
- **Model changes** for the GUI are produced as today, by comparing two `Game` values
  (`ffb-server/src/util/server_game_sync.rs`). The server code does not change.
- **Save and resume** use a versioned binary form of the fast state. The GUI never sees it.

The views cost time only where they are attached. Search uses the bare `State` with `NoSink`
and pays nothing.

### 14.3 What this gives

| Use | How |
|---|---|
| A full BB2025 server on the fast core | `ffb-server` started with `engine = fast`; the unmodified Java GUI connects as today |
| A search bot in a server seat | The bot searches from the very state the server holds. No conversion, no second engine in the process |
| Analysis during a game | Evaluate or search the live position from the server's own state |
| The same agents everywhere | The three agents run on either engine through the seam, so an arena result on one can be checked on the other |
| A stronger certificate | The fast core can be compared with Java directly, not only through the Rust engine |

### 14.4 Stages

Each stage ends in a state that works and can be kept. None removes anything.

| Stage | Change | Proof |
|---|---|---|
| A. Seam | The `GameEngine` trait; the existing engine implements it; server, agents, parity runner and replay tools use the trait | Unit tests and the smoke unchanged; a pure refactor |
| B. Views | Model view and full recorder in `ffb-fast-host` | In the differential runner, the views equal the existing engine's own `Game`, reports, events and prompts at every decision |
| C. Adapter | `FastEngine` implements the trait | The differential runner now compares the two engines **through the trait**, as the server will see them |
| D. Agents on the fast core | The three agents run against `FastEngine` | Each returns the same action and draws the same agent dice on both engines, over the suites |
| E. Server switch | `engine = classic` (default) or `fast`, per server and per game; save and resume for the fast engine | GUI integration tests and the client-view check pass on both settings; a game saved at each phase of a match resumes to the same canonical form |
| F. Shadow check | An optional server mode runs both engines in step and logs any difference in canonical form, prompt or view | A period the user sets, with zero differences |
| G. Java-direct certificate (optional) | The Java parity harness runs Java against `FastEngine` | The BB2025 cells of the mirror, cross, star and skill groups, at their fixed sizes, on one frozen build |
| H. Replays (optional) | Replay tools and decision records can run on `FastEngine` | `scripts/replay_parity_check.py` green on all 2,224 replays |

Stage A is worth doing early and on its own: it is small, it is neutral, and it also lets the
differential runner of F3.5 be written once against the trait.

### 14.5 Speed on the server path

With the views attached, the fast core is slower than bare: rebuilding a `Game` and the reports
costs far more than the simulation step. This does not matter. A server game has a few hundred
decisions and waits on people and the network. The speed that matters is the search running
beside it, and that uses the bare state.

### 14.6 Risks particular to this step

| Risk | Mitigation |
|---|---|
| The views drift from what the GUI expects | Stage B compares them with the existing engine's own output at every decision; stage F repeats it on live games |
| Report fields the key-field recorder never carried | The full recorder is built from an inventory of every report kind live under BB2025 and every field |
| The seam leaks: some server code reaches past the trait into `DriverGameState` | Stage A is closed by a source check that no consumer names the concrete type |
| Two save formats | The format is tagged with its engine; a game resumes on the engine that saved it. Converting a saved game between engines goes through the bridge and is a later, separate item |
| FUMBBL mode expects Java's JSON | The `fast` setting is offered for standalone servers first; FUMBBL mode stays on the existing engine until a converter is asked for |
| An engine change (§R) lands in one engine only | The sync rule of §11.7 already reopens the affected cells; the shadow mode shows any drift on real games |

### 14.7 When this step is worth taking

- When a search-based bot should play people through the Java GUI, or the live position should
  be analysed during a game.
- When the fast core should be certified against Java directly.
- Stage A alone: as soon as F3 starts, because it simplifies the differential runner.

Until one of these is wanted, the main plan is complete without this section.

---

## 15. Backlog (§F)

### Ground rules (every item)

- The existing Rust engine at the named commit is the oracle. A difference is fixed in the fast
  core. If the existing engine is found wrong against Java, that is a `FINISH_BACKLOG` item, not
  a fast-core change.
- Dice order is sacred, on both streams.
- A fast function cites the engine file it re-expresses. An item is closed by unit tests derived
  from that file's tests **and** a green differential smoke on the match-ups it touches.
- No new test approach. Unit tests, parity match suites (the differential runner is one), replay
  parity.
- Seeds are fresh from `scripts/seed_alloc.py`; fixed seeds only to reproduce a red cell. About
  1,000 games per group. No sweeps, no full chains without the user's word.
- Heavy runs only weekdays 16:00–08:00, at most 70 % of the cores, resumable.
- One bare command per shell call; stage files explicitly; remove scratch output.
- No number in §12 is edited without a measurement behind it; record the command and the commit.
- Sizes: S (one sitting), M (a few), L (many), XL (a campaign of its own).

### F0 — Baseline (measure before designing further)

- [ ] **F0.1 Bench harness.** A `--bench-fast` mode beside `ffb-parity --bench`
  (`ffb-parity/src/runner.rs`) that reports games/s, decisions/s, steps/s and ns per step for any
  engine behind one trait. Done when it reproduces the §2.1 numbers for the existing engine
  within 10 %. (S)
- [ ] **F0.2 Steps per decision.** Count steps, pushes, publishes and reports per decision by
  prompt kind over 100 games. Done when the table is in this file and §12.1 is updated. (S)
- [ ] **F0.3 Maxima.** Over the same games plus the star and skill cells: maximum players per
  team, stack depth, live sequences, players sharing a square, temporary skills, action-list
  length. Done when §4.1 has measured values. (S)
- [ ] **F0.4 Route cost.** Time the three searches of §8.2 per call and per prompt. Done when
  §12.3 "today" is measured. (S)
- [ ] **F0.5 Outside reference.** Build `bermell/botbowl_rust` (`master`) in a scratch folder
  and run its random-game bench. Done when its ms per game on this machine is recorded with a
  note on what it does and does not simulate. (S)
- [ ] **F0.6 Profile.** A sampling profile of the existing engine on a random game. Done when
  the top 20 functions are listed here against §2.2. (S)
- [ ] **F0.7 Cheap wins in the existing engine (optional, parity-neutral).** Cache the
  environment flags read in `drive()` and in hot steps behind `OnceLock`, and drop the "before"
  id clones when no trace is on. This speeds the oracle and therefore every differential run.
  Done when the unit tests and the smoke are unchanged and F0.1 shows the gain. (S)

### F1 — Inventories (generated from the existing source, checked in as tables)

- [ ] **F1.1 Parameter flow.** For every `StepParameter` variant: publishers, acceptors,
  consumers, under BB2025. (M)
- [ ] **F1.2 Generators.** For each of the 32 BB2025 generators and the shared ones: the step
  list, labels, conditions; decision "variants" or "skip predicate". (M)
- [ ] **F1.3 Flow controls.** Every use of `Repeat`, `push_self`, `clear_stack`,
  `cleanup_to_label`, cross-sequence gotos. (S)
- [ ] **F1.4 Step-local fields.** Per live step: fields, which survive a repeat or a wait. (M)
- [ ] **F1.5 Dice sites.** Every draw, its stream, its shape, its `RollKind`. (M)
- [ ] **F1.6 State actually read.** Fields of `Game`, `FieldModel`, `Player`, `TurnData`,
  `ActingPlayer`, `GameResult` and the options read on a live BB2025 path; used-once skills. (M)
- [ ] **F1.7 Nondeterminism.** Every iteration over a `HashMap` or `HashSet` on a live path;
  each either proved order-free or filed against the engine. (S)
- [ ] **F1.8 Routes in the data.** Which search writes the routes in the decision records and
  the model's options; every caller of the three searches. (S)
- [ ] **F1.9 Prompts and actions.** Live prompt kinds and action variants under BB2025 with
  their payloads; the action encoding of §7.1 fixed. (S)
- [ ] **F1.10 Hooks and modifiers.** The 51 hook sites with their skills in priority order;
  every modifier per roll type with its condition. (M)

Done for each: the table is generated by a script under `scripts/`, checked in under
`docs/fast/`, and the script fails if the source changes without the table.

### F2 — Foundation

- [ ] **F2.1 Crates and profiles.** `ffb-fast`, `ffb-fast-bridge`, release profile of §10. (S)
- [ ] **F2.2 `Rules25` generation.** `build.rs` reads `data/` and the F1 tables; emits skill
  and property sets, values, sequence tables, neighbour masks, Zobrist keys. Test: every skill
  property of `properties_for(Bb2025)` matches. (M)
- [ ] **F2.3 `State` and `MatchStatic`.** Layout of §4 with the measured maxima; size
  assertion; setters; debug invariant check. (M)
- [ ] **F2.4 Bridge.** `Game` + driver → fast state, and back, at any decision point. Test:
  round trip is the identity on the canonical form. (L)
- [ ] **F2.5 Canonical form and dice.** §11.2 on both sides; `SeededDice` with both streams.
  Test: 10⁶ draws equal on each stream. (M)
- [ ] **F2.6 Source checks.** No field write outside setters; no generator use outside `Dice`;
  no `std::env`, `String`, `Vec`, `Box`, `HashMap` in `ffb-fast/src` outside build and test. (S)
- [ ] **F2.7 Fork benchmark.** Copy and hash costs recorded in §12.2. (S)

### F3 — Spike and gate

- [ ] **F3.1 Driver loop, frames, contexts.** §5.1–5.3, 5.6. (M)
- [ ] **F3.2 Turn loop.** Init and end of turn, activation, select, end of activation,
  turnover, for a game entered after setup through the bridge. (M)
- [ ] **F3.3 Move.** Move, dodge, rush, pick-up, with their modifiers and re-rolls. (M)
- [ ] **F3.4 Block.** Block roll, choice, push and follow-up, knock-down, armour, injury,
  casualty without apothecary. (L)
- [ ] **F3.5 Differential runner.** §11.3 with mid-game entry and hand-back: when the fast core
  meets an unported step it returns the state to the existing engine. (M)
- [ ] **F3.6 Measure.** Decisions/s and games/s on the ported slice. (S)
- [ ] **F3.7 Gate.** Go if the slice is green on about 1,000 lineman games and at least 30×
  the existing engine on the same steps. Otherwise revise §4–§5 before continuing. **User
  decision point.** (S)

### F4 — Match structure

- [ ] **F4.1** Setup phase and its legality checks. (M)
- [ ] **F4.2** Kick-off: kick, scatter, touchback, the 11 events. (L)
- [ ] **F4.3** Touchdown, end of drive, knock-out recovery, secret weapons. (M)
- [ ] **F4.4** Halves, overtime and its options, end of game, MVP, winnings. (M)
- [ ] **F4.5** Stalling, including its route search. (M)

### F5 — Actions

- [ ] **F5.1** Pass, interception, catch, scatter, bounce, throw-in, hand-off. (L)
- [ ] **F5.2** Foul, argue the call, bribes. (M)
- [ ] **F5.3** Blitz and its move, jump and leap with the multi-jump search. (M)
- [ ] **F5.4** Throw team-mate, kick team-mate, swoop, landing. (L)
- [ ] **F5.5** Special actions: stab, chainsaw, bomb, projectile vomit, breathe fire, hypnotic
  gaze, multiple block, and the rest of the live special-action steps (list from F1.2). (L)

### F6 — Skills

Waves grouped by hook site, so each wave touches few steps. Each wave: skills listed from
F1.10, unit tests, the skill-squad cells that field them.

- [ ] **F6.1** Block skills (Block, Dodge, Wrestle, Tackle, Guard, Stand Firm, Side Step,
  Grab, Frenzy, Juggernaut, Mighty Blow, Claws, ...). (L)
- [ ] **F6.2** Movement and agility skills. (L)
- [ ] **F6.3** Ball skills: passing, catching, kicking. (L)
- [ ] **F6.4** Negative traits and big-guy traits (Bone Head, Really Stupid, Wild Animal,
  Animal Savagery, Take Root, Unchannelled Fury, Bloodlust, ...). (L)
- [ ] **F6.5** Injury-side skills (Regeneration, Thick Skull, Stunty, Decay, Nurgle's Rot,
  ...). (M)
- [ ] **F6.6** The 63 stars' special rules. (XL)
- [ ] **F6.7** Remaining skills until all 176 are listed as done against
  `RULESET_SKILL_NAMES`. (L)

### F7 — Casualties and bench

- [ ] **F7.1** Apothecary of every kind, regeneration, raised players, plague. (M)
- [ ] **F7.2** Sent-off, secret weapons, substitutes, swarming, journeymen on the pitch. (M)

### F8 — Pregame

- [ ] **F8.1** Weather, coin toss, kick or receive, fan factor. (S)
- [ ] **F8.2** Inducement purchase: the 17 inducements, 20 staff, stars and mercenaries, with
  the purchase prompts. (L)
- [ ] **F8.3** The 16 prayers, their rolls and durations. (L)
- [ ] **F8.4** The 13 team special rules. (M)
- [ ] **F8.5** Start a game in the fast core alone, from two team specifications and a seed,
  with no existing-engine object in the process. (M)

### F9 — Legal actions and routes

- [ ] **F9.1** `legal()` for every live prompt kind, in canonical order. (L)
- [ ] **F9.2** The three route searches in array form (§8.3). (L)
- [ ] **F9.3** Pre-filter and exact-input cache (§8.4). (M)
- [ ] **F9.4** Route differential on parity positions and replay positions (§8.5). (M)
- [ ] **F9.5** Soundness and completeness checks (§11.5); route costs recorded in §12.3. (M)

### F10 — Certification

- [ ] **F10.1** Hand-back removed: the fast core refuses nothing the existing engine plays. (S)
- [ ] **F10.2** Mirror, cross, star and skill groups green on one frozen build, with events
  and reports; manifest `docs/fast_cert_manifest.json` written. **Run only with the user's
  word.** (L)
- [ ] **F10.3** Unit-test ledger: every live engine step maps to fast tests. (M)

### F11 — Tuning

- [ ] **F11.1** Benchmarks of §12.2 on the certified build. (S)
- [ ] **F11.2** Counting-allocator test: zero allocations per game. (S)
- [ ] **F11.3** Profile; hot and cold split; `#[cold]`; inlining review. (M)
- [ ] **F11.4** Profile-guided optimisation; decide on the delta journal. (M)
- [ ] **F11.5** Core scaling curve from 1 to all permitted cores. (S)
- [ ] **F11.6** Close or revise each target of §12.2 with the measured number. (S)

### F12 — Search layer

- [ ] **F12.1** `ChanceDice`, `TapeDice`, `PolicyDice`. (M)
- [ ] **F12.2** Outcome classes with the property test. (M)
- [ ] **F12.3** Observation encoder, value for value against the Python features. (L)
- [ ] **F12.4** `VecEnv` and the Python binding. (M)
- [ ] **F12.5** Tree, transpositions, state slab; memory trade-off measured. (L)
- [ ] **F12.6** Batching queue and the in-process inference back end. (L)
- [ ] **F12.7** Reference search with the BC model as prior; simulations per second and the
  engine-to-network balance recorded in §12.4. (L)
- [ ] **F12.8** `MCTS_SEARCH_SPEC.md` rewritten on top of this core. (S)

### F13 — Adoption

- [ ] **F13.1** Arena and model agent run on the fast core; strength numbers unchanged within
  noise against the existing-engine arena. (M)
- [ ] **F13.2** Sync rule in force: step-to-fast map generated; differential smoke in the
  engine's item check. (S)
- [ ] **F13.3** Replay parity on the fast core once the rules-level follower exists. (L)

### F14 — Optional: attach the fast core to the rest of the pipeline (§14)

Not part of the main plan. Starts only on the user's word. Nothing here removes or replaces the
existing engine; it stays the default. F14.1 may be taken early, with F3.

- [ ] **F14.1 Engine seam (stage A).** The `GameEngine` trait; `DriverGameState` implements
  it; `ffb-server`, the agents, the parity runner and the replay tools use the trait. Done when
  the unit tests and the smoke are unchanged and a source check finds no consumer naming the
  concrete type. (M)
- [ ] **F14.2 Report and event inventory.** Every report kind and event kind live under
  BB2025 with all fields; the full recorder's record types are derived from it. (M)
- [ ] **F14.3 Views (stage B).** `ffb-fast-host`: model view and full recorder. Done when each
  equals the existing engine's own `Game`, reports, events and prompts at every decision of the
  differential suites. (L)
- [ ] **F14.4 Adapter (stage C).** `FastEngine` implements `GameEngine`; the differential
  runner compares the two engines through the trait. (M)
- [ ] **F14.5 Agents (stage D).** `RandomAgent`, `HeuristicAgent` and `ModelAgent` on
  `FastEngine`: same action and same agent dice on both engines. (M)
- [ ] **F14.6 Server switch (stage E).** `engine = classic | fast` per server and per game,
  default `classic`; BB2016 and BB2020 always `classic`. GUI integration tests and client-view
  check on both settings. (L)
- [ ] **F14.7 Save and resume.** Versioned binary form of the fast state, tagged with its
  engine; resume at each phase of a match gives the same canonical form. (M)
- [ ] **F14.8 Search bot in a seat.** The server's bot seat can hold a search agent that reads
  the server's own fast state. Done when a person can play a full game against it through the
  Java GUI. (M)
- [ ] **F14.9 Shadow check (stage F).** Optional server mode with both engines in step; zero
  differences over the period the user sets. (M)
- [ ] **F14.10 Java-direct certificate (stage G, optional).** The Java harness against
  `FastEngine`; the BB2025 cells of the four groups green on one frozen build. **Run only with
  the user's word.** (L)
- [ ] **F14.11 Replays (stage H, optional).** Replay tools and decision records on
  `FastEngine`; replay parity green on all 2,224. (L)
- [ ] **F14.12 Model view kept incrementally (optional).** Update the `Game` view from the
  recorder's changes, not by rebuilding. Only if a profile of the server path asks for it. (M)

### Log

- 2026-12-07 — Specification written. Nothing implemented.
- 2026-12-08 — §14 and F14 added, then reframed on the user's word: the optional step makes
  the fast core attachable to the server, agents and tools as a choice of engine. It does not
  replace the existing engine.
