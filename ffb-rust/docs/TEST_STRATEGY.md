# Test strategy

Decided by the user on 2026-12-04, after two nights went into playing tens of thousands of
parity games while the backlog stood still. The user's words are quoted; the rest is how they
are applied. This file is binding: `CLAUDE.md` points here, and the loop command
`/finish-iter` and `docs/FINISH_BACKLOG.md` follow it. Where another document says otherwise,
this one wins.

## The rule in one paragraph

> "We test with unit tests and some parity matches."

A change is **proved by unit tests, written on both sides**. Parity matches are a **small check
beside them**, at fixed sizes. Progress is counted in **backlog items closed**, never in games
played or differences fixed.

## 1. Unit tests, on both sides

> "I always want all unit tests on both sides to ensure parity."

- Every new or changed behaviour gets the **same test in Java and in Rust**: same name (camelCase
  in Java, snake_case in Rust), same setup, same assertions.
- **Java first.** Write the Java test and run it against the Java engine. That is what proves
  what Java does. Then write the Rust test. A Rust test written from reading Java proves only
  that Rust does what the author believes Java does.
- The test is derived from the Java class under test, branch by branch. Cite the Java file and
  line in the test's doc comment.
- Show that the Rust test **fails without the change** when the change is a fix.
- A test that exists on one side only is **unfinished work**: say so in the commit message and
  in the backlog. Do not call the change closed.
- If the Java fixtures cannot set a case up, say that plainly. Do not ship a weaker test as
  equivalent.

Where they live:

| side | location | run |
|---|---|---|
| Java | `ffb-java/ffb/ffb-ai/src/test/java/...` (the fixture is `ai/defects/DefectFixture.java`); server-only code may be tested under `ffb-java/ffb/ffb-server/src/test/java/...` | from `ffb-java/ffb`: `mvn -o -q -pl ffb-ai test -Dtest=<Class>` |
| Rust | `#[cfg(test)]` module of the file under test | `cargo test -p <crate> -- <name>`, and `cargo test --workspace` before a push |

The Java **engine** (`ffb-server/src/main`, `ffb-common/src/main`) is the oracle and is never
edited. Java tests are not engine code. Tests that pin a Java defect live apart
(`java_defects/` in Rust, `ai/defects/` in Java).

Known gap, 2026-12-04: the 4,635 Java tests of the August test-equalization campaign are not
in this repository (they were written in another checkout that is off limits), and the
Rust-only tests written on 2026-12-03 and 12-04 owe their Java twins. `FINISH_BACKLOG.md`
tracks both.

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

### When a parity match is red

1. Localise it (the recipes are in `docs/PARITY_PROCESS.md` and the backlog Log).
2. Write the Java test that pins what Java does, then the Rust test, then the fix (Rust only).
3. Re-check that one match-up. The suite runs again at the next milestone.

A game that ends where stock Java throws, and where Rust stops at the same step and state,
counts as a match (`docs/JAVA_DEFECTS.md`). Whether a Java HANG mirrored the same way counts
is an open question to the user (2026-12-04); until answered it is red.

## 3. Machine and housekeeping

- Machine hours: weekdays 16:00 to 09:00 only, unless the user says otherwise for a given
  period. Every run stops by itself.
- Freeze the exe and the jar for a suite run; never rebuild either under a running suite.
- Delete scratch output when it is no longer needed: superseded suite roots, probe and gate
  folders, old frozen builds. Keep the published certification and the newest one.
- Work in small pieces, each green, committed and pushed before the next.

## 4. Checklist before a change is called closed

- [ ] Java test written and passing against the Java engine.
- [ ] The same test in Rust, passing; for a fix, seen failing without it.
- [ ] `cargo test --workspace` passes; the source checkers (`scripts/check_*.py`) are unchanged
      or better.
- [ ] Smoke run green.
- [ ] Committed and pushed; the backlog item ticked with the commit, or marked partly done
      with what is left.
