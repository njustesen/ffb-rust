# Fast BB2025 core: specification and backlog (§F)

Status: **implementation started 2026-12-23** (written 2026-12-07 against `50706ee0f`; backlog
rewritten 2026-12-22 against `aaeb262b1` on `cert13`, the engine certified by cert40 / cert40h).
Progress is in the checkboxes of §15 and in the Log at the end.
Figure: `docs/img/fast_core_architecture.png`.

This document specifies `ffb-fast`, a second BB2025 game simulation written for search. It plays
the same game as the existing Rust engine, die for die, and is built so that an AlphaGo-style
algorithm can fork, step and evaluate millions of positions per second. When it is done and
certified it **replaces the existing engine for BB2025** (decision N1); until then both exist,
so that parity can be tested.

Sections 1–13 are the specification. Section 14 is the closing step: how the fast engine takes
the existing engine's place for BB2025 in the server, the agents and the tools. Section 15 is
the ordered backlog, in the form of `FINISH_BACKLOG.md`, so a `/loop` can work it.

**Item numbers.** Sections 1–14 still cite the item numbers of 2026-12-07 (for example "F0.3
measures", "F12.2"), except in the rows edited on 2026-12-22. The table "Old → new item
numbers" at the end of §15 translates them.

---

## RESUME HERE

Work happens in the worktree `C:/Users/Admin/niels/ffb-fast-wt`, branch `fast-core`. Read the
ground rules of §15 first: no JVM, work only in the worktree, the machine is shared with another
agent, low compute (N8). The last entry of the Log (end of §15) says where the work stands.

Commands (one bare command per shell call; the Cargo target directory is on `D:` because `C:`
is nearly full):

- `cargo test --manifest-path C:/Users/Admin/niels/ffb-fast-wt/ffb-rust/Cargo.toml --target-dir D:/ffb_fast/target -j 4 -p ffb-fast -p ffb-fast-bridge`
- `python -I C:/Users/Admin/niels/ffb-fast-wt/ffb-rust/scripts/fast_backlog_check.py`
- `python -I C:/Users/Admin/niels/ffb-fast-wt/ffb-rust/scripts/fast_gen_enums.py --check`
- `cargo build --manifest-path C:/Users/Admin/niels/ffb-fast-wt/ffb-rust/Cargo.toml --target-dir D:/ffb_fast/target -j 4 --profile fast -p ffb-fast-bridge --bin fast-bench`, then `D:/ffb_fast/target/fast/fast-bench.exe --seeds 1-20`

## Decision (user, 2026-12-23)

| # | Decision |
|---|---|
| N8 | The backlog is **implemented under low compute**: coding, unit tests, `cargo` builds capped at 4 jobs, single-core differential smoke runs of a few seconds per item, and the one spike gate run (F6.8). The large runs (F14 certification, F15 tuning, F17 shadow mode) wait for the user's word. |

## Decisions (user, 2026-12-22)

These override the 2026-12-07 table below where they differ.

| # | Decision |
|---|---|
| N1 | The new engine **replaces** the existing engine for BB2025, but only when it is done. Until then both exist so parity can be tested. Supersedes D9. |
| N2 | **BB2025 only.** The existing engine stays in the repository for BB2016 and BB2020. |
| N3 | Parity means **states and actions are never semantically different**. Data structures are free. (This is D2 and §1.3.) |
| N4 | The engine is built for **AlphaGo / AlphaZero-style search on many cores**; whatever that needs is in scope. |
| N5 | The goal metric is **engine time per game**, agent time excluded. |
| N6 | **Never run the Java engine.** Parity is tested only against the existing Rust engine. |
| N7 | Work happens in a **new git worktree**; another agent is working in the repository. |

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
| D9 | (2026-12-08) The specification includes an **optional** step that makes the fast core **attachable** to the rest of the pipeline (server, GUI connection, agents, replay tools), so a full BB2025 server can be hosted on it (§14, backlog F14). This is not a replacement: the existing engine stays. It is not part of the main plan and starts only on the user's word. **Superseded 2026-12-22 by N1:** the step is part of the main plan (backlog F17) and ends with the fast engine as the BB2025 default. |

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

While the fast engine is being built, the existing engine is the reference implementation and
the only engine behind the server; the fast engine is a second implementation certified against
it. Once certified (F14) and attached (F17, §14), the fast engine becomes the BB2025 default
for the server, the agents and the tools (N1). The existing engine is not deleted: it keeps
BB2016 and BB2020 (N2) and remains the oracle for any later BB2025 change.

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
- The inducement purchase (12-29, decided by the coordinator for lane S): a game-start input
  like the roster, not a listed decision (`legal()` gives `Unsupported(BuyInducements)`; the
  self-play's purchase is the start input, empty by default; `--diff` counts the engine
  agent's purchase as "input, not listed"). Possible later item for the search layer, not
  done: the purchase as a sequence of sub-decisions (an iterator over one inducement type or
  hire at a time, then "done"), each step listable within `CAP`, so a search could choose the
  purchase.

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

- No JVM is involved and none may be (N6): the runner links both Rust engines and has no code
  path that starts a process. A game costs about what the existing engine costs: roughly
  0.1–1 s with the agents in use. A group of 1,000 games is minutes on a few cores.
- Sizes follow the house budget: the BB2025 cells of the existing suites (mirror, cross, star,
  skill, options, bias) at their fixed sizes, on **the fixed seed map** (`scripts/seed_map.py`),
  the same seed for a game on every run. No fresh seeds, no sweeps.
- The machine is shared with another agent (N7): capped job count, memory watched, nothing
  heavy while a cert of theirs is frozen or running (§15 ground rule 4).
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

**Measured 2026-12-27 on m36** (`D:/ffb_fast/m36.exe`, branch `fast-core`, the commit named in
`docs/fast_cert_manifest.json`; profile `fast`; i7-10700KF, 8 cores / 16 threads; one thread
unless said; detail in `docs/fast/SPEED.md` "State at m36"):

| Quantity | Measured | Target met? | Command |
|---|---|---|---|
| Fork a running game | 38-49 ns (`copy_ns`, batched) | expected (50 ns) yes | `fast-bench --selfplay --matchups lineman:lineman --seeds 1-20 --reps 50 --kinds 1` |
| One decision without routes (apply, engine-agent mix) | 133.1 ns lineman, 142.1 ns k1_scope | stretch (0.2 µs) yes | `fast-bench --speed --seeds 1-20 --reps 100` |
| Random game, one core, with `legal()` and a pick | 330-400 games/s (lineman), about 370 (k1_scope) | floor (500) no: `legal()` is 75-80 % of the time | the self-play command above |
| Simulation, apply only (decisions chosen elsewhere) | 133 ns × about 944 decisions a game: some 8,000 games/s | stretch (6,000) yes | `--speed` |
| Speed-up of the simulation | 493× (lineman), 508× (k1_scope) | stretch (300×) yes | `--speed` (existing engine timed on the same decisions) |
| Across cores | efficiency 1.00 / 0.94 / 0.90 / 0.71 / 0.47 at 1 / 2 / 4 / 8 / 16 threads (m35) | linear to 4 threads; the hardware limits beyond | `fast-bench --scaling` |
| `legal()` per decision | lineman about 5.4-7.0 µs, k1_scope about 7.3-7.6 µs (`legal_hot_ns`, shared machine) | task targets 3 / 5 µs **no** | the self-play command above |

The `legal()` targets are not met: an exact list (unported codes excluded, not counted) needs
each trial run past its first die; `docs/fast/CERTIFICATION.md` §4 gives the reason in full.

### 12.3 Routes

| Quantity | Today | Target | Measured by |
|---|---|---|---|
| Reach of one player (all targets) | about 20 µs (derived from the 220 µs per activation prompt quoted in `HEURISTIC_AGENT.md` §9; to be measured) | 1–2 µs (10–20×) | F0.4, F9.5 |
| One route to one target | not measured | below 1 µs | F0.4, F9.5 |

**Measured 2026-12-27 on m36** (same command as §12.2's self-play row, `--kinds 1`, columns
`route_ns` and `cells`): the reach of the acting player at InitMoving (every target, the
pass-block-aware path finder in array form) takes 4.0-5.0 µs over about 164 cells on lineman
games and 3.6-4.0 µs on k1_scope; at the kinds where the column covers larger searches
(InitBlocking, BlockRoll, Pushback: 270-350 cells) it reads 10-15 µs. So the reach is 4-5× faster than the derived 20 µs but not at the
1-2 µs target. One route to one target is not timed on its own (the multi-square fast path
walks a given route square by square instead).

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
| The engine keeps changing (§R, then §V: cert41 on `cert13` while this is built in a worktree) | Certified against a moving target | Named oracle commit in the manifest; re-base procedure that regenerates the inventories and reopens the items whose cited files changed; step-to-fast map | F0.4, F17.14 |
| A tool starts a JVM by accident (N6) | The user's rule is broken | List of forbidden tools in §15 ground rule 2; source check on the new crates | F0.2 |
| Conditional generators | Wrong sequence shape | Per-generator decision and a test that expands frames to the existing stack digest | F1.2 |
| Outcome classes merge faces wrongly | Search explores a wrong game | Property test on the exact hash | F12.2 |
| Encoder differs from the Python features | The BC prior misreads positions | Value-for-value check | F12.3 |
| Effort is spent before the speed is proven | Sunk cost | Spike and gate at 30× | F3.7 |

---

## 14. Replacement for BB2025: attaching the fast engine to the rest of the pipeline

**Changed 2026-12-22 (N1, N6).** This section was optional (D9). It is now the closing phase of
the main plan (backlog F17): the fast engine is **plugged in wherever the existing engine sits
today** (the server and its GUI connection, the agents, the bench and replay tools) and, after
the shadow check and on the user's word, becomes the default for BB2025. Where the text below
says "optional", "not a replacement" or "stays the default", read it with these changes:

- The engine seam (stage A) is done first, as backlog group F4.
- Stage G, the Java-direct certificate, is deleted: Java is never run (N6). The line "a
  stronger certificate" in §14.3 and the Java row of §14.1 no longer apply.
- Stage H (replay tools) is required, from saved data only.
- The default becomes `fast` for BB2025 at F17.13.

What stays true:

- The existing engine stays in the repository and stays the file-for-file port of Java.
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

**Ticks of 2026-12-27 (m36).** Ticked on the frozen build `D:/ffb_fast/m36.exe`: every step and
skill the item names runs natively in the m36 coverage ledger, the eleven coverage sets (which
stand in for the spec's `mirror25` / `cross25` / `star25` / squad cells) give 0 differences,
and the item's unit tests pass (`docs/fast/COVERAGE_STATUS.md` "m36", `docs/fast/CERTIFICATION.md`).
Left open on purpose: items naming a step or skill that no set reaches natively (F8.11 Kick
Team-Mate, F8.15 `MULTI_BLOCK_FORK`, F9.1 stat increases, F9.7 Insignificant, F10.3/F10.5/F10.7
Bugman's XXXXXX, Swift as the Breeze, Whirling Dervish, F12.1/F12.3/F12.4 the pregame steps the
runner enters after, F12.17 Bugman's inducement, F12.22 the prayers purchase) and items that
depend on them; the F1/F2 measurement and drift items (their scripts are outside this lane's
rules); F13 route items without their own differential; F14 (F14.4 needs the user's word);
the F15 items without a recorded gain.

Rewritten 2026-12-22 on decisions N1–N7. It overrides the backlog of 2026-12-07 (old F0–F14);
the mapping from the old numbers is at the end. Nothing is started. Items are worked in order
inside a group; groups in order unless an item's **Dep** says otherwise.

### Ground rules (every item)

1. **Oracle.** The existing Rust engine at the commit named in `docs/fast_cert_manifest.json`
   (first value: head of `cert13` when F0.1 is done; cert40 is its certificate). A difference
   is fixed in the fast engine. A suspected defect of the existing engine is reported to the
   user; it is never fixed on this branch. The oracle moves forward only through F0.4.
   (12-31) Re-based to `cert13` head `41edb3d1d` (merge into `fast-core-start`; brings
   0764211c5, 28a36289f, edb4839b3, 19e13ea63, b61c5c816, 25fc9d1a5, 1c1baeb1d); the m38
   certificate was made against the engine as of `ffe455631`.
2. **No JVM, ever (N6).** Forbidden in every item: `ffb-parity` in its default parity mode (it
   fetches Java output and falls back to starting `java` on a cache miss,
   `ffb-parity/src/runner.rs` `run_java_headless_range`; `scripts/java_cache.py`
   `ensure_server`), `cert_chain.ps1`, `final_cert.ps1`, `gate.py`, `sksweep.py`,
   `options_gate.py`, `view_suite.py`, `replay_suite.py`, `bc_set.py`, Maven, anything under
   `ffb-java/`. Allowed: `cargo`, `ffb-parity --bench` (`runner::run_bench_game`),
   `scripts/determinism_check.py`, `scripts/seed_map.py`, `scripts/cert_tapes.py` and
   `scripts/replay_parity_check.py` (both read saved data only), and the differential runner of
   F5, which links both Rust engines into one process and has no code path that starts one.
3. **Workspace (N7).** Worktree `C:/Users/Admin/niels/ffb-fast-wt`, branch `fast-core`, its own
   Cargo target directory, output only under `D:/ffb_fast/`. The existing crates are read-only
   until F17, except F4 and behaviour-neutral accessors for the bridge, each in its own commit.
   Commits name their paths. No push and no merge into `cert13` or `main` without the user's
   word.
4. **Shared machine.** Another agent runs certs and the soak. Runs here use a capped job count
   (start at 4), watch free memory, and never start while that agent freezes or runs a cert.
5. **Dice order is sacred, on both streams** (`GameRng`, `ffb-model/src/util/rng.rs`;
   `Game.collections_rng`).
6. **Tests.** Only the three tools of `docs/TEST_STRATEGY.md`: unit tests, parity match suites
   (the differential runner is the one for this engine), replay tests from saved data.
7. **Seeds.** The BB2025 cells of the fixed seed map (`python -I scripts/seed_map.py seeds
   <suite> <cell>`), the same seed on every run, at the fixed suite sizes (mirror 2 per cell,
   cross 1, star 2, skill squads 10). No sweeps, no fresh seeds.
8. **Citation.** Every fast function names the engine file it re-expresses. Every unit test
   names the engine test it is derived from.
9. **Numbers.** No figure in §12 changes without a measurement, its command and its commit.
10. **One bare command per shell call**; scratch output removed when an item closes.

**Item form.** `Steps:` the live BB2025 StepIds the item makes native (class per id in
`ffb-engine/src/step/java_step_dispatch.tsv`). `Skills:` the skill names it makes native.
`Cites:` engine code re-expressed. `Dep:` items that must be closed first. `Done:` the closing
proof. Size: S (one sitting), M (a few), L (many), XL (a campaign).

**Done shorthand.**
- **U** — unit tests derived from the cited files' tests pass in `cargo test -p ffb-fast -p
  ffb-fast-bridge`.
- **D(cells)** — the differential runner is green on the named cells at their mapped seeds, and
  the coverage ledger (F5.7) shows the item's steps and skills ran in the fast engine, not
  handed back. Cells: `lineman` = BB2025 lineman v lineman; `mirror25`, `cross25`, `star25`,
  `options25`, `bias25` = the BB2025 cells of that suite; `skill:<name>` = the skill squad that
  fields the skill.
- **Smoke** — `D(lineman)` on 25 mapped seeds plus the cells an item names; the check after any
  change.
- **GATE** — the user decides before the next item starts.

**Counts, re-derived from the source on 2026-12-22** (`aaeb262b1`): 178 live BB2025 StepIds;
174 BB2025 skill names in `RULESET_SKILL_NAMES` (the 12-07 text said 176); 63 stars; 17
inducements; 16 prayers; 11 kick-off results; 36 rosters; 74 prompt kinds over all editions.
Every StepId and every skill name appears in exactly one `Steps:` / `Skills:` field below;
`scripts/fast_backlog_check.py` (F0.5) holds that.

---

### F0 — Workspace and rules

- [x] **F0.1 Worktree and manifest.** Branch `fast-core` in the worktree (created 2026-12-22);
  `D:/ffb_fast/` for output; `docs/fast_cert_manifest.json` with the oracle commit. **Cites:**
  ground rules 1, 3. **Dep:** none. **Done:** manifest committed; main checkout untouched. (S)
  *Closed 2026-12-23.*
- [x] **F0.2 No-JVM check.** A test that fails if any file of `ffb-fast`, `ffb-fast-bridge`,
  `ffb-fast-host` or `ffb-search` contains `Command::new`, `std::process`, the quoted word
  `"java"`, `java.exe` or `javaw` (the bare word is not refused: the dice cite `JavaRandom`).
  **Cites:** ground rule 2. **Dep:** F3.1. **Done:** the test runs in `cargo test` and
  fails on a planted line. (S) *Closed 2026-12-23: `ffb-fast/tests/source_checks.rs`.*
- [x] **F0.3 Machine protocol.** A one-page note in this file: how to see that the other agent
  is freezing or running a cert, the job cap, the memory floor, where output goes. **Dep:**
  none. **Done:** note written; first heavy run follows it. (S) *Closed 2026-12-23: the note
  "Machine protocol" below this group.*
- [ ] **F0.4 Re-base procedure.** When `cert13` publishes a new certificate (cert41): merge it
  into `fast-core`, regenerate the F2 tables (their scripts fail on drift and name the changed
  steps), reopen the items whose cited files changed, re-run Smoke, update the manifest.
  **Dep:** F2. **Done:** procedure written; exercised once on the cert41 merge. (S)
- [x] **F0.5 Backlog check.** `scripts/fast_backlog_check.py`: every live BB2025 StepId and
  every BB2025 skill name is in exactly one `Steps:` / `Skills:` field; every `Dep:` names an
  item or group that exists (the seven forward references are listed, not refused); no
  forbidden tool name appears in a `Done:`. **Dep:** none. **Done:** green on this file. (S)
  *Closed 2026-12-23.*

**Machine protocol (F0.3).**

- *Where things go.* Cargo target directory `D:/ffb_fast/target` (`--target-dir`; `C:` has
  about 14 GB free, a full debug build of the workspace is several GB). Run output under
  `D:/ffb_fast/runs/<name>/`. Nothing is written into the main checkout
  `C:/Users/Admin/niels/ffb-rust` or under `D:/ffb_scratch`, which belong to the other agent.
- *Jobs.* `cargo ... -j 4`. Differential smoke runs use one thread. Anything that would use
  more than 4 cores or run longer than about ten minutes is a large run and waits for the user
  (N8).
- *Is the other agent busy?* A cert or a freeze shows as running `ffb-parity.exe`, `java.exe`
  or `cargo.exe` processes that are not ours (`tasklist`), and as a fresh `cert*_chain.log` in
  the main checkout. While one runs, only edits, `cargo check` and unit tests of the fast crates
  are started here.
- *Memory.* Below 8 GB free physical memory (`systeminfo`, "Available Physical Memory"),
  nothing is built; wait and look again.
- *Never.* No tool of ground rule 2. No process is stopped that this work did not start.

### F1 — Baseline measurements

All on the oracle commit, `[profile.fast]` build, one core, BB2025 lineman v lineman on a fixed
list of mapped seeds, plus the star and skill cells where the item says so.

- [ ] **F1.1 Engine seam bench.** `--bench-engine` beside `ffb-parity --bench`: games/s, engine
  ms per game, µs per decision, steps/s, ns per step, with agent time excluded, for any engine
  behind the trait of F4. **Cites:** `ffb-parity/src/runner.rs` `run_bench_game`. **Dep:** F4.1.
  **Done:** reproduces §2.1 (36–80 ms per game, about 99 µs per decision) within 10 %. (S)
- [ ] **F1.2 Steps per decision.** Steps, sequence pushes, parameter publishes, reports and
  events per decision, by prompt kind, over 100 games. **Dep:** F1.1. **Done:** table in §2.1;
  §12.1 updated. (S)
- [ ] **F1.3 Maxima.** Over the same games plus `star25` and the skill squads: players per
  team, stack depth, live sequences, players sharing a square, temporary skills per player,
  legal-action list length, report list length. **Dep:** F1.1. **Done:** §4.1 holds measured
  values. (S)
- [ ] **F1.4 Route cost.** Time per call and per prompt of the three searches of §8.2.
  **Cites:** `ffb-model/src/util/pathfinding/`, `ffb-parity/src/replay/mde.rs` `find_routes`,
  `ffb-mechanics/src/mechanics/path_probability.rs`. **Dep:** F1.1. **Done:** §12.3 "today"
  measured. (S)
- [ ] **F1.5 Profile.** A sampling profile of the existing engine on 100 games. **Dep:** F1.1.
  **Done:** top 20 functions listed against §2.2; §2.2 corrected where the profile disagrees.
  (S)
- [ ] **F1.6 Clone and JSON fork cost.** Cost of the only fork the existing engine has (the
  JSON round trip, `driver.rs`). **Dep:** F1.1. **Done:** number in §12.2 "today". (S)
- [ ] **F1.7 Outside reference.** Build `bermell/botbowl_rust` (`master`) in `D:/ffb_fast/ref`
  and run its random-game bench. **Dep:** none. **Done:** its ms per game on this machine
  recorded with what it does and does not simulate. (S)

### F2 — Inventories

Each is a table under `docs/fast/`, generated by a script under `scripts/fast_inv_*.py` that
exits non-zero when the source no longer matches the checked-in table. BB2025 live paths only
(a step counts as live when `driver.rs` `make_step_for` builds it for BB2025).

- [ ] **F2.1 Parameter flow.** Per `StepParameter` variant: publishers, acceptors, consumers.
  **Cites:** `step/framework.rs`, `step/driver.rs` (publish walk). **Dep:** none. **Done:**
  table + drift check. (M)
- [ ] **F2.2 Generators.** Per BB2025 generator (the 34 files of `step/generator/bb2025/` and
  the shared ones they call): the step list, labels, conditions; per generator the decision
  "table variants" or "skip predicate" (§5.2). **Dep:** none. **Done:** table + drift check.
  (M)
- [ ] **F2.3 Flow controls.** Every use of `Repeat`, `push_self`, `re_pushed`, `clear_stack`,
  `cleanup_to_label`, and every goto that leaves its sequence. **Dep:** F2.2. **Done:** table +
  drift check. (S)
- [ ] **F2.4 Step-local fields.** Per live step: its fields, and which survive a repeat or a
  wait for a command. **Dep:** none. **Done:** table + drift check. (M)
- [ ] **F2.5 Dice sites.** Every draw: file, stream, shape, `RollKind`, re-roll path. **Dep:**
  none. **Done:** table + drift check; every site reached by a unit test or a cell. (M)
- [ ] **F2.6 State read and written.** Fields of `Game`, `FieldModel`, `Player`, `TurnData`,
  `ActingPlayer`, `GameResult`, `PlayerResult` and the options touched on a live path; the
  skills tracked as used. **Dep:** none. **Done:** table + drift check; §4 lists a home for
  each field. (M)
- [ ] **F2.7 Nondeterminism.** Every iteration over a `HashMap` or `HashSet` on a live path,
  each proved order-free or reported to the user as an engine item. **Dep:** none. **Done:**
  table; zero open rows. (S)
- [ ] **F2.8 Route callers.** Every caller of the three searches; which search writes the
  routes in the decision records. **Dep:** none. **Done:** table + drift check. (S)
- [ ] **F2.9 Prompts and actions.** Of the 74 prompt kinds and the `Action` variants, those
  live under BB2025, with payload fields; the `u32` encoding of §7.1 fixed. **Cites:**
  `ffb-model/src/prompts/agent_prompt.rs`, `ffb-engine/src/action/`. **Dep:** none. **Done:**
  table + drift check. (S)
- [ ] **F2.10 Hooks and modifiers.** Each skill-hook call site with its skills in priority
  order; every modifier per roll type with its condition. Confirms or regroups the `Skills:`
  fields of F9 and F10. **Cites:** `skill_behaviour/dispatch.rs`, `skill_behaviour/bb2025/`.
  **Dep:** none. **Done:** table + drift check; F9 / F10 skill lists agree with it. (M)
- [ ] **F2.11 Reports and events.** Every report kind and `GameEvent` kind live under BB2025
  with all fields; marks the key fields the recorder compares. **Cites:**
  `ffb-model/src/report/`, `ffb-model/src/events/game_event.rs`. **Dep:** none. **Done:** table
  + drift check. (M)
- [ ] **F2.12 Data tables.** From `data/`: rosters (36), stars (63), inducements (17), prayers
  (16), infamous staff, team special rules in use, injuries; which fields a live path reads.
  **Dep:** none. **Done:** table + drift check. (S)
- [ ] **F2.13 Options.** Every game option read on a live BB2025 path, its type and default,
  and the `options25` cells that vary it. **Cites:** `ffb-model/src/model/game_options.rs`.
  **Dep:** none. **Done:** table + drift check. (S)
- [ ] **F2.14 Server revision switches.** Every `ServerRevision` gate on a live BB2025 path; the
  fast engine implements the revision the oracle certifies as default, others listed. **Dep:**
  none. **Done:** table; decision per switch recorded. (S)

### F3 — Foundation

- [x] **F3.1 Crates and profile.** `ffb-fast` (no dependency on this workspace at run time),
  `ffb-fast-bridge`; `[profile.fast]` inheriting `release` with fat LTO, one codegen unit,
  `panic = "unwind"`; default `release` unchanged. **Cites:** §3.1, §10. **Dep:** F0.1.
  **Done:** workspace builds; `cargo test` of the existing crates unchanged. (S)
  *Closed 2026-12-23: both crates build and test; the existing crates' sources are untouched by
  this item, so their tests are unchanged by construction.*
- [ ] **F3.2 `Rules25` generation.** `build.rs` reads `data/` and the F2 tables; emits skill
  ids, property sets, skill values, rosters, stars, tables for block dice, injuries, range
  ruler, neighbour masks, Zobrist keys. **Cites:** `ffb-model/src/enums/skill_id.rs`
  `properties_for`, `ffb-model/src/data/loader.rs`. **Dep:** F2.10, F2.12. **Done:** U; a bridge
  test shows every skill property and every roster stat equal to the existing engine's. (M)
- [ ] **F3.3 `State` layout.** Hot and cold parts of §4 with the F1.3 maxima; `Copy`; size
  assertion (4 KB cap); no padding read by hash or equality. **Dep:** F1.3, F2.6. **Done:** U;
  size recorded in §4.1. (M)
- [ ] **F3.4 `MatchStatic`.** Teams as fielded, slots in `Team.players` order, id rank, base
  skill sets, skill values, typed options. **Dep:** F3.2, F2.13. **Done:** U. (M)
- [ ] **F3.5 Setters and invariants.** `set_square`, `set_player_state`, `set_ball` and the
  rest; grid, bitboards, shared-square overflow and Zobrist updated together; debug build
  recomputes and asserts after every step. **Cites:** `ffb-model/src/model/field_model.rs`.
  **Dep:** F3.3. **Done:** U, including shared-square order tests derived from `player_at`. (M)
- [~] **F3.6 Dice.** `Dice` trait; `SeededDice` with both streams, same seeding, rejection
  sampling and call counters. **Cites:** `ffb-model/src/util/rng.rs`. **Dep:** F2.5. **Done:**
  10⁶ draws equal on each stream for 100 seeds. (M) *2026-12-23: `ffb-fast/src/dice.rs`;
  `ffb-fast-bridge/src/dice_tests.rs` green in a debug build (20,000 main-stream draws and
  2,000 collections draws per seed, 100 seeds). Open: the same test in an optimised build, where
  it runs the full 10⁶; and the roll kinds, which grow with F2.5 and the steps.*
- [ ] **F3.7 Canonical form.** One byte string from either engine: everything in
  `state_string` (`ffb-model/src/util/state_hash.rs`), what that hash does not see (players
  beyond 11, used and temporary skills, stat changes, turn counters, re-rolls, inducement and
  prayer state, result counters), the step-stack digest (`DriverGameState::step_stack_digest`),
  both RNG call counters. **Dep:** F3.3, F3.6. **Done:** U; a test mutates each state field and
  sees the bytes change. (M)
- [ ] **F3.8 Bridge, engine → fast.** `Game` + driver stack → `State` at any decision. **Dep:**
  F3.4, F3.7. **Done:** canonical forms equal at every decision of 100 lineman games. (L)
- [ ] **F3.9 Bridge, fast → engine.** `State` → `Game` + driver stack. **Dep:** F3.8. **Done:**
  round trip is the identity on the canonical form at every decision of the same games; the
  existing engine continues to the same end from the converted game. (L)
- [ ] **F3.10 Source checks.** No `String`, `Vec`, `Box`, `HashMap`, `Rc`, `std::env`, `format!`
  in `ffb-fast/src` outside build and tests; no field write outside the setter module; no
  generator use outside `Dice`. **Dep:** F3.1. **Done:** check in `cargo test`, fails on a
  planted line each. (S)
- [ ] **F3.11 Fork and hash bench.** Copy cost, position hash and exact hash cost. **Dep:**
  F3.5. **Done:** §12.2 "fork" row measured. (S)

### F4 — Engine seam

The one planned change to existing crates before F17. It changes no behaviour.

- [~] **F4.1 `GameEngine` trait.** The trait of §14.2 in `ffb-engine`; `DriverGameState`
  implements it by forwarding. **Cites:** `ffb-engine/src/step/driver.rs`. **Dep:** F0.1.
  **Done:** existing unit tests unchanged; `scripts/determinism_check.py` in a two-executable
  form shows byte-identical `--bench --bench-harness` logs before and after on 25 seeds of 3
  match-ups. (M) *2026-12-23: `ffb-engine/src/game_engine.rs` added (a new file and one `pub
  mod` line; no existing line changed). The trait holds what the runner needs now (model,
  prompt, apply, events, state hash, stack digest, dice counter); `take_reports` and `save` join
  in F17. Open: the two-executable log comparison.*
- [ ] **F4.2 Bench and runner on the trait.** `--bench` and the F5 runner name only the trait.
  **Dep:** F4.1. **Done:** source check finds no concrete engine type in them. (S)

### F5 — Differential runner

- [ ] **F5.1 Core loop.** One process, per seed: build the game in the existing engine, convert,
  then at every decision compare prompt (kind, coach, canonical payload), canonical form, both
  dice counters; ask the agent (acting on the existing engine's state) and apply to both.
  **Cites:** `runner::run_bench_game`, `agent/random_agent.rs`, `agent/heuristic_agent.rs`.
  **Dep:** F3.9, F4.2. **Done:** runs 100 lineman games with the fast side fully handed back
  (F5.3) and reports green. (M)
- [ ] **F5.2 First-difference dump.** Both canonical forms as text, the field that differs, the
  last 20 steps of each engine, the dice of each stream since the last decision. **Dep:** F5.1.
  **Done:** a planted difference is reported at the right field and step. (S)
- [ ] **F5.3 Hand-back.** When the fast engine meets a step it has not ported it returns the
  state through the bridge; the existing engine plays on to the next decision; the fast engine
  resumes. **Dep:** F5.1. **Done:** U; games stay comparable end to end with any subset of
  steps native. (M)
- [ ] **F5.4 Mid-game entry.** Convert at a random decision and finish in the fast engine alone;
  compare the end state and the dice counters. **Dep:** F5.3. **Done:** green on the slice of
  F6. (S)
- [ ] **F5.5 Events and reports.** `RecordingSink`; the bridge maps its records to the event
  kinds and report kinds of F2.11 and compares order and key fields. **Dep:** F2.11, F5.1.
  **Done:** green on the slice of F6; a planted missing modifier name is caught. (M)
- [ ] **F5.6 Cells, seeds, resume.** Cell lists for `mirror25`, `cross25`, `star25`, skill
  squads, `options25`, `bias25` with seeds from `scripts/seed_map.py`; a run is resumable;
  verdict lines per cell in `D:/ffb_fast/<run>/`; job cap from F0.3. **Dep:** F5.1. **Done:** a
  killed run resumes without replaying finished cells. (M)
- [ ] **F5.7 Coverage ledger.** Per run: which StepIds, skills, prompt kinds, report kinds ran
  natively and which were handed back. This ledger is what "D(cells)" reads. **Dep:** F5.3.
  **Done:** ledger file per run; a table in this file updated from it. (S)
- [ ] **F5.8 Progress window.** The fast-engine runs appear in the progress plots (status JSON
  `suites` rows). **Dep:** F5.6. **Done:** a run shows live. (S)

### F6 — Spike and gate

- [x] **F6.1 Driver loop, frames, contexts.** §5.1–5.3, §5.6; sequence tables from F2.2.
  **Steps:** `GOTO_LABEL`, `NEXT_STEP`, `NEXT_STEP_AND_REPEAT`, `CONSUME_PARAMETER`.
  **Cites:** `step/driver.rs`, `step/framework.rs`. **Dep:** F2.1–F2.4, F3. **Done:** U; frames
  expand to the existing stack digest. (M)
- [x] **F6.2 Turn loop and activation.** Start and end of turn, turnover, select, end of
  activation, for a game entered after setup. **Steps:** `END_TURN`, `INIT_SELECTING`,
  `END_SELECTING`, `INIT_ACTIVATION`. **Cites:** `generator/bb2025/select.rs`, `end_turn.rs`,
  `activation_sequence_builder.rs`. **Dep:** F6.1. **Done:** U; D(lineman). (L)
- [x] **F6.3 Move.** Move, dodge, rush, stand up, fall. **Steps:** `INIT_MOVING`, `MOVE`,
  `MOVE_DODGE`, `GO_FOR_IT`, `END_MOVING`, `STAND_UP`, `RESET_TO_MOVE`, `FALL_DOWN`.
  **Cites:** `generator/bb2025/move_.rs`, `end_player_action.rs`. **Dep:** F6.2. **Done:** U;
  D(lineman). (L)
- [x] **F6.4 Pick-up and loose ball.** **Steps:** `PICK_UP`, `CATCH_SCATTER_THROW_IN`.
  **Dep:** F6.3. **Done:** U; D(lineman). (M)
- [x] **F6.5 Block.** Roll, choice, both down, push, follow-up. **Steps:** `INIT_BLOCKING`,
  `BLOCK_ROLL`, `BLOCK_CHOICE`, `BOTH_DOWN`, `BLOCK_DODGE`, `PUSHBACK`, `FOLLOWUP`,
  `END_BLOCKING`, `BLOCK_STATISTICS`, `SET_DEFENDER`. **Cites:** `generator/bb2025/block.rs`.
  **Dep:** F6.2. **Done:** U; D(lineman). (L)
- [x] **F6.6 Knock-down, armour, injury.** Without apothecary use. **Steps:**
  `DROP_FALLING_PLAYERS`, `HANDLE_DROP_PLAYER_CONTEXT`, `DROP_ACTING_PLAYER`. **Cites:**
  `ffb-engine/src/injury/`, `ffb-mechanics` injury mechanics. **Dep:** F6.5. **Done:** U;
  D(lineman). (L)
- [x] **F6.7 Measure.** Decisions/s and games/s on the native slice against the existing engine
  on the same steps. **Dep:** F6.2–F6.6, F1.1. **Done:** numbers in §12.2 with command and
  commit. (S)
- [x] **F6.8 GATE.** Go if D(lineman) is green on the full lineman cell set (about 1,000 games
  over the mapped mirror seeds of the lineman tier) and F6.7 shows at least 30×. Otherwise §4–§5
  are revised and F6 repeated. **Dep:** F6.7. **Done:** the user's decision recorded in the
  Log. (S)

### F7 — Match structure

- [x] **F7.1 Setup.** Placement and its legality checks, swarming excluded. **Steps:** `SETUP`.
  **Dep:** F6.8. **Done:** U; D(lineman) from setup on. (M)
- [x] **F7.2 Kick-off core.** Kick, scatter, touchback, return, result roll and dispatch.
  **Steps:** `INIT_KICKOFF`, `KICKOFF`, `KICKOFF_SCATTER_ROLL`, `KICKOFF_SCATTER_ROLL_ASK_AFTER`,
  `KICKOFF_ANIMATION`, `KICKOFF_RETURN`, `TOUCHBACK`, `END_KICKOFF`, `KICKOFF_RESULT_ROLL`,
  `APPLY_KICKOFF_RESULT`. **Cites:** `generator/bb2025/kickoff.rs`. **Dep:** F7.1. **Done:** U;
  D(lineman). (L)
- [x] **F7.3 Kick-off: Get the Ref.** **Dep:** F7.2. **Done:** U from the engine's test of that
  result; seen native in the ledger. (S)
- [x] **F7.4 Kick-off: Time-out.** **Dep:** F7.2. **Done:** as F7.3. (S)
- [x] **F7.5 Kick-off: Solid Defence.** **Dep:** F7.2. **Done:** as F7.3. (M)
- [x] **F7.6 Kick-off: High Kick.** **Dep:** F7.2. **Done:** as F7.3. (S)
- [x] **F7.7 Kick-off: Cheering Fans.** **Dep:** F7.2. **Done:** as F7.3. (S)
- [x] **F7.8 Kick-off: Weather Change.** **Dep:** F7.2, F7.19. **Done:** as F7.3. (S)
- [x] **F7.9 Kick-off: Brilliant Coaching.** **Dep:** F7.2. **Done:** as F7.3. (S)
- [x] **F7.10 Kick-off: Quick Snap.** **Dep:** F7.2. **Done:** as F7.3. (M)
- [x] **F7.11 Kick-off: Charge.** **Steps:** `BLITZ_TURN`. **Dep:** F7.2. **Done:** as F7.3.
  (M)
- [x] **F7.12 Kick-off: Dodgy Snack.** **Dep:** F7.2. **Done:** as F7.3. (S)
- [x] **F7.13 Kick-off: Pitch Invasion.** **Dep:** F7.2. **Done:** as F7.3. (S)
- [x] **F7.14 Touchdown and end of drive.** Scoring in either turn, knock-out recovery, drive
  reset. **Cites:** `step/bb2025/step_end_turn.rs`. **Dep:** F6.2, F7.2. **Done:** U;
  D(lineman). (M)
- [x] **F7.15 Halves and overtime.** Half-time, re-roll reset, overtime and its options, sudden
  death. **Steps:** `PENALTY_SHOOTOUT`. **Dep:** F7.14. **Done:** U; D(lineman, options25 cells
  that set overtime). (M)
- [x] **F7.16 End of game.** **Steps:** `INIT_END_GAME`, `END_GAME`, `MVP`, `PLAYER_LOSS`,
  `WINNINGS`, `DEDICATED_FANS`. **Cites:** `generator/bb2025/end_game.rs`. **Dep:** F7.15.
  **Done:** U; D(lineman) to the last step. (M)
- [x] **F7.17 Stalling.** With its route search. **Steps:** `STALLING_PLAYER`,
  `FORGONE_STALLING`. **Dep:** F13.3 for the native search; before that the search is called
  through the bridge. **Done:** U; D(mirror25). (M)
- [x] **F7.18 Turn limits and illegal procedure.** Turn counters, blitz / pass / hand-off / foul
  once per turn, concede and timeouts as the existing engine treats them headless. **Dep:**
  F6.2. **Done:** U. (S)
- [x] **F7.19 Weather in play.** The five weather kinds' effects on rushes, passes, catches,
  KO recovery. **Cites:** `ffb-model/src/enums/weather.rs` and its readers (F2.6). **Dep:**
  F6.3. **Done:** U; D(options25 weather cells). (S)

### F8 — Actions

- [x] **F8.1 Ball placement.** **Steps:** `PLACE_BALL`. **Dep:** F6.4. **Done:** U. (S)
- [x] **F8.2 Scatter, bounce, throw-in in full.** Crowd, throw-in template, chained bounces,
  catch attempts by any player. **Cites:** the engine file of `CATCH_SCATTER_THROW_IN`. **Dep:**
  F6.4. **Done:** U; D(mirror25). (M)
- [x] **F8.3 Pass.** **Steps:** `INIT_PASSING`, `DISPATCH_PASSING`, `PASS`, `MISSED_PASS`,
  `RESOLVE_PASS`, `END_PASSING`. **Cites:** `generator/bb2025/pass.rs`. **Dep:** F8.2. **Done:**
  U; D(mirror25). (L)
- [x] **F8.4 Interception and pass block.** **Steps:** `INTERCEPT`, `PASS_BLOCK`. **Dep:**
  F8.3. **Done:** U; D(mirror25). (M)
- [x] **F8.5 Hand-off.** **Steps:** `HAND_OVER`. **Dep:** F8.3. **Done:** U; D(mirror25). (S)
- [x] **F8.6 Foul.** **Steps:** `INIT_FOULING`, `FOUL`, `REFEREE`, `EJECT_PLAYER`,
  `END_FOULING`. **Cites:** `generator/bb2025/foul.rs`. **Dep:** F6.6. **Done:** U;
  D(mirror25). (M)
- [x] **F8.7 Argue the call and bribes.** **Steps:** `BRIBES`. **Dep:** F8.6. **Done:** U;
  D(cells that buy bribes). (M)
- [x] **F8.8 Blitz.** Target selection, the move, the block. **Steps:** `SELECT_BLITZ_TARGET`,
  `SELECT_BLITZ_TARGET_END`, `REMOVE_TARGET_SELECTION_STATE`. **Cites:**
  `generator/bb2025/select_blitz_target.rs`, `blitz_move.rs`, `blitz_block.rs`. **Dep:** F6.3,
  F6.5. **Done:** U; D(lineman). (M)
- [x] **F8.9 Jump.** Over prone players, with the multi-jump search. **Steps:** `JUMP`. **Dep:**
  F6.3. **Done:** U; D(mirror25). (M)
- [x] **F8.10 Throw team-mate.** **Steps:** `INIT_THROW_TEAM_MATE`, `THROW_TEAM_MATE`,
  `END_THROW_TEAM_MATE`, `DISPATCH_SCATTER_PLAYER`, `INIT_SCATTER_PLAYER`, `END_SCATTER_PLAYER`,
  `RIGHT_STUFF`, `ALWAYS_HUNGRY`, `EAT_TEAM_MATE`. **Cites:**
  `generator/bb2025/throw_team_mate.rs`, `scatter_player.rs`, `carried_player_scatter.rs`.
  **Dep:** F8.3. **Done:** U; D(skill:throw team-mate squads, the mirror cells of ogre,
  goblin, halfling, snotling, orc). (L)
- [ ] **F8.11 Kick team-mate.** **Steps:** `INIT_KICK_TEAM_MATE`, `KICK_TEAM_MATE`,
  `KICK_TM_DOUBLE_ROLLED`, `END_KICK_TEAM_MATE`. **Dep:** F8.10. **Done:** U; D(its skill
  squad). (M)
- [x] **F8.12 Swoop.** **Steps:** `SWOOP`. **Dep:** F8.10. **Done:** U; D(its skill squad). (S)
- [x] **F8.13 Punt.** **Steps:** `INIT_PUNT`, `PUNT_DIRECTION`, `PUNT_DISTANCE`, `END_PUNT`.
  **Cites:** `generator/bb2025/punt.rs`. **Dep:** F8.2. **Done:** U; D(its skill squad). (M)
- [x] **F8.14 Bomb.** **Steps:** `INIT_BOMB`, `RESOLVE_BOMB`, `END_BOMB`, `BOMBARDIER`.
  **Cites:** `generator/bb2025/bomb.rs`. **Dep:** F8.3, F8.4. **Done:** U; D(its skill squad,
  goblin mirror). (L)
- [ ] **F8.15 Multiple block.** **Steps:** `MULTI_BLOCK_FORK`, `BLOCK_ROLL_MULTIPLE`,
  `APOTHECARY_MULTIPLE`, `DAUNTLESS_MULTIPLE`, `FOUL_APPEARANCE_MULTIPLE`, `DOUBLE_STRENGTH`,
  `DISPATCH_DUMP_OFF`. **Cites:** `generator/bb2025/multi_block.rs`. **Dep:** F6.6, F11.1.
  **Done:** U; D(its skill squad). (L)
- [x] **F8.16 Stab.** **Steps:** `STAB`. **Dep:** F6.6. **Done:** U; D(its skill squad). (S)
- [x] **F8.17 Chainsaw.** **Steps:** `BLOCK_CHAINSAW`, `FOUL_CHAINSAW`. **Dep:** F6.6, F8.6.
  **Done:** U; D(its skill squad). (M)
- [x] **F8.18 Projectile vomit.** **Steps:** `PROJECTILE_VOMIT`. **Dep:** F6.6. **Done:** U;
  D(its skill squad). (S)
- [x] **F8.19 Breathe fire.** **Steps:** `BREATHE_FIRE`. **Dep:** F6.6. **Done:** U; D(its
  skill squad). (S)
- [x] **F8.20 Hypnotic gaze.** **Steps:** `HYPNOTIC_GAZE`. **Dep:** F6.3. **Done:** U; D(its
  skill squad, vampire mirror). (S)
- [x] **F8.21 Ball and chain.** **Steps:** `MOVE_BALL_AND_CHAIN`, `BLOCK_BALL_AND_CHAIN`.
  **Dep:** F6.3, F6.5. **Done:** U; D(its skill squad). (M)
- [x] **F8.22 Chomp.** **Steps:** `CHOMP`. **Dep:** F6.5. **Done:** U; D(its skill squad). (S)
- [x] **F8.23 Remaining action sequences.** Any BB2025 generator of F2.2 not named in F6–F8,
  F10 or F12 gets an item here before F14. **Dep:** F2.2. **Done:** F2.2 has no generator
  without an item. (S)

### F9 — Skills

One row per skill is added under each item when it is opened (behaviour file, hook site, unit
test, skill squad), from F2.10. The grouping below was made from the names; F2.10 may move a
skill to another wave, never drop one. Each wave's **Done** is: U for every row; D(skill:<squad>)
for every row's squad; D(mirror25) still green.

- [ ] **F9.1 Stat increases.** **Skills:** +AG; +AV; +MA; +PA; +ST. **Dep:** F3.4. (S)
- [ ] **F9.2 Block skills.** **Steps:** `DAUNTLESS`, `HORNS`, `JUGGERNAUT`, `WRESTLE`,
  `DUMP_OFF`, `FOUL_APPEARANCE`, `TRICKSTER`, `HIT_AND_RUN`, `PILE_DRIVER`. **Skills:** Block;
  Wrestle; Tackle; Dauntless; Horns; Juggernaut; Brawler; Frenzy; Foul Appearance; Dump-Off;
  Hatred; Guard; Defensive; Multiple Block; Trickster; Hit And Run; Pile Driver. **Dep:** F6.5,
  F8.15 for Multiple Block. (XL)
- [x] **F9.3 Push and follow-up skills.** **Skills:** Stand Firm; Sidestep; Grab; Fend; Strip
  Ball; Eye Gouge; Taunt; Unsteady. **Dep:** F6.5. (L)
- [x] **F9.4 Armour, injury and foul skills.** **Skills:** Mighty Blow; Claws; Iron Hard Skin;
  Thick Skull; Stunty; Decay; Regeneration; Plague Ridden; Slashing Nails; Lethal Flight; Dirty
  Player; Sneaky Git; Lone Fouler; Quick Foul; Put the Boot In; Violent Innovator; Saboteur;
  Krump and Smash; Chainsaw; Secret Weapon; Stab; Monstrous Mouth. **Dep:** F6.6, F8.6, F8.16,
  F8.17, F11.2. (XL)
- [x] **F9.5 Movement and agility skills.** **Steps:** `JUMP_UP`, `DIVING_TACKLE`,
  `DROP_DIVING_TACKLER`, `TENTACLES`, `SHADOWING`, `STEADY_FOOTING`. **Skills:** Dodge; Break
  Tackle; Sprint; Sure Feet; Leap; Pogo; Very Long Legs; Jump Up; Diving Tackle; Tentacles;
  Shadowing; Prehensile Tail; Titchy; Arm Bar; Steady Footing; Two Heads; Big Hand; Extra Arms;
  Sure Hands; Ball and Chain. **Dep:** F6.3, F6.4, F8.9, F8.21. (XL)
- [ ] **F9.6 Ball, pass and special-action skills.** **Steps:** `HAIL_MARY_PASS`, `ANIMOSITY`,
  `RESET_FUMBLEROOSKIE`. **Skills:** Pass; Accurate; Cannoneer; Cloud Burster; Strong Arm; Safe
  Pass; Safe Pair Of Hands; Nerves of Steel; Hail Mary Pass; Catch; Diving Catch; On The Ball;
  Kick; Punt; Fumblerooski; Give and Go; Animosity; Disturbing Presence; No Ball; My Ball;
  Bullseye; Throw Team-Mate; Kick Team-Mate; Right Stuff; Swoop; Always Hungry; Bombardier;
  Projectile Vomit; Breathe Fire; Hypnotic Gaze. **Dep:** F8.1–F8.5, F8.10–F8.14, F8.18–F8.20.
  (XL)
- [ ] **F9.7 Negative and big-guy traits.** **Steps:** `BONE_HEAD`, `REALLY_STUPID`,
  `TAKE_ROOT`, `UNCHANNELLED_FURY`, `ANIMAL_SAVAGERY`, `BLOOD_LUST`, `INIT_FEEDING`,
  `END_FEEDING`. **Skills:** Bone Head; Really Stupid; Take Root; Timmm-ber!; Unchannelled Fury;
  Animal Savagery; Bloodlust; Drunkard; Loner; Insignificant; Keen Player. **Dep:** F6.2. Extra
  Done: the vampire and negative-trait mirror cells are green. (L)
- [x] **F9.8 Re-rolls and team skills.** Team re-rolls, skill re-rolls, the re-roll offer and
  its order. **Steps:** `PRO`, `PICK_ME_UP`. **Skills:** Pro; Leader; Team Captain; Halfling
  Luck; Old Pro; Pick-me-up. **Cites:** `step/util_server_re_roll.rs`. **Dep:** F6.3. (L)
- [ ] **F9.9 Skill ledger closed.** Every one of the 174 names is ticked in a row of F9 or F10
  with its unit test and squad. **Dep:** F9.1–F9.8, F10. **Done:** ledger script green. (S)

### F10 — Stars

Each star is a row (stats and skills from `data/star_players/bb2025.json`, its special rule,
the unit test, its `star25` cells). Batch **Done**: U for each special rule; D(star25 cells of
the batch's stars), native in the ledger.

- [x] **F10.1 Star hiring and fielding.** Slots, pairs hired together, stars that count as two
  players. **Cites:** `ffb-parity/src/stars.rs` (how the cells field them), the inducement
  step. **Dep:** F12.4. **Done:** U; D(star25 smoke of 25 cells). (M)
- [x] **F10.2 Star special steps.** **Steps:** `AUTO_GAZE_ZOAT`, `BALEFUL_HEX`, `BLACK_INK`,
  `CATCH_OF_THE_DAY`, `INIT_FURIOUS_OUTBURST`, `FIRST_MOVE_FURIOUS_OUTBURST`,
  `SECOND_MOVE_FURIOUS_OUTBURST`, `END_FURIOUS_OUTBURST`, `INIT_LOOK_INTO_MY_EYES`,
  `LOOK_INTO_MY_EYES`, `RAIDING_PARTY`, `THEN_I_STARTED_BLASTIN`, `END_THEN_I_STARTED_BLASTIN`,
  `TREACHEROUS`, `WISDOM_OF_THE_WHITE_DWARF`, `THROW_KEG`, `END_THROW_KEG`, `QUICK_BITE`,
  `ALL_YOU_CAN_EAT`, `GETTING_EVEN`. **Cites:** the 14 special-rule generators of
  `generator/bb2025/` (`auto_gaze_zoat.rs` … `treacherous.rs`). **Dep:** F6–F8. **Done:** U per
  step; each step native in a `star25` cell. (XL)
- [ ] **F10.3 Star special skills.** **Skills:** A Sneaky Pair; All You Can Eat; Baleful Hex;
  Beer Barrel Bash!; Black Ink; Blast It!; Blind Rage; Bounding Leap; Bugman's XXXXXX; Catch of
  the Day; Crushing Blow; Dwarven Scourge; Frenzied Rush; Furious Outburst; Fury of the Blood
  God; Gored By The Bull; I'll be back!; Incorporeal; Indomitable; Kaboom!; Kick 'em while
  they're down!; Look Into My Eyes; Lord of Chaos; Master Assassin; Maximum Carnage; Mesmerising
  Dance; Primal Savagery; Pump Up The Crowd; Putrid Regurgitation; Quick Bite; Raiding Party;
  Ram; Reliable; Savage Blow; Savage Mauling; Shot to Nothing; Slayer; Sneakiest of the Lot;
  Star of the Show; Strong Passing Game; Swift As The Breeze; Tasty Morsel; The Ballista; The
  Flashing Blade; Thinking Man's Troll; Toxin Connoisseur; Treacherous; Unstoppable Momentum;
  Vicious Vines; Watch Out!; Whirling Dervish; Wisdom of the White Dwarf; Woodland Fury;
  Working in Tandem; Yoink!. One row per skill; worked inside the batch of the star that owns
  it. **Dep:** F10.2. **Done:** every row ticked by a batch below. (XL)
- [x] **F10.4 Batch 1.** Akhorne The Squirrel; Anqi Panqi; Barik Farblast; Bilerot Vomitflesh;
  Boa Kon'ssstriktr; Bomber Dribblesnot; Captain Karina von Riesz; Cindy Piewhistle; Count
  Luthor von Drakenborg. **Dep:** F10.1–F10.3. (L)
- [ ] **F10.5 Batch 2.** Deeproot Strongbranch; Dribl and Drull; Eldril Sidewinder; Estelle la
  Veneaux; Fungus the Loon; Glart Smashrip; Gloriel Summerbloom; Glotl Stop; Grak and
  Crumbleberry. **Dep:** F10.1–F10.3. (L)
- [x] **F10.6 Batch 3.** Grashnak Blackhoof; Gretchen Wächter; Griff Oberwald; Grim Ironjaw;
  Grombrindal; Guffle Pusmaw; H'thark the Unstoppable; Hakflem Skuttlespike; Helmut Wulf.
  **Dep:** F10.1–F10.3. (L)
- [ ] **F10.7 Batch 4.** Ivan 'the Animal' Deathshroud; Ivar Eriksson; Jeremiah Kool; Jordell
  Freshbreeze; Josef Bugman; Karla von Kill; Kiroth Krakeneye; Kreek Rustgouger; Lord Borak the
  Despoiler. **Dep:** F10.1–F10.3. (L)
- [x] **F10.8 Batch 5.** Maple Highgrove; Max Spleenripper; Morg 'n' Thorg; Nobbla Blackwart;
  Puggy Baconbreath; Rashnak Backstabber; Ripper Bolgrot; Rodney Roachbait; Rowana Forestfoot.
  **Dep:** F10.1–F10.3. (L)
- [x] **F10.9 Batch 6.** Roxanna Darknail; Rumbelow Sheepskin; Scrappa Sorehead; Scyla
  Anfingrimm; Skitter Stab-Stab; Skrorg Snowpelt; Skrull Halfheight; Swiftvine Glimmershard; The
  Black Gobbo. **Dep:** F10.1–F10.3. (L)
- [x] **F10.10 Batch 7.** The Mighty Zug; The Swift Twins; Thorsson Stoutmead; Varag
  Ghoul-Chewer; Wilhelm Chaney; Willow Rosebark; Withergrasp Doubledrool; Zolcath the Zoat;
  Zzharg Madeye. **Dep:** F10.1–F10.3. (L)

### F11 — Casualties and bench

- [x] **F11.1 Apothecary.** Team apothecary, its re-roll of the casualty, the choice prompt.
  **Steps:** `APOTHECARY`. **Dep:** F6.6. **Done:** U; D(mirror25). (M)
- [x] **F11.2 Regeneration and its re-rolls.** **Dep:** F11.1. **Done:** U; D(undead,
  necromantic, khemri mirrors). (S)
- [x] **F11.3 Raised players and plague.** Masters of Undeath, Plague Ridden; new players
  enter free slots. **Dep:** F11.1. **Done:** U; D(their mirror cells). (M)
- [x] **F11.4 Casualty table and lasting injuries.** `data/injuries/serious_injuries.json`,
  stat reductions, miss-next-game, death. **Dep:** F6.6. **Done:** U against the table. (S)
- [x] **F11.5 Sent-off and secret weapons.** Ejection at drive end, bans. **Dep:** F8.6, F7.14.
  **Done:** U; D(goblin, snotling mirrors). (S)
- [x] **F11.6 Substitutes, journeymen, short teams.** Fewer than 11, reserves order. **Dep:**
  F7.1. **Done:** U; D(mirror25). (M)
- [x] **F11.7 Swarming.** **Steps:** `SWARMING`. **Dep:** F7.1. **Done:** U; D(the mirror cells
  of rosters with the Swarming rule). (S)

### F12 — Pregame and inducements

- [ ] **F12.1 Start of game.** **Steps:** `INIT_START_GAME`, `WEATHER`, `SPECTATORS`.
  **Cites:** `generator/bb2025/start_game.rs`. **Dep:** F6.8. **Done:** U; D(lineman) from the
  first step. (M)
- [x] **F12.2 Coin toss and receive choice.** **Steps:** `COIN_CHOICE`, `RECEIVE_CHOICE`.
  **Dep:** F12.1. **Done:** U; D(lineman). (S)
- [ ] **F12.3 Petty cash and treasury.** **Steps:** `PETTY_CASH`. **Dep:** F12.1. **Done:** U;
  D(cross25 cells with unequal team value). (S)
- [ ] **F12.4 Inducement purchase.** The purchase prompt and its limits per roster and special
  rule. **Steps:** `BUY_INDUCEMENTS`. **Dep:** F12.3. **Done:** U; D(cross25). (L)
- [x] **F12.5 Inducement use in play.** **Steps:** `INIT_INDUCEMENT`, `END_INDUCEMENT`. **Dep:**
  F12.4. **Done:** U. (M)
- [x] **F12.6 Team Mascot.** **Dep:** F12.4. **Done:** U; native in the ledger. (S)
- [x] **F12.7 Blitzer's Best Kegs.** **Dep:** F12.4. **Done:** as F12.6. (S)
- [x] **F12.8 Bribes (purchase side).** **Dep:** F12.4, F8.7. **Done:** as F12.6. (S)
- [x] **F12.9 Bribery and Corruption re-roll.** **Dep:** F12.8. **Done:** as F12.6. (S)
- [x] **F12.10 Halfling Master Chef.** **Steps:** `MASTER_CHEF`. **Dep:** F12.4. **Done:** as
  F12.6. (S)
- [x] **F12.11 Mortuary Assistant.** **Dep:** F12.4, F11.2. **Done:** as F12.6. (S)
- [x] **F12.12 Plague Doctor.** **Dep:** F12.4, F11.2. **Done:** as F12.6. (S)
- [x] **F12.13 Riotous Rookies.** **Steps:** `RIOTOUS_ROOKIES`. **Dep:** F12.4, F11.6.
  **Done:** as F12.6. (S)
- [x] **F12.14 Temp Agency Cheerleaders and Part-time Assistant Coaches.** **Dep:** F12.4,
  F7.7, F7.9. **Done:** as F12.6. (S)
- [x] **F12.15 Weather Mage.** **Steps:** `WEATHER_MAGE`. **Dep:** F12.5, F7.19. **Done:** as
  F12.6. (S)
- [x] **F12.16 Biased Referee.** **Dep:** F12.4, F8.6. **Done:** as F12.6. (S)
- [ ] **F12.17 Bugman's XXXXXX (inducement).** **Dep:** F12.4. **Done:** as F12.6. (S)
- [x] **F12.18 Throw a Rock (inducement).** **Steps:** `THROW_A_ROCK`. **Cites:**
  `generator/bb2025/throw_a_rock.rs`. **Dep:** F12.5. **Done:** as F12.6. (S)
- [x] **F12.19 Wizard and special effects.** **Steps:** `WIZARD`, `SPECIAL_EFFECT`. **Cites:**
  `generator/bb2025/special_effect.rs`. **Dep:** F12.5. **Done:** U; native where a cell buys
  one, else U only with the reason recorded. (M)
- [x] **F12.20 Infamous coaching staff.** One row per staff member of
  `data/infamous_staff/bb2025.json`. **Dep:** F12.4. **Done:** U per row; D(cells that hire
  them). (L)
- [x] **F12.21 Star Player and mercenary purchase.** **Dep:** F12.4, F10.1. **Done:** U;
  D(star25 smoke). (M)
- [ ] **F12.22 Prayers: roll and dispatch.** **Steps:** `PRAYERS`, `PRAYER`. **Dep:** F12.4.
  **Done:** U; D(cross25). (M)
- [x] **F12.23 Prayers, part 1.** Treacherous Trapdoor (**Steps:** `TRAP_DOOR`); Friends with
  the Ref; Stiletto; Iron Man; Knuckle Dusters; Bad Habits; Greasy Cleats; Blessing of Nuffle.
  One row each with duration. **Dep:** F12.22. **Done:** U per row; each native in the ledger.
  (L)
- [x] **F12.24 Prayers, part 2.** Moles under the Pitch; Perfect Passing; Dazzling Catching; Fan
  Interaction; Fouling Frenzy; Throw a Rock; Under Scrutiny; Intensive Training. One row each
  with duration. **Dep:** F12.22. **Done:** as F12.23. (L)
- [x] **F12.25 Team special rules.** One row per `SpecialRule` in use by a BB2025 roster
  (`ffb-model/src/model/special_rule.rs`; list from F2.12). **Dep:** F12.4. **Done:** U per row;
  D(the mirror cell of a roster with the rule). (M)
- [x] **F12.26 Rosters.** All 36 rosters of `data/rosters/bb2025/` load into `Rules25` and
  field through `MatchStatic` with no existing-engine object. **Dep:** F3.2. **Done:** U;
  D(mirror25) all cells. (M)
- [x] **F12.27 Stand-alone start.** A game starts in the fast engine from two team
  specifications, options and a seed, with no existing-engine object in the process. **Dep:**
  F12.1–F12.26, F7.1. **Done:** the game equals the bridged game at every decision on
  D(mirror25). (M)
  Status 12-25: `ffb_fast_start::start` (P1-P10 of `docs/fast/PREGAME_DESIGN.md`, no purchases)
  in `crates/ffb-fast-start` and `crates/ffb-fast-io`; 189 whole games from the start, 0
  differences (`docs/fast/STANDALONE_START.md`). Status 12-26: advancement skills and stat
  increases, drafted rosters and catalogue stars start too; `fast-bench --standalone` reads the
  differential cache. Done: the full BB2025 matrix (`full.txt`, both agents) from the start,
  13,612 games, 10,310,090 decisions, 0 differences; skill set 862 and star set 6,560 games,
  0 differences (games end as outs at unported steps). Open, elsewhere: purchases (P11-P13,
  the inducement worktree; the hire gate is refused).

### F13 — Legal actions and routes

- [ ] **F13.1 Action encoding and prompt payloads.** §7.1, §7.2 from F2.9; mapping to and from
  the existing `Action` and `AgentPrompt`. **Dep:** F2.9, F6.1. **Done:** U; round trip on every
  prompt of D(lineman). (M)
- [x] **F13.2 `legal()` for turn decisions.** Activation, action type, single-square moves,
  block, blitz, foul, pass, hand-off targets, in canonical order. **Cites:**
  `ffb-engine/src/legal_actions/mod.rs`, `decision_record::turn_options`. **Dep:** F13.1, F8.
  **Done:** U; F13.9 on D(mirror25). (L)
- [ ] **F13.3 Route search 1: the client path finder.** `PathFinderWithPassBlockSupport` and
  multi-jump in array form, same expansion order and tie-breaks. **Cites:**
  `ffb-model/src/util/pathfinding/`. **Dep:** F3.5. **Done:** U; F13.7. (L)
- [ ] **F13.4 Route search 2: `find_routes`.** **Cites:** `ffb-parity/src/replay/mde.rs`.
  **Dep:** F13.3. **Done:** U; F13.7. (L)
- [ ] **F13.5 Path probability.** **Cites:** `ffb-mechanics/src/mechanics/path_probability.rs`.
  **Dep:** F13.3. **Done:** U; equal to the last bit on F13.7's positions. (M)
- [ ] **F13.6 Pre-filter and exact-input cache.** §8.4; debug builds recompute on every hit.
  **Dep:** F13.3, F13.4. **Done:** U; F13.7 unchanged with the cache on. (M)
- [ ] **F13.7 Route differential.** Square-by-square equality for every mover and every target
  on positions sampled from D(mirror25) games and from the 2,224 saved replays (saved data
  under `D:/ffb_replays/`, read only). **Dep:** F13.3–F13.5. **Done:** zero differences; count
  of positions recorded. (M)
- [x] **F13.8 `legal()` for every other live prompt kind.** One row per kind from F2.9 (setup,
  kick-off, re-roll offers, skill use, apothecary, inducements, pushback, follow-up, and the
  rest). **Dep:** F13.1, F7–F12. **Done:** U per row; F13.9. (L)
- [ ] **F13.9 Soundness and completeness.** Every listed action is accepted by the existing
  engine and leads to the same canonical form; every action the agents take is in the list; the
  list equals `turn_options` where that defines the model's options. **Dep:** F13.2, F13.8.
  **Done:** green on D(mirror25, cross25, star25). (M)
- [ ] **F13.10 Two-level generator.** Players and action types without routes; targets of one
  player on demand (§7.4). **Dep:** F13.2. **Done:** U; equals the flat list. (S)
- [ ] **F13.11 Route costs.** **Dep:** F13.6. **Done:** §12.3 measured. (S)

### F14 — Certification

- [x] **F14.1 Hand-back removed.** The ledger shows every StepId, skill, prompt kind and report
  kind native on the suites; the hand-back path is compiled out of the certification build.
  **Dep:** F6–F13. **Done:** build without hand-back passes Smoke. (S)
  *(m37, 12-29: closed in substance. No game that passes the entry can reach a hand-back: the
  748 `Flow::Unported` / `Recv::Unknown` sites are class a (impossible, debug-asserted), c
  (refused at entry, asserted), d (a command no list offers) or the one decision-only b site;
  0 OUTs and 0 unported codes over every certification set. `Flow::Unported` stays in the code
  as the refusal answer of those sites, not as a path back to the existing engine. The rows no
  set reaches are F14.5's.)*
- [ ] **F14.2 Determinism.** The fast engine against itself: two runs, byte-identical canonical
  streams. **Dep:** F14.1. **Done:** identical on 100 games of 5 match-ups. (S)
- [ ] **F14.3 Unit-test ledger.** Every live engine step, generator and behaviour file maps to
  fast unit tests. **Dep:** F14.1. **Done:** generated table, no empty row. (M)
- [ ] **F14.4 GATE: certification run.** On one frozen build and one named oracle commit:
  `mirror25`, `cross25`, `star25`, all skill squads, `options25`, `bias25`, at their fixed sizes
  and mapped seeds, with events and reports compared, plus mid-game entry on `mirror25`.
  **Dep:** F14.1–F14.3; the user's word. **Done:** all green;
  `docs/fast_cert_manifest.json` records build hash, oracle commit, cells, seeds, verdict
  files. (L)
- [ ] **F14.5 Never-played rows.** Any step, skill or report kind no cell reaches is listed with
  its unit test as its only proof, as the existing engine's ledger does. **Dep:** F14.4.
  **Done:** list in this file. (S)

### F15 — Tuning (the N5 goal)

After each item: Smoke, and before F15.8 closes, F14.4 repeated on the tuned build.

- [x] **F15.1 Benchmarks on the certified build.** Engine ms per game, µs per decision, ns per
  step, games/s, by agent. **Dep:** F14.4. **Done:** §12.2 "measured" column filled. (S)
- [ ] **F15.2 Zero allocations.** Counting allocator in a test. **Dep:** F14.4. **Done:** zero
  allocations per game with `NoSink`. (S)
- [ ] **F15.3 Profile and hot/cold split.** `#[cold]` on rare steps, inlining review, state
  field order. **Dep:** F15.1. **Done:** gain recorded. (M)
- [ ] **F15.4 Hook and modifier masks.** §5.4, §5.5 verified to cost nothing when no skill
  applies. **Dep:** F15.3. **Done:** gain recorded. (M)
- [ ] **F15.5 Bounds checks.** Removed only where a profile shows them and a proof exists.
  **Dep:** F15.3. **Done:** each one listed with its reason. (S)
- [x] **F15.6 Profile-guided optimisation.** `target-cpu=native`, PGO from a self-play run.
  **Dep:** F15.3. **Done:** gain recorded; build recipe in the file. (M)
- [x] **F15.7 Core scaling.** 1 to the permitted number of cores. **Dep:** F15.1. **Done:**
  curve in §12.2. (S)
- [ ] **F15.8 Targets closed.** Each row of §12.2 and §12.3 closed or revised with its
  measurement; the tuned build re-certified. **Dep:** F15.1–F15.7. **Done:** §12 has no
  estimate left for the simulation. (S)

### F16 — Search layer (N4)

- [ ] **F16.1 `TapeDice`.** **Dep:** F3.6. **Done:** U; a recorded game replays identically.
  (S)
- [ ] **F16.2 `ChanceDice`.** Stop at each roll with kind, sides, target. **Dep:** F2.5, F3.6.
  **Done:** U; supplying the seeded values reproduces the seeded game. (M)
- [ ] **F16.3 `PolicyDice`.** **Dep:** F16.2. **Done:** U. (S)
- [ ] **F16.4 Outcome classes.** Per `RollKind`, with the property test: every face in a class
  gives the same exact hash. **Dep:** F16.2. **Done:** property test green for every declared
  class. (M)
- [ ] **F16.5 Crate `ffb-search`, state slab, `VecEnv`.** `reset`, `step`, `observe`, `legal`
  over N games per thread. **Dep:** F14.4. **Done:** U; games/s per core recorded. (M)
- [ ] **F16.6 Observation encoder.** Player-embedding inputs, global features, legal mask,
  written into the batch tensor. **Cites:** `decision_record::state_json`,
  `ml/game_bc/gfeatures.py`. **Dep:** F16.5, F13. **Done:** value for value equal to the Python
  features on 10,000 positions. (L)
- [ ] **F16.7 Action index.** Stable policy-head index mapped to the BC model's outputs. **Dep:**
  F16.6. **Done:** the BC model's top action through the index equals the present pipeline's on
  the same positions. (M)
- [ ] **F16.8 Python binding.** `pyo3`, zero-copy views. **Dep:** F16.5. **Done:** a Python
  loop steps 1,000 games. (M)
- [ ] **F16.9 Tree.** Decision and chance nodes, arenas, transpositions on the position hash,
  state slab policy. **Dep:** F16.4, F16.5. **Done:** U; memory per million nodes measured. (L)
- [ ] **F16.10 Parallel search.** Root- and tree-parallel, virtual loss, lock-free statistics.
  **Dep:** F16.9. **Done:** scaling curve. (L)
- [ ] **F16.11 Batched evaluation.** Shared pinned batch buffer, inference threads. **Dep:**
  F16.6, F16.9. **Done:** U with a stub network. (L)
- [ ] **F16.12 Inference back end.** In-process ONNX Runtime with a GPU provider. **Dep:**
  F16.11. **Done:** the BC model evaluates in process; outputs equal `ml/game_bc/serve.py`
  within float tolerance. (L)
- [ ] **F16.13 Reference search.** AlphaZero-style search with the BC model as prior. **Dep:**
  F16.10, F16.12. **Done:** simulations per second and the engine-to-network balance in §12.4.
  (L)
- [ ] **F16.14 Self-play data writer.** Positions, policies, outcomes in the training format.
  **Dep:** F16.13. **Done:** a file the training script reads. (M)
- [ ] **F16.15 `MCTS_SEARCH_SPEC.md` rewritten** on this engine. **Dep:** F16.13. **Done:**
  document updated. (S)

### F17 — Replacement for BB2025 (N1)

The existing engine is not deleted and keeps BB2016 and BB2020.

- [ ] **F17.1 Crate `ffb-fast-host` and the full recorder.** A third `Sink` keeping every field
  of every report and event of F2.11. **Dep:** F14.4. **Done:** reports and events rebuilt equal
  to the existing engine's, text included, at every decision of D(mirror25). (L)
- [ ] **F17.2 Model view.** A `Game` kept in step with the fast state. **Dep:** F17.1. **Done:**
  equal to the existing engine's `Game` (full state string and JSON form) at every decision of
  D(mirror25, cross25, star25). (L)
- [ ] **F17.3 `FastEngine` adapter.** Implements `GameEngine`. **Dep:** F17.2, F13.1. **Done:**
  the differential runner compares the two engines through the trait, green on Smoke. (M)
- [ ] **F17.4 Agents on `FastEngine`.** `RandomAgent`, `HeuristicAgent`, `ModelAgent`. **Dep:**
  F17.3. **Done:** same action and same agent dice on both engines over D(mirror25). (M)
- [ ] **F17.5 `ffb-parity --bench` and arena on `FastEngine`.** **Dep:** F17.4. **Done:**
  `--bench --bench-harness` logs byte-identical between the engines
  (`scripts/determinism_check.py`, two-engine form); arena strength unchanged within noise. (M)
- [ ] **F17.6 Save and resume.** Versioned binary form, tagged with its engine. **Dep:** F17.3.
  **Done:** a game saved at each phase resumes to the same canonical form. (M)
- [ ] **F17.7 Server switch.** `engine = classic | fast` per server and per game; default
  `classic`; BB2016 and BB2020 always `classic`. **Cites:** `ffb-server/src/game_state.rs`.
  **Dep:** F17.3, F17.6. **Done:** server unit tests green on both settings; a scripted
  two-client game completes on `fast`. (L)
- [ ] **F17.8 Tape replay on `fast`.** `tape_replay` runs the saved BB2025 tape sets through
  the fast engine. **Dep:** F17.7. **Done:** `scripts/cert_tapes.py` shows the same Rust
  verdicts as the cert40 run for every BB2025 set, zero `REGRESSION`. (M)
- [ ] **F17.9 Replay tools on `fast`.** `ffb-replay actions` and the decision records. **Dep:**
  F17.4. **Done:** new Rust output for the BB2025 replays equals the saved cert40 Rust output
  (`scripts/replay_parity_check.py`, saved data only). (L)
- [ ] **F17.10 GUI check.** The Java GUI client (a client, not the Java engine) plays a game on
  a `fast` server, muted. **Dep:** F17.7; the user's word that a GUI client counts as allowed
  under N6. **Done:** one full game; client-view check as for `classic`. (M)
- [ ] **F17.11 Search bot in a seat.** **Dep:** F17.7, F16.13. **Done:** a person can play a
  full game against it. (M)
- [ ] **F17.12 Shadow mode.** Optional server mode with both engines in step, logging any
  difference in canonical form, prompt or view. **Dep:** F17.7. **Done:** zero differences over
  the period the user sets. (M)
- [ ] **F17.13 GATE: default `fast` for BB2025.** **Dep:** F17.5, F17.8, F17.9, F17.12; the
  user's word. **Done:** default switched; `CLAUDE.md` and `docs/TEST_STRATEGY.md` say which
  engine runs what. (S)
- [ ] **F17.14 Sync rule.** While both engines exist: a generated map from each engine step
  file to the fast function citing it; Smoke is part of the existing engine's item check.
  **Dep:** F14.3. **Done:** map generated; rule written into `CLAUDE.md`. (S)
- [ ] **F17.15 Model view kept incrementally.** Only if a profile of the server path asks for
  it. **Dep:** F17.2. **Done:** gain recorded, or closed as not needed. (M)

---

### Risks carried by group

| Group | Risk | Retired by |
|---|---|---|
| F0 | The oracle changes under cert41 while the fast engine is built | F0.4 |
| F2 | Parameter flow is implicit; a context field is missed | F2.1, F6.1 digest test |
| F2 | The existing engine iterates a hash map on a live path | F2.7 |
| F3 | Shared squares and id tie-breaks | F3.5 |
| F5 | Hand-back hides an unported rule | F5.7 ledger, F14.1 |
| F6 | Effort before the speed is proven | F6.8 |
| F7–F12 | Long tail of rare rules no cell reaches | F14.5 |
| F13 | A route differs for a pair the BC model plays | F13.7 |
| F15 | A tuning change alters behaviour | Smoke after each item, F15.8 |
| F16 | Encoder differs from the Python features | F16.6 |
| F17 | The views drift from what the GUI expects | F17.2, F17.12 |

### Old → new item numbers

| Old (2026-12-07) | New |
|---|---|
| F0.1–F0.6 | F1.1–F1.7 (F1.6 is new) |
| F0.7 cheap wins in the existing engine | dropped: it would change the oracle |
| F1.1–F1.10 | F2.1–F2.10; F2.11–F2.14 are new |
| F2.1–F2.7 | F3.1–F3.11 |
| F3.1–F3.7 | F6.1–F6.8; F3.5 became group F5 |
| F4 | F7 |
| F5 | F8 |
| F6.1–F6.5, F6.7 | F9; F6.6 became group F10 |
| F7 | F11 |
| F8 | F12 |
| F9 | F13 |
| F10 | F14 |
| F11 | F15 |
| F12 | F16 |
| F13.1 | F17.4, F17.5 |
| F13.2 | F17.14 |
| F13.3 | F17.9 |
| F14.1 | F4.1 |
| F14.2 | F2.11 |
| F14.3–F14.9, F14.11, F14.12 | F17.1–F17.15 |
| F14.10 Java-direct certificate | deleted (N6) |

### Log

- 2026-12-07 — Specification written. Nothing implemented.
- 2026-12-08 — §14 and F14 added, then reframed on the user's word: the optional step makes
  the fast core attachable to the server, agents and tools as a choice of engine. It does not
  replace the existing engine.
- 2026-12-22 — Decisions N1–N7. The fast engine replaces the existing one for BB2025 when it
  is done; never run Java; parity against the existing Rust engine only; work in the worktree
  `ffb-fast-wt` on branch `fast-core`. §15 rewritten as this backlog (204 items, groups F0–F17); §§1, 11, 13,
  14 edited to match. Nothing implemented.
- 2026-12-23 — Decision N8 (low compute). Implementation started. Closed: F0.1, F0.2, F0.3,
  F0.5, F3.1. Partly done: F3.6 (dice equal to `GameRng` and `JavaRandom` in a debug build),
  F4.1 (trait added, log comparison open). Findings: `C:` has 14 GB free, so the Cargo target
  directory is `D:/ffb_fast/target`; `GameRng` hides its generator, so the bridge re-creates a
  running stream from the seed and the call counter (`SeededDice::resume`); the collections
  stream has no counter, its state is compared instead; `state_string` already covers most of
  what §11.2 lists, so the canonical form is that string of a model view written back from the
  fast state, plus the stack digest and the dice.
- 2026-12-23 (later) — Committed through `fast-core`:
  - **F2**: ten tables under `docs/fast/` with their `scripts/fast_inv_*.py --check` (params,
    flow, step_fields, state, hooks, prompts, reports, data, options, revisions); generators,
    dice, nondeterminism and routes are being written. Numbers that differ from this file: 200
    step ids build a BB2025 step (178 in `java_step_dispatch.tsv`), 180 skills (176 + 4
    upstream), 204 `SkillId`s, 136 options, 111 revision switches all on by default, 40 live
    hook call sites (not 51), 60 live prompt kinds, 79 live actions (18 do not fit the §7.1
    word: paths and name strings).
  - **Canonical form changed (F3.7).** `state.md` shows `state_string` blind to much rules
    state (all pass state, stalling, additional assists, arrival stamps, acted players,
    `has_triggered_effect`, target selection, prayer state). The canonical form is therefore
    the fast `Position` itself: `ffb-fast-bridge/src/convert.rs` `position_of(Game)` builds one
    from the oracle at each decision and `diff` compares it with the fast engine's, field by
    field. A model field with no home in `Position` is refused at entry (an `Err` naming it),
    never skipped. No model view is written back before F17.
  - **F3.3 / F3.5 (partly)**: `ffb-fast/src/{geom,pstate,board,state,enums}.rs`. Squares and
    state words are checked exhaustively against `FieldCoordinate` / `PlayerState`, the board on
    random operation sequences against `FieldModel` (`player_at` on shared squares included).
    64 slots (32 a team), `SkillSet` of 256 bits. Enum copies are generated
    (`scripts/fast_gen_enums.py`, `--check`) and held equal by `enum_tests.rs`. Open: bitboards,
    Zobrist, size assertion, players' skills and stats (`MatchStatic`), inducements, prayers,
    pass state, target selection.
  - **F3.8 (partly)**: every decision of a lineman game converts; a change of each of 14 kinds
    in the oracle shows in the diff.
  - **F1.1 (partly)**: `fast-bench` (`ffb-fast-bridge/src/bin/fast_bench.rs`) through the
    seam, `[profile.fast]`, one core, lineman v lineman, random agent, seeds 1–20: 114.9 ms
    engine time per game, 121.7 µs per decision, 944 decisions per game. Measured while four
    inventory agents were running; to be repeated on a quiet machine before §2.1 is changed.
  - **Existing crates touched** (each in its own commit, no existing line changed):
    `ffb-engine/src/game_engine.rs` + one `pub mod` line; `ffb-parity/src/harness_api.rs` + one
    `pub mod` line in `lib.rs` (the binary does not declare it). The bridge links the
    `ffb-parity` library for team construction; `tests/bridge_source_checks.rs` holds it to
    `harness_api`. Reported to the user as a looser reading of ground rule 2.
  - Next: F6.1 (frames, sequence tables, driver loop) from `generators.md`, then the runner
    with drop-out and re-entry (F5.1, F5.3), then the spike steps.
- 2026-12-23 (evening) — All fourteen F2 tables committed. **Design decisions for F6.1**
  (they revise §5.2 and §5.3; the reasons are in `ffb-fast/src/stack.rs`):
  - **Flat stack first.** The fast step stack is the engine's stack in small form: one 16-byte
    `Entry` per step (id, label, flags, six payload words), a sequence pushed whole, the
    engine's goto, cleanup, insert and publish walk kept as they are. Frames and typed contexts
    (§5.2, §5.3) become a tuning step under F15, taken when the differential runner covers the
    steps. Reason: publish/consume order is the largest semantic risk (§5.3), `params.md` shows
    `EndTurn` / `EndPlayerAction` published by about 40 steps across sequences, and the cost the
    flat form keeps (a table copy per push, a short walk per publish) is small beside what it
    removes (boxed steps, strings, hash maps, the driver's environment reads per step).
    Deepest stack at a decision in two lineman games: 45 entries; cap 192.
  - **Revision.** The fast engine implements the newest `ServerRevision` (all 111 switches on),
    which is what `new_full_pregame` gives the oracle games of the harness (F2.14).
  - **Step payload from the engine.** `DriverGameState::step_stack_json` (new accessor, own
    commit) gives each engine step's fields; a ported step kind reads its payload from them at
    entry, and the same conversion is the comparison at every decision. An unported kind on the
    stack carries no payload and makes the fast engine drop out when it is reached.
  - **Parameters.** `ParamKey` (165, generated from `StepParameter`) with a small value; list
    values (`MoveStack`, `BlockTargets`) go to side buffers in the state. For unported kinds the
    publish walk uses the consumer column of `params.md`.
  - **Drop-out and re-entry (F5.3).** The oracle always plays the whole game. The fast engine
    enters at a decision by conversion, plays natively while every step it reaches is ported,
    drops out otherwise, and re-enters at a later decision. No fast → engine conversion is
    needed before F17.
  - Done so far of F6.1: `stack.rs` (unit-tested), `stack_convert.rs` (the fast entries print
    `step_stack_digest` at every decision of two lineman games). Open: the driver loop, the
    outcome type with pushes and publishes in the engine's order, sequence tables, the first
    steps.
  - Later the same evening: `machine.rs` (the driver loop, 19 unit tests on a toy rule set),
    `rules.rs` (the BB2025 rule set for the machine; ported so far: `GotoLabel`), `census.rs` +
    `fast-bench --census`. **Census, 10 lineman games, random agent** (porting order):
    165,064 step runs for 9,360 decisions (17.6 steps per decision). Waiting steps:
    InitSelecting 5,695 (ActivatePlayer 2,996, Move 2,699), InitMoving 2,640, Setup 470,
    BlockRoll 204, SelectBlitzTarget 66, Followup 65, Pushback 65, MoveDodge 38, Apothecary 26,
    the rest under 25 each. Most-run kinds: Apothecary 8.8 %, CatchScatterThrowIn 8.0 %,
    SteadyFooting 7.3 %, GotoLabel 5.0 %, HandleDropPlayerContext, PlaceBall,
    ResetFumblerooskie, GoForIt, EndMoving, InitMoving; 37 kinds make 95 % of the runs, almost
    all of them the select, move and end-player-action sequences with their activation block.
    So the spike order is: the Select sequence, the Move sequence, EndPlayerAction, then
    EndTurn, then Block.
  - Next: bridge payload loaders per ported kind and the runner (enter at a decision, play
    natively, drop out at an unported kind, ledger), then `InitSelecting`
    (`bb2025/shared/step_init_selecting.rs`, 3,820 lines) and the activation block.
  - Runner done (`ffb-fast-bridge/src/runner.rs`): one lineman game goes through with no
    difference and every decision accounted for; nothing is native yet because no waiting step
    kind is ported.
  - **What the first native decision needs** (read from `step_init_selecting.rs`; the plain
    MOVE declaration, `ActivatePlayer { Move }`, which parks): (a) the action type with the
    `PlayerActionChoice` splits (`split_shot_to_nothing`, `split_incorporeal`, `split_fired`);
    (b) `TurnActionLimitService::allows`; (c) `util_server_steps::change_player_action` →
    `change_acting_player` (retire the old acting player, granted-skill cleanup, strength with
    modifiers, standing up, MOVING base, the Squig Rage undeclared-action rule), which needs
    player stats and skills in `MatchStatic` (F3.2, not written yet); (d)
    `UtilServerPlayerMove::update_move_squares` and `ServerUtilBlock::update_dice_decorations`
    (both stored state in the engine: move squares are read by `StepInitMoving`; decide which
    of the two the fast state stores and which it derives); (e) `check_for_staller` →
    `find_pick_up_partners`, `StallingExtension::is_considered_stalling` (a route search);
    (f) `apply_moving_activation_updates`. A step arm that is not ported yet needs a
    `Flow::Unported` so the step can drop out after looking at the command. Order: F3.2
    `MatchStatic`, then (c), (d), (f), (b), (e), then the `Move` arm and `execute_step`.
  - Branch pushed as `origin/fast-core` on the user's word (2026-12-23). Done after that:
    F3.2 player data in the position (`PlayerData`: stats with modifiers, skills, used skills,
    temporary properties; `props.rs` generated by `fast-bench --gen-props` from the engine's
    own `properties_for` / `usage_type_for`, checked pair by pair); (c) `acting.rs`
    `change_acting_player`, equal to the engine's on every player at sampled decisions of
    lineman and skilled games; `moves.rs` movement queries, equal to `UtilPlayer` on over
    50,000 comparisons. Paths that report themselves unported: Squig Rage retire while standing
    up, removal of the Wisdom enhancement.
  - **Move squares are stored state** (decided from `update_move_squares`): the engine computes
    them at one moment and `StepInitMoving` reads them later, so the fast state stores them
    (up to 24 squares with the minimum dodge and rush roll each) and the conversion compares
    them. They need the dodge modifiers (`dodge_modifier_selection_service.rs`
    `minimum_roll_dodge_preview`, bb2025 `DodgeModifierFactory`, skill dodge modifiers,
    eligible diving tacklers) and the rush modifiers (`GoForItModifierFactory`, moles under the
    pitch, weather). Next: those two modifier sets with differential tests, then
    `update_move_squares`, then `change_player_action`, `apply_moving_activation_updates`,
    `TurnActionLimitService::allows`, `check_for_staller`, and the first arm of
    `InitSelecting`.
  - **First native decisions (2026-12-23, late).** `init_selecting.rs`: the plain MOVE
    declaration of `StepInitSelecting` runs in the fast core (`limits.rs`, `acting.rs`,
    `select.rs`, `moves.rs` with stored move squares). Runner over 6 games (lineman, skaven v
    dwarf, ogre v wood elf; seeds 5, 6): 5,330 decisions, 1,420 answered natively and equal
    at the next decision (26.6 %), 0 differences. `Flow::Unported` lets a ported step drop
    out on a path it does not hold. Out reasons, largest first: the action kind (the path /
    deselect answered at the parked step), `InitMoving`, `Setup`, `BlockRoll`.
    Not entered (conversion refuses): a target selection (blitz), bomb pass state.
    Unported inside ported code: jump and pass-block move squares, the stalling route search
    (every unmarked ball carrier), a Squig Rage carrier, pick-up partners.
    **Next:** the `Action::Move` arm of `InitSelecting` with `execute_step`; it publishes
    MOVE_STACK, a path, so the context needs one shared path buffer (refuse entry when two
    stack steps hold different paths); then `EndSelecting` and the Move sequence
    (`InitMoving` is the largest out reason after the action kind).
  - **Whole moves native (2026-12-24).** 45 step kinds wired in `steps/mod.rs` (one module
    each under `steps/`, contract and porting rules in its top comment; brief for a group of
    steps in `docs/fast/STEP_PORT_BRIEF.md`): the Select tail, the activation rolls, the Move
    sequence, falls and the loose ball (idle paths), end of player action, end of turn.
    Generators in `seqs.rs` (Select, Move, EndPlayerAction, EndTurn; Inducement in
    `steps/init_inducement.rs`), built with `seq.rs`. Bridge: table-driven stack loader over
    `steps::def` (`Field` with `written` phase bits and `plus_one`), stack read as the newest
    server revision. Payload rule learned the hard way: a fresh all-zero entry must equal the
    engine step's default. 376 unit tests in `ffb-fast`. Runner over the same 6 games: 5,330
    decisions, **3,995 native (75.0 %), 0 differences.** Out reasons, largest first: `Setup`
    277, `EndFeeding` 208, `InitInducement` 131 (needs two per-team inducement bits),
    `BlockRoll` 130, action kind 129, a target selection 115.
    **Open inside ported steps** (each returns `Flow::Unported` at its branch): every failed
    roll that needs an injury or a re-roll offer, the pick-up roll except Secure the Ball
    (needs base agility in `PlayerData`), the Blood Lust roll (needs skill values), blitz
    moves (`TurnData.blitzing_player_id`), target selection state, jump, the stalling route
    search. `InitFeeding.endPlayerAction` is not in the engine's stack JSON, so a stack with
    a waiting InitFeeding is not entered. Helpers duplicated across step files
    (`check_touchdown`, `skill_roll_successful`, `no_re_roll_offer`, `check_negatraits`, the
    inducement generator) are to be merged into shared modules.
    **Next:** the `EndFeeding` and `InitInducement` outs, base agility for the pick-up, then
    the Block sequence (F6.5 / F6.6), then F6.7 measure and the F6.8 gate.
  - **Block, blitz, falls, setup; F6.7 measured (2026-12-24).** 67 step kinds wired, 511
    unit tests. Added since the entry above: inducement bits per team and base agility;
    the Block sequence (`seqs::block`, block roll, die choice, push, follow-up, end of
    block); the blitz (target selection state and blitzing player in `Position`,
    `SelectBlitzTarget`, blitz move and block); falls (`injury.rs`: armour and injury rolls
    to prone / stunned / KO, drop contexts packed into parameter words, block knock-downs);
    `Setup` with its legality check. Runner over the same 6 games: 5,330 decisions,
    **5,000 native (93.8 %), 0 differences.** Out reasons, largest first: `EndTurn` 32 (end
    of half), the apothecary prompt 23, `MoveDodge` 23 + 20 (re-roll offers),
    `InitThrowTeamMate` 18, throw-team-mate and foul declarations with a target 16 + 10,
    `BoneHead` 15 + 14 (re-roll), `DropFallingPlayers` 12, `DwarfenWisdom` 12, `Kickoff` 12,
    `Mvp` 12.
    **F6.7** (`fast-bench --speed`, `speed.rs`; `--profile fast`, one thread, random agent,
    both engines in one executable; 20 lineman games, 18,304 native decisions timed):
    engine 68.7 µs per decision (mean of two engine-only passes), fast core 1.49 µs net of
    the state copy, 1.93 µs with it: **46× net, 36× with the copy**; skaven v dwarf and
    ogre v wood elf (2 games each) 48× / 37×. Two runs agree within 2 %. By kind: the move
    command (54 % of engine time) 39× net; deselect 56×; move declaration 63×; blitz
    declaration and target above 100×; setup confirm 17×. Caveats: the fast side builds no
    reports, events, prompt or legal-action list (§12.1 prices the list at 100-500 ns: with
    500 ns the ratio is about 35× net, 28× with the copy); the fast run is repeated on a hot
    cache, the engine runs once; only natively completed decisions are timed and the
    unported branches are the heavier ones; the state is 14 KB per fork (`Position` 11 KB,
    machine 3.2 KB) against the 3-4 KB §12.1 assumes; nothing is tuned yet (F15).
    **F6.8 is the user's decision.** Covered by unit tests only (not reached in the 6
    games): a failed rush or dodge with no re-roll possible, several blitz waits, Claws,
    a KO without an apothecary.
  - **Near-complete games; speed re-measured; tuning plan (2026-12-23 evening).** About 115
    step kinds, 704 unit tests. Added since the entry above: re-roll offers (`reroll.rs`),
    kick-off and drive / half end (`steps/kickoff.rs`), casualties and the apothecary,
    throw team-mate to its end, foul, start and end of game (`steps/end_game.rs`), pass and
    hand-over (`steps/pass_steps.rs`, `passing.rs`), the stalling route search
    (`select.rs`), skill-use prompts (`act::USE_SKILL`). Three comparison tests, all 0
    differences: standard six games 5,301 / 5,330 native (99.5 %); the same with
    apothecaries used 5,464 / 5,522; a wide set of ten further matchups 9,170 / 9,371
    (97.9 %), which found one fast-core bug (block roll did not clear the cheering-fans
    assist). **F6.8: passed, decided by the developer** (the user: technical gates are the
    developer's; both parity and speed must be perfect before §F is done).
    **Speed** (same 20 lineman games, 18,803 decisions timed, 99.6 % native): engine
    60.9 µs, fast 1,547 ns apply + 344 ns copy: 39× net, 32× with copy. A random-agent Move
    is one square and costs 3.3 µs: about 39 steps, 92 entries built, about 284 `set_param`
    and 113 `init_param` calls, 3 `update_move_squares`; roughly 60 % is parameter delivery.
    **Tuning plan, in order** (read-only analysis, savings are estimates):
    (1) a static key-interest mask per step kind so a publish calls `set_param` only where
    the key is taken (Move −0.9 µs); (2) prebuilt sequences, patched and pushed straight to
    the stack (Move −0.65 µs); (3) hoist tackle zones / rush data out of the per-square
    loop in `update_move_squares` and drop the dead first call on a moving activation;
    (4) fork cost: static per-match player table (players are 9,216 of 11,064 bytes, only
    `used` is written), live-prefix stack copy, `Path` out of `Action` (target about 4 KB,
    copy about 90 ns); (5) machine loop: run entries in place, no-op fast path;
    (6) tackle-zone bitboards and a bit-parallel stalling search; (7) bit sets for
    moving / blocked marks; (8) skipping provably inert steps (needs a proof per step);
    (9) frames with typed contexts (changes the stack at a decision: comparison on a
    canonical form). (1)-(7) leave dice, position and stack at every decision identical.
    Projected after (1)-(5): mean apply about 700 ns. Counters behind a feature (steps,
    deliveries, entries, move-square updates per command) are to validate the counts.
    **Parity debts to close:** three masked payload words in `compare`; entry refusals;
    `Entry::phase` bits not compared; accepted re-rolls and several kick-off events covered
    by unit tests only; game result and statistics not held.
  - **To report to the user** (ground rule 1, suspected engine items, not verified by a run):
    `nondeterminism.md` lists 23 hash-order sites that may reach dice or prompts, among them
    `skill_behaviour/registry.rs:67` (equal-priority hooks run in hash order),
    `step_pick_me_up.rs:103`, the Swoop target list, `inducement_set.rs` first-with-usage.
- **2026-12-24: the 13,612-game matrix; tuning passes one to four; F6.8 decided.**
  - **F6.8 gate:** decided by the developer (the user's rule of 12-23: technical gates are
    the developer's call; the requirement is "as fast as possible"). Passed; 30x is a floor.
  - **Matrix** (`fast-bench --diff --matchups D:/ffb_fast/runs/matchups/full.txt --agent both`,
    41 rosters, random and heuristic agents, 13,612 games, 10,310,090 decisions). First run:
    2,525 games with a difference. Causes: (a) a fast-core bug: the engine shares one injury
    result between all steps holding it, the fast Apothecary did not (fixed: fast-only key
    `InjuryResultShared`); (b) a loader bug in the bridge (steady-footing context names).
    After the fixes: differences=0. Native share by commit: 97.73 % -> 98.56 % (raised
    players enter: the slot map is refreshed; pass and hand-over thrown from a move;
    EndMoving holds any start square) -> 98.83 % (Pass dialogs and skill re-rolls, Intercept
    question and failed roll, arm-bar dodge fall, used Diving Tackle, Dauntless, rooted /
    chomped pushback, one-player chain). 120,183 decisions handed back; largest:
    BuyInducements 19,616 (needs Prayers first), Apothecary 7,216, bombs about 12,000,
    Pushback 5,598 (crowd push), EndTurn 3,638 + newHalf 2,757, Shadowing, StandUp,
    FoulAppearance.
  - **Merging tuning and porting:** the interest table must list every key a `set_param`
    handles; its three tests caught `InjuryResultShared` missing after the merge.
  - **Speed** (lineman v lineman, seeds 1-20, reps 300, ns per decision, fork + apply;
    engine 59-65 us): pass one 855 (apply 815, fork 40); pass two 761; pass three 637
    (block-copy template push, bitmask reset of moving / blocked marks; rdtsc counters and
    micro loops showed no single hot spot left in the machine); pass four 290 = 223x
    (whole-command fast paths in `fastpath.rs` for a plain one-square Move, 226 ns, and a
    plain EndPlayerAction, 153 ns; the machine is fallback and reference; hit rate 95 % /
    89 % / 72 % of moves on lineman / skaven v dwarf / ogre v wood elf). Skaven v dwarf
    296 (222x), ogre v wood elf 405 (167x). Passes three and four are on branch
    `fast-core-runs` until merged; the full matrix on the fast-path build is owed.
  - **Equality of the fast paths:** debug builds run the machine on a copy at every
    application and assert identical position, dice, stack; a randomized test (60,000
    positions); release `--verify-fastpath` (22,375 decisions, 0 mismatches).
  - **Engine observations to report** (engine not edited): `RandomAgent` answers the
    Juggernaut and Safe Pass skill prompts with a placeholder skill, so 123 of 6,806 random
    games never finish (the runner stops them after 1,000 identical decisions); step JSON
    writes the dodge-fall injury type as `InjuryTypeDropDodge#noArmBar`.
  - **Parity debts added:** EndMoving `move_start` has no JSON key and no entry refusal;
    interception modifiers checked by diff runs only; successful interception, crowd push,
    raising a player natively are Unported.
- **2026-12-24 (later): tuning passes five to nine, porting to 99.62 %, block classes, test
  ledger.** Every merge of the tuning and porting lines got both crates' tests and a full
  matrix on the combined tree before `fast-core` moved; differences=0 at every push.
  - **Native share** (full matrix, 13,612 games): 98.94 -> 99.19 -> 99.29 -> 99.38 (overlay of
    per-position player changes: hatred, snacks; MA/AV read through `pos.ma` / `pos.av`)
    -> 99.42 (16-bit stored player states `PState::to_word`; Hit and Run declined, pinned
    follow-up, Claws with Mighty Blow, chainsaw armour, FallDown square (0,0)) -> 99.62
    (inducement window with no purchase, successful interception, bribes used in a bridge
    test, moveStart (0,0) in GoForIt and Jump). Hand-backs 120,183 -> 39,341.
  - **Speed** (lineman, seeds 1-20, fork + apply, ns per decision): pass five 238, six 202,
    seven 179, eight 162, nine about 157 quiet (tails: the rest of a run answered by a fast
    path at the turn end and action end; a blitzer's end of action as one command). On the
    merged tree, busy machine: 190 ns, 374x the engine; release `--verify-fastpath`
    0 mismatches on 18,885 decisions; blitz Block fast path 75.4 %.
  - **Merge lessons:** changed payload encodings (`sq_word` squares, compact state words) broke
    fast-path and block-class code that wrote or read the words directly; a textually clean
    merge is not a semantic one, so the combined tree is always tested and matrix-run.
  - **Withdrawn idea:** incremental reachable squares (the list is anchored on the mover's
    square; nearly everything changes per step). Lazy reachable squares stays the only large
    lever on that cost.
  - **F16 block outcome classes** (`block_class.rs`, branch `fast-core-search`; user decision
    12-24, also in `ALPHA_BACKLOG.md`): faces merged only where provably one game for this
    attacker, defender, position and stack. 13.16 M comparisons equal; 4.1 / 10.5 / 16.8
    outcomes on average for 1 / 2 / 3 dice.
  - **F14.3 unit-test ledger** (`docs/fast/UNIT_TEST_LEDGER.md`): of the 2,270 engine tests in
    the BB2025 steps, generators and skill behaviours, 1,828 apply to the fast design;
    1,022 ported, 806 wait for their step, 0 known gaps. The workspace's 17,660 tests:
    9,007 in scope for the BB2025 rules, 8,653 out of scope (other editions, client, server,
    harness).
  - **User rules of the day:** parity runs cache the slow engine's side so later runs execute
    only the fast engine (being built); subagents run on Opus.
  - **Robustness item:** `setup::execute` loops forever on a team with no players (only in
    artificial positions); the machine has no step bound.
- **2026-12-24 (evening): the differential cache in `fast-core`; porting to 99.95 %.**
  - **Cache** (`ffb-fast-bridge` `cache.rs`, `codec.rs`, `view.rs`): the slow engine's side of
    every game is recorded once per key (source hashes of the engine, the data, the bridge's
    conversion and the fast state modules) and replayed; a full matrix takes 36-50 s instead
    of 13-20 min, verdicts identical (proved live vs cached on every re-record). Positions are
    written field by field (no raw memory, no padding reads); every recording is decoded and
    compared at record time. About 460 MB per key on D:.
  - **Native share** (full matrix, 13,612 games, differences=0 at every push): 99.68 -> 99.81
    (bombs complete) -> 99.85 (Hypnotic Gaze, Breathe Fire, Hit and Run) -> 99.89 (Trickster,
    Pass Block with `Position::pass_block`, Ball and Chain) -> 99.91 (Brawler / Pro block
    re-rolls, Catch re-roll, Pitch Invasion, Followup) -> 99.92 (Jump / Leap) -> 99.93 (Kick
    Team-Mate, Eat Team-Mate, Swoop question) -> 99.94 (Swoop flight, Ballista offer, thrown
    player into the crowd) -> 99.95 (Diving Catch, PickUp, Foul with chainsaw holders and Iron
    Hard Skin, Bribes waiting state derived on entry). Hand-backs 32,896 -> 4,989.
  - **Speed** (lineman, seeds 1-20, fork + apply, ns per decision, release `--verify-fastpath`
    0 mismatches every round): 173-217 depending on machine load, 369-418x the engine; quiet
    readings 173-181. No regression from the ports on the common path.
  - **Differences found and fixed in the rounds:** a waiting Jump held the team re-roll source
    before the answer (72 decisions); a thrown player pushed into the crowd packed as a landing
    (4 decisions; the apothecary result differs).
  - **Entry refusals added** (comparison only, not fast-alone play): five bomb options off
    default, `allowBrawlerOnBothBlocks`, `swoopDistance`; a PassBlock window running at entry
    (932 OUTs; the thrower's old state has no JSON key); an EndBomb with no ResolveBomb above.
    Hidden-field exclusions: EndBomb exploded, the PassBlock acting/defender/target saves
    (compared once restored). Each is on the F14 list.
  - **Unit tests:** 989 in `ffb-fast`, 61 + 51 in the bridge; ledger 1,142 of 1,828 applicable
    engine tests ported.
- **2026-12-25: the full matrix at 0 hand-backs; coverage sets beyond it.**
  - **Native share** (full matrix, differences=0 at every push): 99.95 -> 99.97 (End Moving)
    -> 99.98 (Raise Dead, Block sequence) -> 99.99 (one named re-roll mechanism; negative
    traits) -> Ball and Chain prone, throw-in, dump-off, Pro-only offer -> Punt -> Hit and
    Run list, regeneration re-roll, Safe Pair of Hands -> stalling and the rock, BlockProne
    -> Hail Mary, interception rescue -> the pushback chain held in the fast core, defender
    injury properties -> **0 hand-backs** (13,612 games, 10,310,090 decisions; run
    `od12_final`, cache key 800d42a81cab7c7e). Hand-backs 4,989 -> 1,300 -> 805 -> 459 ->
    213 -> 140 -> 77 -> 9 -> 0.
  - **Speed** (lineman, fork + apply, `--verify-fastpath` 0 mismatches every round): 168-253
    ns per decision, 340-401x; readings above ~210 ns were taken with a second agent loading
    the machine (the engine slowed by the same share).
  - **Coverage (F5.7):** `docs/fast/COVERAGE_PLAN.md` (road to 100 % of BB2025) and the
    harness merged from `fast-core-runs`: matchup specs with skill squads, stars and options,
    `--coverage-bias`, `--inducement-cash`, `--hire-same-star`, `--ledger`. First runs in
    `docs/fast/COVERAGE_STATUS.md`. The inducement set found one real difference (the mascot
    re-roll not refreshed at half time, 78 games), now fixed; the bomb options,
    `allowBrawlerOnBothBlocks` and `swoopDistance` are held (options set 85.56 -> 98.88 %).
  - **Unit tests:** 1,072 in `ffb-fast`, 67 in the bridge; ledger 1,247 of 1,825 applicable.
- **2026-12-25 (later) to 2026-12-26: coverage beyond the matrix, four lanes, m25-m28.**
  Details per round in `docs/fast/COVERAGE_STATUS.md`.
  - Eleven coverage sets besides the matrix (`full`, `options`, `skill_dir`, `star`, `bias`,
    `forced`, `inducement`, `forced2`, `options2`, `forced3`, `inducement_same`; files in
    `D:/ffb_fast/runs/matchups/`), all at 0 differences after every merge. Ported on the way:
    the star players' special rules and skills (all 63 stars native), the inducement window
    and the purchases, the prayers, Wizard, Weather Mage, Biased Referee, Throw a Rock,
    Multiple Block, the foul's injury modification, the options cluster (overtime, penalty
    shoot-out, Dedicated Fans), Look Into My Eyes, Quick Bite, Catch of the Day, Star of the
    Show, Blast It.
  - **Stand-alone start (F12.27, closed):** `ffb_fast_start::start` plays the whole matrix
    from two team specifications with no existing-engine object, 13,612 games, 0 differences.
  - **Cache v2** (`cache.rs`, `codec.rs`): the slow engine's side recorded once per slow key;
    the conversion key covers the fast state modules the conversion reads.
  - **m27** (the legal, start and inducement lanes merged): one difference found and fixed
    (an engine StepEndSelecting holding `blockDefenderId`). **m28**: player-table grants on
    any table through one content-interning store; the parked thrower's CLIENT_PASS.
- **2026-12-27: certification re-records m29-m34; F15 round 5 (m35).**
  - **m29-m31**: the reach, star and legal lanes merged three times; the dialog rule for the
    lists (a list holds what the Java client can send at the open dialog); the engine
    self-play check (`--legal-engine-selfplay`: every listed code put to the existing engine).
  - **m32**: the recording keeps the engine's open dialog (`FFBDIFF3`; `view.rs` changed, so
    every set was re-recorded once).
  - **m33**: the recording keeps the engine's prompt (`FFBDIFF4`); the BlockRoll, Weather Mage,
    Apothecary and AllYouCanEat masks of `compare_view` removed.
  - **m34** (the granted exception, `ffe455631`, behaviour-neutral): seven engine steps write
    the fields they kept only in struct fields into `unsaved_json`; the bridge records and
    loads them. Nothing is skipped or inferred in `compare_view` any more; one entry refusal
    is kept (BuyInducements with an inducement in a team's set, reached by no set). All
    eleven sets re-recorded: 0 differences, 0 OUTs, 0 panics; ledger steps 168 / 178,
    skills 167 / 176, prompts never native 0 / 88.
  - **m35** (F15 round 5, `a70d589dd`): activation masks in `legal()`, batched copy timing,
    the PGO build script (`docs/fast/tools/pgo_build.py`), the scaling analysis
    (`docs/fast/SPEED.md` "Round 5"). `legal()` targets of 3 / 5 µs not met (4.47 / 7.48 µs).
  - **m36** (this session): the move part of other actions in the fast path, the team-mate
    throw's open squares in `legal()`; the frozen build `D:/ffb_fast/m36.exe` verified on every
    set (`docs/fast/COVERAGE_STATUS.md` "m36") and certified for sign-off in
    `docs/fast/CERTIFICATION.md` and `docs/fast_cert_manifest.json`.
- **2026-12-29: m37 certified (two lanes, S and T; awaiting the user's sign-off).**
  - Source `886f5ca35`; frozen `D:/ffb_fast/m37.exe` (sha256 `35bc07a6…1aab0`) and
    `D:/ffb_fast/m37_debug.exe` (`36de8317…375e1`, debug asserts on). Report:
    `docs/fast/CERTIFICATION.md`; record: `docs/fast_cert_manifest.json`.
  - Every unported / refusal site classified (982 → 748: a 403, b 1, c 96, d 248), 0 blocking
    post-die sites, so `legal()` stops each trial at its first die by default and stays exact.
  - Lane S: the eleven sets with the skill echo (24,966 games, 18,647,961 decisions) plus scenes
    and forced sets; lane T: twelve forced sets, its scenes, the oracle, legal, dialog,
    engine self-play and debug runs. All: 0 differences, 0 panics, 0 OUTs, oracle missing =
    extra = 0, early stop 0 wrong verdicts; STOPs only in lane T's random-agent games (known
    skill loops, fo's no-prompt ends) and JD-002.
  - Speed: `legal()` lineman 2.86 µs on a quiet machine (target 3 µs met), 3.8-4.2 µs shared;
    k1_scope 5.4-5.6 µs shared (target 5 µs: not measured quiet). SPEED.md "State at m37".
  - F14: F14.1 ticked (no reachable hand-back). Left: F14.2 (the stated two-run byte check was
    not run as such), F14.3 (the unit-test ledger dates from 12-24 and still counts 394 "a"
    rows; it needs a recount against m37), F14.4 (the user's word), F14.5 (the never-native
    rows are listed in CERTIFICATION.md §4; to copy here once F14.4 is given).
  - Next: F15 tuning on the certified base (the select lister, InitThrowTeamMate's and
    InitBlocking's trials, BlockRoll), F16, F17; the user's decisions in CERTIFICATION.md §9.
