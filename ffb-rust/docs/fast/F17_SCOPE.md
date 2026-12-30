# F17 scope: what replacing the BB2025 engine still takes (12-30, lane T, read-only survey)

Made for an estimate to the user. Read from the tree of branch `fast-core-legal` at 7e0177c7e.
Nothing was built or run for this page. Sizes are working days for one lane at the m37 pace,
given as a low-high range. They include the item's own gate, but not the machine time of the
slow-engine runs that gate needs.

## What there is to build on

- `ffb-fast-bridge` converts one way only, the existing engine's `Game` and step stack into a
  fast `Position` and stack: `convert.rs` (3,078 lines) and `stack_convert.rs`, plus `runner::enter` / `enter_view`.
  - `runner::compare` compares the two engines on the canonical form.
  - `runner::action_of` maps an engine `Action` to a fast action. The other direction exists
    only by trial (`legal_bridge.rs`).
  - `legal_dialog.rs` reads the engine's prompt and dialog as fast action kinds.
  - `codec.rs` writes a `Position` and its player table as versioned bytes (used by the cache).
  - `search_api.rs` hands a fast `Game` to a search.
  - `ledger.rs` counts every prompt, report, step, skill and star a game handles natively.
    These counts are taken from the engine's side.
- `ffb-fast-start` starts a game from two team specs and options, with no engine object
  (F12.27, 13,612 matrix games with 0 differences).
- Each fast step module carries the engine's JSON field names (`steps::def` FIELDS). Today they
  are used to load the engine's step JSON. Written the other way, they would give the engine's
  own save format.
- Missing in the fast core itself:
  - There is no report or event output. The `Sink` of FAST_CORE_SPEC §5.7 was never built: steps
    are `start(ctx, e, fx)`, and F5.5 `RecordingSink` is open.
  - There is no dialog state.
  - There is no `AgentPrompt`. `legal/prompt.rs` has the fast `PromptKind`, and F13.1 (encoding
    and prompt round trip) is open.
- Nothing outside the bridge goes through the `GameEngine` trait. These hold the concrete engine
  `GameState` / `DriverGameState`:
  - the agents (`Agent::act(&GameState)`; they read `gs.game`, `pending_prompt`,
    `current_step_id`);
  - `ModelAgent` (`ffb-parity/src/model_agent.rs`);
  - `ffb-parity::runner::run_bench_game`;
  - the replay tools (`ffb-parity/src/replay/`, 21 files);
  - the server (`ffb-server/src/game_state.rs`: `driver: Option<DriverGameState>`, with
    persistence through `DriverGameState::to_json_value` / `from_json`).
- The sizes of what the outputs must equal:
  - 103 report kinds and 79 prompt kinds appear in the star set's ledger
    (`m37t_s8_end_star/ledger.tsv`);
  - 174 live bb2025 step kinds are wired (`UNPORTED_SITES.md`, "Live bb2025 step kinds").

## The table

