# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What This Project Is

FFB-Rust is a **1:1 Java-to-Rust translation** of a Fantasy Football (Blood Bowl) game engine. The goal is a complete, file-for-file, method-for-method translation of the Java source into idiomatic Rust — every Java class becomes one Rust file, every Java method becomes one Rust function (same name in snake_case), every Java field becomes one Rust struct field.

The project supports three rule editions (BB2016, BB2020, BB2025).

## Translation Ground Rules

- **Before writing any Rust code:** open the corresponding Java source file at `ffb-java/ffb/<module>/src/main/java/com/fumbbl/ffb/<path>.java`
- Translate every field (drop `f` prefix, camelCase → snake_case)
- Translate every method in order (same name in snake_case, same internal logic)
- Do not add any logic that cannot be traced back to a line in the Java source
- Java enum variants use SCREAMING_SNAKE_CASE with `#[allow(non_camel_case_types)]`
- Java `getId()` → `get_id()`, `getName()` → `get_name()`, `forName()` → `for_name()`

See `TRANSLATION_TRACKER.md` for per-file status (`○` no Rust file, `~` file exists, `✓` marked done by hand, `—` not translated by design). It is generated: `python -I scripts/gen_translation_tracker.py`.

## Common Commands

```bash
cargo build                                        # Build all crates
cargo build --release                              # Optimized build
cargo test --workspace                             # Run all unit tests
cargo test -p ffb-engine                           # Test a single crate
cargo test -p ffb-engine -- block                  # Run tests matching "block"
cargo clippy                                       # Lint
cargo fmt --check                                  # Check formatting
```

## Crate Architecture

The workspace has seven crates with a strict dependency order:

```
ffb-model → ffb-mechanics → ffb-engine → ffb-client
                                       → ffb-parity
                                       → ffb-server
ffb-model → ffb-protocol → ffb-client
                         → ffb-server
```

| Crate | Purpose | Java Source |
|-------|---------|------------|
| **ffb-model** | Data types: enums, domain structs (Game, Team, Player, FieldModel), RNG, events, agent prompts | `ffb-common` |
| **ffb-mechanics** | Pure rule calculations — block dice, pass, injury, scatter, modifiers. No game state mutation. | `ffb-server/mechanic/` |
| **ffb-engine** | Step-based game state machine. Each Java step class → one Rust file. | `ffb-server/step/` |
| **ffb-protocol** | Serializable client/server command structs for WebSocket communication | `ffb-common/net/` |
| **ffb-client** | Client-side state machine and WebSocket handling | `ffb-client-logic` |
| **ffb-parity** | Parity test harness: runs both Java and Rust headless, diffs JSONL logs | (Rust-only harness) |
| **ffb-server** | WebSocket server the unmodified Java GUI client plays on (BACKLOG §P) | `ffb-server/net/`, `GameState` |

## Engine Architecture

**`engine.rs` has been deleted (Phase ZR).** `driver.rs` is the live code path — `Box<dyn Step>` dispatch via `make_step()`, `DriverGameState` game loop, `GameState` type alias for backward compat. All 2,521 step/generator files are translated (100%), but not all are live: about 110 bb2020 / bb2016 edition step files are never dispatched, because `make_step_for` serves those editions from the bb2025 step behind edition gates. The 2026-12-02 decision is to dispatch each edition as Java does (`docs/FINISH_BACKLOG.md` §R4). Before reasoning about a step, grep `driver.rs` for the arm that builds it.

**Live work queue:** `docs/UPSTREAM_BACKLOG.md` §U9 (last gaps, cert41, clean-up, the first soak run). Next there: cert42, the full re-run owed for the two soak fixes of 2026-12-23 (U9.10), then the soak again. `docs/FINISH_BACKLOG.md` (§R) is closed but for R8.1, the user's human two-window game. `docs/README.md` is the index of the docs; closed backlogs and old status files are in `docs/archive/`.

**Java step class → Rust:** `StepBlockRoll.java` → `step/bb2025/step_block_roll.rs` → `struct StepBlockRoll`

**Generator classes → Rust:** Each `XxxSequence.java` or `XxxGenerator.java` → `step/generator/bb2025/xxx.rs`. Generators push ordered step sequences onto the stack.

### Engine output channels

The Rust engine uses two output channels instead of Java's direct networking calls:

| Java pattern | Rust equivalent |
|---|---|
| `server.sendXxx(...)` | Emit `GameEvent::Xxx` via `StepOutcome::with_event()` |
| `UtilServerDialog.showDialog(dialog)` | Return `StepOutcome::cont().with_prompt(AgentPrompt::Xxx)` |

`GameEvent` variants are defined in `ffb-model/src/events/game_event.rs`.  
`AgentPrompt` variants are defined in `ffb-model/src/prompts/agent_prompt.rs`.

The `ffb-server` crate turns these into Java protocol commands (dialogs and model changes) for the Java GUI client over WebSocket.

**Loop pattern:** Java `pushCurrentStepOnStack() + setNextAction(NEXT_STEP)` → Rust `StepAction::Repeat`. The driver re-calls `start()` on the same step instance (same struct, same mutable fields). `StepAction::Continue` = waiting for user dialog.

## BB2025 Ruleset Reference

`rules/` contains the full Blood Bowl 2025 ruleset as local markdown files.

- `rules/core_rules/` — 11 files: game essentials, rules & regulations, etc.
- `rules/star_players/` — 63 individual files, one per star player

To refresh: `python scripts/download_rules.py`

## Data

