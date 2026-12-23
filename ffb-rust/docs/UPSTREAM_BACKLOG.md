# Backlog §U: the upstream merge, server revisions, and parity beyond the agents

Source: the parity review of 2026-12-13 (`docs/PARITY_REVIEW_2026-12-13.md`), approved by the
user the same day. This is the work queue after §R (`docs/FINISH_BACKLOG.md`). It is named §U
because T1 to T4 are already the follower's tail classes in `docs/REPLAY_STOPS_BB2025.md`.

**Goal.** The Rust engine behaves exactly as the Java engine in all three rulesets, measured
against the Java that FUMBBL runs today and against the versions that played our replays, on
real games as well as on the agents' games.

**Starts when §R closes** (the cert24 certificate written, the merge to main decided). Whatever
of R9.1 is still open then moves to U5.1. The speed backlog (`FINISH_BACKLOG.md` section S,
`docs/FAST_CORE_SPEC.md`) starts after U8.

**Status legend:** `[ ]` open · `[~]` in progress (note what is left below it) · `[x]` done
(commit hash) · `[!]` blocked (the question for the user).

## RESUME HERE

2026-12-14 ~09:10: done since 08:30: U0.3 (cert24 ALL SUITES GREEN incl. views; README table),
U6.3 (merged, 4 engine bugs, gate 10/10, pushed), R9.1 bc7 19/20 (the red = missing
clientFieldCoordinate encoding, fixed). U3.3 follower drifts D17-D21 committed (2011-era server
differences); bb2016 92 re-follow on `D:/ffb_scratch/ffb-ai-u33f.jar` (`refollow_set.py bb2016_92f
2 --no-build`). Running (resumable): replay lanes (`D:/ffb_scratch/replay8/lane.cmd 0 2` / `1 3`);
U1.4 chain `D:/ffb_scratch/u14_refollow.cmd` (head done: it measures the follower, median stop sync
186 vs 2,560, so an agent adapts ReplayFollow in the three `D:/ffb_scratch/u14_*` trees to
`-f2` jars); U3.1 download paused until ~09:31 by `D:/ffb_scratch/bb2020_dl_resume.cmd` (112/300
on disk; FUMBBL stopped answering 08:29); agents: U3.3 bb2016 GUI arms (8 Rust tapes), U6.2,
R8.1 gui_check's 4 FAILs (games goblin v human, resume, admin, one generated game). Next: replay
suite manifest rewrite (`replay_suite.py write`, 12 new whistles) after a run on the D21 jar;
census (U4.1, R8.1).

2026-12-14 ~08:30 (after the 00:30 Windows-Update reboot; user 12-14: "work autonomously until
the parity backlog is cleared", decisions recorded under Decisions): done U0.4, U1.3, U6.1, U6.4.
Running (all resumable): cert24 view-star (`D:/ffb_scratch/cert24/view24_star_6w.cmd`, 6 workers,
root `D:/ffb_view_cert24_star`); R9.1 `bc7` (20 games, R9.1 worktree); U3.1 download (resume:
`fetch_fumbbl_night.py --start-id <lowest id in manifest - 1> --rules BB2020 --max-kept <300 - on
disk> --delay 10`); U3.3 bb2016 follow (`D:/ffb_scratch/refollow_set.py bb2016_92 4 --no-build`,
jar `D:/ffb_scratch/ffb-ai-u33.jar`); cert24 `ffb-server` build from 0c25b915b in `ffb-gate-wt`
→ `D:/ffb_star/bin/ffb-server-cert24.exe` → `D:/ffb_scratch/cert24/gui_check_all.cmd`; agents:
U1.4 oracle jars (`D:/ffb_scratch/u14_*`, notes `u14_build_notes.md`), U6.3 and U6.2 in their own
worktrees. After view-star: `cert_tally.py cert24`, README table (U0.3), census (U4.1), replay
lanes (`D:/ffb_scratch/replay8/lane.cmd 0 2` / `1 3`), U1.4 re-follow with the three jars.

2026-12-13 ~23:30: U0.1, U0.2, U1.1, U1.2, U1.3, U6.1 done. Running: cert24 star views (8
workers; the rest of cert24 GREEN under the strict tally), replay lanes A/B (rust8), R9.1 (agent:
clean 20-game bc run, then bc4), U3.1 BB2020 download (D:/ffb_replays/bb2020_u31, from id 1876000).
U0.3 waits on cert24's views (README table). U0.4 is `[!]`. U6.2 needs a jar rebuild (after the
cert24 runs). U6.4 has a code trace; next is a Java TRACE run of goblin bb2025 seed 11. Next:
U1.4 (the Java merge on a branch, separate jar; head plus ~09-09 and ~11-21 oracle points).

## Decisions (user)

- 2026-12-12 **BB2016 is part of the target**: all three rulesets.
- 2026-12-12 **BB2020 corpus:** one download of about 300 BB2020 replays, 10 s between requests;
  then the corpus is fixed again.
- 2026-12-13 **Upstream merge:** `github.com/christerk/ffb` (806 commits ahead of our
  ~2026-04-19 snapshot) is merged into `ffb-java`; §R is finished on 3.2.0 first.
- 2026-12-13 **Several server versions are supported**, so as many replays as possible can be
  followed (design: review section 4).
- 2026-12-13 **Suites, replay runs and cert chains run on Claude's judgement; the machine is free
  24/7.** Fixed suite sizes, no seed sweeps and "never to look for work" stay.
- 2026-12-14 **Autonomy until the parity backlog is cleared** ("work autonomously until the
  parity backlog is cleared"; "work as efficiently as possible to close tasks"). The `[!]`
  questions are decided by Claude for correctness, each reversible: U0.4 `ml/` in this
  repository; U1.7 the Swing client moves to the same upstream commit as the server; U1.4 → U1.5
  go when the measurement shows the head jar removes named limits. The speed backlog after U8.1
  is asked, not started.
- 2026-12-14 (Claude) **cert25 stopped, cert26 next.** cert25 (738d92360) is the first cert
  with the U6.2 ACTIONS compare; its star suite showed 92 reds in 3,289 (dialogs and legal choices,
  nine groups A-I, all fixed and merged: Dump-Off defender dialog in the harness, Lord of Chaos
  single re-roll, Black Ink one-target dialog, Unstoppable Momentum once, reRolledAction names,
  bb2016 Hail Mary Pass dialog, bb2016 StepEndTurn events, bb2025 multi-block Pro index and
  Hatred). Running the other suites on a build known to be wrong costs hours and proves nothing,
  so the chain was stopped; cert26 is frozen from the head with these fixes. The 1,000-game BC set
  keeps running on cert25's binaries as a bug finder; its reds are re-run on the cert26 build.
- 2026-12-15 (Claude) **cert26 runs to its end, then cert27.** cert26 (0a3561f91, 12-15 ~01:00):
  star 4,007/4,012 and skill 117/118, all 6 reds fixed on the head; cross 4,012/4,012 and bias
  330/330 green; mirror 329/330 judged -- the 330th cell (khemri_fumbbl bb2016 @0) is green in
  its own log, but `sweep_worker.ps1` lost its summary line to one unretried Add-Content; the
  worker now retries like the cross / star workers and falls back to `<log>.lost`, which
  `cert_tally.py` reads. Options 128/129: the red (argueTheCall=false bb2020 dwarf_sk, seed
  1226820, ACTIONS only: a saved fumble's pass re-roll offered with fumble=true) is the StepPass
  bug already fixed on the head. cert26's replay suite still runs (it finds reds early);
  cert27 then freezes from the head with every fix since 0a3561f91.
- 2026-12-15 (Claude) **cert27 frozen and running.** cert26's replay suite: 100/100 GREEN. cert27 =
  3a086e8cf (all cert26 / BC fixes, the u15j ledger groups, the three-edition replay manifest),
  pair `D:/ffb_star/bin/*cert27*` with ffb-server and tape_replay; smoke 25/25 (the usual 15 + bb2025
  and bb2020 goblin, for u15j's base change to bomb injuries). Chain started ~02:20, 5 workers.
- 2026-12-15 ~04:20 (Claude) **cert27 reds and the BC set's reds, fixed on the head (70075614d).**
  The 23 BC reds (cert25 binaries) re-played on cert27: 19 GREEN (fixed since cert25), 4 red. Those
  4 + cert27's 2 star reds (so far) fixed: Hit and Run pick-up sequence without its GOTO_LABEL /
  NEXT_STEP (StepHitAndRun :156-162); Bloodlust pass-to-move without changePlayerAction's move
  squares (StepEndPassing :164-170); the Wizard casting a spell outside its effects() (StepWizard
  :145-179); bb2025 dodge re-roll dialog without its modifyingSkill (StepMoveDodge :485-486,
  RollMechanic :280-288); Intensive Training choosing from a stale enhancement map
  (IntensiveTrainingHandler :28-40); and in the harness, TapeReplay answering a thrower-set
  INIT_PASSING park with CLIENT_END_TURN as ParityRunner does (BC 1224322 stays red on the frozen
  cert27 jar). The bb2020 / bb2016 dodge modifying-skill dialog is being ported next.
- Standing, from §R: Java is the truth; no exempt list; a Java defect is ported and recorded in
  `JAVA_DEFECTS.md` with a fix flag; `ffb-ai` (MCTS, simulation, strategy) is out of scope; the
  server hosts BB2025 only, as Java's.

## Ground rules

The ground rules of `FINISH_BACKLOG.md` and `docs/TEST_STRATEGY.md` hold unchanged. Added for §U:

- **Oracle points.** Parity is claimed only against a Java jar we hold: 3.2.0 (the cert24 jar)
  and the merged head, later perhaps a point between. Every verdict line and certificate names
  its oracle point.
- **The port keeps the old side.** An upstream behaviour change is ported as a `ServerRevision`
  switch with the 3.2.0 branch kept. No switch without a jar that has each side and a Rust unit
  test per side, derived from the Java at that commit.
- **The Java engine changes through the merge only.** Our harness hooks are a patch series on
  top. Never touch or build in `../ffb`.
- **Both oracle points after every group:** the 3.2.0 profile on the cert24 jar stays green; the
  head profile on the merged jar turns green for the mechanic ported.
  **Decided 12-15 (lead, user: "make your own best judgement"; suite review §8c):** a full
  certification chain runs on the head jar only; the 3.2.0 profile gets a fix-round-sized check
  (mirror, bias, skill, replay suite) at the same milestone. Every head behaviour is behind a
  ServerRevision switch and cert29 certified the full suites at 3.2.0, so a second full chain
  doubles every cert for little reach.
- No new follower step-over or drift exclusion for a difference that a switch will carry.

---

## U0 — Strict gates and records

Before any further certificate.

- [x] **U0.1** done 2026-12-13 (commit "U0.1"): the mirror / cross / star workers and
  `sksweep.py` now record EVENTS and STACK (before, those suites' verdict lines carried PARITY and
  REPORTS only); `gate.py` and `cert_tally.py` judge strictly (all three lines n/n, 0 differ, 0
  skipped; games = the line's seed range = the suite's size per cell); a run from before U0.1 is
  judged through its per-cell raw outputs. `scripts/test_cert_tally.py` 14/14 doctored cases;
  cert24 still tallies green (its 8,354 game-suite and 116 skill raw outputs all clean on EVENTS
  and STACK); smoke 15/15 on the cert24 pair through the strict gate. Engine untouched, so no
  `cargo test`.
  Item as written: **A gate cannot pass on absent data.** A missing REPORTS, EVENTS or STACK verdict line
  is red (`scripts/gate.py:97-98`). A game with a file on one side only is red, not skipped
  (`crates/ffb-parity/src/main.rs:894-901`); a log without stack digests is red
  (`comparator.rs:93-95`). `scripts/cert_tally.py` checks the games judged against the schedule
  (cells × seeds) per suite. Done: a doctored run (a line removed, a game file removed) is red;
  cert24's logs still tally green; `cargo test --workspace` and the smoke green.
- [x] **U0.2** closed 2026-12-13, no change: the one cell is cert21's red view game bb2025
  nurgle vs slann_fumbbl seed 1116352 (`D:/ffb_view_cert21_cross/summary.txt`, REPORTS 0/1), the
  Kroxigor raised by Nurgle's Rot; fixed with a unit test from `InjuryMechanic.canRaiseInfectedPlayers`
  :36-43 in `1d73388ab`, green since cert22. The census summed a red game; U4.1's census is to
  count green games only.
  Item as written: **`raiseDead` 50 / 49.** The cert21 census counts 50 in Java and 49 in Rust for bb2025
  (`docs/COVERAGE_CENSUS.md:131`). Find the game, root-cause it, close with a unit test or with
  the proof that the census counted wrongly.
- [x] **U0.3** done 2026-12-14: the README certification table is cert24's (`cert_tally.py
  cert24`: mirror 330, cross 4012, star 4012, skill 116, options 113, views 330/4012/4012, ALL
  SUITES GREEN). Before, 2026-12-13: headers of `PARITY_STATE_HASH.md` (R2.1's parts listed) and
  `HEURISTIC_AGENT.md` (implemented) rewritten; the follower's second D12 (`ReplayFollower`
  reRollModifierChoice) renumbered D3. **Left:** the README certification table, when cert24's
  view-c and view-s are tallied.
  Item as written: **Records.** The README certification table on cert24; the headers of
  `docs/PARITY_STATE_HASH.md` ("not covered" predates R2.1) and `docs/HEURISTIC_AGENT.md`
  ("nothing implemented"); the follower drift numbering (no D3, D12 twice).
- [x] **U0.4** done 2026-12-14 (decided by Claude under the user's 12-14 autonomy grant; reversible
  by moving the folder out): `ml/game_bc` is tracked in this repository (code, `serve.py`,
  reports, paper sources and figures, ~20 MB); `runs/`, `*.pt`, `*.jsonl`, caches and old paper
  builds stay ignored (`.gitignore`). Reason: R9.1 / U5.1 run it from here, and one repository
  keeps the harness and the model it judges at one commit.
  Item as written: **`ml/` under version control** (the model code, `serve.py`, the paper; not data or
  checkpoints). R9.1 depends on it and it has no backup. Question for the user: in this
  repository or in its own?

## U1 — Upstream merge with switchable server revisions

Source `https://github.com/christerk/ffb`. Work in `ffb-java/` on a branch.

- [x] **U1.1** done 2026-12-13: base upstream `1888d612` (2026-03-31, master, 3.2.0; 875 commits
  behind the head `25e2eec3e`); 17 engine files differ, all classified in `docs/UPSTREAM_MERGE.md`
  (2 hooks, 12 debug-only, the upstream fix 421834c89 taken early, 1 engine-neutral local change);
  the series `ffb-java/upstream_patches/0001-0005` applied to the base equals our HEAD.
  Item as written: **Pin the base (read-only).** Find the exact upstream commit `ffb-java/ffb` derives
  from. Our engine differs from `../ffb` in 66 server and 10 common files: separate the harness
  hooks (DiceRoller, GameState, Fortuna, ReportSink, ...) from genuine version differences.
  Done: `docs/UPSTREAM_MERGE.md` names the base commit and lists every local engine patch as a
  hook or an explained difference; the hooks exist as a patch series that applies to the base.
- [x] **U1.2** done 2026-12-13 (`docs/UPSTREAM_MERGE.md` U1.2, data in `docs/upstream/`): 420
  engine commits classified from their diffs (233 behaviour); 14 of 20 K mapped to commits (K6,
  K12, K13, K15, K18 unmatched; K14 is a follower gap, not a version); **no version field in a
  replay, but the protocol vocabulary dates the build: the 791 are two FUMBBL builds, OLD (691
  games, ≈ master 08-23..10-22) and NEW (89, ≈ 11-12..11-21), neither 3.2.0 nor the head.**
  Upstream head still fixes the Ball & Chain injury roll at {5,5} (K3; a Java defect at head).
  Item as written: **List the delta (read-only).** Every upstream commit since the base that touches
  `ffb-server` or `ffb-common`, grouped by mechanic and by edition (`@RulesCollection`), marked
  behaviour / refactor / client-only / shipped as a game option. Every K of
  `docs/REPLAY_STOPS_BB2025.md` and every T2 to T4 signature is mapped to a commit or marked
  unmatched. Establish how a replay's server version is known (a field in the `.ffbr` or the
  FUMBBL API; else the game date against commit dates) and histogram the corpus by it. Done: the
  table in `UPSTREAM_MERGE.md`. **The user sees it before anything merges.**
- [x] **U1.3** done 2026-12-13: smoke 15/15 at `--server-revision 3.2.0` on the cert24 jar (all
  four lines), the 791 tapes `rust OK 791 / 791` with the new `tape_replay`.
  Item as written: **`ServerRevision` scaffold.** `crates/ffb-model/src/model/server_revision.rs`
  modelled on `java_defect_fixes.rs`; the field on `Game` (`serde(default)`, not hashed);
  `ServerRevision::at(..)`; `--server-revision` on `ffb-parity` and `tape_replay`; `revision` in
  a tape's `meta.json`. No switch yet. Done: the 3.2.0 profile runs the smoke green on the cert24
  jar, and the 791 tapes still replay to their ends.
- [x] **U1.4** (12-14) the three jars are built: `D:/ffb_star/bin/ffb-ai-u14-{head,0909,1121}.jar`
  = upstream `25e2eec3e` (3.6.1) / `b53c68235` (09-09, 3.4.0) / `e078d7989` (11-21, 3.4.0), each
  with hooks 0001/0002/0003/0005 (0004 already upstream) and our `ffb-ai` from `b82657816`;
  branches `u14-head` / `u14-0909` / `u14-1121` in `D:/ffb_scratch/u14_*`. Upstream's own tests
  green on all three (`-Pmockito5`, Java 21; head common 369 / server 294 / statetest 369).
  Harness carried: `resendTrimmedPath` (bb2025 StepInitMoving cuts a path at the first rolled
  square since `2986325bc`), the new apothecary-choice command, re-roll sources /
  RE_ROLL_MODIFIER_CHOICE, team-checked dialog answers. One-game smokes finish both halves with
  no exception on each (red against Rust as expected: version differences).
  - 12-14 ~10:10, the follower adapted to each engine (agent; commits u14-head `7b1a8f982`,
    u14-1121 `1a8ac76eb`, u14-0909 `c277f285d`; jars `ffb-ai-u14-{head,1121,0909}-f2.jar`). The
    first head re-follow (789/791 stops, median sync 186 v 2,560) measured the follower, not the
    engine. Follower drifts: D22 per-step move-square refresh (e5bfba150), D25 Diving-Tackle-aware
    dodge preview (beeff0090), the trimmed path sent as further CLIENT_MOVEs (2986325bc), a
    CLIENT_RE_ROLL_MODIFIER_CHOICE candidate per option + D21 no-option dialog as the old
    reRollProperties (33cf474b3), D23 LEADER as TRR, D24 menuProperty, DRIVE_BONUS candidates,
    `continueUnaskedDialog` (loose-ball catch re-roll, Stumble dodge, non-tripping Diving Tackle).
    20-replay sample (baseline 14 whistles, median 2,530): head 0 -> 4 whistles (median 115 ->
    1,150), 1121 0 -> 7 (115 -> 1,704), 0909 10 -> 10 (2,376). Real version stops named:
    actingPlayerSetInitialAdjacentPartnerIds (April/May replays, before 1fdee7ea4), Team Captain
    (head, 5f36d8db7), Steady Footing acting-player only (head, d2e1502ec), Break Tackle offered
    as a choice (head, 1121), 0909's mid-rework dodge dialog, Swoop (all). Left: the re-follow of
    the 791 + 39 with the -f2 jars (`D:/ffb_scratch/u14f_refollow.cmd`, sets `u14f<J>_25/_20`)
    and the table. Notes `D:/ffb_scratch/u14_build_notes.md`.
  - Table, head row (12-14 ~13:00, -f2 jar, step-overs off): 791 BB2025: whistles 440 (current
    jar, `stops25`) -> **130** on the head, median stop sync 2,558 -> 941; 526 replays stop
    earlier, 143 later, 122 same. bb2020 39: 2 -> 2 whistles, 8 later, 0 earlier. As U1.2
    predicted (the replays were played on ~09-09 / ~11-21 servers, not the head). The 11-21 and
    09-09 rows follow from the running re-follow.
  - 11-21 row (12-14 ~15:00): 233 whistles of 791, median stop 1,585. By build bucket (U1.2's
    `replay_builds_bb2025.csv`), whistles current jar / head / 11-21: **NEW (89 games played on
    the 11-21 server) 29 / 21 / 34**; OLD (691, ~09-09 server) 410 / 109 / 199; A 0/0/0, B
    1/0/0, STR 0/0/0. The jar matching the server beats the 3.2.0 jar on its own games; the OLD
    bucket waits for the 09-09 row.
  - 09-09 row (12-14 ~16:45): 335 whistles of 791, median stop 2,074; OLD 316, NEW 19. Each
    bucket is best on the upstream jar of its own build (NEW: 11-21 34 v 09-09 19 v head 21;
    OLD: 09-09 316 v 11-21 199 v head 109), so the replay's build is what the oracle must match.
    Against the cert13 jar's stops (`stops25`): the matching jar takes **88 stopped replays to
    the whistle** (OLD 67 on 09-09, NEW 21 on 11-21), listed in
    `docs/upstream/U14_FIXED_BY_BUILD.txt`. It also loses whistles the cert13 jar reaches (OLD
    161, NEW 16): the cert13 follower's 3.2.0 step-overs are off in these runs and the -f2
    follower adaptations are partial (named in the -f2 note above), so the loss measures the
    follower, not the engine. bb2020 39: 2 -> 2 on every jar.
  - **Decided (12-14): U1.5 GO.** The measurement shows named limits that the later engines
    remove (88 replays, each a U1.5 target that must reach the whistle once its switch is
    ported), and the oracle builds behave as U1.2 predicted. U1.5 ports by U1.2's mechanic
    groups, with each group's targets from the list; the losses go to U1.6 (follower clean-up).
    Table also in `docs/UPSTREAM_MERGE.md` when U1.5 writes its per-group record.
  Was: waits only for the user to have seen U1.2's table (shown 2026-12-13). U1.2's
  finding: the replays were played by two FUMBBL builds, about master 09-09 (691 games) and 11-21
  (89), neither 3.2.0 nor the head. Middle oracle points are inside the approved plan (U1.6,
  review section 4: a jar each, no Rust code), so the measurement re-follows with three jars: the
  head, ~09-09 and ~11-21 (each with the hook series).
  Item as written: **Merge on the Java side and measure (no Rust touched).** Branch `upstream-merge`:
  merge, re-apply the hooks, `mvn package` to a separately named jar (never a cert jar), Java's
  own tests green. Re-follow the 791 and the bb2020 39 with it, step-overs off. Done: a table of
  whistle share and stop classes before and after; which K vanish; which replays now stop
  earlier (played by a server older than the head: the case for a middle oracle point). Then go
  or no-go for U1.5 with the user.
- [x] **U1.5 Port to Rust, mechanic by mechanic,** in U1.2's order. Each behaviour change is one
  `ServerRevision` switch; a change upstream ships as a `GameOptionId` is ported as that option.
  Per change: the Java class at both commits, a Rust unit test per side (the new side red
  first), the port. Per group: the smoke at both oracle points; the four source checkers
  (`check_generator_ports.py`, `check_step_parameters.py`, `check_skill_behaviours.py`,
  `check_skill_properties.py`); `gen_translation_tracker.py` back to 0 `○` and 0 `~`. Protocol
  changes: `CommandFixtureDump` fixtures regenerated, the round-trip test green. Data:
  `check_skill_names.py`, `gen_java_parity_data.py`. Done: every behaviour row of U1.2 is ticked
  with its commit.
  - **Decided (12-14):** a switch is cut per behaviour as it stands at each oracle point
    (3.2.0, ~09-09, ~11-21, head), not per intermediate commit: WIP commits between two oracle
    points (e.g. I'll Carry You's ONCE_PER_TURN / ONCE_PER_HALF flips n97-n113) are ticked with
    the switch of the point that ships their end state, because no oracle and no replay ever ran
    the intermediate state. The rows of `docs/upstream/U14_FIXED_BY_BUILD.txt` are the
    acceptance replays: a group is done when its targets reach the whistle on the follower at
    their build's profile. Started 12-14 ~16:50 with groups 1-5 (agent, own worktree); the
    rest follows as memory frees (2-3 agents at a time).
  - **Decided (12-14 ~17:40): U1.5 integrates on branch `u15`,** not cert13, until cert25 is
    frozen: `Game::new` defaults to the NEWEST revision, so a switch merged into cert13 would
    reach cert25's BC set and ffb-server games, whose oracle is 3.2.0. cert25 freezes cert13
    without U1.5; u15 merges into cert13 after the freeze, and U8.1 certifies the result.
  - Group 1 **I'll Carry You** done (20 rows, switch `ILL_CARRY_YOU`, end state identical at
    0909 / 1121 / head; new StepIllCarryYou, StepPlaceCarriedPlayer, CarriedPlayer, two
    generators, `StepOutcome.ordered`; 25 older tests pinned to the base revision; gate 30/30;
    checkers 0 differ; tracker 0/0). On `u15`. Acceptance tapes 0/88 so far: 84 fail on the
    unknown step `dwarfenWisdom` (group 12), 4 on the prayer "Blessing of Nuffle" (group
    prayers) -- they measure after those groups. Groups 2-5 and 6-12: agents running.
  - 12-14 ~18:00 on `u15`: **bomb** done (5 switches at 0909: RecheckExplodeSkill, Ball & Chain
    no armour roll, send-to-box turn of the bombardier, end restores the bomber's base, turnover
    when down); **dwarfen grit** partial (switch DWARFEN_GRIT; the 07-06 modification-aware
    injury types and the DropPlayerContext routing left). Gate 30/30 on the merged tree. Next
    agent: dwarfen wisdom + prayers first (they unblock the acceptance tapes), then the
    acceptance table, then grit, pass block, catch, pastries, jump.
  - 12-14 ~18:20 on `u15`: **command validation** done (9 switches, 0909 to head:
    PASS_RANGE_GUARD, TTM_DUPLICATE_GUARD, END_TURN_COMMAND_VALIDATOR, TRIM_UNSAFE_MOVE_STACK,
    TURN_ACTION_LIMIT, FEEDING_VICTIM_SERVICE, APOTHECARY_SENDER, SWOOP_ANSWER,
    BLOCK_COMMAND_VALIDATOR); gate 30/30, u15 tests green. Merge note: SWITCHES must stay sorted
    by master date (a revision turns on the first N); the merge re-sorted three bomb rows. Open
    from it: at TRIM_UNSAFE_MOVE_STACK an emptied path reaches Rust's StepInitMoving as an empty
    MOVE_STACK and Rust waits for a new path, where Java ends the move -- to be checked when the
    acceptance tapes run. Groups 3-5 (squig rage, re-roll dialogs incl. the rest of
    OfferedSkillService, optional roll modifiers): agent started.
  - 12-14 ~19:00 on `u15`: **dwarfen wisdom** (DWARFEN_WISDOM 0909, DWARFEN_WISDOM_REACTIVATE
    1121) and **prayers** (PRAYER_BLESSING_OF_NUFFLE, PRAYER_ROLL_NOT_HARD_CODED,
    PRAYER_COST_ZERO_SKIPS(+_BB2020), THROW_A_ROCK_SINGLE_INJURY) done; gate 30/30. The 88
    acceptance tapes now load: **1/88 to the whistle** (1965242). First stops: Leader not
    marked used after the setups (StepMasterChef, row n155, group "leader / team captain")
    **50**; jump flag 5; acting player left at turn start 5; die count 6; player results 5;
    Break Tackle / Fury / Unchannelled 3; defender id kept 4; turn data 2; Getting Even 2;
    single fields 5 (tape ids in `UPSTREAM_MERGE.md`). From here U1.5 is acceptance-driven:
    the next group is the one that unblocks the most tapes (leader / team captain first).
  - 12-14 ~21:10 (on u15 68a8f6316) **acceptance 60/88** after the acceptance-driven
    groups 1-12 (19 switches: Leader / Team Captain, apothecary multiple, foul / end-moving
    defender, Getting Even, Grab-Sidestep option, Weather Mage, stand-up confusion, chainsaw
    kickback, Jump Up order, TTM out of bounds, pass block state, concession SPP, assign
    touchdowns, player-loss count) and squig rage; gate 30/30 at base. Two 3.2.0 Rust bugs fixed
    on the way (StepFoulChainsaw requiresArmourBreak, StepAssignTouchdowns GUI pick). Left (28):
    re-roll dialog layer 9 + Break Tackle / Fury / Unchannelled 4 (both need upstream's
    ReRollService, a port of its own), kick-off/scatter axis 4, TTM Bullseye 2, singles 9.
  - 12-14 ~22:00 **acceptance 67/88**: the re-roll service layer (switches
    EXPLICIT_TEAM_RE_ROLL_SOURCES 11-04, APOTHECARY_CHOICE_FROM_DIALOG 10-27; on at 1121) merged
    into u15 and cert13 (cert13 now carries u15: merged 12-14 ~21:20, before the cert26 freeze;
    every U1.5 change is behind a switch, base gate 30/30).
  - 12-14 ~23:00 **acceptance 77/88**: the 1121 bb2025 dodge rework (switch
    OPTIONAL_DODGE_MODIFIERS 10-23: optional Break Tackle, the modifier-choice dialog and
    `clientReRollModifierChoice`, the Diving Tackle look-ahead, the dodge preview) and
    BROKEN_SHOULDER (11-15, a bb2025 SeriousInjury of its own) merged into u15 and cert13; base
    gate 30/30, workspace tests green. Left 11: kick-off 1, TTM Bullseye 2, selectBlitzTarget 1,
    singles 7 (agent). Not ported, no tape needs them: the same modifier choice on the other 1121
    rolls (jump, pick-up, intercept, catch, Right Stuff), DUMP_OFF_PASS_BLOCK, optional Consummate
    Professional.
  - 12-15 ~00:20 **acceptance 88/88**, no first stop left: 7 more switches at 0909 (Arm Bar and
    Break Tackle dodge fix, Diving Tackle re-roll keeps the roll, Plague Ridden on a block only,
    Steady Footing not for a player already down, The Ballista offered, Taunt not when
    distracted, Diving Catch as one catcher choice), none a 3.2.0 Rust bug; base gate 30/30.
    Merged into u15 and cert13. **Not done yet:** U1.5's criterion is every U1.2 row ticked, and
    no row ledger exists; the agents also named behaviours no tape needs (the modifier choice on
    the other 1121 rolls, DUMP_OFF_PASS_BLOCK, optional Consummate Professional, ...). Agent
    (u15j): a `port` column in `upstream_delta.csv` for all 420 rows (switch / option / none with
    a checkable reason / open), then the open rows ported.
  - 2026-12-15 ~08:00: **all 420 rows closed (0 open)**: groups u15ka (apothecary, Dwarfen Grit,
    n177, base fix: StepHandleDropPlayerContext updates the move squares), u15kb (re-roll
    dialogs, pick-up, catch, Right Stuff / interception, Jump Up, Jump, bb2025 Consummate
    Professional has no bb2020 re-roll property, dump-off pass block), u15kc (Cheering Fans,
    keywords, Steady Footing, Bullseye / Swoop, Trickster chomps, Dodge on Stumble), u15kd
    (Trickster against gazes). Every group: workspace tests, the four checkers, tapes 88/88,
    base gate 30/30. Merged into u15 and cert13, workspace tests green, pushed. **Left to close
    U1.5: the smoke at the oracle points.** First try (`D:/ffb_scratch/u15close`, the -f2 jars,
    `FFB_SERVER_REVISION` per point): every cell red at step 1 on the harness, not the engine:
    the -f2 jars carry the 12-14 ffb-ai (no activation set, other parity team ids). Agent
    (u15h): the current harness and parity data carried into the three u14 worktrees (-f3
    jars), then the base gate green at each point.
  - 2026-12-15 ~08:45, **closed.** Base gate (`--mask 0x1F --n 3`, the 10 cells) green at all
    three oracle points, 30/30 cells (u14head, 1121, 0909) on the `-f3` jars
    (`D:/ffb_star/bin/ffb-ai-u14-{head,1121,0909}-f3.jar`: the in-repo harness at 613d2fcf2
    3-way merged onto each u14 worktree's adaptations, plus the parity data). No engine
    (switch) difference found; the reds were harness gaps, fixed in the Rust agent behind
    switches off at base (a1c60c412): the trimmed path re-sent (TRIM_UNSAFE_MOVE_STACK), a team
    re-roll answered as the first offered team source (EXPLICIT_TEAM_RE_ROLL_SOURCES), and a
    no-progress guard in both harnesses (the same path from the same square twice ends the
    action). The guard's cause is not established: at 1121 bb2025:vampire seed 1247412 both
    engines refused the path [9,4 10,4] from 8,3 alike (parity held; the harness looped).
    Re-run: `D:/ffb_scratch/u15close/smoke_point.cmd <point> <jar-tag>` with an exe from
    a1c60c412 or later.
- [x] **U1.6 Follower clean-up.** Each step-over and drift exclusion whose cause is now a switch
  is deleted from `ReplayFollow.java`. The follower and `scripts/replay_suite.py` choose jar and
  profile per replay. A middle oracle point is added if U1.4 showed its bucket.
  - 12-15 (agent worktree). Record: `docs/UPSTREAM_MERGE.md` "U1.6".
  - Jar and profile per replay: done. `scripts/replay_profile.py` maps a replay's start to its
    point: 3.2.0, 0909 from 09-09 19:34, 1121 from 11-21 09:00, u14head from 12-13. The tape's
    meta revision carries the point to Rust. `replay_suite.py --profile auto` follows each
    replay on its point's `-f3` jar. The default stays 3.2.0.
  - Exclusions: none deleted. Deleted and re-followed, 17 of 30 earlier stops were caused by the
    deletion on the same jar, and 15 acceptance tapes lost the whistle. The oracle jars do not
    reproduce the replay servers for K1, D7, D15 and others, so the U1.4 cause mapping does not
    hold. Reverted everywhere.
  - Validation (139 replays, auto with every exclusion, against all on 3.2.0):
    - the 88 acceptance tapes reach the whistle: 0 → 88;
    - the 51 sample replays: 25 → 14 whistles; 14 stop earlier, because the upstream point does
      what 3.2.0 and the replay's server did not;
    - tapes OK 139/139, so no tape got worse.
  - Open: a middle point does not fit as a master commit. The 1121 jar is no better for OLD
    (4 further, 8 earlier of 35). FUMBBL's own builds (3.2.x with cherry-picks, and 3.2.3 for
    A/B) would fit; that needs an upstream jar built outside this repo, which is the user's or
    coordinator's call.
  - **Closed 12-15 (Claude, autonomy grant; see Decisions).** The item's premise does not hold:
    FUMBBL did not run upstream master on the replays' dates (it behaves as a 3.2.x release line
    with cherry-picks), so an exclusion's switch at the replay's date does not reproduce that
    server, and deleting exclusions only loses whistles. What the item can deliver is delivered:
    per-replay jar and profile (`--profile auto`), the default 3.2.0, every exclusion kept with
    its reason. **Decided:** no middle oracle point from FUMBBL release builds now. U2.2 already
    lets a bucket close as a named limit with its Java line; a release-line jar is built only if
    a U2.2 bucket of at least 3 replays needs one and no switch explains it.
