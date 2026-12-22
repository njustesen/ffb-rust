# Project history

FFB-Rust is a 1:1 Rust port of the FUMBBL "FFB" Blood Bowl engine, written in Java.
Every Java step, generator, mechanic and model class has a Rust file with the same name.
The port covers all three rule editions: BB2016, BB2020 and BB2025.
Parity suites show it identical to the stock Java engine on every game the parity agents play.
They compare per-step state hashes, the full report stream and the client view, on one frozen Rust build and one frozen Java jar.
Rust also processes every downloaded FUMBBL replay as Java's client does: the same states and action records from the recorded model changes (the rules engine is not re-run on them yet).
The unmodified Java Swing client plays whole BB2025 games on the Rust server.

What that does not yet cover is the subject of [`FINISH_BACKLOG.md`](FINISH_BACKLOG.md), written
after the port review of 2026-12-02: BB2020 and BB2016 run mostly on BB2025 step code behind edition
gates (about 110 edition step files are never dispatched), most of Java's server features are not
connected, several mechanics are reached by no certification suite, and replays are not re-simulated
through the rules.

This file replaces about 150 campaign logs, plans and sweep dumps that were kept in `docs/`.
The live work queue is [`FINISH_BACKLOG.md`](FINISH_BACKLOG.md); [`BACKLOG.md`](BACKLOG.md) and
[`HARDENING_BACKLOG.md`](HARDENING_BACKLOG.md) are the logs of the earlier campaigns.
The latest certification is recorded in [`cert_manifest.json`](cert_manifest.json); the earlier certified milestones stay in [`MILESTONE_FULL_PARITY.md`](MILESTONE_FULL_PARITY.md) and [`MILESTONE_SKILL_COVERAGE.md`](MILESTONE_SKILL_COVERAGE.md).

## Timeline

Newest first. "Gate" means seeds 1-100 of one matchup in one edition unless stated otherwise.
A "cell" is one roster in one edition; the heuristic matrix runs each cell at three agent scales.

