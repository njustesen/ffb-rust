# FFB-Rust

**A Rust port of [FUMBBL](https://fumbbl.com)'s Blood Bowl engine, proven to play exactly like the original.**

FFB-Rust is a file-for-file, method-for-method translation of the Java *Fantasy Football* (FFB)
engine into Rust. It covers all three rule editions: BB2016, BB2020 and BB2025. It is not an
approximation. Every game is replayed through both engines and compared after every step: the
same dice, the same decisions, the same state, the same game log and the same client view.

The unmodified Java Swing client can connect to the Rust server and play a full game on it.

```mermaid
flowchart LR
    subgraph rust["ffb-rust (Cargo workspace)"]
        model["ffb-model<br/>game state, rules data, RNG"]
        mech["ffb-mechanics<br/>pure rule maths"]
        engine["ffb-engine<br/>step machine + agents"]
        proto["ffb-protocol<br/>wire commands"]
        client["ffb-client<br/>client logic"]
        server["ffb-server<br/>WebSocket server"]
        parity["ffb-parity<br/>parity + replay harness"]
        model --> mech --> engine
        model --> proto --> client
        engine --> parity
        engine --> server
        proto --> server
    end
    subgraph java["ffb-java/ffb (reference)"]
        jengine["Java engine<br/>(the oracle)"]
        harness["ffb-ai<br/>ParityRunner, AiMain"]
        gui["Swing client"]
    end
    parity <-->|"same seed, compare<br/>every step"| harness
    harness --- jengine
    gui <-->|"unchanged protocol"| server
```

## Quick start

Requirements: Rust (stable), Java 17+ and Maven (only for the Java side).

```bash
cd ffb-rust
cargo build --release
cargo test --workspace
```

### Run a parity check against Java

```bash
# build the Java oracle + harness once
cd ffb-java/ffb && mvn -o -q -DskipTests package && cd ../../ffb-rust

# lineman regression gate (no arguments)
./target/release/ffb-parity

# a chosen matchup, edition and seed range
./target/release/ffb-parity --home human --away orc --edition bb2020 --tier 3 \
    --agent heuristic --seeds 1-20
```

Each run prints `PARITY: n/n games match` and `REPORTS: n/n games identical`. The first differing
step is reported with both engines' hashes. The full method is in
[docs/PARITY_PROCESS.md](ffb-rust/docs/PARITY_PROCESS.md).

### Re-simulate FUMBBL replays

```bash
cargo build --release -p ffb-parity --bin ffb-replay
python -I scripts/replay_parity_check.py
```

### Play with the Java GUI on the Rust server

```bash
cargo build -p ffb-server
# the server must run from the Java server tree (it loads teams/, rosters/, setups/)
cd ../ffb-java/ffb/ffb-server
../../../ffb-rust/target/debug/ffb-server 127.0.0.1:22227
```

Then start the Swing client (`com.fumbbl.ffb.client.FantasyFootballClientAwt -player -coach Kalimar
-server localhost -port 22227`) or the headless `AiMain` agent, and create a game. No database is
needed. `python -I scripts/gui_check.py --games 3` plays whole AI-vs-AI games through the server.

### Play against a built-in agent

The server can seat an agent as the second coach, so one Java client is enough:

```bash
python -I scripts/play_bot.py                  # the scripted agent
python -I scripts/play_bot.py --agent model    # the learned policy (newest checkpoint in ml/game_bc/runs)
```

This starts the server with `FFB_BOT=<teamId>:<agent>` and one Swing client. Enter a game name,
press Create and pick a team; the agent joins with its team and the game starts.
`python -I scripts/gui_check.py --bot heuristic` plays whole games of the headless Java client
against it.

## Parity

The Java engine is the oracle. Each test game is played twice, once by each engine:

- **Same inputs.** Both engines share one seeded dice stream (Xoshiro256**), the same teams and the
  same options. Matching agents (Rust in `ffb-engine`, Java in `ParityRunner`) make every decision
  from the same state with the same rules, so any difference comes from the engine itself.
- **Compared every step.** After each decision the harness compares the state hash (players,
  ball, turn data, flags, results; see [PARITY_STATE_HASH.md](ffb-rust/docs/PARITY_STATE_HASH.md))
  and the dice-call count; the report stream and the client view (what the GUI shows, at each
  activation) are compared too. One mismatch anywhere fails the game, even if the final state
  converges.
- **No silent passes.** A game that aborts, stalls or loops counts as a failure. A crash in stock
  Java is reported separately as JAVA-CRASH and must be documented in
  [JAVA_DEFECTS.md](ffb-rust/docs/JAVA_DEFECTS.md).
- **Suites.** Mirror (every roster against itself), cross (roster against roster), star players and
  skill squads, in all three editions and at three heuristic-agent scales (0, 1 and 10⁶). A
  certification runs every suite on one frozen Rust binary and Java harness jar.
- **Real games.** FUMBBL replays are processed as Java's client does (the recorded model changes
  applied in order), and every state and action record must come out identical. A seeded sample is
  also re-run through both rules engines from the recorded client commands (the `replay` suite).
