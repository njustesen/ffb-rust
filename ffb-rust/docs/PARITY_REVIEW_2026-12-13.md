# Parity review, 2026-12-13

Asked by the user on 2026-12-12: where does the port stand against its goal (the Rust engine
behaves exactly as the Java engine, all three rulesets; bonus: it could replace the Java server),
are we testing the right way, do we cover enough game events, should the replay suites and the
BC-model tests go on, are we drifting. The backlog that follows from it is
`docs/UPSTREAM_BACKLOG.md` (§U).

Numbers are of 2026-12-13 ~21:15 (`python -I scripts/cert_tally.py cert24`, `FINISH_BACKLOG.md`
RESUME HERE, `docs/REPLAY_STOPS_BB2025.md`). Three read-only audits fed it (coverage, replays,
BC / server / drift); file:line pointers are to the tree at `7ada56cef`.

User decisions taken during the review:

- BB2016 is part of the target: all three rulesets.
- A one-off download of about 300 BB2020 replays is allowed (10 s spacing); then the corpus is
  fixed again.
- The newer upstream FFB (`github.com/christerk/ffb`, 806 commits ahead of our ~2026-04-19
  snapshot) is merged into `ffb-java` as a work item of the next backlog; §R is finished on
  3.2.0 first.
- Several server versions are to be supported side by side, so that as many replays as possible
  can be followed (section 4).

## 1. Status in numbers

| area | state | evidence |
|---|---|---|
| Translation | 2,542 ✓, 0 `~`, 0 `○`, 0 dead twins; 407 "—" by design (128 = the Swing client is kept) | `TRANSLATION_TRACKER.md:27-33` |
| Unit tests | about 16,000 Rust tests, workspace green | `FINISH_BACKLOG.md` section S |
| Match suites, cert24 (frozen head `0c25b915b`) | mirror 330 / 330, cross 4,012 / 4,012, star 4,012 / 4,012, skill 116 / 116, options 113 / 113: all green | `cert_tally.py cert24` |
| Client views, cert24 | view-mirror 3 × 330 green; view-cross 1,515 / 4,012 and view-star 1,474 / 4,012 judged, no red, running | same |
| Replays, model level | 2,224 / 2,224 states and actions (cert18); owed again for R8.1 | R6.0 |
| Replays, rules level (tapes) | R6.1 closed 12-13. Every Rust tape equals Java to its end: BB2025 2,036 / 2,036 (chunk run on `c17470ebe`), the 791-set 1,582 / 1,582 (Java + Rust), bb2020 39 / 39. The Java follower takes 440 of the 791 to the final whistle; 351 stop, none on a Rust difference: 223 named known limits, 124 tail (carry 28, no sync 25, hidden die 6, model change 65) | `docs/REPLAY_STOPS_BB2025.md`, `634934141`, `67522729d` |
| BC-model set (R9.1) | Built 12-13 as tapes: bot v bot on the Rust server, the tape replayed by Java `TapeReplay` and Rust `tape_replay`. First run bc1 0 / 20: 15 with a decision the encoder has no client command for, 5 on one Rust red in the folded agent path (`turn_started` stays set after Move + deselect of a prone player) | `FINISH_BACKLOG.md:4175-4204` |
| Server and GUI | R5 closed (12 items); 119 of Java's 124 commands round-trip byte-equal; `gui_check` scenarios pass (spectator, resume, admin, replay, timer, agents); `scripts/play_two.py` and `docs/HUMAN_GAME.md` ready for the user's two-window game | `FINISH_BACKLOG.md` R5, `7ada56cef` |
| Open in §R | R8.1 (views, model-level replays, `gui_check`, census, records, the human game, merge to main) and R9.1 | RESUME HERE |

## 2. Main findings

