# Test strategy

Decided by the user on 2026-12-04, after two nights went into playing tens of thousands of
parity games while the backlog stood still. The user's words are quoted; the rest is how they
are applied. This file is binding: `CLAUDE.md` points here, and the loop command
`/finish-iter` and `docs/FINISH_BACKLOG.md` follow it. Where another document says otherwise,
this one wins.

## The rule in one paragraph

> "We test with unit tests and some parity matches."
> "I like unit tests; fine if we keep them only in Rust, and the parity match suites for
> comparing behavior across different teams."

> "And, the replay parity tests too. Remember that"

Three tools, and no fourth: **unit tests in Rust** prove a change, the **parity match suites**
compare the behaviour of the two engines across teams, at fixed sizes, and the **replay parity
tests** compare the two engines on real FUMBBL games (section 2b). Progress is counted in
**backlog items closed**, never in games played or differences fixed. Do not propose or build
another test approach (recorded test cases, coverage-driven corpora and the like): the user
turned that down on 2026-12-04.

## 1. Unit tests (Rust)

- Every new or changed behaviour gets a Rust unit test in the `#[cfg(test)]` module of the
  file under test.
- The test is **derived from the Java class**, branch by branch: open the Java source first and
  cite the file and line in the test's doc comment. A test must not assert something that
  cannot be traced to a line of Java.
- For a fix, show that the test **fails without the change**.
- `cargo test --workspace` passes before every push.
- Java tests are optional. The user first asked for every test on both sides and then settled
  on Rust only ("fine if we keep them only in Rust"). One Java twin exists
  (`ffb-ai/src/test/.../defects/ParityTwinsTest.java`); it stays, and more are not required.
  Tests that pin a Java defect keep their Java side (`ai/defects/JavaDefectsTest.java`) and live
  apart in Rust (`java_defects/`).
- The Java **engine** (`ffb-server/src/main`, `ffb-common/src/main`) is the oracle and is never
  edited.

## 2. Parity matches

> "I purposefully kept it low around 1000-ish matches for each parity group."
> "I want Mirror, 2 seeds, Cross All 2 seeds, Star All 2 seeds, Skills, 10 seeds. Not sure
> what the Client views are for but follow my line."

### Suite sizes (fixed; do not raise without asking)

