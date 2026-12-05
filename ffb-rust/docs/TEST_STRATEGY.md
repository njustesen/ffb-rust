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
| cross | different rosters | 4,012 | 2 | 8,024 |
| star | rosters with a hired star player | 4,012 | 2 | 8,024 |
| skill | squads built so that each skill fires | 121 | 10 | 1,210 |
| view mirror | what the server sends each coach's client, mirror cells | 330 | 2 | 660 |
| view cross, view star | the same for cross and star cells | 4,012 each | 1 | 4,012 each |

These are the defaults of `scripts/sweep_worker.ps1`, `cross_worker.ps1`, `star_worker.ps1`
and the sksweep call in `scripts/cert_chain.ps1`. A new suite (for example the planned
"options" suite) starts at about 1,000 games.

### When they run

| level | what | when | who decides |
|---|---|---|---|
| smoke | 3 match-ups, one per edition, 5 seeds each (15 games), plus the one or two match-ups that exercise the change | after each backlog item, before the push | the developer |
| re-check | the one match-up a suite showed red, 2 to 5 seeds | after its fix | the developer |
| suites | the four game suites at the sizes above (views only while GUI work is active) | at a milestone: a baseline, the end of a backlog group, the final certification | **the user** |

### What is not done

- No seed sweeps: no playing a schedule on more seeds to look for differences.
- No suite or cert chain started to find work, or because the machine is free.
- No re-running a whole suite because one cell was red: fix it, re-check that cell.
- No verdict from a reused Java process (`--reuse-java`), and never two runs of one edition and
  match-up at the same time.

This gives something up, knowingly: a difference that shows only on particular seeds stays
undetected until a suite seed or a real game reaches it. That is accepted.

### Seeds: never the same twice

> "Make sure that the order of seeds are not the same over and over in the parity matches. One
> unique seed per run." (user, 2026-12-05)

Every run plays seeds no earlier run played: `scripts/seed_alloc.py` hands out consecutive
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
counts as a match (`docs/JAVA_DEFECTS.md`). Whether a Java HANG mirrored the same way counts
is an open question to the user (2026-12-04); until answered it is red.

## 2b. Replay parity tests

The 2,224 downloaded FUMBBL replays (`D:/ffb_replays`, never re-downloaded without need; 10 s
between requests) are run through both engines and compared: `scripts/replay_parity_check.py`,
2,224 / 2,224 on 2026-11-24 at model level (states and actions). They are real games by real
coaches, so they reach what the agents of the match suites never play.

- They are part of the test strategy, beside the unit tests and the match suites.
- They run at the same milestones as the suites, when the user says so, and after a change to
  the replay path itself. The corpus is fixed; do not add replays to look for work.
- A replay that differs is handled like a red parity match: read the Java class, write the
  Rust unit test, fix Rust, re-check that replay.
- Rules-level replay parity (dice and decision tapes, `docs/REPLAY_PARITY_PLAN.md`, backlog R6)
  is planned work, not a new test approach.

## 3. Machine and housekeeping

- Machine hours: weekdays 16:00 to 09:00 only, unless the user says otherwise for a given
  period. Every run stops by itself.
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