- [x] **U1.7 The GUI client.** Question for the user once U1.2 shows the protocol changes: does
  the Swing client move to the same upstream commit? `gui_check` green on the resulting pair.
  Decided 12-14 (Claude, autonomy grant; see Decisions): yes, the Swing client moves to the same
  upstream commit as the server. Done 12-15 (c2eb63989, 252f498c3 and the resume-revision fix
  after them): head client jar
  `D:/ffb_star/bin/ffb-ai-u17-head.jar` (u14_head 3392fe294, upstream 25e2eec3e); the server
  plays a revision from `--server-revision TAG` / `FFB_SERVER_REVISION` (process-wide loading
  revision, `serverVersion` = the oracle point's Java version, 3.6.1 at u14head). Ported: join /
  joinReplay client info (n290, decoded only, not logged), clientApothecaryChoice head form,
  clientUseProReRollForBlock `reRollSource`, head CommandFixtureDump fixtures
  (`java_generated_command_fixtures_u14head.jsonl`), model sync at the game's revision
  (turnDataSetCheeringFansBlockAssist, actingPlayerSetAwaitingActionDeclaration,
  actingPlayerSetInitialAdjacentPartnerIds + STRING_ARRAY), DialogSkillUseParameter
  `setting.dodgeBlock`; a game loaded from the DB plays as the server's revision (it took
  `Game`'s default, the newest). gui_check every mode and scenario green on both pairs (head:
  u14head + ffb-ai-u17-head.jar; 3.2.0: base + ffb-ai-cert27.jar), whole_game_fallbacks 0;
  the replay check now waits for the batches (the head client lost that race).