1. **The match suites are saturated; the tapes are where differences were found.** Certifications
   have been green, or one red from green, since cert20. In the same two weeks the replay tapes
   found about 55 Rust differences: about 30 in step logic (Hail Mary, StepInitFouling waiting,
   Solid Defence, Pass Block, canRaiseDead, the stalling option default, Throw Team-Mate in three
   editions, Stunty injury modifiers, regeneration, the Niggling count, ...) and about 20 in the
   GUI-command bridge. The cause is the method: in a match suite one heuristic policy drives both
   engines from one RNG contract, so a suite certifies the states that policy visits. Real
   coaches visit others. "All suites green" means parity on the heuristic agent's distribution.
2. **On real BB2025 games the port now equals Java 3.2.0 wherever the oracle can follow.** No red
   tape in 2,036 + 791 replays. This is the strongest evidence the project has.
3. **The remaining distance is the oracle, not the port.** Every one of the 351 stops is our Java
   snapshot disagreeing with the server that played the game: Ball and Chain double injury 51,
   Sidestep dialog 36, Leader re-roll at a later kick-off 32, Break Tackle 21, Swoop direction 18,
   Getting Even for a star 14, and so on. 44 % of the replays are cut short, some at 2 to 10 % of
   the game. Exact parity with a Java that FUMBBL no longer runs is a weaker result than it reads.
4. **A second policy finds differences at once.** The first 20 BC-model games exposed a red in
   the folded agent path, the path every match suite runs on. Off-policy play deserves a fixed
   set.
5. **BB2020 and BB2016 rest on the agents alone.** 39 short bb2020 tapes (2 followed to the
   whistle), no bb2016 tape, against 2,201 BB2025 replays.

## 3. The five questions

### 3.1 Are we testing the right way?

The three tools of `docs/TEST_STRATEGY.md` are the right ones; their roles have shifted. The
suites are the regression net. The tape (the real client commands and the dice, replayed in both
engines, the state hash compared before every command) is the tool that discovers.

Weaknesses in the method:

- **Gate leniency.** A missing REPORTS, EVENTS or STACK verdict line passes
  (`scripts/gate.py:97-98`, `not rr`). A game with a file on one side only is "skipped" and leaves
  the total, so 0 / 0 is green (`crates/ffb-parity/src/main.rs:894-901`). Logs without stack
  digests are skipped (`comparator.rs:93-95`). Nothing suggests this hid a red, but a certificate
  must not be able to pass on absent data.
- **Thin spots in the comparison.** Events are compared as counts per kind for 57 paired kinds,
  5 kinds are unpaired, and event-only kinds (playerMoved, touchdown, ballPickedUp, mvpRoll) are
  not compared (`event_compare.rs:18-109`). The hash is taken at agent decisions, not after every
  step. The legal-action list of each decision is logged and left out of `steps_differ`
  (`comparator.rs:221-224`). The BC tape verdict compares hash and dice only, not reports, events
  or the stack, and leaves two kinds of decision unchecked (`FINISH_BACKLOG.md:4185-4191`).
- **Normalisation.** Reports: null = absent = `[]`, ids rewritten, 7 modifier arrays sorted, runs
  of `prayerEnd` / `chompRemoved` as multisets (`report_compare.rs:113-174`). Client views: four
  wall-clock fields ignored, about 14 setup paths allowed to differ while constant, 5 lists
  unordered, object lists re-keyed (`scripts/client_view_check.py:26-117`). Each is defensible;
  together they are the list to re-read whenever a certificate is written.
- **An unexplained count.** cert21 census, bb2025 `raiseDead`: 50 in Java, 49 in Rust
  (`docs/COVERAGE_CENSUS.md:131`), in a suite reported green.
- **Open ends.** JD-011's cause is not traced (`docs/JAVA_DEFECTS.md:366`); Rust's resume of the
  SD-002 / SD-003 fields is unchecked (`:399`, `:409`).

### 3.2 Do we cover enough game events?

For BB2025 on 3.2.0: yes for practical purposes, once the census counts the tapes. The
measurement itself has holes:

- The census is cert21 and view suites only (8,684 games): the skill suite, the options suite and
  the tapes are not in it. It has no denominator for steps and no table for dice kinds,
  inducements, prayers or stars. The only step total is `docs/DEAD_STEP_INVENTORY.md` (August,
  random agent, stale by its own note).
- What it shows: report kinds reached bb2016 62, bb2020 102, bb2025 103 (of 162 ids over all
  editions); step ids run 110 / 159 / 163; method census 67 % of methods, 79 % of statements
  (`docs/METHOD_CENSUS.md:10`).
- Resting on a unit test alone as far as recorded (`docs/NEVER_REACHED.md`): bb2025 `trapDoor`,
  `throwAtPlayer`, `skillWasted`, `showStarReRoll`, `showStarReRollLost`, `passBlock`,
  `lookIntoMyEyesRoll`; bb2020 `passBlock`, `lookIntoMyEyesRoll`,
  `modifiedDodgeResultSuccessful`, `weepingDaggerRoll`, `fumblerooskie`, `leader`,
  `apothecaryChoice`. The tapes very likely reach several of these (Fumblerooskie, Leader, the
  apothecary choice were followed on 12-12 / 12-13); nobody has counted.
- Three skills are counted green without firing (TheBallista, Unsteady, Insignificant,
  `docs/archive/MILESTONE_SKILL_COVERAGE.md:47-50`); The Ballista has since been followed in a replay.

### 3.3 Should we proceed with the current replay suites?

Yes: they are the most productive tool. But not with more follower work against 3.2.0. The
step-overs of 12-13 (K1, K2, K7, K8, K20) took the 791 from 64 to 440 to the whistle in a day,
which was right for closing R6.1. Each further known limit is an upstream change that the merge
removes, so the order is: merge, measure, then BB2020 (the new 300) and BB2016 (the 92 on disk).

Two properties of the present suite to change when it is rebuilt: its 100 replays were driven
green one by one (the wider set reaches 56 %, not 81 %), and a known-limit replay passes when it
stops at the recorded sync without the cause being checked (`scripts/replay_suite.py:142-147`).
The suite should report commands compared, not replays.

### 3.4 Should we do more tests with the BC model?

Yes. R9.1 as built is the right design: no model code in Java, the Rust server plays model v
model, the tape is the test, and both engines replay it. It paid off on its first run. Left to
do: the encoder to zero unencoded decisions, the `turn_started` fix, reports / events / stack in
the tape verdict, then the 1,000 games. The model knows BB2025 only (its training data); for
bb2020 and bb2016 the off-policy equivalent is the existing `--coverage-bias` agent, which today
runs only in small gates and never in a certification.

### 3.5 Are we drifting?

- **The largest drift is the oracle** (finding 3).
- **Mild: Rust-only state.** Fields and gates with no Java counterpart have grown on the GUI and
  agent paths: `ActingPlayer.move_after_foul`, `blood_lust_discards_move_stack`,
  `Game.folded_blitz_target`, StepInitSelecting's `acted` gate, the `#[serde(skip)]` server flags
  on `Game`. The rule is that every line traces to Java. The structural cause is that the engine
  has two entrances, the folded agent path and the parked GUI path; the BC red is a difference
  between exactly those two.
- **Not drifting.** `FAST_CORE_SPEC.md`, `MCTS_SEARCH_SPEC.md` and `WEB_LOBBY_PROPOSAL.md` are
  specifications with nothing built. `ffb-ai` stayed out of scope. The server is closed.
- **Stale records.** The README's certification table is cert14; `PARITY_STATE_HASH.md`'s "not
  covered" list predates R2.1; `HEURISTIC_AGENT.md`'s header says nothing is implemented; the
  follower drift numbering has no D3 and uses D12 twice.
- **A risk outside the goal.** `ml/` (the BC model, `serve.py`, the paper) is not in git, and
  R9.1 now depends on it.

## 4. Several server versions side by side