`data/` contains JSON configs loaded at runtime by `ffb-model/src/data/loader.rs`:
- `rosters/` — Team definitions per edition (positions, stats, starting skills).
  **bb2025 is audited against the official team pages** (`rules/teams/*.md`, fetched by
  `scripts/download_rules.py`; reconcile with `scripts/audit_rosters.py`); **bb2016 is
  cleaned FUMBBL LRB6/CRP data** (`docs/BB2016_DRAFTING_AND_ROSTERS.md`). Every roster
  skill name must resolve in BOTH engines (`scripts/check_skill_names.py` + the
  `all_roster_starting_skills_resolve` test).
- `teams/` — Hand-drafted, rule-legal parity teams per edition (one spec per race;
  drafted ONCE 2026-08-08, spend breakdowns in `docs/TEAM_DRAFTS_BB2025.md`/`_BB2016.md`).
  `scripts/gen_java_parity_data.py` converts them (plus the rosters) into the Java-side
  `roster_<race>_<edition>.xml` / `team_<race>_parity{25,16}_*.xml` files — rerun it after
  ANY roster or team data change, or the engines will disagree.
- `skills/`, `inducements/`, `injuries/`, `prayers/`, `cards/`, `star_players/`

## Testing

**Read `docs/TEST_STRATEGY.md` before writing or running any test. It is binding** (user,
2026-12-04). In short:

- **Unit tests in Rust** prove a change; each is derived from the Java class it ports (cite the
  Java file and line). Java-side tests are optional. Do not propose another test approach.
- **Parity match suites** compare behaviour across teams, at **fixed sizes**: mirror 2 seeds per
  cell, cross 1, star 2, skill squads 10. Do not raise them.
- **A fixed seed set (user, 2026-12-21: "a stable test set to see that we are progressing";
  "all the thousand matches across all parity suites all use a unique seed"; "when we run all the
  tests again, each match use the same seed again").** Every game of every suite has its OWN
  seed from the seed map (`scripts/seed_map.py`: each suite a fixed block, cell i its own range),
  never shared with another game, and the same seed on every run; Java's side comes from the
  Java-output cache (`scripts/java_cache.py`), so a re-run after a Rust fix is Rust-only. Reds are fixed and
  re-checked on their own seeds; when the fixed set is all green the testing round is done
  (commit, push, plan the next phase with the user). No fresh-seed exploration runs.
  `docs/TEST_STRATEGY.md` "How a test iteration works".
- **The soak (user, 2026-12-22)** is the only place fresh seeds are played: `scripts/soak.py`
  plays new games for ever in the background (the suites' cells in turn, game n on seed
  1,000,000,001 + n at the head, Java through the cache; `D:/ffb_soak/<name>/`, stop with a `STOP`
  file). It is not part of any suite or certificate and gates nothing. A soak red is fixed with a
  Rust unit test from the Java class; its seed joins the fixed set only if no unit test can hold
  the bug. `docs/TEST_STRATEGY.md` "The soak".
- **Replay parity tests** (the 2,224 FUMBBL replays, `scripts/replay_parity_check.py`) are the
  third tool; they run at the same milestones.
- **Never** start a seed sweep, a full suite or a cert chain to look for work. The suites run
  at milestones; Claude decides when, using its judgement on what makes sense at the time
  (user, 2026-12-13). The machine is free 24/7, the whole of it (user, 2026-12-13).
- Progress is backlog items closed, not games played.

Unit tests are colocated with implementations (`#[cfg(test)]` modules). After translating each file, run:

```bash
cargo test --workspace
```

All tests must pass before marking a file `✓` in TRANSLATION_TRACKER.md. If tests fail, the translation is incorrect: fix the port, never the test.

## The Java engine: `ffb-java/` ONLY

**Never touch, build, or run anything in `../ffb/` (i.e. `C:\Users\Admin\niels\ffb`).**
It is a reference checkout of a non-touched Java engine and nothing more. Do not run Maven
there, do not treat it as the source of truth, and do not point any tool at its jar.

The Java engine and parity harness this project uses live **in this repo**, at `ffb-java/`:

```bash
# build the jar the harness runs (Maven lives at /c/Users/Admin/bin/maven/bin)
cd ffb-java/ffb && mvn -o -q -DskipTests package
# -> ffb-java/ffb/ffb-ai/target/ffb-ai-jar-with-dependencies.jar
```

`ffb-parity/src/runner.rs` resolves that jar and `ffb-java/ffb/ffb-server`, and nothing else.
It used to lead its search with an absolute path into `../ffb/`, so the harness ran a jar that
lived outside version control while `ffb-java/` silently went stale -- by 2026-09-16 the
in-repo copy was missing `ReportSink`, the `--reports` flag and `SetupPlacement` entirely, and
nobody noticed because the external path always won the search. Keep the search in-repo.

**What may be edited:** `ParityRunner.java` and the rest of `ffb-ai/` (the harness) are ours.
The Java **engine** (`ffb-server/`, `ffb-common/`) is the ORACLE that parity is measured
against -- change it only deliberately, never to make a test pass, and never in a way that
alters behaviour.

## Parity & coverage

`ffb-parity` runs both engines headless and diffs per-step state hashes (see `docs/PARITY_PROCESS.md` for the method and `docs/HISTORY.md` for the campaign timeline). To inspect which game mechanics a parity suite actually exercised — actions, dice rolls, injuries, kickoff events, the full `GameEvent` catalog — follow `docs/COVERAGE_REPORT.md` (aggregation commands + the reusable report template at `docs/coverage_report.html`).