- [x] **U1.8 Baseline on the head oracle.** On a frozen pair: the four game suites, options and
  the views at the fixed sizes; the 3.2.0 profile's mirror and skill suites as the regression
  check. Reds worked as usual.
  **Closed 2026-12-16 02:56.** Head (u14head), every suite run once at its fixed size and every
  red fixed, then re-checked on fresh seeds (fix rounds) rather than the suite re-run:
  star 4,012 (cert32h, 7 red → fix round GREEN on cert33h); skill 118, cross 4,012 (1 seed),
  mirror 330, options 129 (cert33h: 2 + 1 + 1 + 3 red → fix rounds GREEN on cert34h / cert35h);
  mirror view 330 at three scales (cert36h, **330/330 GREEN**, coverage OK; the first run on
  cert35h was stopped on the blitzingPlayerId cause, fixed). Head oracle jar **f7**
  (33e3d6e24). 3.2.0 regression on cert34: mirror 330/330, bias 330/330, replay sample 150/150
  GREEN, skill 117/118 (renegades → fix round GREEN on cert35). Cross / star views are out of
  the cert (suite review 12-15). Causes and Java lines: the dated notes below.
  - 12-15 (goblin agent, branch worktree-agent-a42f88b6b89ec8ff6): the cert31h smoke's goblin
    reds (bb2025 1/3, bb2020 0/3 at u14head; green at base) are two Rust causes, no harness one.
    They also explain most of the star sweep's reds so far (about 35 of the 95 first diffs).
    (1) **bb2020 Ball & Chain re-roll.** DODGE_BLOCK_SETTING (n338 a43be1b60) only asks for a
    re-roll with a reRollBallAndChain setting, but only in **bb2025** StepMoveBallAndChain
    (u14head :191 `askForReRoll = StringTool.isProvided(reRollSetting)`). bb2020 :191 keeps
    `askForReRoll = true`. Rust's mixed step applied the guard to both editions, so a bb2020
    Fanatic or Fungus the Loon was never offered the team re-roll or the Whirling Dervish
    direction re-roll that Java gives. Gated on `rules == Bb2025`. Test
    `whirling_dervish_reroll_needs_a_setting_from_the_switch_on` now has bb2020 rows, red first.
    (2) **bb2025 bombs explode on an empty square.** DIVING_CATCH_CHOICE's commit c9f8dc6b4
    (master 08-28) also adds `bombBouncesOnEmptySquares = false` to
    UtilServerStartGame.addDefaultGameOptions (u14head :322-324), so bb2025 StepInitBomb
    (:188-191) does not bounce the bomb. Rust bounced it with a d8 where Java rolled the blast
    d6 (goblin bb2025 seed 1293407 i=6, dice-traced). Ported in the engine's
    `add_default_game_options` (test `local_games_bombs_do_not_bounce_from_the_switch_on`, red
    first). The harness gets `runner::revision_setup_options(rev)` with that option and the
    BRETONNIAN_PASTRIES max 5 (u14head :325-327); test
    `revision_options_follow_the_head_default_game_options`.
    Scope then widened to **every bb2020 red** of the cert31h star sweep (bb2025-only causes went
    to a second agent). Grouped by first report difference, they came down to (1) above (Kreek
    Rustgouger and Fungus: ~45 seeds), (3) and (4) below (Maple Highgrove, Kiroth Krakeneye:
    ~25 seeds), (3') below (the bomb re-throw stall), and knock-on agent divergences of those.
    (3) **bb2020 Tentacles hold publishes nothing more.** TENTACLES_HOLD_SKIPS_PICK_UP (n18) and
    TENTACLES_HOLD_ENDS_ACTION (n199) publish SKIP / END_PLAYER_ACTION only in the **bb2025**
    TentaclesBehaviour (u14head :124-125). bb2020 TentaclesBehaviour (:116-130, unchanged since
    3.2.0) publishes COORDINATE_FROM null alone, so the held mover walks the rest of its path.
    Rust's shared behaviour ended the bb2020 action (imperial_nobility v renegades seed 1293844
    i=6: Java's held mover rolled two GFIs to (10,10)). Gated on `rules == Bb2025`; test
    `a_held_bb2020_mover_keeps_its_action_at_head`, red first.
    (3') **Out-of-range bomb re-throw stalled.** PASS_RANGE_GUARD (mixed StepInitPassing, u14head
    :140-149) ignores an out-of-range CLIENT_PASS and the step stays parked with the thrower
    unset; ParityRunner's INIT_PASSING case then draws a new target. Rust returned a bare
    Continue, so the bomb re-throw park lost its BombRethrow prompt and the game ended
    `no_prompt` (goblin bb2020 seed 1293407 i=23: the catcher's pick (0,7) is a 17-square throw,
    Java re-picked (8,1)). The guard now re-runs executeStep's wait. Test
    `pass_range_guard_re_raises_the_bomb_rethrow_park`, red first. Mixed step: bb2025 too.
    Re-run of all **119 bb2020 red cells** of the sweep so far (same seeds, u14head,
    `ffb-ai-cert31h.jar`, `D:/ffb_scratch/agentgob/rr20`): **119/119 green**, reports identical.
    (The Loner and selectBlitzTarget first diffs were knock-ons of (3).)
    Gates: workspace 16,914 passed / 0 failed; the 10 base cells plus goblin in all three
    editions (vampire, ogre and goblin carry the negatraits), `--mask 0x1F --n 3` fresh seeds,
    **13/13 at u14head** (`ffb-ai-cert31h.jar`) and **13/13 at base** (`ffb-ai-cert31.jar`).
    Shared with bb2025: (2) the bomb option and (3') the mixed StepInitPassing guard; (1) and
    (3) are bb2020-only.
  - 12-15 (bb2025 agent, branch worktree-agent-a88797f63d8ffcb0d): the **bb2025 non-goblin reds**
    of the cert31h star sweep (171 cells when scanned, sweep at ~1,860/4,012). Grouped by first
    difference:
    (B1) **Bombs do not bounce in local games**, about 40 seeds: the same cause as (2) above.
    I had my own port of it; I dropped it for the u15 one.
    (B2) **Bullseye re-roll dialog** (38 cells; same hash, different dialog parameters).
    BULLSEYE_SCATTER_CHOICE's dialog (u14head StepInitScatterPlayer.java:399-436) carries the
    messages "This is scatter N of M." plus "The player would land out of bounds!" or the
    target square, and the thrown player's square (DialogSkillUseParameter.java:75-192,
    serialized `playerCoordinate`). Tests
    `the_bullseye_re_roll_dialog_names_the_scatter_and_the_thrown_players_square` and
    `the_head_thrown_player_coordinate_is_written_as_player_coordinate`.
    (B3) **Skill re-roll on the modifier-choice dialog** (17 seeds: Catch 8, Diving Tackle then
    Dodge 8, Steady Footing then Dodge 1). This is a harness gap. On a
    DialogReRollModifierChoiceParameter the head ParityRunner (:2308-2309, :5276-5300) uses the
    skill only through `usesSingleDieSkillReRoll`: a single-die-once-per-period skill or a gaze
    re-roll. The Rust heuristic used any skill. Fixed in `harness_uses_re_roll_skill`; test
    `the_modifier_choice_dialog_uses_only_single_die_or_gaze_re_roll_skills`.
    (B4) **Team re-roll draw on a Pro-only modifier-choice dialog** (4 seeds: Pro on a failed
    Dodge or Pick Up, then a turnover, then a different first activation). On that dialog the head
    harness passes `hasProperty(TRR)` (:2314-2317), and `reRollSourceFor` returns null without a
    draw (:5322-5324). The engine's `team_re_roll_option` also counts Pro and Mascot, so Rust
    drew. Fixed in `harness_asks_team_re_roll`; test
    `the_modifier_choice_dialog_asks_for_a_team_re_roll_only_when_trr_is_listed`.
    (B5) **Pass faces graded at the game's revision** (about 4 cells, goForItRoll vs passRoll).
    Java BallMoves.gradeFaces (:247-266) grades through the oracle's PassMechanic, where a
    modified 1 is INACCURATE at the head (1c5ceb093; bb2025 PassMechanic.java:82). `pass_weight`
    now uses `pass_mechanic_in(g)` through the new `grade_faces`; test
    `the_pass_face_grades_follow_the_games_revision`.
    (B6) **Dump-off tacklezones** (2 cells). DUMP_OFF_COUNTS_STOOD_UP_BLOCKER was switched in the
    bb2025 mechanic, but not in `PassModifierFactory::pass_modifiers`, its copy that builds the
    pass roll's modifiers. Rust reported "1 Tacklezone" where Java reported "2 Tacklezones"
    (seed 1293514). Now gated (bb2025 only); test
    `the_dump_off_tacklezone_count_follows_the_revision`.
    (B7) **Harness gaps in the Java ParityRunner**, fixed in the head jar
    **`D:/ffb_scratch/a25h/ffb-ai-u14-head-f6.jar`** (built in the clone
    `D:/ffb_scratch/a25h/u14_head_f6`, branch u14-head, commits a2bc89eec and 680824c4e; head
    engine untouched):
    (a) RE_ROLL_FOR_TARGETS_PROPERTIES (4f32a2865; bb2025 AbstractStepModifierMultipleBlock
    :24-36) was unhandled, so Grim Ironjaw's Dauntless multiple block stuck. 3 cells; the jar now
    answers with the base decline.
    (b) USE_APOTHECARIES was injected for no team. bb2025 StepApothecaryMultiple :278-281 only
    accepts it from the handled team's coach (`isFromHandledTeam`, d39d36616), so the game stuck
    at APOTHECARY_MULTIPLE (chaos vs dwarf seed 1295759). `getDialogTeamId` now names the team.
    **The f6 jar is the oracle for any further head-oracle run; the bb2020 agent's cells may need
    it too.**
    Re-run of the bb2025 non-goblin red cells (same seeds, u14head, exe
    `D:/ffb_scratch/a25h/ffb-parity-a25h-2.exe` on u15 + B2-B6, f6 jar, `D:/ffb_scratch/a25h/rr2`):
    **190 of 191 green** when it was stopped. 222 cells were listed by then; the coordinator's
    re-freeze ended the run. The earlier residuals (seeds 1295581, 1295684, 1297764, 1294103/4,
    1295759, 1298413, 1298194, 1294365, 1293514, 1295168) are all green in it. One red remains:
    snotling v underworld [bomber_dribblesnot | ripper_bolgrot] seed **1300303** i=62. Both sides
    show the same reRollProperties dialog for Ripper's failed Regeneration (LONER, TRR, skill
    Thinking Man's Troll) and both draw at the same running total (318). Rust takes the team
    re-roll, which is reported as a Thinking Man's Troll re-roll; Java takes none. Open: the two
    heuristics decide this REGENERATION/Loner re-roll differently, or the head server drops the
    harness's TEAM_RE_ROLL answer.
    Gates: workspace **16,923 passed / 0 failed** on u15 + these changes. The 10-cell base gate
    (base and u14head) was **not run** before the re-freeze.
  - 2026-12-15 (agent a88386053170128b1): **cert32h residual reds fixed** (pair
    `ffb-parity-cert32h.exe` + `ffb-ai-cert32h.jar`, u14head), plus one base red from the cert29
    cross view. No new jar; all fixes are on the Rust side.
    (A) **Ripper Bolgrot's Thinking Man's Troll on a failed Regeneration.** Four reds: orc v black
    orc seed 1302920 i=109, snotling v underworld 1300303 i=62 (the open red above), black orc v
    slann 1307297 i=19 and skaven v orc 1305502 i=11 (the last two are new in the tally). Under
    REGENERATION_RE_ROLL_SOURCES both engines offer TMT in the Regeneration dialog. The head
    harness `usesSingleDieSkillReRoll` (u14head ParityRunner.java:5290-5314) takes a single-die
    skill only when `step instanceof AbstractStepWithReRoll`. bb2025 StepApothecary extends
    AbstractStep (:95), so Java asks the heuristic's useReRoll, which declines. Rust used TMT for
    free. Fix: `harness_uses_re_roll_skill` returns false at StepId::Apothecary (agent only; base
    strips the skill, so base is unchanged). Test
    `the_apothecary_regeneration_dialog_never_uses_the_single_die_skill`.
    (B) **A pass at a casualty after Animal Savagery** (renegades v old world alliance ogre bb2020
    1302021 i=126). The PASS_MOVE thrower's planned receiver became a casualty, so both
    heuristics pass to his box square (-4,0). Head StepInitPassing.java:140-149 / :189-192
    ignores the out-of-range CLIENT_PASS. The thrower stays unset and the harness's INIT_PASSING
    case (ParityRunner :843-866, :859-861) answers with sendPassAction (:4430-4456). Rust's
    bb2020/bb2025 StepInitMoving and StepInitSelecting set the thrower and target first. The
    InitPassing step then took the out-of-range END_TURN tail. Fix behind PASS_RANGE_GUARD:
    `PassRangeService::ignores_client_pass`; InitMoving does not bridge the thrower and target,
    and InitSelecting does not publish the target, for an ignored pass. The InitPassing
    thrower-null park raises the BombRethrow prompt for any action, and the heuristic answers
    that prompt at InitPassing with the parity contract (sendPassAction). Tests
    `ignores_client_pass_follows_the_acting_player_and_the_switch`,
    `an_out_of_range_pass_sets_no_thrower_from_the_range_guard` (base still takes it), and
    `pass_range_guard_parks_an_ordinary_pass_for_a_new_target` (base: no prompt).
    (C) **Base 3.2.0: a fouled player is already down** (cert29 cross necromantic v ogre bb2020
    1301269 i=52, ball in the fouled player's square). Mixed StepFoul.java:102-103 builds
    `new DropPlayerContext(injury, defenderId, DEFENDER, true)`. That 4-argument constructor's
    last parameter is `alreadyDropped` (DropPlayerContext.java:30-33). The port had set
    `eligible_for_safe_pair_of_hands`, so StepHandleDropPlayerContext dropped him again and
    bounced the ball (an extra d8). Fix in `step/mixed/foul/step_foul.rs`. Test
    `drop_player_context_is_already_dropped` replaces the test that asserted the misreading.
    All five tests fail first (checked with each fix disabled). Red seeds re-run on the new exe:
    1302021, 1302920, 1300303, 1307297, 1305502 green at u14head (cert32h jar). 1301269 is green
    at base on the cert29 jar and the cert32 jar. 1307297 and 1305502 are red on the frozen
    cert32h exe (reRoll "Thinking Man's Troll" in the Rust reports only).
    Gates (commit 11487ebf7): workspace **16,927 passed / 0 failed**. 10 base cells at base
    (cert32 jar) and at u14head (cert32h jar), plus goblin / khemri / chaos_dwarf × 3 editions
    at both (the flow-change negatrait gate; the vampire cells are among the 10): `--n 3 --mask
    0x1F`, fresh seeds 1308309-1309360, **38/38 green** (`D:/ffb_scratch/a32h/gate_*.log`).
  - 2026-12-15 (agent, branch worktree-agent-a0e01ecf806a96092): **the two cert33h skill-suite
    reds fixed** (pair `ffb-parity-cert33h.exe` + `ffb-ai-cert33h.jar`, u14head; the skill suite
    ended 116/118). No new oracle jar: one fix in the Rust parity log, one Java engine defect ported.
    (1) **khemri_sk bb2025 seed 1312775 i=108** (hash-only red; reports, events, stack identical).
    The bb2025 multi-block attacker dialog (reRollBlockForTargetsProperties) lists each roll's
    reRollProperties, a HashSet that BlockRollProperties.toJsonValue writes as a list (u14head
    BlockRollProperties.java:32, :226-227). With DRIVE_BONUS and TRR the Rust writer refuses (no
    reproducible Java order), so the parity decision log wrote one decision with `actions: null`
    where ParityRunner logs one per target (:2207-2227). The log compares lists as sets:
    `legal_set::dialog_decision` now uses `DialogParameter::to_json_value_as_set` (wire writer
    unchanged). Test `a_multi_block_dialog_with_two_re_roll_properties_is_logged_per_target`,
    red first.
    (2) **slann_sk bb2025 seed 1312930 i=32: JD-013** (docs/JAVA_DEFECTS.md). A thrown-in ball
    lands at (11,7) next to H6 (Diving Catch, the passive team). Rust asked H6 and, declined,
    bounced the ball; Java ended the turn with the ball where it landed. Head
    StepCatchScatterThrowIn: the throw-in re-runs the step through pushCurrentStepOnStack +
    NEXT_STEP (:482-484, :513); the CATCH_THROW_IN run's askForDivingCatch (:414-416, :517-579)
    shows the CATCH choice and returns with no next action, StepResult.reset (:33-37) keeps
    NEXT_STEP, and StepExecutor (:115-121, :146-148) moves on: the dialog is never answered and
    the next step's hideDialog clears it. Confirmed with probes in a copy of the head clone
    (`D:/ffb_scratch/sk33h/u14_f7`, probes only, no f7 oracle jar). Rust carries Java's next
    action (`java_next_step`) and drops the step on the catch-choice flow (DIVING_CATCH_CHOICE,
    bb2025 head only; base unchanged); `defect_fixes.diving_catch_dialog_keeps_step` waits
    instead. Tests `jd013_a_throw_in_diving_catch_dialog_drops_the_step_unless_fixed` (red first)
    and `the_step_carries_javas_next_action_across_runs`.
    Re-checks at u14head (cert33h jar, exe `D:/ffb_scratch/sk33h/ffb-parity-sk33.exe`): both seeds
    green, and both whole cells 10/10 (1312770-1312779, 1312921-1312930), 0 null decisions.
    Gates: workspace **16,931 passed / 0 failed**; the 10 base cells plus goblin / khemri /
    chaos_dwarf × 3 editions (flow change: vampire and negatrait cells), `--n 3 --mask 0x1F`,
    fresh seeds, **19/19 at base** (`ffb-ai-cert33.jar`, 1315935-1316190) and **19/19 at
    u14head** (`ffb-ai-cert33h.jar`, 1316203-1316476) (`D:/ffb_scratch/sk33h/gate_*.log`).
  - 2026-12-15 (agent, branch worktree-agent-adc3d251fc34b5d69): **cert33h mirror red
    imperial_nobility bb2025 @1e6 seed 1317535 is a Java harness gap; new head jar f7.** Java ended
    the game `stuck_step` at GO_FOR_IT (i=67; Java's reports stop after H4's failed Rush, the
    UNHANDLED_STEP loop in err.log). H4 had Pro and the team had no team re-roll left, so the bb2025
    reRollProperties dialog listed PRO only. ParityRunner asks the heuristic with
    teamReRollOption = `true` there (:2296-2297), the heuristic said yes, and `offeredTeamSource`
    (:5334-5345) kept TEAM_RE_ROLL when the dialog offers no team button. The head server ignores a
    source the dialog did not offer (AbstractStepWithReRoll.java:50-52 →
    OfferedReRollSourceService.isOffered :105, b6fedf466), so the step waited for good. Rust raises
    the same Pro-only offer with the TRR source (`util_server_re_roll.rs` `pro_offer`), draws the
    same, and its `use_reroll(TRR)` finds no re-roll and fails the Rush (bb2025
    `step_go_for_it.rs` execute_step). Fix, harness only: `offeredTeamSource` returns null (no
    re-roll) when `teamReRollSources` is empty, i.e. the dialog has no TRR property. The draw is
    unchanged, and only games that used to stall change. Jar
    **`D:/ffb_scratch/agin33h/ffb-ai-u14-head-f7.jar`** (clone `D:/ffb_scratch/agin33h/u14_f7`,
    commit 33e3d6e24 on 680824c4e; head engine untouched). **f7 replaces f6 as the head oracle.**
    No Rust change, so there is no Rust test, and the base pair and workspace inputs are unchanged.
    Seed 1317535 green at u14head on the frozen cert33h exe + f7. Gate on cert33h exe + f7, u14head,
    `--n 3 --mask 0x1F`, fresh seeds 1317924-1318099: the 10 base cells plus bb2025
    imperial_nobility @1e6 and @1.0, **12/12 green** (`D:/ffb_scratch/agin33h/gate_head.log`).
  - 2026-12-15 (agent af5bf705baa225fe7): **cert33h cross red dark_elf v high_elf bb2020 seed
    1314617** (pair `ffb-parity-cert33h.exe` + `ffb-ai-cert33h.jar`, u14head). Not a hash
    difference: every state hash, report, event and stack matches. The verdict's "step 127" is
    the game's last step; the failure is the U6.2 ACTIONS compare ("dialog decisions before step
    24": a Rust-only reRoll dialog, playerId=A3, skill=Pass, minimumRoll=5). A3 blitzes H2, H2
    dumps off and the pass roll is INACCURATE. Java StepPass (bb2020 :248, bb2025 :251, same at
    3.2.0) asks the re-roll for `game.getThrower()`; under RE_ROLL_SKILL_ALWAYS_RESOLVED the head
    ReRollService (:37-43) resolves the null re-roll skill from that player
    (`UtilCards.getRerollSource(H2, PASS)`: none), and bb2020 RollMechanic (:247-270) shows no
    dialog. Rust asked for the acting player (the blitzer A3, who has Pass), so it offered the
    blocker's Pass skill. The agent declined it, so nothing else differed. Fix:
    `step_pass::re_roll_player_for_pass` asks for the thrower from RE_ROLL_SKILL_ALWAYS_RESOLVED
    on, in the bb2020 StepPass and the bb2025 StepPass (the ask and the properties dialog). Base
    kept the acting player at first; see "Base too" below. Tests
    `a_dump_off_re_roll_never_resolves_the_blockers_pass_skill_at_head` (bb2020 and bb2025),
    red first at u14head.
    **Base too (coordinator's decision, commit fb18674c5):** 3.2.0 Java StepPass asks for the
    thrower as well (in-repo ffb-java bb2020 StepPass.java:248, bb2025 :251), so base Rust asking
    the acting player was a latent bug: on a Dump-Off it used the blocker's team re-roll, Pro,
    single-die skill and id. `re_roll_player_for_pass` now returns the thrower at every
    revision; only the head's skill resolution stays behind RE_ROLL_SKILL_ALWAYS_RESOLVED (in
    `ask_core`). Tests `the_failed_pass_re_roll_is_asked_for_the_thrower_at_every_revision`
    (bb2020, bb2025: the thrower's team re-roll is offered while another player acts), red at
    base with the old helper. The 11-17 comment saying StepPass used the acting player was
    wrong: that is PassBehaviour's StepHailMaryPass hook only (bb2020 :175, bb2025 :172).
    `scripts/repro_cell.py --revision R` now writes FFB_SERVER_REVISION into run.cmd ('base'
    clears it); without the flag the caller's variable carries over as before. Tests in
    `scripts/test_repro_cell.py`.
    The skill suite's khemri_sk bb2025 red (seed 1312775) has another cause: a Rust-only
    `reRollBlockForTargetsProperties` dialog, not this one.
    Gates (commit 5d9db5e43): workspace **16,929 passed / 0 failed**. Seed 1314617 green at
    u14head. The 10 base cells plus dark_elf:high_elf bb2020 and bb2025 (the dump-off cells),
    `--n 3 --mask 0x1F`: **12/12 at u14head** (cert33h jar, seeds 1317109-1317226) and **12/12
    at base** (cert33 jar, seeds 1317227-1317397) (`D:/ffb_scratch/agentx33/gate_*.log`).
    After the base change (fb18674c5): workspace **16,931 passed / 0 failed**; seed 1314617
    green at u14head; the same 12 cells **12/12 at u14head** (seeds 1318293-1318458) and
    **12/12 at base** (seeds 1318499-1318674) (`D:/ffb_scratch/agentx33/gate_*2.log`).
  - 2026-12-16 (agent, branch worktree-agent-a8dd966a37a47a124): **the cert33h options-suite buy
    reds** (bb2025 only: buy human_sk 0/10, buy+sameStar human_sk 3/10, buyRookies ogre_sk 4/10).
    They reproduce on the newer pair (cert34h exe + f7 jar, `D:/ffb_scratch/agentop33/repro34h`:
    1/10, 1/10, 4/10). One harness cause, Rust side; not the pre-game buying. Every first
    difference is a re-roll on the head's bb2025 **DialogReRollModifierChoiceParameter** (failed
    Dodge / Rush / Pick Up) for a team that bought a Team Mascot (or a Pro player). Java reports
    `mascotUsed` (or a Pro re-roll), Rust reports a "Team ReRoll" (human_sk seed 1319317 i=2,
    report #55: star S1 fails a Dodge; dialog LONER, MASCOT, TRR). Under `--coverage-bias` the head
    ParityRunner answers that dialog with PRO, else MASCOT (RE_ROLL_MODIFIER_CHOICE arm,
    u14head ParityRunner.java:2306-2313, as its RE_ROLL_PROPERTIES arm :2285-2294). Rust's
    `agent::bias_re_roll_source` read only the ReRollProperties dialog, so the heuristic weighed
    a team re-roll there. Fix: it reads the modifier-choice dialog's properties too (the dialog
    exists only after 3.2.0, and the bias is off outside the options / bias suites, so base and
    unbiased games are unchanged). Test
    `the_biased_modifier_choice_dialog_takes_pro_then_the_mascot`, red first. No new jar.
    Gates (exe `D:/ffb_scratch/agentop33/ffb-parity-op33.exe`): the three cells at u14head on the
    f7 jar (`ffb-ai-cert34h.jar`), the suite's own command, fresh seeds: **10/10, 10/10, 10/10**
    (1320905-1320934, `D:/ffb_scratch/agentop33/fix34h`). The 10 base cells, `--n 3 --mask
    0x1F`, fresh seeds: **10/10 at base** (`ffb-ai-cert34.jar`, 1321055-1321322) and **10/10 at
    u14head** (`ffb-ai-cert34h.jar`, 1321058-1321356). Workspace (commit 8341aeb0e): **16,938 passed / 0 failed**.
  - 2026-12-16 (agent, branch worktree-agent-a00480e8920896525): **cert34 skill red bb2020
    renegades_37730_sk seed 1321422** (pair `ffb-parity-cert34.exe` + `ffb-ai-cert34.jar`, base).
    Hashes and stack matched; Rust wrote one extra `injury` report (i=67). The Rat Ogre's Multiple
    Block failed Animal Savagery and lashed out at team-mate away_10 (armour held). Java bb2020
    MultiBlock (:33-55) has StepApothecary(ANIMAL_SAVAGERY) and the acting team's
    StepApothecaryMultiple on the stack when StepHandleDropPlayerContext publishes the INJURY_RESULT
    (:156). Neither consumes it, so both hold the ONE object (StepApothecary :161-166,
    StepApothecaryMultiple :200-207). StepApothecary reports it (NO_APOTHECARY, :223-226) and mixed
    StateMechanic.reportInjury sets alreadyReported (:154-164), so the multiple step's NO_APOTHECARY
    report (:269-272) writes nothing. Rust's `DriverStepStack::sync_injury_result` (the Java
    identity of a published result) reached only steps holding ONE result
    (`shared_injury_result_mut`); StepApothecaryMultiple's list kept a stale copy and reported the
    lash-out again after the block results. Fix: `Step::held_injury_results_mut` (default: the
    single shared result), overridden by the bb2020 and bb2025 StepApothecaryMultiple to return
    their list; the sync and the driver's post-step sync use it. Not a flow change, and it does
    not touch fb18674c5 (StepPass) or the bot / Lethal Flight fixes. Test
    `sync_injury_result_reaches_an_apothecary_multiple_list` (driver.rs), red before the override.
    Gates: workspace **16,938 passed / 0 failed**; seed 1321422 green; the cell 10/10 on fresh seeds 1321998-1322007; the 10 base cells
    `--n 3 --mask 0x1F` **10/10 at base** (cert34 jar, 1322008-1322039) and **10/10 at u14head**
    (cert34h jar, 1322040-1322071); plus bb2020 renegades_sk, bb2025 renegades_37733_sk and
    renegades_sk 3/3 each at base (`D:/ffb_scratch/rg34/`).
  - 2026-12-16 (view agent, branch worktree-agent-ae7b90fd9aafbd8e5): **cert35h views, 0 identical
    steps in every cell** (`D:/ffb_view_cert35h_mirror1.0`; parity, reports, events and stack all
    identical). `client_view_check.py` named one path: `turnData{Home,Away}.blitzingPlayerId`, Java
    `null` (or the blitzer) where Rust had no key. Upstream d066a210b (PR #246 "blitz icon", merged
    5faae79bd, master 06-21 19:41) adds `TurnData.fBlitzingPlayerId`: `setBlitzUsed` sets it to the
    acting player when the flag changes (head TurnData.java:162-169), `startTurn` clears it
    (:392-394), `toJsonValue` writes it, null included (:473), `initFrom` reads it (:513). No
    ModelChangeId: the client's own setBlitzUsed fills it. The U1.2 ledger had it as client-only
    (delta row 35), so no switch existed. Rust: new switch BLITZING_PLAYER_IN_TURN_DATA (before
    n99; in 0909, 1121 and the head). Every engine write of the flag goes through
    `Game::set_blitz_used` / `TurnData::set_blitz_used`; the key is written only from the switch on,
    so the 3.2.0 JSON is unchanged. ModelChangeProcessor applies it like the Java client. The server
    diff sends turnDataSetBlitzUsed after the acting-player changes where the key exists, which is
    Java's order. Tests `blitzing_player_id_follows_set_blitz_used` and
    `blitzing_player_id_is_in_the_json_from_the_switch_on` (turn_data.rs, red first: no setter or
    key), plus `head_blitzing_player_travels_with_blitz_used` (model_change_diff.rs). No harness
    change, no new jar. Gates: workspace **16,945 passed / 0 failed**. View suite, exe
    `D:/ffb_scratch/agentview/ffb-parity-av.exe`, fresh seeds, at u14head (`ffb-ai-cert35h.jar`):
    bb2016 amazon 322/322, bb2016 dwarf 266/266, bb2020 black_orc 264/264, bb2025 human 246/246
    identical (1322270-1322277). At base (`ffb-ai-cert35.jar`): bb2016 amazon 264/264, bb2025
    human 272/272 (1322279-1322282). All with parity, reports, events and stack clean
    (`D:/ffb_scratch/agentview/{head,base}/summary.txt`).

## U2 — BB2025 replays on the head oracle

- [x] **U2.1** Re-follow all 2,201; every Rust tape to its end (per red: the Java class, a unit
  test red first, the fix).
  - 2026-12-21/22 (U2.1/U2.2 close agent, branch worktree-agent-a9f0b4da7bb2029ba): **done.**
    The follow had finished (`D:/ffb_scratch/u21/run`). **Reused:** every follow and every Java
    tape it held. **Re-run:** only (a) the Rust side, all 2,200 tapes on a cert13 build
    (`D:/ffb_scratch/target-agentu21b/release/tape_replay.exe`; new `refollow_all.py tapes
    --rust-only`); (b) the one planned re-follow: the f4 chunks' 154 stops in the D26 / concede /
    Pro TRR buckets on the f8 jars. Of those, 19 were already followed on the same f8 jars in
    `D:/ffb_scratch/u22/f8` and copied in, and 135 were followed new (`follow --tag f8re`; the f4
    output is kept in `D:/ffb_scratch/u21/f4_saved`). 134 of the 154 now reach the whistle.
    (c) 48 stale Java results: a chunk restart had followed them again after their Java tapes
    were written, so the Java verdict belonged to an old tape. `tape_one` now replays a result
    older than its tape. **Result:** 2,201 replays (0909 2,053, 1121 144, 3.2.0 4); 1966104 has
    no kick-off. Followed 2,200: **1,747 to the whistle, 37 to the end of a replay file that ends
    early, 416 stops** (buckets in U2.2). **Tapes Java = Rust 2,200/2,200 OK, 2,251,641
    commands compared on each side**, and every replay has the same count on both sides.
    **Reds:** 3 Rust reds. 1965182 was red on the old build and is already OK on cert13. 1963972
    and 1965996 were new with cert13 (Dwarfen Wisdom: turn mode setup where Java has
    dwarfenWisdom). Cause: `tape_replay` decoded each client command at the 3.2.0 base, because
    the LoadingRevision guard covered only init.json. The Java TapeReplay runs in the point's
    jar, and its ClientCommandPlayerChoice.initFrom (:82) reads the mode through that jar's
    PlayerChoiceModeFactory (0909 has DWARFEN_WISDOM, cddbe82fd). Since a75ef58cd an upstream
    mode is unknown to an older loading revision, so the coach's choice was dropped. Fix:
    `tape::decode_command` decodes at the tape's revision (804e7d7f2). Test
    `a_tape_command_is_decoded_at_the_tape_revision`, red first. Workspace **16,974 passed / 0
    failed**. The engine did not change (ffb-server tape harness only), so no gate was run.
  - 12-15 (U2.1/U2.2/U3.2 agent, branch worktree-agent-acb11b920b8bdd9c7): **partial, 155 of
    2,201 followed** with `--profile auto` (`scripts/refollow_all.py`, `D:/ffb_scratch/u21/run`;
    the 2,201 split by date: 0909 2,053, 1121 144, 3.2.0 4). Result: 99 to the whistle, 2 to the
    end of a replay file that ends early, 54 stops. Tapes Java 155/155 and **Rust 155/155** OK,
    159,306 commands each side. One Rust red, 1963683, now fixed: `find_player_reroll_source`
    read the cross-edition re-roll table. A bb2025 Monstrous Mouth registers no re-roll source,
    but under RE_ROLL_SKILL_ALWAYS_RESOLVED (0909 UtilServerReRoll.java:56-62, :153-157) Rust
    offered a catch re-roll after a failed kick-off catch, where Java scatters. It now reads
    `reroll_sources_for(rules)`. Test `a_bb2025_monstrous_mouth_is_no_catch_re_roll_skill`, red
    first; workspace 16,906 passed; gate 19/19 (the 10 base cells plus goblin / undead / khemri
    in each edition). Follower: D8 is dropped on the 3.2.0 point only (the `-f4` jars).
    Throughput: about 22 min per 25-replay chunk per worker.
    **RESUME** (it skips `.done` chunks; needs the u21 jars and the worktrees
    `D:/ffb_scratch/u21/up_{0909,1121,head}`):
    `python -I ffb-rust/scripts/refollow_all.py follow D:/ffb_scratch/u21/all25.txt
    D:/ffb_scratch/u21/run --base-jar D:/ffb_scratch/u21/ffb-ai-u21-f1.jar --point-jar
    0909=D:/ffb_scratch/u22/ffb-ai-u22-0909-f8.jar --point-jar
    1121=D:/ffb_scratch/u22/ffb-ai-u22-1121-f8.jar --point-jar
    u14head=D:/ffb_scratch/u21/ffb-ai-u21-head-f4.jar --workers 2 --chunk 25 --rust
    D:/ffb_scratch/target-agentu21/release/tape_replay.exe`. Then run `tapes` (same list, outdir
    and jars, plus `--rust`), then `tally`, and then U2.2's `classify_stops.py --doc`. That is
    about 2,046 replays left, roughly 15 h on 2 workers.
    2026-12-15 23:54: **jars switched mid-run.** Chunks 1-42 (about 1,050 replays) ran on the
    0909 / 1121 **f4** followers; the rest runs on **f8** (U2.2's D26, D27 and Pro-source fixes;
    sources on branches `u22-0909-f8` / `u22-1121-f8` in `D:/ffb_scratch/u22/up_{0909,1121}`).
    When the run ends, the f4 chunks' stops in the D26 / concede / Pro TRR buckets are
    re-followed once on f8, not the whole run.
- [x] **U2.2 Stops by bucket.** `classify_stops.py` regenerates `docs/REPLAY_STOPS_BB2025.md`. A
  bucket closes as a Rust fix, a follower fix, a switch (U1.5) or a named limit with its Java
  line. No per-replay work below a bucket of 3.
  - 2026-12-21/22 (same agent as the U2.1 close): **done.** `docs/REPLAY_STOPS_BB2025.md` was
    regenerated from the finished run: **416 stops; 28 buckets of 3 or more (288 stops), none OPEN**, plus
    128 stops in 111 signatures below the bucket size. By class: R 214 (3.2.x release build), K
    123, T1 22, T2 17, T3 4, T4 35, T5 1. The largest buckets: K3 52, K8 28, catch choice 20 (R),
    R carried from block 14, R Shadowing 14 + 13, R deselect 13, K14 11 + 4, K1 10 + 3. The
    follower fixes D26 / D27 / Pro TRR (f8) closed by the re-follow: 134 of the f4 chunks' 154
    stops in those buckets now reach the whistle. No Rust fix was needed (no Rust tape red from
    the engine); no new switch. New labels and closures:
    - **Catch choice dialog (R 20, plus R-further 2 and 2 below the size): named limit, 3.2.x
      release build.** Since c9f8dc6b4 (08-28, switch DIVING_CATCH_CHOICE) the point asks the
      catching team for its catcher (bb2025 StepCatchScatterThrowIn.java:475,
      DialogPlayerChoiceParameter CATCH), also with one candidate. The replay's server shows no
      dialog, and the 3.2.0 jar went to the whistle on all 20. The D26 regex used to take these
      stops as "follower fix D26".
    - **K1 after a dodging blitz move (3): named limit K1.** Java rolls Foul Appearance on the
      blitz move and again at the block (FoulAppearanceBehaviour :47-73, BlitzBlock :37). After
      the move's dodge, the follower's die release (blitzMoveFoulAppearance) leaves the block
      another die. In 1964380 the tape's last move takes 2 dice (dodge 3, Foul Appearance 3), and
      the block then rolls 4 where the replay has 3.
    - **K14 with no sync at the point's square dialog (4).** StepSwoop :76-82; every replay has a
      swoopDirectionRoll.
    - **Shadowing carry without R (3).** The same move-path limit as the R bucket (2986325bc,
      UtilServerPlayerMove.trimUnsafeMoveStack :238-268); here the 3.2.0 jar stopped no later.
  - 12-15 (same agent): `docs/REPLAY_STOPS_BB2025.md` regenerated from the partial U2.1 run
    (54 stops; the 3.2.0-jar 791-stop table is in git history). A stop where the 3.2.0 jar went
    further is class `R`, the named limit "server is a 3.2.x release build" (31 stops, via
    `scripts/reach_vs_base.py`). Buckets of 3 or more, all closed as named limits:
    - R + N1 Dodge 11: the 0909 point offers the Dodge skill re-roll, b53c68235 bb2025
      StepMoveDodge :489.
    - R + K20 4, and K20 3: the replay's server asks the defender about Dodge on every block;
      Java asks only when there is a choice (mixed StepBlockDodge findDodgeChoice :103-143). A
      follower relaxation was tried and moved none of the 8 stops, so it was reverted.
    - K3 Ball & Chain double injury 3 (UtilServerInjury.dropPlayer :339-342).
    - K8 Sidestep against Grab in a blitz 3 (bb2025 SidestepBehaviour :44-56).

    30 stops in 25 signatures are below the bucket size. Still open: the classification of the
    remaining ~2,046 replays once U2.1's follow finishes.
  - 12-15 evening (U2.2 agent, branch worktree-agent-acae004b029931012), second pass on the
    running U2.1 follow (`classify_stops.py --chunks`, 359 stops so far). No Rust change; all
    are follower fixes in new jars `D:/ffb_scratch/u22/ffb-ai-u22-{0909,1121}-f8.jar` (sources:
    worktrees `D:/ffb_scratch/u22/up_{0909,1121}`, uncommitted, diffs
    `D:/ffb_scratch/u22/u22-{0909,1121}-f8.patch`). Each bucket was re-followed alone:
    - **D26 (N1 Dodge 102, N1 Sure Hands 10, INIT_MOVING / INIT_SELECTING J[dialog] R[] 20).**
      The 0909 point's ReRollService (89c9e67de, ReRollService.java:37-44) fills a null re-roll
      skill. bb2025 StepMoveDodge :445-448 / :489 (Tackle cancels Dodge) and StepPickUp :260
      (Secure the Ball) pass that skill on purpose, and the 3.2.x servers show null. Fix: the
      dialog's skill is compared as null, and a skill-only dialog that the replay never shows is
      answered "no re-roll". The 116 stopped replays: **103 to the whistle**, tapes 116/116 OK in
      Java and Rust.
    - **D27 concede (9).** The server zeroes the currentSpps of a conceding team's players
      (StepInitEndGame.adjustScore -> PlayerResult.clearSpp). Those values come from the roster
      (GameCache :293-296), which the replay start state lacks, so the field is compared out. The
      conceded game's touchdowns then go one player per choice (StepAssignTouchdowns :113-119),
      and the candidate is the player in the next "is awarded a touchdown" report. Result:
      **9/9 to the whistle**.
    - **Pro TRR (3, 1121).** e5011c445 lets the Pro block command carry a composed source
      (StepBlockRoll :126-136). The candidates now include PRO_TRR / PRO_MASCOT(_TRR) /
      PRO_(MASCOT_)DRIVE_BONUS by die. Result: **3/3 to the whistle**.
    - **K14 Swoop (7): named limit.** The follower now answers the point's CLIENT_SWOOP square
      dialog (StepSwoop :76-82). The replay's server instead rolls a direction for each square,
      so the stops move on and none reaches the whistle.
    - **Trimmed move path (no sync INIT_MOVING 4, SHADOWING 8): named limit, 3.2.x release
      build.** 2986325bc trimUnsafeMoveStack (UtilServerPlayerMove :238-268). The 1121
      follower's path continuation was ported to 0909, also after a Shadowing or re-roll answer.
      It moved none of the 8, since each starts at an earlier partial pick.
    - **Named:** K3 (22), K8 (17), K20 (7+), K1 (5), K15 (3), TOUCHBACK 1887697-9 (e571c04ed,
      StepTouchback :112-125). "no sync INIT_SELECTING" (6) has no single cause: each case
      follows an earlier partial pick.
    - Regression check: 10 D26 whistle replays on f8 are still 10/10. Tapes in all runs are OK on
      both sides (126,663 + 14,670 + 22,798 commands).
- [x] **U2.3 Re-cut after a stop.** `ReplayFollower` resumes at the replay's next kick-off (the
  R6.1b start: the state from the replay's syncs, the edition's Kickoff pushed) and writes a
  further tape, so a remaining limit costs a drive, not the rest of the game. Done: the stopped
  replays yield tapes for their later drives, equal in Java and Rust.
  - Done 12-14 ~16:10 (merged): `ReplayFollower --recut` (off by default; `RECUT <id>_k<N>`
    lines after the summary, ignored by every digit-keyed parser). The 20 stopped replays of
    the suite yield 19 later-drive segments, 8 to the whistle; all 39 tapes (20 first-stop + 19
    segments) replay OK in Java and Rust. Five replays have no later kick-off. The three Rust
    divergences it found were one engine bug: **bb2025 Leader registry not ported** (Java
    `GameState.hasLeader` :454-461 reads `activeEffects.leaders`, filled by `StepMasterChef`
    :53-57 and cleared by `StateMechanic.resetLeaderState` :85-92; Rust read the skill on the
    pitch) -- fixed with 5 tests. Gate 10/10, the replay suite 100/100 GREEN without the flag.
    Left: overtime (coin-choice) segments not seen; 11 segment stops are new known-limit
    candidates, unlabelled (U2.2 classifies them). Run: `D:/ffb_scratch/u23_recut2`.