- **Fixing a difference.** Rust is changed to match Java line for line, never the reverse. A genuine
  Java bug is still ported as the default, with the fix behind a flag, so the two engines stay
  comparable.

| Check | Result |
| --- | --- |
| Mirror matches: every roster against itself, 3 editions | **330 / 330** identical (head and 3.2.0) |
| Cross matches: roster against roster, 3 editions | **4,012 / 4,012** identical |
| Star-player matches | **4,012 / 4,012** identical |
| Mirror matches with coverage bias in both agents | **330 / 330** identical (head and 3.2.0) |
| Skill squads: every skill each edition resolves | **118 / 118** squads identical (head and 3.2.0) |
| Game options: one game per option value, plus the coverage cells | **129 / 129** identical |
| Real games: FUMBBL replays re-run through the rules engine (`replay` suite, a seeded sample) | **150 / 150** as the manifest (104 to the whistle, 46 stop on named limits), 0 regressions (3.2.0); the 300 bb2020 tapes (`bb2020_u31`) **300 / 300** |
| Real games: FUMBBL replays processed from their model changes | **2,224 / 2,224** states identical and **2,224 / 2,224** actions identical |
| Real games: every saved follower tape re-run through the Rust rules engine | **2,789 / 2,789** OK to the end (BB2025 2,200, bb2020 405, bb2016 184) |
| BC set: matches played by the behaviour-cloned model | **1,000 / 1,000** identical (states, reports and events; fixed seeds 80001-81000) |
| Client view: what the GUI shows, step by step | mirror **330 / 330** at all three scales, cross **4,012 / 4,012**, star **4,012 / 4,012** identical, coverage OK in each |
| Java GUI client on the Rust server (`gui_check`, every scenario) | 18 / 18 runs passed (both revisions, AI-client jars `cert41g` / `cert41gh`) |
| Unit tests | **17,037** passing, 0 failing (`cargo test --workspace` at `ff83d881e`) |

**After cert41 (2026-12-23): the branch head is two engine fixes ahead of the certified build.**
The soak, a background run that plays the suites' cells on new seeds, played 27,509 games on the
cert41 pair and found two differences from Java (a pass continuation after an action that does
not end the activation; the stalling rock and Steady Footing at the upstream head). Both are fixed
with unit tests and merged, and both red games replay green. The suites have not been re-run on
the fixed build, so the table below describes `ff83d881e`, not the head; the full re-run (cert42)
is the next step ([docs/UPSTREAM_BACKLOG.md](ffb-rust/docs/UPSTREAM_BACKLOG.md) U9.10).

