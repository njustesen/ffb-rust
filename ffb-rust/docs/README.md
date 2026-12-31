# docs/ index

What is current, what is reference, and what is history. Paths are relative to `ffb-rust/docs/`.

## Current: read these first

| File | What it is |
| --- | --- |
| [TEST_STRATEGY.md](TEST_STRATEGY.md) | The binding test rules: unit tests from the Java class, the fixed-size parity suites on the seed map, replay tests, the soak. |
| [PARITY_PROCESS.md](PARITY_PROCESS.md) | How parity is measured and a difference is debugged; the Java-output cache. |
| [UPSTREAM_BACKLOG.md](UPSTREAM_BACKLOG.md) | The live backlog (§U). Section U9 is the open one: last gaps, cert41, clean-up, the soak. |
| [cert_manifest.json](cert_manifest.json) | The latest certification (cert41 / cert41h): frozen binaries, suite logs, verdicts. Read by `scripts/skill_parity_check.py`. |
| [replay_manifest.json](replay_manifest.json) | The tools and outputs of the model-level replay check (`scripts/replay_parity_check.py`). |
| [replay_suite.json](replay_suite.json) | The seeded sample of the `replay` suite and what each replay is expected to do (`scripts/replay_suite.py`). |
| [CENSUS.md](CENSUS.md) | Generated (`scripts/census.py`): what the green runs of the certification reached, per edition. |
| [NEVER_REACHED.md](NEVER_REACHED.md) | Every zero of the census, classified, with the unit test that holds it. |
| [COVERAGE_REPORT.md](COVERAGE_REPORT.md) | How to see which mechanics a suite exercised; template `coverage_report.html`. |
| [HISTORY.md](HISTORY.md) | The project timeline: what each milestone and certification took. |
| [JAVA_DEFECTS.md](JAVA_DEFECTS.md) | Bugs found in stock Java (JD-nnn), the Rust fix flags, and the suspects that were not defects. |
| [PARITY_STATE_HASH.md](PARITY_STATE_HASH.md) | What the per-step state hash covers. |
| [HUMAN_GAME.md](HUMAN_GAME.md) | How to play the human two-window game on the Rust server (R8.1, the one open item of §R). |
| [FINISH_BACKLOG.md](FINISH_BACKLOG.md) | Backlog §R. Closed but for R8.1; still read by `scripts/progress_window.py` and `/finish-iter`. |

Where a certification's files are: the suite logs and chain logs in `<repo root>/runs/`
(`scripts/run_paths.py`), the game roots and everything else on `D:/ffb_*` as the manifest names them.

## Reference

| File | What it is |
| --- | --- |
| [HEURISTIC_AGENT.md](HEURISTIC_AGENT.md) | The scripted agent of every parity suite, mirrored in the Java harness. |
| [UPSTREAM_MERGE.md](UPSTREAM_MERGE.md), [upstream/](upstream/) | The upstream merge (§U1): the delta tables and the server revisions. |
| [REPLAY_STOPS_BB2025.md](REPLAY_STOPS_BB2025.md), [REPLAY_STOPS_BB2020.md](REPLAY_STOPS_BB2020.md) | Generated (`scripts/classify_stops.py`): where the replay follower stops, and why. |
| [REPLAY_PARITY_PLAN.md](REPLAY_PARITY_PLAN.md) | The plan for rules-level replay parity (§N, carried out as R6 / §U2). |
| [PARITY_SUITE_REVIEW_2026-12-15.md](PARITY_SUITE_REVIEW_2026-12-15.md) | The review that set today's suite sizes and the fix round. |
| [PARITY_REVIEW_2026-12-13.md](PARITY_REVIEW_2026-12-13.md) | The review §U was written from. |
| [PARITY_COVERAGE_REQUIREMENTS.md](PARITY_COVERAGE_REQUIREMENTS.md) | The team matrix and what a cell requires. |
| [BB2016_DRAFTING_AND_ROSTERS.md](BB2016_DRAFTING_AND_ROSTERS.md), [ROSTER_PROVENANCE_BB2016.md](ROSTER_PROVENANCE_BB2016.md), [ROSTER_PROVENANCE_BB2020.md](ROSTER_PROVENANCE_BB2020.md) | Where the roster data comes from and how it was reconciled. |
| [TEAM_DRAFTS_BB2016.md](TEAM_DRAFTS_BB2016.md), [TEAM_DRAFTS_BB2020.md](TEAM_DRAFTS_BB2020.md), [TEAM_DRAFTS_BB2025.md](TEAM_DRAFTS_BB2025.md), [TEAM_DRAFTS_COVERAGE.md](TEAM_DRAFTS_COVERAGE.md) | The drafted parity teams with their spend. |
| [GENERATOR_DISPATCH.md](GENERATOR_DISPATCH.md), [DISPATCH_WORKLIST.md](DISPATCH_WORKLIST.md), [METHOD_CENSUS.md](METHOD_CENSUS.md) | Generated tables: sequence-generator dispatch, step dispatch differences, method counts per class. |
| [GUI_COMMAND_AUDIT.md](GUI_COMMAND_AUDIT.md) | The 2026-12-02 audit of the client-command bridge in `ffb-server`. |
| [step_port/](step_port/) | Notes on porting the step framework, sequences, skills and network layer. |
| `coverage_report.html`, `decision_replay_template.html`, `img/` | Report templates and figures. |

## Plans, not started

| File | What it is |
| --- | --- |
| [FAST_CORE_SPEC.md](FAST_CORE_SPEC.md) | The fast BB2025 core (§F); worked on the `fast-core` branch. |
| [MCTS_SEARCH_SPEC.md](MCTS_SEARCH_SPEC.md) | Tree search with chance nodes on the engine. |
| [WEB_LOBBY_PROPOSAL.md](WEB_LOBBY_PROPOSAL.md) | A web lobby for teams and games. |

## History

| File | What it is |
| --- | --- |
| [BACKLOG.md](BACKLOG.md) | The working log of the campaigns before §Q (still named by the older `/…-iter` commands and by code comments, so it stays here). |
| [DEAD_STEP_INVENTORY.md](DEAD_STEP_INVENTORY.md) | The 2026-08-25 dead-step measurement (stale; superseded by CENSUS.md and NEVER_REACHED.md). |
| [COVERAGE_CENSUS.md](COVERAGE_CENSUS.md) | The cert21 coverage census (superseded by CENSUS.md). |
| [archive/](archive/) | Closed backlogs and old status files: `HARDENING_BACKLOG.md` (§Q, superseded 2026-12-02), `MILESTONE_FULL_PARITY.md` (2026-09-10), `MILESTONE_SKILL_COVERAGE.md` (cert9, 2026-11-22), `PROGRESS_REPLAY_PROCESSING.md` (2026-11-23). |