- [x] **U2.4 The `replay` suite rebuilt:** a fixed, seeded random BB2025 sample (not hand-picked)
  that runs in under an hour, in `cert_chain.ps1`. It checks the stop signature of a known-limit
  replay, not only the sync number, and reports commands compared.
  - 12-14 ~13:15: `replay_suite.py sample 100 --seed 2412` drew the suite from the 2,178 in
    `fumbbl_night_20261122` (old hand-picked follow40+follow60 manifest in git history); `write`
    stores each stop's signature (the follower's step / turnMode / dialog / acting player), and
    `check` fails a stop at the right sync with another signature; `check` prints the commands
    both tapes replayed (d22b re-checked: 100/100, 110,375 commands each side) and writes
    `<dir>/verdict.txt`; `--jar` / `--rust` run a frozen pair; `cert_chain.ps1 -suites replay`
    (needs `tape_replay-<name>.exe` frozen with the pair) and `cert_tally.py` (from cert25).
    First run recorded 12-14 ~14:15 (`D:/ffb_scratch/replay_suite_u24`, 3 workers, **56 min**):
    80 whistles, 20 stops at 19 distinct signatures, 0 tape failures, 102,855 commands compared
    each side; the manifest's self-check is 100/100 GREEN. The 20 stops stay `UNLABELLED` until
    U2.2 buckets them. The suite moves to the head oracle with U2.1.

## U3 — BB2020 and BB2016 replays

- [x] **U3.1 Download about 300 BB2020 replays,** once, with the existing downloader, at least
  10 s apart, sequential, from the last months BB2020 was live. The list is frozen in
  `docs/replay_manifest.json`; `scripts/replay_parity_check.py` at model level. Independent of
  the merge; may run during U1.
- [x] **U3.2 bb2020 tapes.** Follower and tapes as for BB2025: tape reds first, then the stop
  buckets. Their servers are older than 3.2.0, so a backward switch is added per bucket worth it
  (review section 4), never up front.
  - 12-14 ~16:30 (merged; U3.1 + U3.2 agent): the 300 frozen as set `bb2020_u31`
    (`replay_parity_check.py --set bb2020_u31`): Rust 300/300, Java 299/300 (1875310: our parser
    lacks `serverRemovePlayer`). 300 tapes: Java OK 300, **Rust OK 295**; follower +2 (prayer
    shuffle picks, Officious Ref victims) takes the whistles 132 -> 234, 64 stops. 7 Rust fixes
    with tests (end-feeding clears the acting player, declaration after enforced timeout,
    Vicious Vines parks, chainsaw foul after a move, feed clears the defender, skipped Raiding
    Party waits, failed Blood Lust owes no discard). Gate 10/10. Left (agent on it): the 5 Rust
    reds (1875006 / 1875186 player-array order; 1875110 / 1875777 end-of-game turn data; 1875295
    Frenzy dice decoration) and the parser handler. Stop buckets (64): Blood Lust no-sync 7,
    prayer + Intensive Training drift 7, Weather Mage info dialog 6, B&C double injury 6, carried
    B&C 4, kick-off prayer 4, ~22 singletons; no backward switch yet (the drift buckets are 7 + 2).
  - 12-14 ~19:30 (merged): the 5 Rust reds fixed -- penalty shootout waits for both coaches'
    confirms (mixed StepPenaltyShootout :46-64, :118-119); Frenzy second block decorates the
    dice for an unused add-block-die skill (bb2020 StepEndBlocking :267-277, bb2025 :275-285);
    bb2020 High Kick never skips (handleHighKick :360-376); zapped frogs unzapped at a
    touchdown (already merged from the U5.1 agent, kept); the server sends the zapped-player list
    with a zap. **Rust 300/300 tapes OK.** U3.1 closed: the parser handles serverRemovePlayer,
    `replay_parity_check.py --set bb2020_u31` DONE (300/300 both sides, states and actions
    identical). Gate 12/12. Left of U3.2: the 64 follower stop buckets (follower gaps and 9
    drift replays), worked with U1.6 / U2.2.
  - 12-15 (U2.1/U2.2/U3.2 agent, branch worktree-agent-acb11b920b8bdd9c7): **closed.** Follower
    fixes (ReplayFollow, harness): Blood Lust kept and Weather Mage information confirm take
    the replay's own dialog-close sync (bb2020 StepBloodLust :74-79, StepWeatherMage :61-64);
    Intensive Training / Wisdom skill-selection candidates (IntensiveTrainingHandler :39-40);
    Bad Habits d3 inverted from the players the prayer adds (BadHabitsHandler :9-11); prayer
    shuffle tries 2,048 -> 8,192. The 66 stopped replays re-followed (`ffb-ai-u21-f1.jar`,
    `D:/ffb_scratch/u21/b20`): 21 now whistle, 9 go further, 35 same, 1 earlier (1875166, now
    a K13). Tapes Java 66/66, **Rust 66/66** OK, 42,564 commands each side, after two Rust
    fixes found by 1875810 (commit 33c442156): StepInitMoving bb2020/bb2016 now sets the pass
    coordinate, catcher, thrower and thrower action for a Hail Mary's CLIENT_PASS (mixed
    StepInitPassing :120-140, bb2016 :118-135; Rust parked in StepInitPassing), and the bb2020
    PassBehaviour Hail Mary hook sets the ball (bomb) moving on every execution
    (PassBehaviour.java:84-93). Tests from those lines; gate 19/19 (10 base cells + goblin /
    undead / khemri x3 editions). Stops: 45 in `docs/REPLAY_STOPS_BB2020.md`; the three
    buckets of 3 or more are named limits (K13 gaze after a failed Blood Lust 8, K3 Ball & Chain
    double injury 6 + carried 4); 27 stops in 24 signatures below the bucket size. No backward
    switch: no drift bucket reaches 3.
- [x] **U3.3 bb2016 tapes.** The 92 on disk (9 in the 2,224, 83 in `sample_strata`). Expect the
  GUI-command split to be missing in bb2016 steps as it was in bb2020 (StepInitSelecting's
  DeclarePlayer arm, `Action::Pushback`).
  - Tapes done (12-14, agent worktree): the 8 red tapes are OK. All **92/92** `bb2016_92` tapes
    and all **92/92** of the deeper `bb2016_92h` set (follower drift D17-D22; cert13 diverges on
    40 of them) replay OK on the new `tape_replay`. Ported from the Java bb2016 classes, each with a
    Java-cited unit test:
    - GUI arms: StepInitSelecting gets DeclarePlayer (:110-121, the server's `gui_declaration`
      sends it for bb2016), BlockKind (:152-160), FoulWithChainsaw and ThrowTeamMateCommand
      (:208-227). StepInitMoving gets ChangePlayerAction, ThrowTeamMateCommand and BlockKind.
      StepInitBlocking gets BlockKind and ChangePlayerAction. StepInitFouling gets
      FoulWithChainsaw, ChangePlayerAction and EndPlayerAction. StepInitThrowTeamMate gets
      ThrowTeamMateCommand and ChangePlayerAction. StepEndMoving now redirects the GUI forms
      (BlockKind, FoulWithChainsaw, ThrowTeamMateCommand).
    - CLIENT_PASS keeps a declared THROW_BOMB or HAIL_MARY_BOMB (:185-191).
    - Dialogs that name the answering coach (`bot::addressee`): Side Step, Stand Firm and Grab
      skill use; Tentacles, Shadowing and Diving Tackle player choice; Followup choice and Fend
      (:140-141, :163); StepPushback's hideDialog (:143). The pushback squares go on the field
      before the hooks (:150-175).
    - Skill re-rolls (Dodge, Sure Feet, Sure Hands) are offered in any turn mode
      (`UtilCards.getUnusedRerollSource`, no turn-mode guard), so a Blitz kick-off dodge works.
    - StepEndBlocking sets goingForIt before the multiple-block branch (:120-125).
    - bb2016 leap squares use 7 - AG (AgilityMechanic.minimumRollJump).
    - The zap makes the bb2016 frog (5/1/4/0/4, GameMechanic.zappedPlayerStats), and an injured
      frog is BADLY_HURT with no casualty roll (bb2016 RollMechanic :44-46).
  - Follower stops (decided 12-14, recorded): after D17-D22 the 92 stop at a median sync of 46
    (SETUP 13, KICKOFF kick 21, select 8, block die 7, receive 7). They are the 2011-era server's
    protocol and rules (a kickOffResult dialog, Leader / Cheering Fans re-roll timing, "" written
    for null): named limits of the old replays, not drifts to add. Every tape the follower writes
    replays OK in both engines, which is what U3.3 certifies.
  - Also found and ported: bb2020/bb2025 `interpretCasualtyRollAndAddModifiers` returns
    BADLY_HURT for a ZappedPlayer (bb2020 RollMechanic :110-112, bb2025 :145-147); a test each.
  - Merge note: U6.2 had also shown the Side Step / Stand Firm / Grab dialog from StepPushback;
    with U3.3 showing it from the behaviour (where Java does) it was counted twice, so the
    StepPushback copy was removed.
- [x] **U3.4** The `replay` suite gets a bb2020 and a bb2016 section.
  - 12-15 ~02:10 closed: cert26's replay suite ran green on the old manifest (100/100, 0
    regressions, 102,855 commands each side); the three-edition manifest (bb2025 100 + bb2020 30
    + bb2016 20) is now `docs/replay_suite.json`, so cert27 runs all three sections.
  - 12-14 ~22:55: `replay_suite.py section <edition> <n> --seed S` (per-entry path + edition,
    per-section verdict line, `--manifest`). Decided sizes: bb2020 30 of the 300 (`bb2020_u31`),
    bb2016 20 of the 92 (`bb2016_92h` ids; 91 eligible: one is already in the bb2025 sample,
    which was drawn from a directory that mixes editions), seed 2412. Drawn into a draft
    manifest (D:/ffb_scratch/u34_replay_suite.json) and recorded on the cert26 pair; it replaces
    docs/replay_suite.json after cert26's replay suite has run (the chain reads that file).
  - 12-14 ~23:25 recorded (D:/ffb_scratch/u34_rec, 2 workers, 14 min): bb2020 22 whistles + 8
    stops, bb2016 20 stops (median ~40 syncs, the 2011-era limits U3.3 named), 0 tape failures,
    29,118 commands each side; re-check 50/50 GREEN. The follower also ends a replay with
    `STOP sync N after ...` (bb2020 1875345): the suite's parser now reads it (checked: the
    recorded bb2025 run parses identically, 100/100). Left: swap the manifest in after cert26's
    replay suite; the 28 new stops stay UNLABELLED until U2.2 / U3.2 bucket them.