The rows are certification cert41 / cert41h (frozen exe, server, tape_replay and replay
`*-cert41`, built from `ff83d881e`; frozen 2026-12-22 23:32, run started 23:56, game suites and
views done 2026-12-23, 0 parity reds; tallied with `scripts/cert_tally.py`; the manifest is
[docs/cert_manifest.json](ffb-rust/docs/cert_manifest.json)): every suite on one frozen Rust build,
against two Java oracle points, Java 3.2.0 (`cert41`) and the upstream head (`cert41h`, upstream
`45ff0dc89`). cert41 is a full re-run after engine changes: new unit tests for the rows no game
plays found nine differences from Java in the Rust engine (five fixed in `25fc9d1a5`, four in
`19e13ea63`), all in
paths no suite game reaches, and an engine change means every suite again. It follows cert40
(`ece942a7e`), whose results it repeats row for row; new is the bias suite on the head. The harness
jars are cert40's byte for byte, the GUI check jars cert40's final ones (`cert40gg` / `cert40ggh`).
Every game of every suite plays its own seed from the seed map (0 off-map). Verdict (2026-12-23 14:32): every game suite, view, replay suite and model-level replay row, the
saved tapes, the BC set and the GUI check are green; 0 parity reds. In the BC set one game (seed 80694) was cut off
by the 1,200 s game limit on the first pass, while the saved-tape check held about 14 of the 16
cores; its commands and dice were a prefix of cert40's green game of the same seed, and replayed
it is green (alone and inside the set), with no engine change. Named limit of this run: the Java
harness has no answer for the Pile Driver chainsaw dialog (`ParityRunner` has no `USE_CHAINSAW`
case), which no suite game reaches. Not certified here: the skill ledger was run and is not done,
406 / 411 skills firing (5 silent, none an engine difference; see U9.5 in
[UPSTREAM_BACKLOG.md](ffb-rust/docs/UPSTREAM_BACKLOG.md)).
The certification task stays open only for the human two-window game. Since cert15 every edition dispatches its own steps and
sequences as Java does. A few of these games end where stock Java throws an exception (JD-002,
JD-001). Rust ports the defect and stops at the same state, and every step up to the stop is
identical, so they count as matches. The defects are tested apart from parity, see below.
See [docs/HISTORY.md](ffb-rust/docs/HISTORY.md) for how each number was reached.

## Java defects

Parity work turns up bugs in stock Java, where it does something no reading of the rules supports.
Rust reproduces each one by default so the engines stay comparable, and where a fix exists it sits
behind a flag on `Game::defect_fixes`. Each one is confirmed by a unit test that drives stock Java
into it (`ffb-ai/.../defects/JavaDefectsTest.java`) and by a Rust test of the flag off and on
(`ffb-engine/src/java_defects/`, run with `cargo test -p ffb-engine java_defect`). These are
Java-defect tests, kept apart from the parity tests. Details, evidence, the Rust side of each and the
suspects that turned out not to be defects are in [JAVA_DEFECTS.md](ffb-rust/docs/JAVA_DEFECTS.md).