| Date | Milestone | Result | What it took |
|---|---|---|---|
| 2026-12-22 | cert40 / cert40h, the certification of record (R8.1, U8.1) | The clean run: one frozen Rust build (`479c5a709`; exe, server, tape_replay and replay, sha256 in `cert_manifest.json`) against two Java oracle points, 3.2.0 (`cert40`) and the upstream head (`cert40h`, upstream `45ff0dc89`), jars cert39's byte for byte; started 09:04, parity done 17:20, 0 parity reds. Head: star 4,012, cross 4,012, mirror 330, skill squads 118, options 129, mirror views 330 at three scales, cross view 4,012, star view 4,012 (coverage OK in each). 3.2.0: mirror 330, bias 330, skill squads 118, replay suite 150 as the manifest (104 to the whistle, 46 on named limits, 0 regressions). The 2,224 replays at model level 2,224 / 2,224 states and actions identical (1,140,873 action records); the 300 bb2020 tapes 300 / 300; the BC set 1,000 / 1,000 (states, reports and events the same); seed map OK, 0 off-map; `cargo test --workspace` 16,983 passed, 0 failed; census `census.py cert40h`, every zero classified. `gui_check` 18 / 18 PASS on the final jars (`ffb-ai-cert40gg` d4c06660 / `cert40ggh` 700429f8, `D:/ffb_gui_check/cert40gg_full`), 0 client exceptions, 0 panics. Open: only the user's human two-window game | Each game of every suite now plays its own fixed seed from the seed map, and Java's side comes from the Java-output cache. The GUI check found three AI-client (harness) faults: a head resume race (fixed `e2b923e1b`), a head replay login race (fixed `7a4a28bb6`) and a wrong chain-push answer, the locked first square and the wrong player (fixed `0f2858532`, as Java's `PushbackLogicModule`); its final run `cert40gg_full` uses jars that differ from the parity jars only in those AI-client classes. |
| 2026-12-15 | cert29, the final certification (R8.1) | cert29 (`27ca7de57`, frozen exe, server, tape_replay and jar, sha256 in `cert_manifest.json`): mirror 330, cross 4,012, star 4,012, bias 330, skill squads 118, options 129, mirror view 330 (coverage OK), star view 4,012 (coverage OK), replay suite 150 as the manifest, `gui_check` every scenario, all green; the 2,224 replays at model level 2,224 / 2,224 states and actions identical (6,621,983 state lines, 1,140,873 action records; `ffb-replay-cert36r`, `35de7f624`, 2026-12-21, on cert29's Java output); `cargo test --workspace` 16,976 passed, 0 failed (cert13 head `237e9344e`, 2026-12-21). The cross view left the certificate (stopped at 2,528 / 4,012, one game difference since fixed). PENDING: the 2,224 replays at rules level, carried into U8.1's certificate on cert37. Tracker 0 ○ / 0 ~ / 0 dead twin; the R4.1 allow-list empty; the census regenerated on cert29's own views, every zero classified | cert24 (`0c25b915b`, 12-14) was green in every suite but the engine moved after it (§U: client-view and dialog compare U6.2, bb2020 tapes U3.2, census U4.1-U4.3). cert25 to cert28 each found reds that were fixed on the head (dialog and legal-choice differences from the new ACTIONS compare, a heuristic-agent ball-carrier red, and a server bug: a game resumed from the DB took the newest revision). The BC set's fixes after the freeze reach no path the game suites play, so the BC set is certified on cert30. |
| 2026-12-04 | Test strategy; suite sizes | `docs/TEST_STRATEGY.md`: Rust unit tests, the parity match suites, the replay parity tests, nothing else; suites at mirror x 2, cross x 2, star x 2, skill x 10 seeds (17,918 games, was 55,480) | A 20-seed pass over the star schedule (80,240 games planned, stopped at 54,880) found about 30 engine and agent differences the one-seed suites could not see; the user stopped it as the reason the backlog stood still. Its gate-only fixes got their unit tests (R7.4). |
| 2026-12-03 | cert14 tallied; per-edition dispatch | cert14 (`04df4536c`): mirror 330, cross 4,012, star 4,012, skill 121, all view suites green; manifest and README written. cert15 (`5ec1da263`, first build with the per-edition dispatch) green in its four game suites, never closed | Every edition's steps and sequence generators routed as Java's `@RulesCollection` dispatches them (R4.2, R4.2g); four source checkers hold steps, generators, skill behaviours and skill properties to Java. |
| 2026-12-02 | Port review, §R opened | `FINISH_BACKLOG.md`: what is left before the port is complete | Three audits (ledgers, code against the Java tree, verification coverage). Decisions: editions dispatch as Java does; `ffb-ai` is not ported; server is BB2025 with Java's features. |
| 2026-12-02 | Built-in server agents; Java-defect tests apart | Human v agent and agent v agent on the Rust server | `bot.rs` (`FFB_BOT`), `scripts/play_bot.py`; `ffb-engine/src/java_defects/`; a Java crash that Rust mirrors counts as a match. |
| 2026-11-30 | §Q hardening, cert13 | Star 4,012, skill squads 121, view-cross and view-star 4,012 green; mirror 329/330 and cross 4,011/4,012, the reds being stock-Java crashes (JD-002, JD-001); 410/411 skills fire | Strict per-step verdict (an aborted game is never a match), wider state hash (every rostered player, PlayerState id, results, inducement set), client-view suites in the cert, coverage bias in both agents, inducement purchase and star / mercenary hire gated, JD-004 to JD-010 found. bb2016 Multiple Block is fielded but never declared. |
| 2026-11-27 | §P GUI integration: star client view | 4,012/4,012 star gates, client view identical | Four star fixes: bb2020 Wisdom source key, bb2020 Baleful Hex hypnotises, property display names, Old Pro marks Pro used. |
| 2026-11-26 | §P GUI integration: cross client view | 4,012/4,012 cross gates, client view identical | No fix needed. |
| 2026-11-25 | §P GUI integration: skill sweep and mirror client view | Skill squads bb2016 31/31, bb2020 42/42, bb2025 43/43; mirror every race x3 | Skills marked used where Java marks them; bb2016 `Select` routed by edition; bb2020 forced second block asks for the block kind. |
| 2026-11-24 | §O replay processing parity (model changes, not the rules engine) | 2,224/2,224 FUMBBL replays: Java complete, Rust states and actions byte-identical | Java-exact `Game` JSON, `ModelChangeProcessor` port, MDE port, JDK21 `Double.toString`, frozen night run plus manifest. |
| 2026-11-23 | §P GUI integration started | Unmodified Java Swing client logs in and plays on the Rust `ffb-server` | LZString transport, real Java net commands, `serverGameState` and model sync from §O's Java-JSON model. |
| 2026-11-22 | §M skill coverage, cert9 | Mirror 330, cross 4,012, star 4,012, skill squads 121, all green; 411/411 skills counted (one of them, bb2016 Multiple Block, by a lookup and not a use: cert13 counts 410); about 55,000 games, 0 red | Both agents use every skill; skill-advancement squads; Team Captain ported; report-order bug from an un-Java `apply_to`. |
| 2026-11-17 | §L star tier, cert4 | Cross 4,012 + star 4,012 + mirror 330 x 100, steps and reports identical | One hired star per team, every squad pair; full 4,012 sweep reds fixed one by one. |
| 2026-11-15 | §K coverage reach (folded into §L and §M) | Dead mechanics wired into both agents | Stab, Chainsaw, Projectile Vomit, Breathe Fire, Gaze, Jump Up, Shadowing offered identically in Rust and Java agents. |
| 2026-11-15 | §J report-stream parity | Mirror 33,000/33,000 + cross 12,036/12,036 games report-identical, one build (`d4513b93e`) | Started at 8/33,000; ranked report diff families, fixed every missing or misordered `addReport` in Rust. |
| 2026-11-12 | §I.9 real pregame | Mirror 330/330 + cross 4,012/4,012 on the real edition pregame | Petty cash and inducement purchase run (all declined) so report streams match from report 0. |
| 2026-11-12 | §I cross-matchup campaign | Cross 4,012/4,012 + mirror 330/330, one build | Diving Tackle made live, Grab vs Side Step per edition, roster keywords, bb2016 Tackle/Dodge, Getting Even, whole-roster hash. |
| 2026-09-14 | Matrix on report stream + event bridge | 330/330 | Reports became the coverage record; report-to-event bridge; event kinds 76 to 83. |
| 2026-09-13 | Heuristic kick-off setup | Setup sweep 329/330 (+1 stock Java crash), then 330/330 | Scored setup in both engines exposed latent BB2016 kickoff and chain-injury paths. |
| 2026-09-12 | Re-drafted matrix certified | 330/330 (110 cells x 3 scales) | Squads re-drafted from the rulebook; 16 red gates closed incl. stalling, raise-dead, Cloud Burster, JD-001. |
| 2026-09-10 | Full heuristic matrix | 333/333 gates, 33,300 games (tag `parity-matrix-green-2026-09-10`) | New teams drafted (snotling, gnome, black orc, imperial nobility...); Pogo, Grab, Trickster, Pro fixes. |
| 2026-09-01 to 09-09 | Heuristic per-race campaigns | amazon ... wood elf, every race nine gates 100/100 (3 editions x 3 scales) | Alphabetical sweep; skill-use dialogs sampled not auto-used; mix64 cache stamp; goblin 14 fixes. |
| 2026-08-30 | Heuristic amazon parity | 100/100 x 3 editions x 3 scales | Kickoff-return window, `push_self`, pass-block window port, Safe Pass re-roll order. |
| 2026-08-29 | Heuristic agent parity, lineman | Nine gates 100/100 (ITER70) | Class-ladder decision mechanism, bit-identical `DetMath` in both engines. |
| 2026-08-26 | Heuristic agent ball moves | Hand-off and pass chains work; passing +3.75 SE over 12,800 games | Too-small effects look like mistuned weights; measured at scale before tuning. |
| 2026-08-25 | Dead-step frontier | 167/200 steps reached; all 33 dead classified | Stab injury driven live; remaining blocker was one-square-per-activation agents. |
| 2026-08-25 | §12 blitz/gaze select chain | 90/90 (30/30 per edition), merged to main | About 16 engine fixes; last red was an edition-defaulted shared generator. |
| 2026-08-18 to 08-24 | Mechanic tiers: TTM, KTM, Hit and Run, interception, bomb chain, Multiple Block, Old Pro, star specials | Each gate 30/30/30 | Switching on dead mechanics found bugs; state hash gained the ACTIVE bit; vacuous-green checks via events. |
| 2026-08-16 | BB2020 ruleset and roster redraft | All three editions 30/30, merged and pushed | Dirty Player armour and injury, Frenzy guard; about 93 of 104 `step/bb2020` files found dead. |
| 2026-08-13 | BB2016 team matrix | 30/30 | bb2016 steps made agent-drivable with prompt bridges, approach A (faithful 1:1). |
| 2026-08-08 | Per-roster mirror parity, random agent | All 30 bb2025 mirror matchups 100/100 | Rule-legal hand-drafted teams; FUMBBL roster-id aliasing; necromantic, khemri, lizardman fixes. |
| 2026-08-03 | Full human vs human | 100/100 bb2025 | Bone-head prone pre-draw, pass weather range, catch re-roll fresh die. |
| 2026-08-02 | Tier 1: lineman vs lineman | 100/100 bb2025 against stock Java | First per-step state-hash parity; harness `ParityRunner.java` co-edited, Java engine untouched. |
| 2026-08-01 | Test equalization | Rust 14,255/0, Java `ffb-server` 4,635/0 | Same tests on both engines; 14 bugs and 1 fidelity removal found. |
| 2026-07 | Translation complete | All 2,521 step and generator files translated | Phases ZR-ZW: `engine.rs` deleted, `driver.rs` live; Phases AD-AK audit rounds. |

## Lessons that shaped the method

- Java is the truth: a parity difference is fixed in the Rust engine only, never in the Java engine.
- Dice order is sacred: one extra or missing draw shifts every later roll, so compare call stacks, not totals.
- Java `rng_calls` count calls, not dice, and the first dice diff is meaningless once state has diverged.
- Rust `HashMap` order is nondeterministic; a seed that flips between pass and fail on one build is that.
- Edition-gated shared steps need `rules` at every push site, because `..Default::default()` silently supplies BB2025.
- Reason from the live path: most `step/bb2020/*.rs` files were dead, and a silent probe means a dead file.
- The state hash has blind spots (players above 11, ACTIVE bit, report order); green can be vacuous, so check events.
- Freeze the Rust exe and the Java jar for a certification; a stale exe or cache turned gates silently wrong.
- A half fix can measure worse than none; diff the failing seed sets before reverting a faithful fix.
- Probe both engines with the same probe and diff the outputs, instead of inferring Java behaviour.
- Port a Java mechanism as one change set and gate once; components measured alone mislead.
- A new agent policy reaches engine paths that hundreds of green gates never did, so re-sweep after each one.

## Removed documents

Removed from the tree on 2026-11-27; recover any of them with `git log --all -- ffb-rust/docs/<NAME>` and `git show <commit>:ffb-rust/docs/<NAME>`.

- Race and tier campaign logs: `PARITY_<RACE>_CAMPAIGN.md` for amazon, bb2016, bb2020, chaos, chaos_dwarf, chaos_pact, dark_elf, dark_elf_league_fumbbl, dwarf, elf, goblin, halfling, heuristic, high_elf, human, khemri, khemri_fumbbl, lizardman, necromantic, nippon, norse, nurgle, ogre, orc, renegades, skaven, slann, slann_fumbbl, undead, underworld, vampire, wood_elf; plus `PARITY_BB2020_STRUCTURAL_GAP.md`, `PARITY_TIER1.md`, `PARITY_TTM.md`, `PARITY_ROSTER_MATRIX.md`, `CROSS_MATRIX_BB2020.md`.
- Phase plans: `PHASE_AAD_PLAN.md`, `PHASE_AI_PLAN.md`, `PHASE_AJ_PLAN.md`, `PHASE_AK_PLAN.md`, `PHASE_ZV_PLAN.md`, `PHASE_ZW_PLAN.md`, `PHASE_ZX_PLAN.md`, `PHASE_AAF_SKILL_HOOK_AUDIT.md`.
- Sweep and report dumps: `SWEEP_*.txt` (2026-09-10 to 2026-11-13e), `REPORT_PARITY_*.txt` (2026-11-12 to 2026-11-13e).
- Event coverage and census: `EVENT_COVERAGE.md`, `EVENT_COVERAGE_<race>_<edition>.md`, `EVENT_CENSUS_2026-09-10.md`, `EVENT_CENSUS_2026-09-10_REDRAFT.md`, `EVENT_CENSUS_2026-09-13_SETUP.md`, `COVERAGE_GAPS_2026-09-15.md`.
- Team matrices: `TEAM_MATRIX_BB2016.md`, `TEAM_MATRIX_BB2020.md`, `TEAM_MATRIX_BB2025.md`.
- Test-parity ledgers: `TEST_PARITY.md`, `TEST_PARITY_PORT.md`.
- Generated output and scratch: `CROSS_SWEEP_*.txt`, `sweep_*.json`, `cross_sweep_*.json`, `coverage_gaps_*.txt`, `oracle_check_*.txt`, `report_census*.json`, `census_redraft_report.txt`, `SKILL_LEDGER_2026-11-17_base.txt`, `heuristic_agent.html`, `setup_census_report.html`, `squad_page.html`, `squad_report.json`, two `.patch` notes.
- Outside `docs/`: the old flattened Java copies `ffb-java/ffb-{server,common,client,client-logic,resources,tools}` (the engine lives in `ffb-java/ffb/`), `ffb-rust/SESSION.md`, the early `run_t2*/run_t3*` scripts and `.wip-snapshots/`.