| suite | what it is | cells | seeds | games |
|---|---|---|---|---|
| mirror | the same roster on both sides, 110 match-ups at 3 agent scales | 330 | 2 | 660 |
| cross | different rosters (the star suite's match-ups without the stars; 1 seed since 12-15) | 4,012 | 1 | 4,012 |
| star | rosters with a hired star player | 4,012 | 2 | 8,024 |
| skill | squads built so that each skill fires (110 `_sk` + 6 `_st`; the 5 seed-hunt extras run only with the old fixed seeds `1-20`) | 116 | 10 | 1,160 |
| view mirror | what the server sends each coach's client, mirror cells | 330 | 2 | 660 |
| view cross, view star | the same for cross and star cells; **not in the cert since 12-15**: run only when `ffb-server` or the view code changed | 4,012 each | 1 | 4,012 each |
| options | one game option per cell, run on several workers | 129 | 10 | 1,290 |
| bias | the mirror cells with the coverage bias | 330 | 2 | 660 |
| replay | the 150 sampled real-coach replays (`docs/replay_suite.json`) | 150 | | 150 |
| BC set | games played by the BC model (`scripts/bc_set.py`): 1,000 at a certification, 200 in between | | | 1,000 / 200 |

The 12-15 changes (cross 1 seed, views out of the cert, options parallel, the fix round, the BC
set at 200 between certs) come from `docs/PARITY_SUITE_REVIEW_2026-12-15.md`, approved by the
user on 2026-12-15 ("Consider this going forward").

These are the defaults of `scripts/sweep_worker.ps1`, `cross_worker.ps1`, `star_worker.ps1`
and the sksweep call in `scripts/cert_chain.ps1`. A new suite (for example the planned
"options" suite) starts at about 1,000 games.

### When they run

| level | what | when | who decides |
|---|---|---|---|
| smoke | 3 match-ups, one per edition, 5 seeds each (15 games), plus the one or two match-ups that exercise the change | after each backlog item, before the push | the developer |
| re-check | the one match-up a suite showed red, 2 to 5 seeds | after its fix | the developer |
| fix round | every cell red in the open cert (each on its own mapped seeds) plus mirror, bias and skill, about 35 min (`scripts/fix_round.py`) | after a batch of fixes, **instead of a new cert** | the developer |
| certification | the full chain at the sizes above (view mirror in; view cross / star only if server or view code changed) | only at a real milestone: a baseline, the end of a backlog group (U1.5, U8.1), before a merge to main | the developer (user, 2026-12-13: "use your own judgement, considering what makes sense at the time") |

Two oracle points (§U): the full chain runs on the head jar only; the 3.2.0 profile gets the
fix-round-sized check (mirror, bias, skill, replay suite) at the same milestone. The fix round
also plays about 100 BC games (`bc_set.py --games 100`); the BC set is 1,000 at a certification.

A cert stays **open** while its reds are fixed and re-checked on the head (fix rounds). A new full
chain starts only at the next milestone, never because the last one had reds (user, 12-15).

### What is not done

- **No slow run repeated without a reason (user, 2026-12-15: "Make it a really high priority to
  avoid re-running slow tests over and over. It is a waste of time.").** Before a run of more
  than about 10 minutes, name what changed since its last run; same exe, jar and inputs means the
  old result stands. Run only the part the change can affect. Stop a long run on a build that
  fixes have already superseded and run the rest once on the current build. Reuse Java output
  from fixed inputs (replays, tapes) through its fingerprint. Merge all finished branches, then
  run `cargo test --workspace` once.
- No seed sweeps: no playing a schedule on more seeds to look for differences.
- No suite or cert chain started to find work, or because the machine is free.
- No re-running a whole suite because one cell was red: fix it, re-check that cell.
- No verdict from `--reuse-java` (it trusted jar stamps and missed inputs), and never two runs of
  one edition and match-up at the same time. Java output from the Java-output cache
  (`scripts/java_cache.py`, 12-21) is allowed: it is keyed on the jar's sha256, the Java-side data,
  the server revision, the cell and the seeds, and fails closed (`docs/PARITY_PROCESS.md`).

This gives something up, knowingly: a difference that shows only on particular seeds stays
undetected until a suite seed or a real game reaches it. That is accepted, and since 12-21 the
suites play a fixed seed set on purpose (below): a stable test set to measure progress against.

### Seeds: a fixed set, the same every run (2026-12-21)

> "we need a stable test set to see that we are progressing. I.e. we should use the same set of
> seeds per parity suite run. E.g. 1, 2, 3, .. for match 1, 2, 3, .." (user, 2026-12-21)

> "Make sure that all the thousand matches across all parity suites all use a unique seed. I.e.
> not 1,2,3... for star players, 1,2,3.. for cross, etc. It should be 1,2,3... and then 1001,
> 1002, ..." (user, 2026-12-21)
>
> "And still make sure that when we run all the tests again, each match use the same seed again"
> (user, 2026-12-21)

This replaces the 12-05 rule below for the suites. **Every game in the whole test set has its own
seed, no seed is shared by two games of any suite or revision, and every game gets the same seed
on every run.** The seed map `scripts/seed_map.py` gives each suite (and server revision) a fixed
block of 10,000 seeds; the suite's cells, in schedule order, are numbered 1..N, and cell i with k
seeds per cell plays `start + (i-1)k .. start + ik - 1`:

| suite | revision | cells x seeds | games | seeds |
|---|---|---|---|---|
| star | head | 4,012 x 2 | 8,024 | 1-8,024 |
| cross | head | 4,012 x 1 | 4,012 | 10,001-14,012 |
| mirror | head | 330 x 2 | 660 | 20,001-20,660 |
| skill | head | 118 x 10 | 1,180 | 30,001-31,180 |
| options | head | 129 x 10 | 1,290 | 40,001-41,290 |
| view mirror @1.0 / @0 / @1e6 | head | 110 x 2 each | 220 each | 50,001- / 60,001- / 70,001-70,220 |
| BC set | (any) | 1,000 x 1 | 1,000 | 80,001-81,000 |
| mirror | base (3.2.0) | 330 x 2 | 660 | 90,001-90,660 |
| bias | base | 330 x 2 | 660 | 100,001-100,660 |
| skill | base | 118 x 10 | 1,180 | 110,001-111,180 |
| bias | head | 330 x 2 | 660 | 120,001-120,660 |

`python -I scripts/seed_map.py table` prints the current table. Head = `FFB_SERVER_REVISION` set,
base = unset; a suite with no block for the revision is an error (the worker writes NO VERDICT),
never a fallback. A cell is looked up by what it is (its job line, squad or option tag), not by a
worker's line number, so a subset (starrest, the fix round's reds, `--only`) plays each cell's own
seeds; the blocks start on round numbers so a suite gaining a cell never moves another suite's
seeds. `scripts/test_seed_map.py` builds the whole map from the real job files and asserts no seed
appears twice, the map is identical when built twice and each suite fits its block.
`seed_map.py --check <cert>` (run by `cert_tally.py`, which then fails) lists every verdict whose
`seeds=` is not its cell's range. The replay suite has no seeds. Fresh seeds (`seed_alloc.py`,
from 1,000,001 up) never reach the map.