**The problem.** A replay was played by the server FUMBBL ran that day. One oracle follows only
the replays of its own behaviour: 3.2.0 stops 351 of the 791 November games. After the merge the
newest Java will in turn stop on games older than each change: the April window, and all BB2020
and BB2016 replays.

**What exists already.** The answer is a third use of a pattern the code has twice:

1. **Game options** (`GameOptionId`, 74 ids; Rust `GameOptions`). They travel in the game state,
   so a replay brings its own, and upstream ships some behaviour changes as options ("Add BB2025
   grab blitz toggle option", the Sidestep / Grab limit). A catch: a replay older than an option
   does not carry it, and Java's default may be the new behaviour.
2. **`Game::defect_fixes: JavaDefectFixes`** (`crates/ffb-model/src/model/java_defect_fixes.rs`,
   31 call sites): named, documented, `serde(default)`, unhashed switches on `Game`, each citing
   its Java lines and tested on both sides. This is the shape a version switch needs.
3. **Edition dispatch** (`@RulesCollection`, `make_step_for`): whole classes per ruleset. Right
   for editions, too coarse for a one-line server change.
4. **Frozen jars per run** (`PARITY_CP=<jar>`, `D:/ffb_star/bin/ffb-ai-certN.jar`): the harness
   runs any jar, so several oracle jars side by side is routine already.

Not known yet: whether a `.ffbr` names its server version. The version travels in the login
command (`ServerCommandVersion`), not in the game. The fallback is the game's date or id against
upstream's commit dates, plus the unknown option, model-change and report ids the parser already
counts.

**The design: a server revision on the game, one switch per behaviour change, parity claimed
only at oracle points.**

- `Game::server_revision: ServerRevision` beside `defect_fixes`. One named switch per
  behaviour-changing upstream commit; its doc comment names the commit and the Java class and
  lines before and after. The default is the newest merged upstream.
- The switches are ordered in time. `ServerRevision::at(commit or date)` turns on everything up
  to that point and supplies the option defaults a replay of that date lacks. N changes give
  N + 1 valid profiles, never 2^N.
- An **oracle point** is an upstream commit we hold a jar for: upstream at that commit plus our
  hook patch series. Parity is claimed at oracle points only. Two to start: **3.2.0** (cert24 is
  its certificate) and **the merged head**. A middle point, for example the server of November
  2026, is added only if a sizeable bucket of replays follows on neither; it costs a jar build
  and a profile, and no Rust code.
- **The port keeps the old side.** Each upstream behaviour change is ported as a switch with the
  3.2.0 branch kept, not as an overwrite. cert24's suites and the 2,866 green tapes then stay a
  live regression net through the whole port, instead of everything going red for weeks.
- Rules: no switch without an oracle jar that has each side, a Rust unit test per side derived
  from the Java at that commit, and a check at both oracle points. Upstream refactors (moved or
  renamed classes) get no switch; Rust follows the new structure.
- Surface: `--server-revision <tag>` on `ffb-parity` and `tape_replay`; `revision` in a tape's
  `meta.json`; the follower picks jar and profile per replay; the Rust server runs the newest.
- Servers older than 3.2.0 (most BB2020 and all BB2016 replays) need switches ported backwards
  from upstream's history. That is done per measured stop bucket, never up front.
- The follower's step-overs of 12-13 are the mirror image of a switch: they bend the replay to
  3.2.0. Each is deleted when its switch exists.

## 5. Verdict

- **BB2025 against Java 3.2.0:** verified on the agents' distribution (cert24) and on every
  followed decision of about 2,800 real-game tapes. That goal is essentially met.
- **BB2020 and BB2016:** verified on the agents' distribution; the real-game evidence is thin.
- **Against what FUMBBL plays today:** 806 upstream commits short, on the Java side first.
- **The bonus goal (the server):** met as far as it can be without access to FUMBBL.

What to do about it, in order, is `docs/UPSTREAM_BACKLOG.md`.