| ID | Edition | Defect | Rust fix flag |
| --- | --- | --- | --- |
| JD-001 | 2025 | A punt goes into the crowd, the kicker re-rolls the distance and the ball now lands on the pitch, yet the game still treats the ball as out of bounds and throws it in from that square on the pitch, which has no throw-in direction, so the game stops. (`StepPuntDistance` never clears `outOfBounds`.) | yes |
| JD-002 | all | Fouling a prone Ball & Chain player: its armour counts as broken without an armour roll, but the referee then checks those (missing) armour dice for doubles, so the game stops. (`SneakyGitBehaviour`'s `StepReferee` hook reads a null `armorRoll`.) | yes |
| JD-004 | 2020 | A failed leap is saved with a team re-roll and succeeds; when the opposing coach then answers whether to use Diving Tackle, the team pays for the same re-roll again, and a team with no re-rolls left goes to -1. (bb2020 `StepJump` lacks bb2025's Diving Tackle guard.) | yes |
| JD-005 | 2025 | A dodge fails, is team-re-rolled and fails again next to two or more Arm Bar players; when the opposing coach picks which Arm Bar applies, the team pays a second re-roll and the dodge is rolled a third time, so a dodge that failed twice can end with the player standing. (bb2025 `StepMoveDodge` re-runs the re-roll after the Arm Bar choice.) | yes |
| JD-006 | 2020, 2025 | A coach who ends the turn while choosing a Furious Outburst target stops the game. (`StepEndFuriousOutburst` reads a target selection that was never made.) | yes |
| JD-007 | 2020, 2025 | A skill re-rolls a failed armour roll (e.g. Master Assassin on a Stab) and the re-roll breaks the armour, yet the victim is never hurt: the injury dice are rolled but never applied, and an extra casualty roll is made for the original roll, whose armour held. (Eleven injury types finish with the context-less `setInjury`, which works on the original injury context.) | yes |
| JD-008 | 2025 | When a Pitch Invasion picks a Ball & Chain player, the player is reported stunned and its injury is rolled, but the result is never applied and the player stays standing. (`UtilServerInjury.dropPlayer` only publishes the injury, and the bb2025 kick-off sequence has no step that applies it.) | yes |
| JD-010 | 2016, 2020 | A player with Getting Even makes the roll, and the game stops: the gained hatred is recorded, but only the 2025 ruleset has the skill it is meant to grant. (`FieldModel.addHatred` looks up a skill with `canBeGainedByGettingEven` and dereferences null.) | yes |
| JD-013 | 2025 (head) | A thrown-in ball lands next to a Diving Catch player: the coach is shown the catch choice but never gets to answer, and the ball stays where it landed, neither caught nor bounced. (The re-run `StepCatchScatterThrowIn` keeps its old NEXT_STEP, so the step is dropped with its dialog open; head oracle only, no Java test on the in-repo 3.2.0 engine.) | yes |

Not every oddity is a defect. The bb2016 card deck is kept in JVM hash order (PQ-001, formerly JD-003),
which is legal under the rules but means Java cannot replay its own card draws.

## Repository layout

| Path | What it holds |
| --- | --- |
| `ffb-rust/crates/` | The seven Rust crates in the diagram above |
| `ffb-rust/data/` | Rosters, teams, skills, inducements, injuries, prayers, cards, star players |
| `ffb-rust/scripts/` | Suite runners, team drafting, roster audits, replay tools |
| `ffb-rust/rules/` | The BB2025 rulebook and star players as Markdown |
| `ffb-rust/docs/` | Method, backlog, milestones, history |
| `ffb-rust/ml/` | Behaviour-cloning experiments on the engine |
| `ffb-java/ffb/` | The Java engine (reference) and the parity harness (`ffb-ai`) |

## Documentation

- [HISTORY.md](ffb-rust/docs/HISTORY.md): the project timeline and what each milestone took.
- [PARITY_PROCESS.md](ffb-rust/docs/PARITY_PROCESS.md): how parity is measured and debugged.
- [PARITY_STATE_HASH.md](ffb-rust/docs/PARITY_STATE_HASH.md): what the per-step hash covers.
- [cert_manifest.json](ffb-rust/docs/cert_manifest.json): the latest certification;
  [MILESTONE_SKILL_COVERAGE.md](ffb-rust/docs/archive/MILESTONE_SKILL_COVERAGE.md) describes cert9.
- [JAVA_DEFECTS.md](ffb-rust/docs/JAVA_DEFECTS.md): Java bugs found along the way.
- [MCTS_SEARCH_SPEC.md](ffb-rust/docs/MCTS_SEARCH_SPEC.md): the plan for tree search on the engine.
- [FINISH_BACKLOG.md](ffb-rust/docs/FINISH_BACKLOG.md): the live queue, what is left before the
  port is complete and verified.
- [BACKLOG.md](ffb-rust/docs/BACKLOG.md): the working log of the earlier campaigns.

## License

The Rust code is MIT licensed; see [LICENSE](LICENSE). The Java engine in `ffb-java/ffb/` is
MIT licensed by Christer Kaivo-oja; see [ffb-java/ffb/LICENSE](ffb-java/ffb/LICENSE). Blood Bowl is
a trademark of Games Workshop; this project is not affiliated with it.