## U4 — One census over all evidence

- [x] **U4.1** A census from the newest certification, the skill suite, the options suite and
  the tapes, per edition: step ids with a denominator (the edition's dispatch table in
  `driver.rs`), report kinds, dice kinds, dialogs (the per-prompt counter R1.1 left open),
  client-command kinds, inducements, prayers, stars.
  - Done 2026-12-15 (agent): `docs/CENSUS.md` from cert27 (`python -I scripts/census.py cert27`,
    24 min, `D:/ffb_scratch/census_cert27.json`); `docs/NEVER_REACHED.md` carried forward, every
    zero classified. Fixes to `census.py`: (1) the Rust events were never read (the lines' keys are
    sorted, `type` is not first; the regex matched nothing), so roll events and engine prayers were
    all zeros -- now parsed as JSON; (2) the mirror, bias, cross and star suites' per-game logs
    (`D:/ffb_star/{mirror,bias,cross}_<cert>`, `D:/ffb_star/<cert>`; green = the seeds of a strict
    sweep line) are read like skill / options: ~8,700 more green games; (3) dialogs from the U6.2
    `decision` lines, denominator = the DialogIds the Java server builds a parameter for in the
    edition (`dialog_registry`: `new Dialog<X>Parameter(` sites by @RulesCollection; bb2016 32,
    bb2020 45, bb2025 46 of 84; 23 ids are client-only); (4) tapes: the cert's own replay suite
    (`D:/ffb_replay_suite/<cert>`, all three sections), the bb2020 300 (`bb2020_u31`; U3.2's final
    Rust log 295 OK + its 5 reds, OK on `tape_replay-cert27`, `D:/ffb_scratch/u41_bb2020_reds_cert27.txt`)
    and d22b's other 100 bb2025 replays, each replay counted once; (5) step ids: cert27 ran no
    client-view suite, the only source of Rust step run counts (the engine logs keep the Java stack
    at activation decisions only: the Select sequence), so 28/37/37 reached was a missing source;
    the census now takes the step counts alone from the newest complete views (cert24) and says so.
    Zeros per edition (bb2016 / bb2020 / bb2025), before -> after: step ids 92/137/141 -> 9/15/12;
    report kinds 13/31/36 -> 13/18/24; roll events 33/44/46 -> 5/6/6; dialogs unmeasured ->
    11/14/14; client commands 41/unmeasured/27 -> 41/25/27; inducements 1/unmeasured/10 -> 1/4/8;
    prayers -/16/2 -> -/0/0; stars 0/0/0. Unit-test-only (c) for the certificate: bb2016 7, bb2020
    10, bb2025 7.
  - 12-14 ~12:05: `scripts/census.py <cert>` (stdlib, 106 s cold) -> `docs/CENSUS.md` +
    `D:/ffb_scratch/census_cert24.json`, run on cert24 (green games only) + the replay-suite,
    bb2016 and bc8 tapes. Zeros per edition listed in CENSUS.md (e.g. bb2025: 28 step ids, 41
    report kinds, 9 roll events, 25 client commands, 5 inducements, 2 prayers, 1 star).
    Left: (a) dialogs are unmeasured -- cert24's logs carry `dialog: None`; U6.2's `decision`
    lines supply them from cert25 on; (b) bb2020 client commands / inducements need the bb2020
    tapes (U3.2); (c) the step denominator is the same 194 StepIds for every edition because
    `make_step_for` builds them all: U4.2 must divide by the steps Java REGISTERS per edition
    (many bb2016 zeros, e.g. Prayer, Punt, are not bb2016 steps at all). Rerun on cert25.
