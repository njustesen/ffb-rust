---
description: Run one iteration of the FFB finishing campaign (§R) — work the next item of docs/FINISH_BACKLOG.md
---

Run ONE iteration of the finishing campaign, then report and hand off to the next iteration.

## Goal

**The port is complete and verified: item R8.1 of `ffb-rust/docs/FINISH_BACKLOG.md` is met.** The
Java FFB engine and server run in Rust, function by function, each edition dispatched as Java
dispatches it, every mechanic Java can reach counted in a cert suite in both engines, the Java
Swing GUI playing on the Rust server with Java's server features.

## Where it stands

- The queue is **`ffb-rust/docs/FINISH_BACKLOG.md`**. Read its RESUME HERE, its Decisions, and the
  tail of its Log first. Do not re-run a refuted hypothesis.
- `git status` before anything else. Uncommitted work from a previous iteration is finished or
  understood first, never discarded.
- Older ledgers (`archive/HARDENING_BACKLOG.md` §Q, `BACKLOG.md`) are history. Their open items are owned
  by R items through the carry-over table; read the §Q text of an item for its detail.

## Non-negotiable rules

The backlog's "Ground rules" apply in full. In addition:

- **Java is the truth and the Java engine is never edited.** Only Rust `crates/*` and the harness
  (`ffb-java/ffb/ffb-ai`) change; harness changes are mirrored on both sides in one commit.
- **Verify before you fix.** Findings marked *(verify)* came from scans. Open the Rust file and
  the Java class and confirm the gap. If the audit was wrong, close the item with the evidence.
- **`ffb-rust/docs/TEST_STRATEGY.md` is binding (user, 2026-12-04). Read it every iteration.**
  Closure needs a Rust unit test derived from the Java class (cite file and line), shown to
  fail without the change. A parity gate is a small check beside it (15-game smoke plus the
  affected match-up). Java-side tests are optional; no other test approach.
- **No seed sweeps; suites and cert chains at milestones, by your own judgement.** Suite sizes
  are fixed (mirror 2 seeds, cross 1, star 2, skill 10). **Seeds (user, 2026-12-21): every game
  of every suite has its own seed from `scripts/seed_map.py`, never shared, the same on every
  run; Java comes from the Java-output cache, so a re-run after a Rust fix is Rust-only. Reds
  are fixed and re-checked on their own seeds; the fixed set all green = the round is done
  (commit, push, ask the user to plan the next phase). No fresh-seed exploration.** The suites, the replay runs, the final
  certification R8.1 and the BC set R9.1 run when you judge a milestone reached and the machine
  time is worth it (user, 2026-12-13: "use your own judgement, considering what makes sense at
  the time"). Never to look for work. Progress is backlog items
  closed, not games played or differences fixed.
- **Clock.** The machine is free 24/7, all cores (user, 2026-12-13: "We can use the pc now
  24/7"); watch memory, one JVM per worker. Unit tests and the smoke run from a second target
  dir (`CARGO_TARGET_DIR=../target-fix`). Never rebuild the exe or the jar under a running suite.
- **Bash:** one bare command per call, no `&&`, `;`, `|` or redirects.
- **Git:** explicit paths in `git add`; never `git checkout --` a probed file (remove probes with
  targeted edits and read every `-` line); push after every green item.
- Never `tail -f` a worker log. Never two runs of one edition + matchup at once. No verdict from
  `--reuse-java`.

## Iteration procedure

1. **Orient.** RESUME HERE and the Log tail. If a night run was started, check whether it ended
   and tally it before anything else.
2. **Pick** the first open item, top to bottom, whose work fits the clock. If the first open item
   needs the night and it is day, take the next day-sized item and say so in RESUME HERE.
   Skip `[!]` items.
3. **Size it.** An item too large for one iteration is split into lettered sub-items in the
   backlog (`R4.2a`, `R4.2b`, …), each with its own done-criterion. Work the first.
4. **Verify** the finding in code against the Java class.
5. **Port 1:1.** Read the Java first. Same methods, same order, same control flow. Write the test
   from the Java, run it red, then green.
6. **Check** per `TEST_STRATEGY.md` section 4: the Rust unit test passes,
   `cargo test --workspace` passes, the source checkers are unchanged or better, the 15-game
   smoke is green. Larger runs per the milestone rule above.
7. **Record.** Commit with explicit paths and push. Tick the item with the commit hash, or mark
   `[~]` with what is left. Append a Log entry: item, what was verified or changed, gate numbers
   with counts, refuted hypotheses. Rewrite RESUME HERE with the next concrete step.
8. **Report** in a few lines and continue with the next iteration.

## Running the harness by hand (user, 2026-12-07: "Make sure such mistakes doesn't happen again")

- **Suites always run in the fast mode** (one persistent JVM per worker via
  `FFB_JAVA_SERVE_DIR`, set by the worker scripts): `docs/TEST_STRATEGY.md` section 2c has the
  certification, smoke, red-cell and pinning recipes. Read it before starting any run.

- **Reproduce a red only with `scripts/repro_cell.py --line "<verdict line>" --exe <exe> --out
  D:/ffb_scratch/<name>`**, then run the `run.cmd` it writes. Never assemble an `ffb-parity`
  command line by hand. The script takes the seeds as a range from the line, refuses more than
  20 seeds, refuses a stale exe, and pins to mask 7FF.
- The harness refuses unknown flags and a missing `--seeds`, and needs
  `FFB_ALLOW_LARGE_SEED_RANGE=1` for more than 1000 seeds. Never set that variable without the
  user.
- Before running ANY exe, check its timestamp against the last source change (`ls -la`).
  `cargo test` does not rebuild `target-fix/debug/ffb-parity.exe`; build it with `--bin`.
- No core cap since 2026-12-13. `D:/ffb_scratch/pinned.cmd` (mask 7FF) only to leave cores free
  when a build or probe shares the machine with a suite.
- `FFB_TRACE=1` writes about 1 GB per game: use `FFB_DRIVE_TRACE` and `scripts/report_diff.py`
  first.

## Localising a parity red

`FFB_TRACE=1` to a log, then `python scripts/statediff_step.py <trace.log> --step <index+1>`;
`FFB_DRIVE_TRACE=1` for which step consumed which die; `FFB_DICE_TRACE=1` on both engines, compared
by `sides=` / `result=`, never by `rng_calls`; `python scripts/report_diff.py` for the report
streams. Find the live path first: grep `step/driver.rs` `make_step` and `make_step_for` for the
arm that dispatches the StepId. Probe both engines and diff the probes. A seed that flips on one
build is HashMap order: repeat it before triaging. Check the exe timestamp against the last engine
edit before any gate.

## Questions

How to do something is yours to decide. A question about the goal or the scope (drop a feature,
accept a difference from Java, change what a suite certifies) marks the item `[!]` with the
question in the backlog; ask it once and carry on with the next item.

## Stopping

Do **not** stop the loop on your own judgement, not at a stall and not on a hard divergence.
Switch tactics: a smaller sub-item, a fixture test that isolates engine from harness, the next
item. The loop ends when R8.1 is met or when the user says stop.

Chain iterations in the same turn while there is day-sized work. Hand off with ScheduleWakeup at
the 60 s floor only to span turns; while a night suite runs, use a long fallback (1200 s or more)
and do day-sized work that does not touch the frozen exe, the jar or the suite scripts.

An iteration that root-causes but does not fix is a legitimate outcome if it is labelled one:
commit the investigation, report the gate as unchanged, name the next concrete step.
