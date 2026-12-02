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
- Older ledgers (`HARDENING_BACKLOG.md` §Q, `BACKLOG.md`) are history. Their open items are owned
  by R items through the carry-over table; read the §Q text of an item for its detail.

## Non-negotiable rules

The backlog's "Ground rules" apply in full. In addition:

- **Java is the truth and the Java engine is never edited.** Only Rust `crates/*` and the harness
  (`ffb-java/ffb/ffb-ai`) change; harness changes are mirrored on both sides in one commit.
- **Verify before you fix.** Findings marked *(verify)* came from scans. Open the Rust file and
  the Java class and confirm the gap. If the audit was wrong, close the item with the evidence.
- **Closure needs proof:** a unit test derived from the Java class and shown to fail without the
  change, or a parity gate where the mechanic fired in both engines with equal counts.
- **Clock.** 08:00–20:00: code, unit tests, docs, single-pair gates of ≤20 seeds from a second
  target dir (`CARGO_TARGET_DIR=../target-fix`). No release build of the main target, no Maven,
  no suite, no census. 21:00–07:00: suites and censuses, pinned (`start /AFFINITY 7FF`), in
  resumable chunks, stopped before 08:00. Never rebuild the exe or the jar under a running suite.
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
6. **Gate** per the item's done-criterion: `cargo test --workspace`, the item's gate, the standing
   smoke gate. Confirm the mechanic fired (grep the report stream on both sides, compare counts).
   A worse number is not a reason to revert: diff the failing seed sets and root-cause.
7. **Record.** Commit with explicit paths and push. Tick the item with the commit hash, or mark
   `[~]` with what is left. Append a Log entry: item, what was verified or changed, gate numbers
   with counts, refuted hypotheses. Rewrite RESUME HERE with the next concrete step.
8. **Report** in a few lines and continue with the next iteration.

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