- [x] **U4.2** `docs/NEVER_REACHED.md` regenerated from it. Every zero is Java-proved unreachable
  or fielded; what rests on a unit test alone is a count per edition in the certificate.
  - Done 12-14 ~13:40 (agent, merged): `census.py` divides by the steps Java's StepFactory
    registers per edition (StepFactory.java:93-118, Scanner.java:145-169): **bb2016 120, bb2020
    174, bb2025 178** step ids (74 / 20 / 16 listed apart as not in the edition); roll events 34
    / 44 / 46. NEVER_REACHED.md classifies every zero: a Java-proved unreachable, f fielded but
    not countable, b reachable not fielded, c unit test only (each test named and checked).
    **Unit-test-only counts for the certificate: bb2016 23, bb2020 32, bb2025 32.** The b rows
    go to U4.3 (purchase cell with coverage bias, a bb2016 cards cell, agent rules under the
    bias, squads, tapes). Found: the bb2025 prayer data id was upstream's later
    `BLESSING_OF_NUFFLE`, fixed to the oracle's `BLESSED_STATUE_OF_NUFFLE` (only the census
    reads that file).
  - **Decided (12-14, the agent's open question):** U4.3 may add skill / option squads
    (`data/teams_skills`, e.g. a bb2016 Kick Team-Mate carrier, a bb2020 Stab + Multiple Block
    player, Piling On / Weeping Dagger carriers), because squads are how the skill suite fields
    a skill and each new squad runs at the suite's fixed 10 seeds. The hand-drafted parity
    teams (`data/teams`) stay as drafted.
- [x] **U4.3** A mechanic with no cell at all (bb2025 `trapDoor`, `throwAtPlayer`,
  `skillWasted`, `passBlock`, Look Into My Eyes; bb2020 `passBlock`, Weeping Dagger, the
  Incorporeal dodge; whatever U4.1 still shows) gets an options-suite cell with coverage bias,
  inside the suite's size.
  - Done 12-14 ~16:15 (merged): 11 new options cells (`options_gate.py COVERAGE_CELLS`, 10
    seeds each: purchase ×3 editions with cash + bias, buyRookies, buy+sameStar ×3, bb2016
    cards, lookIntoMyEyes, pileDriver ×2, allowKtmReroll on a KTM squad, prayers ×2,
    stabMultipleBlock), all ok; two squads (`bb2016 ogre_ktm_sk`, `bb2020 dark_elf_stabmb_sk`,
    118 squads in the tally from cert25); bias-gated agent rules both sides (Look Into My Eyes,
    Bribes; bb2016 KTM sent as KickTeamMate, never fielded before). 11 Rust engine fixes, each
    with a Java-cited test (bb2016 buy/kick dialogs, bb2020 multi-block dialogs, Shadowing
    descriptions, doubleHiredStaff report, Piling On dialog, Intensive Training conflicts, Belt
    of Invulnerability armour modifiers, bb2016 KTM dice, bb2016 diving catch dialog, prayer
    roll order = Java HashMap order, bb2020 stab double report). Gate 10/10.
    Left as reached-but-not-fielded (class b in `NEVER_REACHED.md`, no further cell at the
    fixed size): Look Into My Eyes (Boa never next to the carrier), ReportStabInjury (1 game of
    20), star rows (Count Luthor, Skrull, Gretchen), bb2016 animosity, passBlock. Java-proved
    unreachable: bb2020 pilingOn (`eligible()` false), bb2020 weepingDaggerRoll. The cells
    re-run on the final build in cert25's options suite.

## U5 — Off-policy sets

- [x] **U5.1 The BC set to done** (closed 2026-12-22: cert40 1,000 / 1,000, last entry) (what R9.1 leaves open): no `unencoded` decision; the
  folded-path `turn_started` red fixed with a Java-derived test; reports, events and the stack in
  the tape verdict (`scripts/bc_set.py`, `tape_replay`, Java `TapeReplay`); the two unchecked
  kinds of decision checked or listed; the `bc` line inside ALL GREEN; then the 1,000 games.
  - 12-14 ~14:40 (agent, merged): (1) the model's last decisions without a command now encode
    (multi-block re-roll, weather, pick-up choice, punt / punt to crowd, the bb2025 Diving Catch
    declaration); test `the_last_model_decisions_are_client_commands`; the rest the model never
    emits. (2) the folded `turn_started` red was fixed in round 3 (d1c45d6b1). (3) the tape
    verdict compares STATES (hash, dice, stack digest per line), REPORTS and EVENTS between the
    Java and Rust replays (`tape_replay --compare`, `TapeReplay` writes `java_states.txt` /
    `java_reports.jsonl`, `bc_set.py --reverdict`); it found and fixed three Rust differences
    (stack labels named as Java's IStepLabel; the server path dropping `driver.apply` events;
    BreatheFire / Chainsaw / ProjectileVomit / Chomp declarations parking in StepInitSelecting).
    (4) `check:false` lines are checked between the two replays. (5) `cert_tally.py` counts a bc
    game green only with `compare="SAME ..."`. Re-verdict: bc9 19/20, bc8 13/20; every RED
    compare is one Rust difference: bb2025 StepEndTurn pushes the next sequence after the
    argue-the-call / bribes / star dialogs, Java before (:302-413 v :428-471) -- agent porting
    it with the vampire + negatrait gates. bc10 (running on the older binaries) gets
    `--reverdict` after the rebuild; then the 1,000.
  - 12-14 ~16:00: StepEndTurn push order ported in all three editions (bb2025 :302-424,
    bb2020 :299-419, bb2016 :187-367; 2 tests each), merged. Re-verdict bc9 20/20, bc8 18/20:
    6 of 7 evidence seeds SAME; s1198790 now stops on a hidden report difference (turnEnd
    `unzapArray` written as ids, Java the full player); s1198747 is a live-tape divergence in
    both engines. Gate 18/22 ok; the 4 reds (goblin / chaos_dwarf, bb2025 + bb2020) are ACTIONS
    only, pre-existing on the base exe: Rust dialogs lack Java fields (Ball & Chain TRR
    defaultValueKey/menuProperty, Breathe Fire messageArray, Shadowing descriptions). Agent on
    both; both must be green before cert25.
  - 12-14 ~17:00 (merged): turnEnd `unzapArray` writes the whole player (`ReportTurnEnd`
    :126-130); bb2016 / bb2020 `StepEndTurn` now unzap at all (they never did). Re-roll dialogs
    carry `menuProperty` / `defaultValueKey` / `messageArray` (`UtilServerReRoll` :69-89; Ball &
    Chain, Breathe Fire); Always Hungry's escape re-roll names the thrown player (found by the
    gate). Gate 12/12 incl. goblin / chaos_dwarf ACTIONS; bc8 re-verdict 19/20 with s1198790
    SAME (s1198747 is the live-tape drift both engines share). U5.1's compare reds are all
    closed; next: bc10 `--reverdict` on the rebuilt binaries, then the 1,000.
  - 12-14 ~19:05: bc10 re-verdict (full compare) 93/100; the 7 reds were two Rust bugs, fixed
    and merged: a waiting Swarming step is also the stack top (Java `pushCurrentStepOnStack`,
    bb2025 StepSwarming :164 / :196, bb2020 / bb2016 SwarmingBehaviour), and Fireball against
    Iron Hard Skin (InjuryTypeFireball :37-38 via `specialEffectArmourModifiers`). Re-verdict on
    the fix: **bc10 100/100 GREEN** with states, reports and events SAME. Gate 10 cells +
    snotling ×2 ok. The 1,000-game set runs on cert25's frozen binaries.
  - 12-14 ~23:30 (merged into cert13): the 1,000-game set's 7 reds in its first ~230 games all
    fixed, each repro SAME: StepPickMeUp events, multi-block ordered push and the server's 3.2.0
    revision default (earlier), StepEndBlocking clears the target selection before the move-on
    decorations (bb2025 :400-404), StepEndBlocking keeps BLOCKED players through end turn /
    action (:217-225), `clientSwoop` encoded by the BC client, the stack digest names a step by
    its Java constant (`multiblockfork`). The cert26 star / skill reds were fixed in the same
    round: a skill re-roll alone raises the re-roll dialog with an empty bank (UtilServerReRoll
    :43-53, bb2020 RollMechanic :255-266), the modifying skill rides on the dialog (bb2020 GFI,
    jump, pass, Hail Mary), Working in Tandem needs a marking partner, block strength counts the
    attacker's own assists on a shared square (`findBlockStrength` on players), a saved fumble
    offers the re-roll as no fumble (StepPass :236/:249/:252). Each with a Java-cited test (the
    agent argued fail-without-fix from the asserted values, not by a fix-off run). The set keeps
    running on cert25 as a bug finder; its certificate run is on the next frozen pair.
  - 12-15 ~00:40 (merged): 6 more reds to game ~280. Four (s1216808, s1218251, s1221438,
    s1223761) are GREEN on the head already. Two were live-only (both replays agreed, the live
    server differed) -- bugs in the BC bot path of `ffb-server/src/bot.rs`: a Kick / Throw
    Team-Mate declaration was folded live (rolled Bone Head at once) where Java parks it
    (bb2025 StepInitSelecting :132-138), and a parked Punt reached StepInitSelecting as the bot's
    own action instead of the server's reading of its command (PUNT is forceDispatch,
    PlayerAction :123-125). Fix: TTM / KTM park live; `server_view` hands the engine what the
    server decodes from the taped command; 2 tests. s1198747 (bc8) was a tape recorded before
    0f8bb09b0; a fresh game is GREEN. All three repros GREEN.
  - 12-15 ~15:00 (agent): the 1,000-game set on cert25 ended 955 GREEN / 45 RED. Each red seed
    played fresh on the frozen cert29 binaries (`bc_set.py --repro`, `D:/ffb_scratch/bc_u51r/
    c29_repro/verdicts.txt`): **38 GREEN** (fixed already), 7 red. Six were four kinds, fixed with
    a Java-cited test each (fail without the fix seen), and GREEN on the fix build
    (`D:/ffb_scratch/bc_u51r/fix_repro/verdicts.txt`, 6/6 SAME):
    (1) unencoded `UseReRollForTarget` (s1271975): the BC wire encodes CLIENT_USE_RE_ROLL_FOR_TARGET
    (DialogReRollForTargetsHandler :47; the action by its Java name, the skill's class name,
    ReRolledAction :20-23), and the server reads `reRolledAction` / `reRollSource` back to the
    engine's names (StepFoulAppearanceMultiple :80 compared the raw Java string before);
    `a_re_roll_for_target_is_the_clients_command`. (2) Intensive Training's "gains Claw" for
    Java's "gains Claws" (s1248082): the ruleset's skill name (IntensiveTrainingHandler :50,
    mixed Claws.java:22); `the_gains_event_names_the_rulesets_skill`. (3) a Getting Even d6 Java
    never rolls (s1233359, s1246588): a Hatred value names several keywords split on ';'
    ("orc;elf", bb2025 Hatred.Evaluator.map :81-84) and StepApothecary :364-367 removes each;
    `a_hatred_value_naming_several_keywords_removes_each`. (4) the move after a Quick Foul
    (s1245977, s1248804): bb2025 StepInitSelecting now parks on the move window as Java's start
    waits (:446-452, CLIENT_MOVE dispatches :195-205) instead of dispatching MOVE at once
    (stack digest: Java initselecting, Rust initmoving); `the_move_after_foul_continuation_keeps_an_
    unfouled_player_acting` (the bb2020 Sneaky Git twin is unchanged). The seventh, s1248363
    (`unfinished`), is the model's own loop: it ends the setup 190 times with its Team Captain in
    the reserves, which bb2025 SetupMechanic :73-75 / :116-117 refuses each time (stuck again on
    cert29; stopped after the bot's "stuck on TeamSetup"); no engine or harness difference.
    `cargo test --workspace` green. Gate (`--mask 0x1F --n 3`, worktree jar, `D:/ffb_scratch/
    gate_bc`): **22/22** -- the 10 base cells, goblin / khemri / chaos_dwarf in all three
    editions (vampire is in the base) and the bb2025 Quick Foul squads skaven_sk / dark_elf_sk /
    black_orc_sk; parity, reports, events and stack identical.
  - 12-15 ~18:00 (agent): the certificate run on cert30 (`D:/ffb_bcset/cert30`) had 3 reds in its
    first ~100 games, all `replay` (Java's replay left the live tape, Rust's followed it). Three
    causes, each fixed with a Java-cited test (seen failing without the fix):
    (1) s1291122, a Multiple Block casualty's apothecary: the BC client sent CLIENT_USE_APOTHECARY
    without the injured player's state; bb2025 StepApothecaryMultiple :220-225 takes it only for
    the injury whose player, serious injury AND state it names, else asks again (:251-254), where
    the live Rust game moved on. `bot_wire` now sends what the Java client's DialogUseApothecaries
    button sends (the description's state and serious injury, :137 / :148-153, handler :77-85),
    and "No Apothecaries" as CLIENT_USE_APOTHECARIES with no description (handler :86-87; it went
    as a CLIENT_CONFIRM the step ignores); `a_multiple_block_apothecary_answer_names_the_injured_
    state`. Left as is: the Rust engine's step does not compare state / serious injury (its
    `Action::UseApothecary` carries neither), and the GUI's single-casualty form sends no serious
    injury (handler :66-76), which Java then refuses for a casualty -- the BC client sends it.
    (2) s1292213, a Ball & Chain attacker's Skull: bb2025 `DropPlayerCommand` inlined the chain
    injury and returned, skipping the rest of `UtilServerInjury.dropPlayer` (ball handling and
    `updateMoveSquares` :392), so the Fanatic's move squares stayed on the field; it now calls
    `drop_player_rng` as Java's :32-35 calls dropPlayer; `a_ball_and_chain_drop_still_redoes_the_
    move_squares`. (3) s1292054, an Animosity roll on a Dump-Off: AnimosityBehaviour (bb2025 /
    bb2020 :58 / :71, bb2016 :96 / :109) marks the skill used on and reports the roll for the
    ACTING player, Rust used the thrower (the blocked defender on a Dump-Off); the re-roll offer
    is the thrower's PLAYER overload (:64-65 / :102-103), Rust asked for the acting player;
    `the_animosity_roll_marks_the_acting_player_not_the_thrower`. All three repros GREEN on the
    fix build (`bc_set.py --repro`, states / reports / events SAME); no newer red in the set's
    first 124 games. `cargo test --workspace` green. Gate (`--mask 0x1F --n 3`, worktree jar,
    `D:/ffb_scratch/gate_bc30`): **21/21** -- the 10 base cells, goblin / khemri / chaos_dwarf in
    all three editions, underworld bb2025 / bb2020 (Animosity).
  - 12-15 ~22:45 (agent, worktree commit 81cc80712): the cert30 set's reds to game 281 (cert30
    binaries 992b324a1; repros on the worktree head with `bc_set.py --repro`,
    `D:/ffb_scratch/bc30agent/{fix,port,stall}_repro/verdicts.txt`, cert32 jar). The three reds fixed in
    a4249295c (s1291122, s1292054, s1292213) are SAME on the head. The rest were three causes:
    (1) **engine**, s1300635 (`compare`, report 851): bb2025 StepInitScatterPlayer :306-307 takes
    Lethal Flight's SPP only if `thrownPlayer.hasUsableSkillProperty(grantsSppWhenHittingOpponentOnTtm,
    oldPlayerState)`, which Player.java:368-370 makes `hasSkillProperty && state.isStanding() &&
    !state.isDistracted()` on the state before the throw (StepInitThrowTeamMate :161/:165). Rust
    asked `has_unused_skill_with_property` and ignored the state, so a hired star thrown while
    prone landed on an opponent as `ttmHitPlayerForSpp` with itself as attacker and the Lethal
    Flight armour modifier, where Java reports `ttmHitPlayer` with none (:324-327). Test
    `lethal_flight_counts_only_for_a_player_thrown_while_standing` (seen failing without the fix).
    (2) **BC client gap**, s1293187 (`unfinished` after 3,600 s at command 95; an engine stall
    shared by both engines, not a model loop): a Treeman's THROW_TEAM_MATE_MOVE failed Take Root on
    its first square, the model declined the re-roll, `cancelPlayerAction` made the action
    THROW_TEAM_MATE and StepEndMoving pushed the throw with no thrown player. bb2025
    StepInitThrowTeamMate waits there for the coach's click or deselect and shows no dialog, so the
    engine raised no prompt and both bots waited for the game's hour. The acting bot now deselects
    (`BotSeat::unprompted_throw_team_mate`; CLIENT_ACTING_PLAYER(null) -> endPlayerAction, Java
    :114-122; ParityRunner deselects in the same spot); test
    `a_throw_team_mate_waiting_without_a_thrown_player_is_deselected_by_the_acting_bot` (seen
    failing without it). The repro plays to the end, SAME. The model has no decision for this
    spot; a scripted deselect is how the set judges it. Two more of the kind, the same Treeman
    (player 18481584): s1310202 (`unfinished commands=814`, re-roll declined at 813) and s1313343
    (still hanging at command 629 at 22:40, Take Root failed with no re-roll to offer); both GREEN
    on the head, the bot's deselect at the stall line. The two hour-long stalls held both set
    workers, which is why the set slowed after 21:30.
    (3) **harness**, s1308339 / 1308367 / 1308390 / 1308415 / 1308437 / 1308455 / 1308466
    (`unfinished commands=0` / `nogame`, 21:07): another process held the set's first port 22400
    (a `--repro` on the default port), the game's server panicked on the bind and its bots joined
    the other server. No game was played; all seven played on the head are GREEN. `bc_set.py`: a
    `--repro` now takes a free port, and a server that cannot bind replays the same seed (5 tries,
    30 s apart). These seven are not reds of the set; re-judge them as not played.
    Of 281 judged: 269 GREEN, 12 red = 3 fixed in a4249295c + 1 engine (s1300635) + 2 BC-client
    stalls (s1293187, s1310202; s1313343 will be the third) + 7 not played (port); all 12 GREEN on
    the head. `cargo test --workspace` green (16,925 passed). Gate (`--mask 0x1F --n 3`, cert32
    jar, `D:/ffb_scratch/gate_bc30b`): **12/12** -- the 10 base cells (human / vampire / ogre x3,
    bb2025 dwarf:elf) plus bb2025 halfling and goblin (TTM, Take Root); parity, reports, events and
    stack identical.
  - 12-16 (agent, worktree commits c1c3e8342 + 9c85a331e): two cert34 BC reds (binaries at cert13
    0bd1db8de). (1) **BC bot**, s1320331 (`unfinished commands=207`): not a stall in the engine. At
    the first setup the formation policy (ml/setup_bc) placed eleven Humans and skipped the Team
    Captain; bb2025 SetupMechanic :73-75 / :116-118 refuses ("Your Team Captain is in reserves.",
    same in Rust), the scripted setup that takes over places nobody on a full field and confirms
    again: 190 refused `clientEndTurn`s, then the bot's "stuck on TeamSetup" and the 1,200 s
    timeout. Same shape as s1248363 (cert25, left open then). `ModelAgent::setup` now swaps each
    `needsToBeSetUp` reserve the formation skips into the last placement of a player that need not
    be set up (same square, so line / wide-zone / field counts stay the policy's), on a full field
    only (short of eleven the refusal hands over to the scripted setup, whose must-field gate fields
    the captain); test `a_full_formation_without_the_team_captain_takes_the_captain_in` (seen
    failing without it). Repro GREEN (`D:/ffb_scratch/agentbc34_captain_repro`, SAME 892 states).
    (2) **engine**, s1322062 (`replay`, STATES differ at line 779): a standing-up Imperial Noble
    with Jump Up and Pro blocked, failed the Jump Up roll (1 v 2+) with the team re-rolls spent
    (r -2). Rust offered a re-roll (Pro), Java went on to the end of the action. Mixed
    JumpUpBehaviour asks for the re-roll (:79-81) BEFORE `markSkillUsed` (:90); Rust marked Jump
    Up used first, so `hasActedIgnoringNegativeTraits` held and bb2025 SkillMechanic.eligibleForPro
    (:35) let Pro in. The mark now comes after the question on every branch; test
    `a_failed_jump_up_offers_no_pro_re_roll_to_a_player_standing_up` (seen failing without it, the
    exact live offer). Repro GREEN (`D:/ffb_scratch/agentbc34_jumpup_repro`, the same Jump Up at
    778, SAME 887 states). Not touched: the 1121 bb2025 Jump Up flow (`execute_hook_1121`) also
    marks before its modifier-choice question; its Java class is not in `ffb-java/`.
    `cargo test --workspace` green (16,941). Gate (`--mask 0x1F --n 3`): **11/11 at base**
    (cert34 jar, `D:/ffb_scratch/gate_agentbc34_base`) and **11/11 at u14head** (cert34h jar,
    `D:/ffb_scratch/gate_agentbc34_head`) -- the 10 base cells plus bb2025 imperial_nobility (Pro +
    Jump Up); parity, reports, events and stack identical.
  - 12-16 (agent): the 1121 Jump Up flow left open above already matches Java, so nothing changed.
    `execute_hook_1121` ports 1121 `server/skillbehaviour/bb2025/JumpUpBehaviour.java`
    (`D:/ffb_scratch/u21/up_1121`). That class marks the skill used at :66
    (`actingPlayer.markSkillUsed(skill)`), right after the roll and report (:57-65) and BEFORE the
    ReRollService question (:75-79). The head file (`D:/ffb_scratch/u14_head`) is the same byte for
    byte. Rust marks at :243 and asks at :254, the same order. Only the pre-1121 mixed class asks
    first (:79-81 then :90), and today's fix covers that one. Code and tests unchanged, no gates run.
  - 12-16 (agent, branch worktree-agent-a8a1fe73d95599e0e, commit d807e627d): **engine**, cert35
    s1322284 (`replay`, Java DIVERGED before command 33 after 13 dice; binaries cert13 1ac83d8cb).
    The first turn after a Cheering Fans tie (both teams +1 assist): the away Ball & Chain (ST 7)
    starts its move at 13,7 next to its own ST 7 team-mate at 13,8. The only differing field
    of the state is that team-mate's dice decoration: Java 2, Rust 1. Java
    ServerUtilBlock.updateDiceDecorations :67-71 decorates a `canBlockSameTeamPlayer` attacker's
    team-mates through the SAME addDiceDecorations (:90-122), so the count goes through
    findNrOfBlockDice :146 -> bb2025 RollMechanic.getTotalAttackerStrength :565-578 (the acting
    team's Cheering Fans assist; Horns; needsNoDiceDecorations, addBlockDie and the block kind as
    for opponents). Rust had a separate team-mate loop with the bare findBlockStrength. Now one
    loop over the opponents then the team-mates, `same_team` passed to `find_nr_of_block_dice`
    (Java :164-167). Test `a_ball_and_chain_team_mate_decoration_counts_the_cheering_fans_assist`
    (seen failing without the fix: 1 where 2). Found by dumping both states at line 33
    (`FFB_TAPE_DUMP_AT=33 tape_replay`) and diffing the fields. Repro GREEN
    (`D:/ffb_scratch/agentbc35_repro/bc35_repro`, cert35 jar: 1024 commands, SAME states=1025
    reports=857 events=1378). `cargo test --workspace` green (16,946). Gate (`--mask 0x1F --n 3`,
    fresh seeds): **13/13 at base** (cert35 jar, `D:/ffb_scratch/gate_agentbc35_base`) and **13/13
    at u14head** (cert35h jar, `D:/ffb_scratch/gate_agentbc35_head`) -- the 10 base cells plus
    goblin in all three editions (Ball & Chain); parity, reports, events and stack identical.
  - 12-16 (agent, worktree commit 96b9f6af8): **BC bot**, cert35 s1323165 (`replay`, both
    replays agree, the live tape differs before command 795; binaries cert13 1ac83d8cb). A
    Shadowing player followed the passer (bb2025 StepShadowing :90 sets `defenderId` to it), the
    pass block then let it declare a MOVE (command 794). `FFB_TAPE_DUMP_AT=795` on the repro: the
    only differing field is the game defender (live `-`, replays `a07`). The replays take the
    server's CLIENT_ACTING_PLAYER(MOVE) as `Action::DeclarePlayer`, which leaves the defender as
    Java's StepInitSelecting :107-142 does; the live bot handed the engine its folded
    `ActivatePlayer`, whose no-target branch clears `game.defender_id`. `bot::server_view` now
    also turns a plain MOVE declaration into what the server reads from its command; test
    `a_plain_move_declaration_goes_as_the_server_reads_it_and_keeps_the_defender` (fails without
    the fix: `server_view` returned None for the move). Repro GREEN
    (`D:/ffb_scratch/agentbc1323165/fix_repro`, cert35 jar: 940 commands, SAME states=941
    reports=760 events=1333). `cargo test --workspace` green (16,952). Engine unchanged, so no
    gate. Left as is: the fold's ActivatePlayer(MOVE) still clears the defender in the engine
    (only the ParityRunner-mirrored agent path uses it now).
  - 12-16 (agent, worktree commit 667eb392a): **engine**, the fold left open above. Java's harness
    declares a plain MOVE as `ClientCommandActingPlayer(pid, MOVE, false)` alone (ParityRunner
    :1325 random path, :1048 heuristic path), the same command the server reads. StepInitSelecting
    CLIENT_ACTING_PLAYER (bb2025 :107-142, bb2020 :102-139; bb2016 the same shape) and executeStep
    never set `defenderId`; in the whole Java StepInitSelecting no line does (it only publishes
    BLOCK/FOUL_DEFENDER_ID). So a defender StepShadowing left (bb2025 :90, bb2020 :87) survives
    the declaration in every edition. Rust bb2020 and bb2025 cleared it in the fold's no-target
    branch before the plain-MOVE park; now the plain MOVE (no fired declaration, no Shot to
    Nothing) skips the clear. Nothing downstream reads it as a folded target for MOVE (execute_step
    publishes none for a MOVE dispatch). The bb2016 fold never touched it. The other no-target
    branches (ball actions, BLITZ, the bridged skill declarations) keep their clear: there
    `game.defender_id` is the folded-target channel execute_step reads. Tests
    `a_plain_move_declaration_keeps_the_defender` in both editions (seen failing without the fix:
    `None` where `p1`). `cargo test --workspace` green (16,965). Gate (`--mask 0x1F --n 3`, fresh
    seeds): **25/25 at base** (cert36 jar, `D:/ffb_scratch/gate_agentfoldmove_base`, seeds
    1323292-1323372) and **25/25 at u14head** (cert36h jar, `D:/ffb_scratch/gate_agentfoldmove_head`,
    1323373-1323451) -- the 10 base cells, goblin / khemri / undead / chaos_dwarf in all three
    editions, and the Shadowing cells bb2025 lizardman / dark_elf and bb2020 lizardman (Shadowing
    reports in all three bb2025 lizardman games); parity, reports, events and stack identical. The
    BC bot's `server_view` route for the plain MOVE (96b9f6af8) is now redundant but harmless.
  - 12-16 (agent, branch worktree-agent-a82a82b914f050960): **engine + BC bot**, cert36 s1323272
    (`replay`, Java DIVERGED before command 496, 226 dice where the tape has 233; binaries cert13
    441aa1940). End of the first half: the away goblins argued for three Secret Weapons with a
    Biased Referee (+1); one argue was a natural 1, kept from the ban by the +1, so bb2025
    StepEndTurn.reRollArgueFailures (:561-565) asked DialogBriberyAndCorruptionParameter. The bot
    declined it with CLIENT_CONFIRM (command 494; the fallback agent's `Acknowledge`, RandomAgent's answer for this prompt, which
    `bot_wire` sends as clientConfirm). Java's handleCommand (:159-213) has no CLIENT_CONFIRM case:
    unhandled, the dialog stays, and after the bribes (495, 2 dice) `reRollArgueFailures` asks
    again, so the half's KO recovery and kick-off (7 more dice) never came. Rust's StepEndTurn
    took `Acknowledge` as a decline, an arm with no Java line. Found from the streams' first
    differing state (line 496: Java's stack still `endturn`, Rust's at the setup) and
    `FFB_TAPE_TRACE` / `FFB_ET_TRACE` on TapeReplay (`ones=1` after 494 and 495). Fixes: the
    `Acknowledge` arm is gone from bb2025 / bb2020 / bb2016 StepEndTurn (Java bb2020 :165-217 the
    same); `bot_wire` sends the Java client's answer, CLIENT_USE_RE_ROLL(ARGUE_THE_CALL, the
    BRIBERY_AND_CORRUPTION source or null) (DialogBriberyAndCorruptionHandler :40; an accepted
    re-roll went as "Team ReRoll" with no action before); RandomAgent / UniformAgent decline with
    `UseReRoll(false)` (0 RNG, the same decline as before). Tests
    `a_confirm_leaves_the_bribery_and_corruption_question_open` (engine) and
    `a_bribery_and_corruption_answer_is_the_argue_re_roll_command` (wire). Left open: the Java
    harness's RandomStrategy :532-535 (ParityRunner's B&C answer) sends `sendUseReRoll(null, null)`,
    which Java ignores the same way (needs ARGUE_THE_CALL, as ScriptedStrategy :576-577); not
    changed here, no jar may be built in-repo during a cert.
    The engine test was seen failing with the old arm put back (NextStep where Continue). Code
    commit e130735e7. Repro GREEN (`D:/ffb_scratch/agentbc1323272/fix_repro`, cert36 jar: 957
    commands, SAME states=958 reports=795 events=1347; command 494 is now clientUseReRoll(Argue
    the Call, null), and a second B&C decline at 707 replays the same on both engines).
    `cargo test --workspace` green (16,965). Gate (`--mask 0x1F --n 3`, fresh seeds): **13/13 at
    base** (cert36 jar, `D:/ffb_scratch/gate_agentbc36_base`) and **13/13 at u14head** (cert36h
    jar, `D:/ffb_scratch/gate_agentbc36_head`) -- the 10 base cells plus goblin in all three
    editions (Secret Weapons, Bribes, Bribery and Corruption); parity, reports, events and stack
    identical.
  - 12-16 (agent, branch worktree-agent-a730449358bc73a17): **harness**, the open item above
    closed. RandomStrategy (ParityRunner's B&C answer, :533-541) now declines with
    `sendUseReRoll(ARGUE_THE_CALL, null)`, the Java client's command, 0 RNG like the Rust
    RandomAgent / UniformAgent `UseReRoll(false)`; `(null, null)` was ignored by bb2025 / bb2020
    StepEndTurn.handleCommand (:172-184 / :178-190), a stall. Audit: ScriptedStrategy already
    sends it (:576-577); ParityRunner's heuristic path has no B&C arm of its own (its
    BRIBERY_AND_CORRUPTION_RE_ROLL case, :2989-3009, calls RandomStrategy); no other ffb-ai
    strategy answers the dialog. StepBribes' own B&C dialog (bb2025 / bb2020 :221-228) cannot
    be shown (a natural 1 is always a ban there, so the re-roll is taken at once); there too
    `(ARGUE_THE_CALL, null)` is the decline Rust's StepBribes ports (:243-246). Test
    `HarnessBriberyAndCorruptionTest` (ffb-ai, stock ffb-server): goblins end the first half
    with a used Secret Weapon, Biased Referee and B&C; the argue is a natural 1; StepEndTurn
    asks; RandomStrategy's answer is CLIENT_USE_RE_ROLL(ARGUE_THE_CALL, null), Java takes it with
    no die (the weapon is banned, the re-roll unspent), and the old `(null, null)` leaves the
    question open -- bb2025 and bb2020, 4/4. At u14head bb2025 judges the ban on the natural roll
    (:817), so a natural 1 is re-rolled at once and the question never comes there (the head
    copy of the test asserts that; bb2020 still asks, 3/3). Jars, not built in-repo:
    `D:/ffb_star/bin/ffb-ai-bandc-base.jar` (this branch, 12cf2f3e1) and
    `D:/ffb_star/bin/ffb-ai-bandc-head.jar` (`D:/ffb_scratch/agbandc_head`, branch agbandc-head
    of D:/ffb_upstream, 45ff0dc89 = u14-head f7 33e3d6e24 + the same patch). Gate (`--mask 0x1F
    --n 3`, fresh seeds, exe cert13 d7ce33597 in `D:/ffb_scratch/target-agentbandc`): **13/13 at
    base** (1323571-1323612, `D:/ffb_scratch/gate_agbandc_base`) and **13/13 at u14head**
    (1323614-1323654, `D:/ffb_scratch/gate_agbandc_head`), the 10 base cells plus goblin in all
    three editions; parity, reports, events and stack identical.
  - 12-16 (agent, worktree commit c1a6d5c8a): **engine**, the clears left open above. No line of
    Java StepInitSelecting calls `setDefenderId` (bb2025 :107-142, :218-311, :430-434; bb2020
    :102-139, :200-292, :395-399): CLIENT_BLOCK / FOUL / GAZE / PASS / HAND_OVER /
    THROW_TEAM_MATE / THROW_KEG only publish their target, and the action's init step sets the
    defender (StepInitBlocking, StepInitFouling, StepInitThrowTeamMate, StepInitKickTeamMate,
    StepInitMoving from GAZE_VICTIM_ID). Rust's bb2020 / bb2025 fold cleared `game.defender_id`
    for every no-target declaration (ball actions, BLITZ, the bridged skill declarations Black
    Ink / Wisdom / Zoat / Blastin' / Catch of the Day / Baleful Hex / Look Into My Eyes / Raiding
    Party / Treacherous, MULTIPLE_BLOCK, the bomb / Hail Mary / keg declarations, a no-victim
    gaze) and set it to the folded target otherwise, then cleared it again after a ball-action
    dispatch. Readers of that carrier (grep): only `execute_step` of both files (the no-target
    ball deselect, the no-target blitz end, the target parameters) plus `ThrowKegAt` and bb2020
    `HypnoticGaze`, which wrote their command target into it; no agent, harness or server reads
    it. Now the target rides on a step-local `folded_target` (live for one command, like
    `thrown_by_command`) and is only published; `game.defender_id` is untouched by the step. The
    blitz no-target end skips a blitz whose defender is in the command (`block_by_command`:
    CLIENT_BLOCK, the Gored CLIENT_USE_SKILL), which used to pass on a left-over defender. And
    AnimalSavageryBehaviour.adjacentTargets loses its pass / hand-over exception (Java :207-216
    has none; it was there only because the fold parked the receiver). Tests, both editions:
    `a_folded_ball_action_keeps_the_defender_and_publishes_its_target`,
    `a_blitz_declaration_keeps_the_defender`, `a_bridged_skill_declaration_keeps_the_defender`
    (the three seen failing without the fix in bb2025: `shadow` cleared),
    `a_folded_block_publishes_its_defender_and_sets_none` (replaces the two tests that pinned the
    parked defender), `adjacent_targets_counts_the_defender_on_a_ball_action_too`.
    `cargo test --workspace` green (16,969). Gates (`--n 3 --mask 0x1F`, fresh seeds): base cert36
    28/28 (10 base cells, goblin / khemri / undead / chaos_dwarf ×3, bb2025 lizardman, bb2025
    dark_elf, bb2020 lizardman, plus the Animal Savagery cells chaos_dwarf:chaos_pact ×2 and
    bb2025 renegades_37733), u14head cert36h 28/28; bridged-skill stars Kiroth (Black Ink)
    dark_elf, Hakflem (Treacherous) skaven, Grombrindal (Wisdom) dwarf, bb2025 + bb2020, 10/10 at
    both revisions. `bc_set.py --repro 1323165` GREEN (940 commands, SAME states=941).
  - 12-16 (agent, worktree commit 386495e59): **engine**, the GUI side of c1a6d5c8a. Java
    StepInitSelecting CLIENT_THROW_TEAM_MATE (bb2025 :290-311, bb2020 :271-292) has no
    thrown-player condition: with the acting player and the turn's TTM free (bb2025 `isTtmUsed`,
    bb2020 `isPassUsed`) or a kick, it publishes THROWN_PLAYER_ID (null or not), IS_KICKED_PLAYER
    and the square, changes the action and dispatches; executeStep (bb2025 :466-477, bb2020
    :428-430) dispatches, and StepInitThrowTeamMate (:151) waits for the thrown player. A GUI
    field click while the action is THROW_TEAM_MATE sends such a command
    (ThrowTeamMateLogicModule :58-59). Rust set `thrown_by_command` only when the command named a
    player, so since c1a6d5c8a (no stale `game.defender_id`) the agents' no-target deselect ended
    the action; now every taken CLIENT_THROW_TEAM_MATE skips it. bb2016 StepInitSelecting had no
    such deselect. Siblings: CLIENT_PASS / CLIENT_HAND_OVER without a target are refused by the
    server decoder (`missing`) and their arms dispatch directly; CLIENT_THROW_KEG without a player
    (:430-434 dispatches, StepThrowKeg would roll at a null target) deselects in Rust as it did
    before c1a6d5c8a; the client never sends one (ThrowKegLogicModule :57), left as is. Test
    `a_throw_team_mate_command_without_a_thrown_player_still_dispatches` (bb2025 + bb2020, throw
    and kick), seen failing first (EndPlayerAction). `cargo test --workspace` green (16,973).
    Gates (`--n 3 --mask 0x1F`, fresh seeds): the 10 base cells plus goblin / halfling ×3 (bb2025
    ogre is the Kick Team-Mate team), base (bandc-base jar) 16/16, u14head (bandc-head jar) 16/16.
    `gui_check.py` has no TTM mode (scenarios: spectator / resume / admin / replay / timer), skipped.
    **Decided 12-16 (me):** CLIENT_THROW_KEG with no player stays a deselect in Rust. Java
    (:430-434) would dispatch and StepThrowKeg roll at a null target, but no Java client sends
    that form (ThrowKegLogicModule :57 always names a player) and no agent does, so no game can
    reach it; matching would port a null-target roll for an unreachable input. Revisit only if a
    client or replay ever sends it.
  - 12-21 (agent, worktree commits 17edf2c7c + 418020318): the three open cert36 reds (binaries
    cert13 441aa1940). Repros on the worktree head (`bc_set.py --repro`, bandc-base jar,
    `D:/ffb_scratch/agentbc36b/repro/*/verdicts.txt`): **all three GREEN**, states / reports /
    events SAME.
    (1) **engine**, s1324140 (`replay`, Java DIVERGED before command 196, same 57 dice). The one
    differing field (`FFB_TAPE_DUMP_AT=196`, both replays) is the acting player's used skills:
    Karina von Riesz fed on an opponent; Java `Bloodlust;Hypnotic Gaze;Tasty Morsel`, Rust without
    Tasty Morsel. bb2025 / bb2020 StepInitFeeding (:112-115 / :136-138) call
    `actingPlayer.markSkillUsed(canBiteOpponents)`, which ActingPlayer :219-229 puts into the
    ACTING PLAYER's used skills (and the player's, ONCE_PER_GAME); Rust's helper marked the
    player's only. It now goes through `util_server_steps::mark_skill_used`. Test
    `biting_an_opponent_marks_tasty_morsel_on_the_acting_player` (bb2025 + bb2020; seen failing
    without the fix). Not one of the five newer merged fixes; the repro is GREEN only with this.
    (2) **sleep artefact**, s1324156 (`java="FAIL timeout"`, compare SAME 864 states). The Java
    replay started 12-16 07:52:17; its streams were written 12-21 10:49:55, after the machine's
    5-day sleep, and complete (hence SAME). `subprocess.run`'s 3,600 s timeout counts the sleep.
    The cert36 jar replays the same tape OK in seconds; the repro is GREEN (65 s). No change.
    (3) **sleep artefact, harness gap**, s1324157 (both replays DIVERGED before command 197,
    secs=442,719). server.log: game start 12-16 06:52 UTC, then dozens of keep-alive ticks at
    12-21 09:49:52 and the end at 09:50:41 -- the sleep fell mid-turn between tape lines 196 and
    197. On waking, ServerGameTimeTask (:25-30, UtilServerTimer.syncTime :36-38) found the turn
    over its limit and set `timeoutPossible` (in the state hash's `g` part); the tape had no line
    for it. Proof: the cert36 tape with `{"event":"timeoutPossible"}` inserted before line 197
    replays OK to the end on both cert36 replayers (743 lines). Fix (harness, ours): the timer
    task writes that event onto the tape when it raises the flag (`TapeRecorder::record_event`,
    the state before it as the line's hash), the line both replays already apply
    (`apply_event`, TapeReplay.applyEvent); a genuinely long live turn is now taped faithfully
    too. Test `a_timeout_made_possible_by_the_timer_goes_on_the_tape`. Repro GREEN (742).
    `cargo test --workspace` green (16,976). Gates (`--n 3 --mask 0x1F`, fresh seeds): the 10
    base cells at base (bandc-base jar) **10/10** and u14head (bandc-head jar) **10/10**, plus
    bb2025 / bb2020 vampire with `FFB_HOME_STAR=star.captain_karina_von_riesz` (Tasty Morsel)
    **2/2**; parity, reports, events and stack identical.
  - **2026-12-22, closed by the cert40 clean run (U8.1's certificate):** the 1,000-game set on
    the frozen cert40 binaries (`bc_set.py --name cert40 --games 1000 --fixed`, seeds 80001-81000
    of the seed map, `D:/ffb_bcset/cert40`): **1,000 / 1,000 GREEN**, every game's Rust and Java
    replay of its tape OK to the end and states, reports and events SAME; no `unencoded`
    decision; the `bc` line inside `cert_tally.py cert40` GREEN.
- [x] **U5.2 The `bias` suite.** The mirror schedule (330 cells × 2 seeds, three editions) with
  `--coverage-bias` on, the same workers (`sweep_worker.ps1` plus the flag) and verdict, in the
  cert chain.
  - Done 12-14 ~12:50: `sweep_worker.ps1 -bias <x>`; `cert_chain.ps1 -suites bias` (mirror job
    files, logs `../bias_<name>`, roots `D:/ffb_star/bias_<name>`); `cert_tally.py` judges it
    (330, strict) from cert25 on. Smoke: bb2025 human @1.0, 2 fresh seeds, all five verdicts
    green; the same seeds without the flag play different games (iter 586/506 vs 416/447), so
    the bias reaches both engines. First full run: cert25 (R8.1) and U8.1.

## U6 — The comparison and the 1:1 rule

- [x] **U6.1** done 2026-12-13 (per step, not in raw order): measured first, the paired events
  never come in Java's report order inside one apply (every smoke game: e.g. Rust goForItRoll,
  dodgeRoll, playerAction where Java has playerAction, dodgeRoll, goForItRoll), because the
  bridged events follow the hand-emitted ones. Nothing reads that order: the GUI server sends
  reports, never GameEvents, and the REPORTS line already compares Java's channel in order with
  full payload. So events now carry the step index `i` of their reports (`runner.rs`; the
  pregame and a concession take theirs with `take_all_events`, split out of `apply`), and
  `compare_steps` checks per step that each paired kind's events equal the Rust reports of that
  step (Rust reports stand for Java's: Java's `i` is one higher on about half the reports).
  Smoke 15/15 green with it. Payload stays on REPORTS.
  Item as written: Events compared in order and with payload for the paired kinds
  (`event_compare.rs`).
- [x] **U6.2** (checked 2026-12-13: NOT logged. Both harnesses write the placeholder
  `actions: ["EndTurn"]` on every step, `runner.rs:1250`; 2,227 smoke steps all hold one
  action. Needs the legal set enumerated on both sides in one vocabulary, so a jar rebuild:
  after cert24's runs end.) The legal-action set compared at each decision (`comparator.rs:221-224`; it is
  logged already).
  Done 2026-12-14 (`ffb-parity/src/legal_set.rs` + `ParityRunner.activationSet/observeDialog`).
  Covered: the activation set at every step line (`H8:blitz`, jersey + Java PlayerAction name,
  sorted) and every dialog the engine waits on, as a `decision` line: its DialogId + the sorted
  leaves of its `toJsonValue` (ids normalised to jerseys / home / away), set-compared per step
  stamp. Seen in smoke: blockRollProperties, reRollProperties, reRoll, followupChoice, skillUse,
  selectBlitzTarget, useApothecary, playerChoice, coinChoice, receiveChoice, interception,
  argueTheCall, buyCardsAndInducements, selectSkill and more. Null list: empty (no dialog needed
  it). Not compared: Rust prompts with no Java dialog (move/push squares, block targets, setup,
  kick). Gate line `ACTIONS: n game(s) differ; ...`; a difference fails PARITY. Found and fixed:
  bb2020 buy dialog never on the game; bb2016 followupChoice / Fend / Stand Firm / Side Step /
  Grab dialogs never on the game; re-rolled action "Go For It" for Java's "Rush" (bb2020/25) and
  none for Getting Even; Intensive Training offered other editions' skills, Piling On and Strong
  Arm (Java's `eligible()` / `canBeAssignedTo`); the Java harness offered TTM after the pass in
  bb2020. Smoke (`--n 5`, human / orc:skaven / dwarf:elf) 15/15 green, ~2,000 sets and ~1,000
  dialogs compared; a doctored run (one option dropped on the Rust side) went red at step 1.
  - 12-14 ~10:45, first gate with ACTIONS on the merged head (U6.2 + U6.3 + U3.3 + R9.1, fresh
    jar, `--mask 0x1F --n 3`, 10 cells x 3 editions, `D:/ffb_scratch/gate_merge14b`): hash,
    reports, events and stack identical in all 30 games; ACTIONS red in 16 on four dialog-content
    differences the new check found (not from the merges): bb2016 re-rolled action "Bone Head"
    for Java's "Bone-Head"; bb2025 Diving Tackle dodge re-roll dialog without its messageArray;
    Throw Team-Mate re-roll `fumble=true` for Java's false; the vampire feed playerChoice dialog
    never on the game. Fixed 12-14 ~11:15, each from its Java lines with a test: Bone-Head
    (BoneHeadBehaviour :53, ReRolledActions :33); the Diving Tackle messages (StepMoveDodge
    :440-444); TTM fumble=false (bb2020 :96-97, bb2025 :110-114, dialog shown once); the feed
    was an engine bug: Rust's thrall test read only the `<thrall>` tag, Java's
    `RosterPosition.isThrall()` :360-362 is tag OR keyword, so the bb2020/bb2025 Thrall Lineman
    was never fed on. Gate 10 cells x 3 seeds (`D:/ffb_scratch/gate_dlg`): **30/30 green incl.
    ACTIONS**.
- [x] **U6.3** done 2026-12-14 (commit "U6.3"): 18 Rust-only fields and gates documented with the
  Java lines they stand for and a unit test each (`took_square`, `move_after_foul`,
  `blood_lust_discards_move_stack`, `folded_blitz_target`, the `acted` gate in
  `StepInitSelecting.start`, and the 13 `#[serde(skip)]` server channels on `Game`; zap/unzap is
  no flag but a diff of Java's own `Player.zapped`); 7 replaced by Java's mechanism (the stored
  `ActingPlayer.has_acted` by the computed `acted()` = Java `hasActed()`, and the write-only or
  never-written `ActingPlayer.defender_id`, `blitz_blocked`, `temporary_claws`,
  `temporary_frenzy`, `ignore_tackle_zones`, `fury_of_blood_god_blocks` removed); 4 bugs fixed
  with tests: StepInitFouling set the Rust-only acting-player defender instead of Java's
  `game.setDefenderId` (a GUI CLIENT_FOUL reached StepFoul with a stale defender; both editions),
  `eligibleForPro` lacked `hasActedIgnoringNegativeTraits`' used-skill term (bb2020, bb2025),
  StepInitFeeding set the stored `has_acted` Java has no counterpart for (all editions), and the
  `ffb-client` logic modules read that never-set field in place of `hasActed()`. A stray
  `#[test]` left `end_player_action_goes_to_label_with_end_player_action` unrun in both
  `step_init_moving.rs`. The 12 folded-vs-parked differences are listed, each with its tests, in
  `docs/HEURISTIC_AGENT.md` "Folded agent path vs parked GUI path". Merged into cert13: workspace
  16,395 green; gate (`D:/ffb_scratch/gate_u63`, `--n 3`, human / vampire / ogre x3 editions +
  bb2025 dwarf:elf) 10/10 cells green.
  Item as written: **Rust-only state.** Every field and gate on the engine path with no Java counterpart
  (`move_after_foul`, `blood_lust_discards_move_stack`, `folded_blitz_target`, the `acted` gate,
  the `#[serde(skip)]` server flags) gets the Java lines it stands for in a doc comment and a
  test, or is replaced by Java's mechanism. With it: one written list of where the folded agent
  path and the parked GUI path may differ, and a test per difference.
- [x] **U6.4** closed 2026-12-14: SD-002 / SD-003 done (below); JD-011 traced as far as any game
  reaches it today (`JAVA_DEFECTS.md` JD-011 "Traced": the referee receives the result, nothing
  consumes it; the hang needs the apothecary-dialog branch, which none of the three recorded cells
  reaches on the current agents; mirrored either way). The harness's `FFB_SERVER_DEBUG` crash is
  fixed and `FFB_SERVER_TRACE=1` added for the next time a game reaches it.
  History: (2026-12-13, read from code, no run yet) JD-011: in bb2025 `Foul` the sequence
  is FOUL, HANDLE_DROP_PLAYER_CONTEXT, APOTHECARY(DEFENDER), REFEREE (`generator/bb2025/Foul.java:30-33`).
  `StepHandleDropPlayerContext.executeStep` publishes INJURY_RESULT once (:157) to the whole stack;
  nothing consumes it (`StepStack.publishStepParameter` :75-89 stops only on `consume`), and the
  context carries ApothecaryMode.DEFENDER (`StepFoul` :94-103), so both APOTHECARY and REFEREE
  should take it. When REFEREE has it, `SneakyGitBehaviour` :88-127 always sets a next action
  (and reads `getArmorRoll()`, null for the no-roll B&C break: an NPE path, JD-002's). So the
  hang means the result never reached REFEREE: the open question is whether the drop-context
  step ran at all in that game (the report stream shows no referee report). Next: a Java debug
  TRACE run of goblin bb2025 seed 11 (publishes / receives lines) on the frozen jar.
  SD-003 ported (Rust's server load now refuses what Java cannot read, `game_state.rs`
  `sd003_unreadable`); SD-002 checked field by field and mirrored (`JAVA_DEFECTS.md`). Left of
  U6.4: the JD-011 TRACE run.
  2026-12-14: the code read narrowed it further: the second HANDLE_DROP_PLAYER_CONTEXT publishes
  INJURY_RESULT (:157) while APOTHECARY(DEFENDER) and REFEREE are both on the stack, and neither
  consumes it (`StepApothecary` :244-259, `StepReferee` :61-73 return true without `consume`), so
  REFEREE does receive it; the open question is what replaces or loses it between that publish
  and REFEREE's start (the apothecary's pushed sequence :446, or a JSON round trip, where
  `StepReferee.initFrom` :115-125 restores it). The trace run on the cert24 jar failed:
  `FFB_SERVER_DEBUG=1` never worked (DebugLog's constructor logs through a null file, an NPE in
  `HeadlessFantasyFootballServer.getDebugLog`). Fixed in the harness source, with
  `FFB_SERVER_TRACE=1` printing the engine's TRACE lines (`publishes`, `consumes`, per-step
  offers) as `JTRACE`; it runs with U6.2's jar rebuild (one game: `gate.py --seeds 11-11 --extra
  "--home-star star.scrappa_sorehead --away-star star.grak_and_crumbleberry"
  FFB_SERVER_TRACE=1 bb2025:goblin:black_orc`).
  Item: JD-011 traced (`docs/JAVA_DEFECTS.md:366`); Rust's resume of the SD-002 and SD-003
  fields checked against Java.

## U7 — Reserved

Findings of U1 to U6 that need an item of their own.

## U8 — Certification on the head oracle

- [x] **U8.1** (closed 2026-12-22: the certificate is cert40 / cert40h, last entry below) On one frozen exe and jar: the game suites, options and bias; the views; the
  `replay` suite in three editions; all tapes; the BC set; `gui_check`; the replays at model
  level. The certificate names the upstream commit and reports, per edition and per oracle
  point: suite cells, tape commands compared, census reached / reachable, the remaining named
  limits, and what rests on a unit test alone. Then the speed backlog.
  - 2026-12-21, cert37h star reds `dark_elf_vs_goblin [jordell_freshbreeze|morg_n_thorg]`
    s1326974 and `goblin_vs_nurgle [ripper_bolgrot|lord_borak]` s1327020 (both bb2025): hashes,
    reports, events and stack identical; the action tape differed at a Swoop skillUse dialog on
    a superb throw by a Bullseye thrower: Java's carries `messageArray` "Swoop replaces the
    scatter, Bullseye scatters the player only twice." (head `StepSwoop.java:256-263`), Rust's
    none. Fixed in the Rust StepSwoop (651aa2ef1, off at base with the Bullseye lookup); test
    `swoop_or_bullseye_is_one_choice_from_the_switch_on` seen failing. Both seeds green on
    repro; 10 base cells x 3 green at base (cert37 jar) and u14head (cert37h jar); the two red
    cells x 3 green at u14head; workspace 16,977 passed / 0 failed.
  - 2026-12-21 evening, **the test paradigm changed** (user: "we need a stable test set to see
    that we are progressing ... the same set of seeds per parity suite run"; "It's okay if we stop
    finding bugs. That just means we are done with this backlog"). The suites now play a FIXED
    seed set (`cert_chain.ps1` default: mirror / bias / star 1-2, cross 1-1, skill and options
    1-10; the BC set `bc_set.py --fixed`, game i = seed i), and Java's side comes from the
    Java-output cache (`scripts/java_cache.py`, 607c64a0d), so a re-run after a Rust fix is
    Rust-only. The cert37 fresh-seed chain was stopped (star 4,010/4,012, cross 2,079 green, 0
    open red); **U8.1 is now cert38 / cert38h** (47dfbd7aa: the Swoop fix in, the cert37 jars),
    chain `D:/ffb_scratch/cert38/cert38_chain.cmd`, started 21:54 with the cache on. Done when
    every suite is green on the fixed set, reds fixed and re-checked on their own seeds (the
    iteration: `docs/TEST_STRATEGY.md` "How a test iteration works").
  - 2026-12-21 22:20, **refined** (user: "all the thousand matches across all parity suites all
    use a unique seed ... 1,2,3... and then 1001, 1002"; "when we run all the tests again, each
    match use the same seed again"): no seed is shared by two games; each suite owns a seed
    block and cell i its own range in it (`scripts/seed_map.py`), the same every run. The cert38
    chain (every cell on 1-2) was stopped after ~25 min; cert38 starts again on the seed map.
  - **2026-12-22, THE CERTIFICATE: cert40 / cert40h, the clean run** (user 12-22: "I need a full
    clean re-run before we can close the backlog"). One frozen pair, every suite once on the seed
    map (`scripts/seed_map.py`, 0 off-map games), started 09:04, parity done 17:20, 0 parity reds.
    Rust 479c5a709 (sha256: `ffb-parity-cert40.exe` 06883d49, `ffb-server-cert40.exe` ec248e00,
    `tape_replay-cert40.exe` 4f3d4a25, `ffb-replay-cert40.exe` df46c6ed); jars = cert39 byte for
    byte (base 93511f97, head 674e8ae3). Oracle points: 3.2.0 and the upstream head (`u14head`,
    upstream 45ff0dc89). Workspace on 479c5a709: 16,983 passed / 0 failed.

    | part | oracle | result |
    |---|---|---|
    | star | head | 4,012 / 4,012 |
    | cross | head | 4,012 / 4,012 |
    | mirror | head | 330 / 330 |
    | skill squads | head | 118 / 118 |
    | options | head | 129 / 129 |
    | mirror views x3 (1.0 / 0 / 1e6) | head | 330 / 330, coverage OK x3 |
    | cross view | head | 4,012 / 4,012, coverage OK |
    | star view | head | 4,012 / 4,012, coverage OK |
    | mirror | 3.2.0 | 330 / 330 |
    | bias | 3.2.0 | 330 / 330 |
    | skill squads | 3.2.0 | 118 / 118 |
    | `replay` suite, three editions | 3.2.0 | GREEN: 150 / 150 as the manifest (104 to the whistle, 46 on named limits), 0 regressions |
    | FUMBBL replays at model level | Java output `cert29_java` (reused by fingerprint) | 2,224 / 2,224 states and actions identical (1,140,873 action records), `replay_parity_check.py` DONE (manifest 46a2426db) |
    | FUMBBL bb2020 replays (`bb2020_u31`) | `u31_java_u32r` | 300 / 300 states and actions identical (159,491 action records), DONE |
    | BC set (U5.1 / R9.1) | 3.2.0 | 1,000 / 1,000 GREEN: states, reports and events SAME in every game |
    | all saved follower tapes (BB2025, the 791-set, bb2020, bb2016) on `tape_replay-cert40` | Java follower output, reused | 2,789 / 2,789 OK to the end, each as its earlier verdict: BB2025 `u21_run` 2,200 (2,251,641 commands); bb2020 `u31_bb2020` 300, `u32_b20` 66, `r61_bb2020_39` 39; bb2016 `u33_bb2016_92` 92 and `92h` 92 (`D:/ffb_scratch/cert40/tapes/summary.txt`) |
    | `gui_check`, every mode | both | 18 / 18 PASS on the final AI-client jars (`ffb-ai-cert40gg` d4c06660 / `cert40ggh` 700429f8, `ffb-server-cert40.exe`, `D:/ffb_gui_check/cert40gg_full`), 0 client exceptions, 0 panics, 48 sessions, no foreign ones. The AI client (harness) was fixed three times during the run: a model race (`e2b923e1b`), a login race (`7a4a28bb6`), a chain-push answer that named the locked first square and the defender (`0f2858532`, `PushbackChoice` as Java's `PushbackLogicModule`; head `5b8498cdc`). Parity used the cert40 jars, which differ from these only in the AI-client classes. Found for the next phase, not a red here: Rust `StepPushback` pushes the square's occupant and ignores the player the client names (`step_pushback.rs:232-240`), Java pushes the named player (`StepPushback.java:213-216`); only a malformed client answer shows it. (Checked in U9.2: not a difference; that is the harness shorthand `PushTo`, a client's command moves the named player as Java.) |

    Census (`census.py cert40h`, `docs/CENSUS.md`; cross counted 812 / 1,560 / 1,640 games): zeros
    bb2016 steps 9, reports 13, dialogs 11, dice 5, commands 41; bb2020 steps 16, reports 16,
    dialogs 14, dice 5, commands 25; bb2025 steps 22, reports 25, dialogs 15, dice 7, commands 18,
    prayers 1. Every zero classified in `docs/NEVER_REACHED.md` (44998bec0). The 17 new against
    cert29: 5 the head oracle (Team Captain roll gone, upstream 5f36d8db7; the modified-dodge
    report, 0391fa3ec; `reRollForTargets` now `reRollForTargetsProperties`, 4f32a2865), 1 the
    census denominator (prayer 8 renamed `BLESSING_OF_NUFFLE` at head, 44a4a49ff), 7 the evidence
    source (the Multiple Block steps, played in the skill suite), 4 the fixed seed set (QuickBite,
    Treacherous, `prayerWasted`, `opponentBlockSelectionProperties`; the last now unit-tested,
    515b14063). Rests on a unit test alone: bb2016 7, bb2020 3, bb2025 8. Named limits: the
    census denominators are still read from the 3.2.0 sources; the replay suite's 46 limits as
    `docs/REPLAY_STOPS_BB2025.md`. After the freeze cert13 adds only that test and harness / script
    / doc changes (no engine change).

## U9 — the last gaps, the cert41 full re-run, clean-up, the soak (user, 2026-12-22)

Approved 2026-12-22 after cert40. User rules: an engine change means a full re-run of the suites
and the unit tests; the test set stays deterministic and grows only if necessary; fresh seeds are
played only by the never-ending background soak, which is no suite and no certificate part and
caches its Java output; the repo and D: are cleaned up; the progress window stays live.

- [x] **U9.1 Unit tests for the rows no game plays.** (closed 2026-12-23: engine-side b = 0) Every engine-side class b row of
  `docs/NEVER_REACHED.md` to class c: a Rust unit test from the Java class (file:line cited).
  - 2026-12-22 (`25fc9d1a5`): 29 rows to c, 3 to a; engine-side b is 0 (left b: the tape-only
    client-command rows). Unit-test-only now bb2016 10, bb2020 16, bb2025 23. **The tests found
    five Rust differences, fixed:** bb2020 StepSelectBlitzTarget had no confirm-end-action dialog
    (`:173-176, :232-233`); bb2025 StepKickoffScatterRollAskAfter resolved the kick on any
    command (`:90-102`); StepPileDriver re-showed useChainsaw on an unrelated command (`:78-89`);
    bb2020 StepApplyKickoffResult ran checkSetup before the moved-player check (`:283`); bb2020
    StepSelectGazeTarget's confirm dialog carried no agent prompt (`:213-214`). ffb-engine 9,034
    passed.
  - 2026-12-22 23:18 (`19e13ea63`): the four differences still open, all four ported (with the
    five above, nine in U9.1): selecting an own team-mate as blitz target restores the turn mode and goes on (bb2020
    `StepSelectBlitzTarget.java:263-266`, bb2025 `:259-262`; the gaze twin was already right);
    the bb2025 Team Captain setup check runs before the no-coordinate skip
    (`SetupMechanic.java:73-75`); bb2016 petty cash puts `DialogPettyCashParameter` on the game
    (`StepPettyCash.java:137-157`); the Pile Driver useChainsaw wait hands the agent a prompt
    (`StepPileDriver.java:78-85, :105-106`; both Rust agents answer it yes with no draw). bb2025
    briberyAndCorruptionReRoll is class a at head (a natural 1 always bans, head
    `bb2025/StepEndTurn.java:817, :828-834`). ffb-engine 9,054 passed.
  - **Named limit (for the next harness jar):** `ParityRunner.handleDialog` has no `USE_CHAINSAW`
    case; it answers through the unseeded RandomStrategy (`ParityRunner.java:3107-3112`). No suite
    game reaches the dialog. The twin is `sendUseChainsaw(true)`; it is not added now because a new
    jar empties the Java-output cache for every suite game (user: Java games are the slow ones).
    It goes in with the next jar build that is needed anyway, or the first soak red that shows it.
- [x] **U9.2 Pushback pushes the player the client names.** (closed 2026-12-22, no engine
  change) The finding was wrong: a client's CLIENT_PUSHBACK is decoded to
  `Action::Pushback { player_id, coord }` (`server_command_handler_factory.rs:2067-2073`) and all
  three edition steps stack it as sent and move the named player, as Java (bb2025 / bb2020
  `StepPushback.java:91-98, :133-161, :210-218`; bb2016 `:105-113, :147-175, :208-216`). The
  occupant is used only for the harness shorthand `Action::PushTo`, where it is the player
  `ParityRunner.sendPushback` names. 12 tests added (4 per edition, `1c1baeb1d`): naming the
  chain-pushed player, naming another player (both end on one square, as Java), the locked square
  asks again, `PushTo`. Named limit: an unknown player id throws in Java (NullPointerException in
  `pushPlayer`), Rust places the id; no client or harness sends it.
- [x] **U9.3 The soak script and the head census.** (closed 2026-12-23) `scripts/soak.py` (game n -> one cell and
  one seed from its own block, Java cached, STOP / PAUSE files, reds with a repro line), tried on
  a few games only; `census.py --revision head` reads its denominators from the head sources.
  - 2026-12-22 (`f6b2fd68b`, `72f5c82eb`): `soak.py` built: game n -> suite `n % 5` (mirror,
    cross, star, skill, options; the BC set is left out, its Java side replays Rust's tape and
    cannot be cached), the cell by a coprime stride, seed 1,000,000,001 + n at head; Java through
    `java_cache.py`; STOP / PAUSE, 45 min timeout per game, resume from `state.json`. Trial on
    cert40h: 21 games GREEN, a replay of game 5 was a cache hit with no JVM. `census.py
    --revision head` reads steps, dialogs, commands, reports, inducements and prayers from the
    head Java. On cert40h's evidence it adds head-only zeros (bb2025 steps SquigRage,
    EndSquigRage, IllCarryYou; reports bretonnianPastriesRoll, dwarfenWisdomRoll, squigRage;
    dialogs reRollModifierChoice, reRollProperties in bb2016 / bb2020; command
    clientReRollModifierChoice) and drops two (the renamed prayer, bb2025 reRollForTargets).
  - 2026-12-23 (`b61c5c816`, merged `ff83d881e`): the head-only zeros classified in
    `NEVER_REACHED.md` "Head denominators (U9.3)". No port gap: Squig Rage, I'll Carry You,
    Bretonnian Pastries and Dwarfen Wisdom are ported and live behind their revision switches; 7
    unit tests from the head Java found no difference. No suite fields them because the data or
    the agents cannot (no roster names Squig Rage; "I'll Carry You" is in the star catalog's
    `dropped_skills`; the pastries and `josefBugman` inducements are not in the purchase lists).
    Head counts: engine-side b = 0 in every column; unit-test-only bb2016 10, bb2020 16, bb2025
    29. ffb-engine 9,061 passed.
- [x] **U9.4 Merge, workspace tests, freeze cert41.** (closed 2026-12-22 23:32) `cargo test --workspace` green, then exe,
  server, tape_replay, replay and both jars frozen.
  - 2026-12-22 23:32: frozen in `D:/ffb_star/bin` from Rust `ff83d881e` (cert13, the U9.1 and U9.3
    merges in; workspace 17,037 passed / 0 failed). sha256: `ffb-parity-cert41.exe` =
    `ffb-parity-cert41h.exe` 01d8fa84c342963c85f9041a9f776bbdd93d3029b79c22181cac737ad98ba6f8,
    `ffb-server-cert41.exe` 9b8cc00e15a4b8cbcd0eeb4058742a9eab2a60a344ed0b736eaaceeb0990358b,
    `tape_replay-cert41.exe` d8ab4d2557272ffe3439d3b4d2ffd9619343930b485d2ca89418ca657424f0cf,
    `ffb-replay-cert41.exe` 05981d79b7492f99182d01b88c20701cbc28d67cfc02c5e196b01abfa47ed637.
    The jars are cert40's byte for byte (no Java change since): `ffb-ai-cert41.jar` 93511f97 (3.2.0),
    `ffb-ai-cert41h.jar` 674e8ae3 (u14head, upstream 45ff0dc89), and for the GUI check
    `ffb-ai-cert41g.jar` d4c06660 / `ffb-ai-cert41gh.jar` 700429f8 (= `cert40gg` / `cert40ggh`).
    Because the jars did not change, Java's game-suite output comes from the Java-output cache.
    Smoke roots (one cell at each oracle point): `D:/ffb_scratch/cert41/smoke_base`, `smoke_head`.
- [x] **U9.5 cert41: every suite once.** (done 2026-12-23 14:32; the skill ledger is run and NOT DONE, 406 / 411, see below) As cert40, plus bias on head and the skill ledger: game
  suites, views, the `replay` suite, the 2,224 + 300 replays, all 2,789 tapes, the BC set 1,000,
  `gui_check` 18, census. A red that needs an engine fix means the run again.
  - **2026-12-23, THE CERTIFICATE: cert41 / cert41h, the full re-run after engine changes.** One
    frozen pair (U9.4), every suite once on the seed map (`scripts/seed_map.py`, 0 off-map games
    at head and at base), started 2026-12-22 23:56 (`D:/ffb_scratch/cert41/cert41_chain.cmd` and the
    view, BC, replay, tape and GUI launchers beside it); head game suites done 02:35, head bias
    02:52, the 3.2.0 suites and the replay suite 04:23, mirror views 05:40, star view 05:50, cross
    view 06:08, the model-level replays 06:06, the saved tapes about 12:45, the BC set 12:53.
    **0 parity reds.** Why it
    was run: the U9.1 unit tests found nine differences from Java in the Rust engine
    (five fixed in `25fc9d1a5`, four in `19e13ea63`), and an engine change means every suite again. All nine are in
    paths no suite game reaches (the rows of `docs/NEVER_REACHED.md` no game plays), which is why
    cert40 was green with them in and why cert41 repeats cert40's numbers row for row. Oracle
    points: 3.2.0 and the upstream head (`u14head`, upstream 45ff0dc89). Java's game-suite output
    came from the Java-output cache (same jars as cert40); of the sweep suites Java played only
    the new head bias suite (330 cells `java=miss`, 660 games, seed block 120,001-120,660).

    | part | oracle | result |
    |---|---|---|
    | star | head | 4,012 / 4,012 |
    | cross | head | 4,012 / 4,012 |
    | mirror | head | 330 / 330 |
    | bias (new at head) | head | 330 / 330 |
    | skill squads | head | 118 / 118 |
    | options | head | 129 / 129 |
    | mirror views x3 (1.0 / 0 / 1e6) | head | 330 / 330, coverage OK x3 |
    | cross view | head | 4,012 / 4,012, coverage OK |
    | star view | head | 4,012 / 4,012, coverage OK |
    | mirror | 3.2.0 | 330 / 330 |
    | bias | 3.2.0 | 330 / 330 |
    | skill squads | 3.2.0 | 118 / 118 |
    | `replay` suite, three editions | 3.2.0 | GREEN: 150 / 150 as the manifest (104 to the whistle, 46 on named limits), 0 regressions; commands compared 133,875 / 133,875 |
    | FUMBBL replays at model level | Java output `cert29_java` (reused by fingerprint) | 2,224 / 2,224 states and actions identical, `replay_parity_check.py` DONE on `ffb-replay-cert41.exe` (`D:/ffb_replay_parity/check_cert41.txt`; the tracked `docs/replay_manifest.json` names it) |
    | FUMBBL bb2020 replays (`bb2020_u31`) | `u31_java_u32r` | 300 / 300 states and actions identical, DONE (`check_cert41_u31.txt`) |
    | BC set (U5.1 / R9.1) | 3.2.0 | 1,000 / 1,000 GREEN, 0 RED, fixed seeds 80001-81000, done 12:53 (`D:/ffb_bcset/cert41/verdicts.txt`, `summary.txt`); one game needed a second pass, see below |
    | all saved follower tapes (BB2025, the 791-set, bb2020, bb2016) on `tape_replay-cert41` | Java follower output, reused | 2,789 / 2,789 OK to the end, 0 not OK: BB2025 `u21_run` 2,200 (2,251,641 commands); bb2020 `u31_bb2020` 300, `u32_b20` 66, `r61_bb2020_39` 39; bb2016 `u33_bb2016_92` 92 and `92h` 92 (`D:/ffb_scratch/v/cert41_tapes.txt`). The summary lists 29 sets, every one with 0 not OK (`D:/ffb_scratch/cert41/tapes/summary.txt`; the other 23, the `r61_bb25_c*`, `r61_791`, `r61f_follow*` and `replay_suite_*` sets, are not in the 2,789 count; 6,816 tape runs in all) |
    | `gui_check`, every mode | both | 18 / 18 runs passed, 28 games, 0 failed (9 runs per revision: games 3, bot 2, bots 2, spectator, replay, timer, resume, admin, generated 2; `ffb-ai-cert41g` d4c06660 / `cert41gh` 700429f8 with `ffb-server-cert41.exe`, `D:/ffb_gui_check/cert41/chain.log`, 12:51 to 14:31) |

    Tally: `python -I scripts/cert_tally.py cert41h --revision head` and `cert41 --revision base`,
    every row above as printed, `SEED MAP OK` in both (re-run by an agent 2026-12-23 06:25).
    BC set, seed 80694: on the first pass the game was cut off by the 1,200 s game limit while the
    machine was overloaded (the saved-tape check used about 14 of 16 cores): `RED unfinished
    commands=866`. Its commands and dice were a prefix of cert40's green game of the same seed.
    Replayed alone it was green (`D:/ffb_bcset/cert41_repro`), and replayed inside the set it is
    GREEN (999 commands, compare SAME states=1000 reports=824 events=1160). The first-pass verdict
    file with the time-out line is kept as `D:/ffb_bcset/cert41/verdicts_with_timeout_80694.txt`.
    No engine change.
    Census (`census.py cert41h --revision head`, head denominators, 06:31, without the BC tapes;
    `D:/ffb_scratch/cert41/census_cert41h.md` + `.json`): against the cert40h head census
    (`D:/ffb_scratch/census_head/census_head.json`) the denominators are identical and every
    engine-side zero set is the same id for id: bb2016 steps 9, reports 13, roll events 5,
    dialogs 12; bb2020 steps 16, reports 16, roll events 5, dialogs 16; bb2025 steps 25, reports
    28, roll events 7, dialogs 14, prayers 0; stars 0. The Rust step run counts of the views are
    equal for every step; no report or dialog count is lower, they rise only by the head bias
    suite (new `game-bias` column, 174 / 240 / 246 games). Tape columns: bb2016 (commands 42,
    inducements 1) and bb2020 (26, 4) unchanged; bb2025 with the BC tapes: commands 19,
    inducements 5, as cert40h (without the BC tapes 28 and 8, the 12 more being
    exactly what only the BC set fields). `docs/CENSUS.md` regenerated with the BC set
    2026-12-23 13:04 (`python -I scripts/census.py cert41h --revision head --bc-set cert41
    --replay-suite D:/ffb_replay_suite/cert41 --out docs/CENSUS.md --json
    D:/ffb_scratch/cert41/census_cert41h.json`): every zero set, tape columns included, equals
    the cert40h head census id for id; prayers 0 and stars 0 in every edition. Classes and unit-test-only counts
    as `docs/NEVER_REACHED.md` (head denominators): bb2016 10, bb2020 16, bb2025 29; engine-side
    class b 0.
    Skill ledger: **run, NOT DONE: 406 / 411** (`D:/ffb_ledger/cert41`, 2026-12-23, 8,354
    mirror / cross / star jobs + 123 skill jobs on the frozen exe; `skill_parity_check.py`:
    suites ok, skill 118 / 118, 5 skills silent; cert14 was 410 / 411). `scripts/skill_ledger.py`
    reads no suite log: `run` plays its own Rust-only bench schedule (about 55,000 games on the
    old seeds 1-100 / 1-3 / 1-2 / 1-20, none on the seed map), and `--bench` always plays at the
    head revision (`crates/ffb-parity/src/runner.rs:3370-3386` sets no revision), so cert14's
    count (3.2.0 behaviour) and this one are not the same measurement. None of the five is an
    engine difference (Java 3.2.0 and head classes compared; the certified games' own
    `seed_N_rust_skills.json` agree, e.g. Break Tackle 3,473 touches in the 3.2.0 suites and 0 in
    the head suites):
    - bb2025 Break Tackle: at the head an optional dodge modifier picked in the
      reRollModifierChoice dialog (head `skill/bb2025/BreakTackle.java:27-46`); neither harness
      picks one (`ParityRunner.java:2299-2318`).
    - bb2025 Whirling Dervish: the head asks the Ball and Chain re-roll only when the move
      carries a reRollBallAndChain setting (head bb2025 `StepMoveBallAndChain.java:191`); the
      harness sends none.
    - bb2025 Swift as the Breeze: the dodge and jump uses moved into the same modifier dialog;
      the rush use is rare.
    - bb2025 Bugman's XXXXXX: the head server takes it from a bought josefBugman inducement
      (head `StepBuyInducements.java:713-725`), not in the purchase lists.
    - bb2020 Yoink: chance in the ledger's seeds; it fires in the certified head star games.
    Also seen: the bb2025 Team Captain roll is gone at the head (upstream 5f36d8db7), and bb2020
    Quick Bite fires only in the ledger's 5 hunted-seed jobs (`data/teams_skills/seed_hunts.json`),
    which left the skill suite on 12-05 and are not on the seed map (the check now expects 118
    suite verdicts). Open for the next jar (user's call): harness rules that pick a modifier and
    send the Ball and Chain setting; the ledger read from the certified games at both oracle
    points; `--bench` honouring `--server-revision`.
    Named limits: `ParityRunner.handleDialog` has no `USE_CHAINSAW` case (U9.1; no suite game
    reaches the Pile Driver chainsaw dialog; it goes in with the next jar); a client pushback
    naming an unknown player id (U9.2; no client or harness sends it); and cert40's: the replay
    suite's 46 limits as `docs/REPLAY_STOPS_BB2025.md`.
- [x] **U9.6 The cert41 certificate.** (2026-12-23) Written here, README, `cert_manifest.json`, HISTORY;
  cert13, u15 and main pushed.
  - 2026-12-23, drafted: the U9.5 entry above is the certificate; `README.md` (the results table
    and the paragraph under it name cert41 / cert41h), `docs/cert_manifest.json` (the cert41
    entry, sha256 of the five binaries and four jars; cert40's is in git history, `ece942a7e`),
    `docs/HISTORY.md` (the 2026-12-23 row), `docs/replay_manifest.json` (both `rust` entries on
    `ffb-replay-cert41.exe`), `docs/NEVER_REACHED.md` (the paragraph "Carried to the cert41h
    census"); `docs/CENSUS.md` is cert41h's, regenerated with the BC set 2026-12-23 13:04. What
    the certificate says: cert41 is a full re-run after engine
    changes; the nine differences (five in `25fc9d1a5`, four in `19e13ea63`) were in paths no
    suite game reaches; every number equals cert40's, plus bias on the head; the skill ledger is
    not done (406 / 411). Open: the `gui_check` row. Not pushed yet.
- [x] **U9.7 Repo clean-up.** Run folders and chain logs out of the repo root into one ignored
  `runs/`; merged agent branches deleted; a docs index, closed backlogs archived; README checked.
  - 2026-12-23, done (nothing was running against the repo; no build, no game played):
    - `runs/` (ignored) holds the 11 run folders and 9 logs of cert40 / cert40h / cert41 / cert41h
      (76 MB); the 108 run folders and logs of cert14 to cert39 and view14 to view36h are deleted
      (636 MB, 303,261 files), with the root's `seed1_sampled_frames/` (46 MB), `.pytest_cache/`,
      `progress.html`, `t3_coverage.html`, `T3_COVERAGE.md` (output of a harness run from the wrong
      directory). Left in the root: the job files `crossjobs_cert2/`, `starjobs_full/`,
      `starjobs_cert6/` (schedule inputs of `seed_map.py` and `cert_chain.ps1`, also read by the
      other worktrees), `parity/` (the harness's default root relative to its working directory,
      `log_format.rs:144`; ignored) and `target-fix/` (the side build dir the scripts name).
    - One place says where the runs are: `scripts/run_paths.py` (`RUNS` = `<checkout>/runs`,
      `FFB_RUNS_DIR` overrides). `cert_tally.py`, `seed_map.py --check`, `fix_round.py` and
      `census.py` read through it, `cert_chain.ps1` writes to `$runs`; `docs/cert_manifest.json`
      "suites" and the progress window's globs name `runs/`. `soak.py` needed no change (it
      writes only under `D:/ffb_soak/<name>/`).
    - Proof: `cert_tally.py cert41h --revision head`, `cert_tally.py cert41 --revision base` and
      `skill_parity_check.py` print byte for byte the same before and after the move (every row
      GREEN as in U9.5, SEED MAP OK, suites 330 / 4012 / 4012 / 118); `test_cert_tally.py`,
      `test_seed_map.py`, `soak.py --help`, `fix_round.py --list` (0 reds) run.
    - Git: the 5 merged agent worktrees removed, 99 `worktree-agent-*` branches deleted with
      `git branch -d` (none refused), 3 leftover worktree folders deleted (2 empty ones are held
      open by another process and stay).
    - Docs: `docs/README.md` is the index; `docs/archive/` holds `HARDENING_BACKLOG.md`,
      `MILESTONE_FULL_PARITY.md`, `MILESTONE_SKILL_COVERAGE.md`, `PROGRESS_REPLAY_PROCESSING.md`
      (links to and from them fixed). `BACKLOG.md` and `FINISH_BACKLOG.md` stay: slash commands,
      `progress_window.py` and code comments name them. `CLAUDE.md` names this backlog as the
      live queue; the tracker is regenerated.
- [x] **U9.8 D: clean-up.** Only this project's `D:/ffb_*` folders: superseded cert output
  deleted, listed with sizes first; replays, BC data, Java cache and the last cert kept.
  - 2026-12-23, done: D: free 96 GB -> 515 GB. Deleted, each listed and sized first: 33 cargo
    build caches under `D:/ffb_scratch` (`target-*`, `u81r_target`, `target_cert24srv`; 298 GB;
    none named by a script or a running process) and 148 folders of superseded cert output
    (121 GB): the view roots of cert14 to cert40h, the cert14 to cert40h folders of
    `ffb_sksweep`, `ffb_options`, `ffb_gui_check`, `ffb_star` and `ffb_bcset`, and the Rust
    replay output older than cert41 in `ffb_replay_parity`.
  - Kept, checked present afterwards: everything of cert41 / cert41h, all Java replay output,
    `ffb_replays`, `ffb_game_bc`, `ffb_java_cache`, the follower tapes (`ffb_scratch/u21`,
    `u22`), `u14_head`, `wt_u15`, `ffb_upstream`, `ffb_mariadb`, `ffb_javaserver`,
    `ffb_replay_suite`, `ffb_ledger`, `ffb_soak`. Both cert41 tallies print their rows as before.
  - Left on purpose: the frozen binaries in `ffb_star/bin` (11 GB; the record of each cert, and
    the Java cache is keyed to the jars); about 30 GB of mixed entries in `ffb_scratch`, where
    saved tape sets sit among old logs (not deleted by pattern); `D:/ffb_fast` (another
    session's); `D:/jar_backup_2026-09-16.jar` (the user's call).
- [x] **U9.9 The soak started.** On the cert41 pair, in the background, with its row in the
  progress window; it has no end.
  - 2026-12-23 14:54, started: `python -I scripts/soak.py --name cert41 --revision head` on
    `ffb-parity-cert41h.exe` / `ffb-ai-cert41h.jar`, output `D:/ffb_soak/cert41/`. It gates
    nothing; a red goes to an agent with a Rust unit test from the Java class. Milestones to
    report: the first 1,000 games, every red, 5,000 games in a row green.
- [x] **U9.10 The first soak run: two engine bugs found and fixed.** 2026-12-23, 15:29 to 21:32,
  on the cert41 pair at the head revision: 27,509 new games (about 5,500 per suite kind), 2 reds,
  both engine differences, both fixed with unit tests from the Java classes and merged
  (`worktree-agent-a41aaa3ae96970a1a`). 10,788 games in a row green after the second red. The
  soak was stopped by its `STOP` file for the wrap-up (user, 21:25).
  - **A false start first (harness, not engine).** The run of 14:54 showed 36 reds in 2,380
    games, every game of the ten option cells that run with `--coverage-bias 1`. The soak's
    persistent JVM reads the bias once (`HeuristicDriver.COVERAGE_BIAS`, a static final), so
    Java played those cells unbiased and Rust biased. `scripts/soak.py` now gives a biased cell
    its own server folder (`ee32c55a8`); the 36 wrong Java cache entries (soak seeds only) were
    deleted and the soak restarted from game 0. The record is in
    `D:/ffb_soak/cert41/first_run_false_reds/`. Reading the bias per game in the Java harness
    needs a new jar and is left for the next jar.
  - **Red 1, game 4022** (star, bb2020 Black Orc with Zzharg Madeye v Renegades, seed
    1000004023). Java `bb2020/shared/StepEndFeeding.java:105` pushes the Pass sequence when the
    player action did not end and the thrower action is a passing one; it never reads who the
    thrower is. Rust also required the thrower to be the acting player. After a pass earlier in
    the turn and a failed Then I Started Blastin', Java's Pass sequence parks and the harness
    ends the turn; Rust went on with the turn. Base and head. The same non-Java guard is removed
    in bb2025 and bb2016 (`StepEndFeeding.java:118` / `:91`), and five bb2016
    `move_/step_end_selecting.rs` pushes now pass Java's parameters
    (`bb2016/move/StepEndSelecting.java:158-161`, `:200`).
  - **Red 2, game 16720** (mirror, bb2025 High Elf at scale 1e6, seed 1000016721). At the head
    the stalling rock is published as DROP_PLAYER_CONTEXT and bypasses Steady Footing
    (`bb2025/shared/StallingExtension.java:138-141` at the head; no STEADY_FOOTING step in the
    head `EndPlayerAction` / `EndTurn` generators). Rust still offered Steady Footing to the
    staller. bb2025 from the switch STEADY_FOOTING_OWN_ACTIVATION on; 3.2.0 unchanged.
  - **Checked:** `cargo test --workspace` on the merge: 17,050 passed, 0 failed (17,037 at cert41, 13 new); both red games and 40 other cached
    soak games replay green on the fixed build against the soak's own cached Java output.
  - **NOT certified.** These are engine changes after cert41, so the rule of U9 applies: every
    suite and the unit tests again on a new frozen pair (cert42) before a new certificate.
    cert41 stays the certificate of record, for `ff83d881e`. Not run.
  - **Open, from the fix review (analysis only, no game or test):** at the 3.2.0 revision in
    bb2020, after a dump-off earlier in the turn and then a failed Then I Started Blastin' or
    Look Into My Eyes, Rust's `mixed/pass/step_init_passing.rs:112-140` parks without a prompt
    where Java's harness answers with a pass. Watch the 3.2.0 suites of cert42 for a hang there.
    Not exercised on a real game: the forgone-stalling rock at the end of a turn.
  - **Next:** cert42 (the full re-run), then the soak again on the cert42 pair.

---

## Log

### 2026-12-13 — backlog written

From the review of the same day. State at writing: cert24 game suites all green (mirror 330,
cross 4,012, star 4,012, skill 116, options 113), views running without a red; R6.1 closed with
every tape equal (BB2025 2,036 + the 791-set, bb2020 39) and 440 / 791 followed to the whistle;
R9.1 built, first run 0 / 20.