`scripts/cert_chain.ps1` passes the map by default (`-seeds map:<suite>` to the workers,
`map:skill` to `sksweep.py`, `--seeds map` to `options_gate.py`; `view_suite.py` takes
`map:view_mirror_<scale>`); `-fresh` restores the never-played draw. Because a cell's Java side
then repeats, its output comes from the Java-output cache when nothing Java depends on changed
(`scripts/java_cache.py`, `docs/PARITY_PROCESS.md` "Java-output cache"): a run after a Rust-only
fix plays Java for no cell. Verdict lines keep `seeds=a-b` and add `java=hit|miss|...`. Only runs
on the map count (user, 12-21: "Don't use historic data"); verdicts, caches and runs from before it
are not compared against.

**The BC set** (`scripts/bc_set.py --fixed`) plays game i on seed 80,000 + i (`BC_SEED_BASE`, the
map's BC block). Its Java side cannot come from the cache: Java replays the tape the Rust server
recorded, so it changes whenever Rust does.

### How a test iteration works (2026-12-21)

1. **Freeze** one build: the Rust exes and the two jars (`D:/ffb_star/bin/*certN*`), from a commit
   whose `cargo test --workspace` is green.
2. **Run every suite once** on the seed map, every game its own seed (`cert_chain.ps1`; the chain file
   `D:/ffb_scratch/certN/certN_chain.cmd`). Java plays a cell only when the cache has no entry
   for it (`java=miss`); everything else is `java=hit`.
3. **A red goes to an agent the turn it appears;** the suite keeps running. The agent reproduces
   the cell on its own seed, finds the first differing field and the Java line, writes a Rust
   unit test that fails, fixes Rust until it passes, and gates the fix (the red cell, the 10 base
   cells at both revisions, the mechanic's own cells).
4. **Merge** the fix (`cert13`), push.
5. **Re-run only the red cells**, each on its own mapped seeds, on the next freeze. Java comes from the cache,
   so this is a Rust-only run. A whole suite is never re-run because a cell was red.
6. **Repeat 3-5 until every suite is green on the fixed set.**

### When the testing is done (user, 2026-12-21)

> "It's okay if we stop finding bugs. That just means we are done with this backlog, can commit and
> push and plan for the next phase of testing."

The fixed set all green is the finish line. There are no exploration runs on fresh seeds to look
for more differences (the one exception, since 12-22, is the background soak below, which is no
suite and gates nothing). When every suite is green: write the certificate, close the backlog items,
commit, merge, push, and plan the next phase of testing with the user.

### The soak: fresh seeds, beside the suites (user, 2026-12-22)

The suites stay the fixed seed set above. Beside them `scripts/soak.py` plays new games for ever in
the background, to find the bugs the fixed set cannot show. **The soak is the only place fresh seeds
are played, and it is not a test suite, not part of any suite or certificate, and not a gate**: no
verdict of it is tallied, and a cert is green or red without it. Game number n is always the same
game: the suites' own cells in turn (mirror, cross, star, skill, options; the BC set is left out)
on seed 1,000,000,001 + n at the head (1,500,000,001 + n at 3.2.0), the soak blocks of
`scripts/seed_map.py`, above every suite block and the fresh counter. Java's side goes through the
Java-output cache, so playing game n again after a Rust fix is Rust-only (`--replay n`). It runs at
below-normal priority on 2 workers, starts a game only while 5 GB of memory are free, and obeys
`<root>/STOP` and `<root>/PAUSE`; output in `D:/ffb_soak/<name>/` (`games.txt`, `reds.txt` with
the one-line repro command per red, `progress.txt`, `state.json`). **A soak red is fixed like any
red: a Rust unit test from the Java class, then the fix. Its seed joins the fixed set only if no
unit test can hold the bug.**

### Seeds before 2026-12-21: never the same twice

> "Make sure that the order of seeds are not the same over and over in the parity matches. One
> unique seed per run." (user, 2026-12-05)

Every run played seeds no earlier run played (still how `-fresh` and `gate.py` without `--seeds`
work): `scripts/seed_alloc.py` hands out consecutive
ranges from a counter (`D:/ffb_scratch/parity_seed_counter.txt`, from 1,000,001 up, locked for
parallel workers). The suite workers (`sweep_worker.ps1`, `cross_worker.ps1`, `star_worker.ps1`
default `fresh:2`), `sksweep.py` (`fresh:10` from `cert_chain.ps1`), `view_suite.py`
(`fresh:N`) and `gate.py` (`--n 5` without `--seeds`) draw a fresh range per cell, and every
verdict line ends with `seeds=a-b`. An explicit range is only for reproducing a red cell.

### When a parity match is red

1. Localise it (the recipes are in `docs/PARITY_PROCESS.md` and the backlog Log).
2. Read the Java class, write the Rust unit test for the branch, then the fix (Rust only).
3. Re-check that one match-up. The suite runs again at the next milestone.

A game that ends where stock Java throws, and where Rust stops at the same step and state,
counts as a match (`docs/JAVA_DEFECTS.md`). So does a Java HANG that Rust mirrors at the same
step and state (`java stuck_step, rust no_prompt`, JD-011; decided 2026-12-07 under the user's
"prioritize correctness").

## 2c. Running the suites and a single cell correctly and fast

> "When you make them run faster, update the documentation so we always run the test and parity
> runs correctly and fast in the future." (user, 2026-12-07)

**Fast mode (FINISH_BACKLOG S1), always on.** About 80 % of a 2-seed cell used to be the JVM
starting. Every suite worker now keeps ONE persistent Java parity server
(`ParityRunner --serve-port`, `ffb-ai/.../parity/ParityServe.java`): the worker scripts set
`FFB_JAVA_SERVE_DIR` (one folder per worker), the first cell starts the server, the rest reuse
it, and it exits 10 minutes after its last request. Each request carries the cell's arguments and
its `FFB_*` variables, so per-cell settings (stars, coverage bias, client-view dir, ...) apply as
before. Proved byte-identical to the one-JVM-per-cell mode on mirror, star and stats cells
(2026-12-07); about 3x less Java time per cell. A cell with a trace flag (`FFB_TRACE`,
`FFB_DICE_TRACE`, `FFB_DICE_DEEP`) starts its own JVM, since those are JVM options.

| what | how |
|---|---|
| a certification | freeze the pair (`D:/ffb_star/bin/ffb-parity-certN.exe` from `target-fix/release/deps`, `ffb-ai-certN.jar` from `mvn -o -q -DskipTests package`, and from cert25 `tape_replay-certN.exe` from the same build for the replay suite), smoke it in serve mode, then two launchers: `cert_chain.ps1 -suites star,skill,cross,mirror,bias,options,replay -name certN -maxRun 4` (bias and replay from cert25, U5.2 / U2.4) and the view chain (`view_suite.py` per view suite), each started with `start "" /AFFINITY 7FF` from a .cmd (see `D:/ffb_scratch/cert18/*.cmd`) |
| the smoke | `python -I scripts/gate.py --exe <exe> --root D:/ffb_scratch/smoke --mask 0x1F --n 5 PARITY_CP=<jar> bb2025:human bb2020:orc:skaven bb2016:dwarf:elf` (cross pairs while a mirror suite runs) |
| one red cell | `python -I scripts/repro_cell.py --line "<verdict line>" --exe <exe> --out D:/ffb_scratch/<name>`, then run the `run.cmd` it writes; `--seeds S-S` for one seed, `--drive-trace` / `--state-trace` (one seed, ~1 MB-1 GB) to localise; never hand-build an ffb-parity command |
| anything while a suite runs | no core cap since 2026-12-13 (pc 24/7); `D:/ffb_scratch/pinned.cmd` (mask 7FF) only to leave cores free when a suite and a build share the machine |

Guards (so the 2026-12-07 mistakes cannot recur): `ffb-parity` refuses unknown flags, a missing
`--seeds` and more than 1000 seeds without `FFB_ALLOW_LARGE_SEED_RANGE=1` (never set it without
the user); a bare `--seeds N` is a COUNT (seeds 1..N). `--help` prints the flags. Check an exe's
timestamp before running it (`cargo test` does not rebuild `target-fix/debug/ffb-parity.exe`).
Pipes: a driver script must send the harness output to a FILE, not a pipe, because the
persistent server may inherit the cell's output handle (`sksweep.py` does this).

Measured wall times: cert17 (one JVM per cell) star 4,012 cells in 2h10m (~31 cells/min, 3
workers); cert18 (fast mode) star ~60 cells/min with the view mirrors beside it.

## 2b. Replay parity tests

The 2,224 downloaded FUMBBL replays (`D:/ffb_replays`, never re-downloaded without need; 10 s
between requests) are run through both engines and compared: `scripts/replay_parity_check.py`,
2,224 / 2,224 on 2026-11-24 at model level (states and actions). They are real games by real
coaches, so they reach what the agents of the match suites never play.

- They are part of the test strategy, beside the unit tests and the match suites.
- They run at the same milestones as the suites, when the developer judges a milestone reached
  (user, 2026-12-13), and after a change to
  the replay path itself. The corpus is fixed; do not add replays to look for work.
- A replay that differs is handled like a red parity match: read the Java class, write the
  Rust unit test, fix Rust, re-check that replay.
- Rules-level replay parity (dice and decision tapes, `docs/REPLAY_PARITY_PLAN.md`, backlog R6)
  is planned work, not a new test approach.
- 2026-12-15: the Java side is reused by fingerprint, not by jar path. A finished Java output dir
  holds `java_fingerprint.json`: a hash of the jar minus the ffb-ai classes the dump cannot reach
  from `FumbblReplayParser` (ffb-common, ffb-server, libraries taken whole), plus the corpus files'
  sizes and mtimes (`scripts/replay_java_fingerprint.py`). `scripts/replay_java_run.py --jar J
  --out O` reuses a saved output with J's fingerprint (no JVM) or runs Java and stamps O;
  `replay_parity_check.py --java-jar J` does the lookup. A manifest java entry with
  `"fingerprint"` stays valid after its jar is deleted. Test: `scripts/test_replay_java_fingerprint.py`.

## 3. Machine and housekeeping

- Machine hours: any time, the whole machine (user, 2026-12-13: "We can use the pc now 24/7";
  the weekday 16:00-09:00 window and the 70 % cap are gone). Watch memory: one JVM per worker.
  Every run stops by itself.
- Freeze the exe and the jar for a suite run; never rebuild either under a running suite.
- Delete scratch output when it is no longer needed: superseded suite roots, probe and gate
  folders, old frozen builds. Keep the published certification and the newest one.
- Work in small pieces, each green, committed and pushed before the next.

## 4. Checklist before a change is called closed

- [ ] Rust unit test written from the Java class, passing; for a fix, seen failing without it.
- [ ] `cargo test --workspace` passes; the source checkers (`scripts/check_*.py`) are unchanged
      or better.
- [ ] Smoke run green.
- [ ] Committed and pushed; the backlog item ticked with the commit, or marked partly done
      with what is left.