| item | exists already | missing | files (main) | days |
|---|---|---|---|---|
| F17.1 `ffb-fast-host` + full recorder (reports and events equal, text included, mirror25) | Nothing in the fast core. The ledger counts report kinds from the engine side. The differential cache records engine views, but no reports. | A sink threaded through every step and mechanic that emits a report: about 180 step modules, injury, passing, reroll, kickoff. It must cost nothing in search builds (hot-path rules: generic `NoSink`, no allocation). Records mapped to the 103 report kinds and to the `GameEvent` kinds, every field. The cache must also record the engine's reports and events, so its key changes and mirror25 must be recorded again. A report comparison in `runner::compare`. | new `crates/ffb-fast-host`; `ffb-fast/src/{machine,rules}.rs` and every `steps/*.rs` (the other lane's code); `ffb-fast-bridge/src/{runner,cache,view}.rs` | 12-18 |
| F17.2 model view (a `Game` equal to the engine's, state string and JSON, mirror25/cross25/star25) | `convert.rs` is the field-by-field map in the other direction: a spec to invert. The team objects come from the start (`ffb-fast-start`, `make_team`). | The inverse: `Position` + table + static teams to `Game`. Fields the fast core drops: names, log, markers, options. Turn data, acting player. The dialog parameter, made from the waiting step (there is no dialog in the fast core). The game log, from the F17.1 records. A check that `convert(view) == position` at every decision is cheap. Equality is also checked on `state_hash` and the JSON. | new `ffb-fast-host/src/view.rs`; bridge `convert.rs` as reference | 8-12 |
| F17.3 `FastEngine` implements `GameEngine` | `runner::action_of` (engine action to fast action). `SeededDice` call counts (`rng_call_count`). The fast stack names steps by `StepId`. | `current_prompt` needs the fast-to-`AgentPrompt` map for 79 prompt kinds (this is F13.1, open). `apply` returns events from F17.1. `step_stack_digest` needs the Java names and labels of the stack. `FastEngine::new` from team specs (`ffb-fast-start`). The differential runner comparing through the trait on Smoke. | `ffb-fast-host/src/engine.rs`; `ffb-engine/src/game_engine.rs` (trait only); F13.1 in `ffb-fast/src/legal/prompt.rs` | 4-6, plus F13.1 2-4 |
| F17.4 agents on `FastEngine` (same action, same agent dice, mirror25) | The agents are deterministic given `Game` + prompt + seed. | `Agent::act(&GameState)` changed to a view trait (`game()`, `pending_prompt`, `current_step_id`). Edits across `heuristic_agent.rs` (9.5k lines), `random_agent.rs` (3.7k) and `model_agent.rs` (2.6k), mostly mechanical. A two-engine agent check. | `ffb-engine/src/agent/*.rs`; `ffb-parity/src/model_agent.rs` | 3-5 |
| F17.5 `ffb-parity --bench` and arena (logs byte-identical, two-engine `determinism_check.py`) | `fast-bench` (bridge) already plays games fast. `run_bench_game` builds the log from the trait's calls (`state_hash`, `step_stack_digest`, events). | `run_bench_game` and the arena take a `Box<dyn GameEngine>` with an `--engine` switch. A byte-identical log needs F17.1 (events) and F17.2 (`state_hash`). An arena strength run. | `ffb-parity/src/runner.rs`, `main.rs`, arena code | 3-4 |
| F17.6 save and resume (versioned, engine-tagged, every phase) | `codec.rs`: a versioned byte form of `Position` and the player table, with a self-check decode. | Machine stack and continuations. Dice state. Static teams and options. The engine tag and version. A test that resumes at every phase. Option: write the engine's own JSON save from `steps::def` FIELDS (the inverse of `load_payload`). That lets a game move between engines, and it is what the server stores (+2-3 days). | `ffb-fast-host/src/save.rs`; bridge `codec.rs` moved or shared | 3-4 (+2-3 for the JSON form) |
| F17.7 server switch `engine = classic / fast` (server tests on both, scripted two-client game on fast) | The server is one wrapper (`game_state.rs`, 515 lines) around `DriverGameState`. `server_game_sync.rs` (1.5k) builds the client sync from `Game` + reports. | An engine enum or a trait object in `GameState`. About 26 concrete uses across 8 files (`bot.rs`, `tape.rs`, `server_game_sync.rs`, replay load/save, upload). Persistence through F17.6. Edition rule: BB2016 and BB2020 always classic. Client sync from F17.1 + F17.2. | `ffb-server/src/{game_state,util/server_game_sync,bot,tape,game_cache}.rs`, handlers | 6-10 |
| F17.8 tape replay on fast (`cert_tapes.py` verdicts as cert40, 0 REGRESSION) | `tape.rs` (726 lines) and `bin/tape_replay.rs` drive the server. | An `--engine fast` flag through F17.7. The verdict comparison against the saved cert40 output. Each tape that stops must be read (a refusal at entry, `entry::class_c`). | `ffb-server/src/tape.rs`, `bin/tape_replay.rs` | 2-3 |
| F17.9 replay tools on fast (`ffb-replay actions`, decision records equal to cert40) | `convert.rs` + `runner::enter` can enter the fast core from any engine `Game`. That is what the replay's state edits need. | The replay tools edit the game mid-replay (`add_player`, `zap_player`, `behaviour_cmd`, setups, states) on the engine `Game`. On fast, each edit becomes a re-entry, or a `Position` edit. The decision records (`decisions.rs`, `mde.rs`) come from the model view. Replays reaching refused or unported states are counted. | `ffb-parity/src/replay/*.rs`, `replay_record.rs` | 5-8 |
| F17.10 GUI check (Java client on a fast server, muted) | The classic GUI path (§P). | A run after F17.7. Needs the user's word under N6. | none new | 1-2 |
| F17.11 search bot in a seat | `ffb-server/src/bot.rs` (810 lines) seats the classic agents. `search_api.rs`. | Needs F16.13 (the search) and F17.7. A bot kind that calls the search. | `ffb-server/src/bot.rs` | 2-3 (after F16.13) |
| F17.12 shadow mode (both engines in step, log any difference) | `runner::compare` (canonical form), `legal_dialog.rs` (prompt kinds), `convert.rs`. | Server mode that steps a `FastEngine` beside the classic one on every command. Compares form, prompt and view, and logs. | `ffb-server/src/game_state.rs`; host | 3-4 |
| F17.13 GATE default fast for BB2025 | | The default switched. `CLAUDE.md` / `TEST_STRATEGY.md`. The user's word. | config, docs | 0.5 |
| F17.14 sync rule (generated engine-step to fast-function map) | `docs/fast/tools/unit_ledger.py` (step to tests) and `unported_sites.py` (live bb2025 kinds wired or `NOT_REACHED`). Each fast step cites its engine file in its doc comment. | A generator: engine step file to fast module and function, from the doc citations. The rule written into `CLAUDE.md`. | `docs/fast/tools/` | 1-2 |
| F17.15 incremental model view | | Only if a profile of the server path asks for it. | host `view.rs` | 0-5 |

## Totals

- **All of F17 at once, one lane:** about 54-82 days. Add F13.1 (2-4). Leave out F17.15, which is
  conditional, and F17.11, which waits for F16.13.
- **Order of the critical path:** F17.1 → F17.2 → F17.3 → F17.4/F17.6 → F17.7 → F17.8/F17.12 → F17.13.
- **With two lanes:** F17.1 can run beside F17.2, and F17.6/F17.14 beside both. The calendar then
  comes to about 35-45 days.
- The biggest items are the recorder (F17.1) and the model view (F17.2). Together they are about
  40 % of the total.
- **Machine time on top:** the F17.1 and F17.2 gates need the slow engine's reports, events and
  `Game` JSON at every decision of mirror25, cross25 and star25. The cache does not keep these
  today, so those sets must be recorded once more (for scale, the star set took 4,379 s for 6,560
  games with every game a miss).
- **Outside F17, also needed:**
  - F14.4 is F17.1's dependency. The unit ledger has 32 rows without a test (`UNIT_LEDGER.md`).
  - F13.1.
  - F16.13 for F17.11.
  - The user's word for F17.10 and F17.13.

## F17.1 design: the report sink (12-30, lane F17)

The sink rides on the dice. Every step already takes `Ctx<D: Dice>`, and every helper that
rolls takes `&mut D`, so the dice type reaches every rule path that can make a report. No step
signature changes, and no second generic parameter goes through 180 modules.

- **`ffb_fast::report`** holds `Rep`, one compact `Copy` record per report kind of the existing
  engine (slots, rolls, minimum rolls, flags, modifier sets as bits; no heap, no strings: the
  hot-path rules of `tests/source_checks.rs` hold). Its variants are named after the engine's
  `ReportId`s.
- **`Dice` gets two provided items:** `const RECORDS: bool = false` and
  `fn report(&mut self, _r: Rep) {}`, both inlined. A report site is written
  `if D::RECORDS { ctx.dice.report(Rep::..) }`. With `RECORDS` false the branch is a constant
  and the record is never built. `SeededDice`, the search's dice and the test dice keep the
  defaults, so the search hot path is unchanged:
  - no field is added to `Position`, `Ctx`, `Machine` or the dice;
  - `state_hash` is untouched;
  - no m38 behaviour changes.
  A helper that makes a report and has no dice today takes the dice as one more argument.
- **The fast paths are off while recording.** `Bb25::shortcut` and `Bb25::tail` return `None`
  and `Tail::No` when `D::RECORDS` holds. Every report site is in the step machine's path, and
  `fastpath.rs` stays free of report code. The fast paths are proven equal to the machine,
  so states do not change; the comparison mode checks that again on every decision.
- **`ffb-fast-bridge` `reports.rs`:**
  - `Rec<D>` wraps a dice value, sets `RECORDS`, and appends each `Rep` to a `Vec`.
  - `engine_report` rebuilds each record as the engine's own report type (`ffb_model::report`)
    with the slot map's player ids. Its `to_json` is what gets compared, so the field names,
    the enum names and the text are the engine's by construction.
- **Comparison (`fast-bench --diff --reports`).** At each decision the fast core plays natively:
  - The runner applies the action a second time, to a copy that runs on `Rec` dice (the
    machine path).
  - It checks that the copy ends equal to the normal fast game, in position and machine.
  - It compares the copy's records with the reports the engine added in the same apply,
    kind and every field, in order.
  - Only the kinds the ledger lists as ported are compared. The engine's other kinds are
    counted per kind, as the work still to do.
- **The engine's reports come from the cache.** A recording already keeps, per apply, every
  report's id and JSON (`IntervalRec::reports`, kept for the coverage ledger since m30), and
  live games read `Game::report_list`. The cache format does not change and nothing is
  recorded again. `cache.rs` gains a read accessor only: the guard hash changes and `MAGIC`
  does not, so the slow key and every recording stay valid.
- **"Done" is checkable.** `docs/fast/tools/report_ledger.py` writes
  `docs/fast/REPORT_LEDGER.md`: every report kind the engine makes under BB2025, the fast step
  modules that emit it (found from their `Rep::` sites), and its status, ported or not yet.
  The list of compared kinds (`reports::PORTED`) is checked against it.

As built (12-30):
- `engine_report` is `reports::engine_json`; the engine side is the `ReportSide` trait
  (`Live`, `Counting`, `Recorder`: the live report list; `Replay`: the recording's interval).
- A report that holds a list is made of item records and the record that closes it
  (`Rep::TurnEndKo`, `Rep::TurnEndHeat`, then `Rep::TurnEnd`); the bridge folds them.
- No projection. Data a report needs that `Position` does not keep from the apply that knows
  it to the apply that reports it is **carried in the recorder** (decision 12-30: `Position`,
  the stack entry and the hash do not grow). `reports::RecCarry` is owned by the recording dice
  (`Rec<D>`), outside `Position`, not hashed, cloned with the recording game. A step writes it
  through `Dice::report` (a no-op that returns nothing on the default dice) and never reads it;
  the recorder joins it to the record that needs it. The test `no_step_can_read_the_carry`
  checks that the dice trait gives nothing back and that no fast-core source names it. In the
  comparison the runner keeps the carry from one copy to the next; the direct way equals the
  copy way, carry included. The list (`reports::STATE_GAPS`, `docs/fast/state_gaps.tsv`,
  rendered in `REPORT_LEDGER.md`) now means "carried in the recorder": save/resume of a
  recording game and the replacement's model view must keep it.
  - `koBonusSplit`: the position holds a team's knock-out recovery bonus as one sum; the
    Bugman's XXXXXX part is carried from where it is set (a purchase, the Josef Bugman grant)
    and split into each recovery.
  - `blockChoiceDice`: the BlockChoice entry does not hold the block dice; they are carried
    from the publishing apply to the choice (a multiple block's choice can run in a later
    apply).
- **How the replacement records.** The copy is for the comparison only. The replacement plays
  each apply once, on recording dice (`Game<Rec<D>>`: the step machine path, the fast paths
  off), and takes the records after the apply. There is no second play. The search and the
  agents keep the non-recording dice. The test
  `reports::tests::recording_directly_gives_the_reports_of_the_copy` checks the two ways
  against each other: whole games, one game on recording dice from start to end, against a
  per-decision copy of the normal game. It checks the same records at every decision, and the
  same position, machine and dice.
- The cache key holds the build profile, so `cache_m38_cert` serves the `fast` profile's exe
  only; a `debugopt` run records its own engine side (a copy of the cache is used for that,
  `D:/ffb_fast/cache_f17`).

## A cheaper interim, for the decision only

A `FastEngine` that keeps the classic engine beside it as a follower would take `Game`, reports
and events from the classic engine. That is exactly what the differential runner does today.
- With it, F17.3-F17.8 and F17.12 could start after about 3-4 days, in place of F17.1 + F17.2.
- The server path would gain no speed, and the classic engine would stay in the process.
- It does not meet the Done of F17.1 and F17.2, so it is not the replacement.
- The search and training paths do not need any of F17: they already run the bare fast core.
