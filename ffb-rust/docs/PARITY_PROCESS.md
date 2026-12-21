# PARITY_PROCESS.md — How the state-hash parity campaign works

This is the methodology for driving **per-step state-hash parity** between the Java
(`ffb-server`, ground-truth) engine and the Rust engine. It captures the loop, the tracing
toolkit, and the discipline. The campaign timeline is `docs/HISTORY.md` and the working log is `docs/BACKLOG.md`; the RNG *contract* the two
agents obey is `AGENT_CONTRACT.md`; step-port invariants are `docs/step_port/INVARIANTS.md`.

## What parity means

`ffb-parity` runs the SAME game (same seed, roster, edition, tier) through both engines
headless, driving each with a deterministic random agent, and compares a **state hash after
every step**. The Java `ParityRunner` (in `ffb-ai`) and the Rust `random_agent.rs` are two
implementations of the same agent contract; the engines must then produce byte-identical
state hashes step for step. The first differing step is the "frontier".

- **Ground truth is the STOCK Java engine.** Never modify `ffb-common` / `ffb-server` engine
  code. Only these are co-editable: the Rust engine (`crates/*`), `random_agent.rs`, and the
  harness `ParityRunner.java`.
- Editing `ParityRunner.java` means rebuilding the Java jar — do this deliberately: commit the
  Rust side first, rebuild, then re-verify the lineman tier is still 100/100 (a prior incident
  lost uncommitted work to a careless rebuild).

## Run commands

**Read `docs/TEST_STRATEGY.md` section 2c first**: the suites run through their worker scripts
in the fast mode (one persistent JVM per worker), a red cell is re-run only with
`scripts/repro_cell.py`, and everything is pinned to the 70 % mask while a suite runs. The raw
harness (from `ffb-rust/ffb-rust`, after `cargo build --release -p ffb-parity`) needs `--seeds`
and refuses unknown flags; a bare number is a COUNT, one seed is `S-S`.

**The suite seed map (2026-12-21).**

> "Make sure that all the thousand matches across all parity suites all use a unique seed. I.e.
> not 1,2,3... for star players, 1,2,3.. for cross, etc. It should be 1,2,3... and then 1001,
> 1002, ..." and "And still make sure that when we run all the tests again, each match use the
> same seed again" (user, 2026-12-21)

Every game of every suite has its own seed, never shared with another game of any suite or server
revision, and the same seed on every run: `scripts/seed_map.py` gives each suite + revision a fixed
10,000-seed block (star 1-, cross 10,001-, mirror 20,001-, skill 30,001-, options 40,001-, view
mirror 50,001- / 60,001- / 70,001-, BC 80,001-, base mirror 90,001-, base bias 100,001-, base skill
110,001-, head bias 120,001-) and cell i of the suite's schedule its own range in it (table and
rules: `docs/TEST_STRATEGY.md` "Seeds"). Workers look the cell up by its job line (`-seeds
map:<suite>`, `python -I scripts/seed_map.py seeds <suite> <job line>`); head = `FFB_SERVER_REVISION`
set, base = unset; an unmapped cell is a NO VERDICT, never a fallback. `seed_map.py --check <cert>`
(and `cert_tally.py`) flags every verdict whose `seeds=` is not its cell's range. A red is reproduced
and re-checked on its own mapped seeds (`repro_cell.py` reads them from the line; `fix_round.py`
looks them up). A gate outside the suites may still draw never-played seeds from
`scripts/seed_alloc.py` (1,000,001 up, clear of the map):

```bash
./target/release/ffb-parity --help
./target/release/ffb-parity --home human --away human --edition bb2025 --tier 3 --seeds 1000001-1000002
# the same through a persistent JVM (what the suites do): set FFB_JAVA_SERVE_DIR=<a folder>
```

The harness stops at the first failing seed and prints `PARITY FAIL seed=N ... step S:` with
the Java and Rust `state_hash`/`post_hash` for the diverging step. `state_hash(step N)` is the
state entering step N; `post_hash(step N)` is the state after it resolves (== `state_hash(N+1)`).

## Java-output cache (2026-12-21)

> "we need a stable test set to see that we are progressing. I.e. we should use the same set of
> seeds per parity suite run." (user, 2026-12-21)

With fixed seeds (the seed map above) a cell's Java side is the same game every run, so it is played once and kept:
`scripts/java_cache.py` (tests: `scripts/test_java_cache.py`). It wraps one cell,
`python -I scripts/java_cache.py run --cache D:/ffb_java_cache [--mask M] -- <ffb-parity.exe> <args>`,
and serves the harness's Java request itself through the persistent-JVM protocol (S1,
`FFB_JAVA_SERVER`), so it needs no harness change and works with frozen exes too.

**The key** is a sha256 over everything Java's output depends on:
- the jar's bytes (sha256 of `PARITY_CP`; remembered per path, size and mtime in
  `D:/ffb_java_cache/_jar_sha256.json`, so a rebuilt jar is always re-read);
- the Java-side data: every file under the server dir's `teams/` and `rosters/` (what
  `HeadlessGameSetup` loads; a star cell's private server dir included), by content, and the skill
  policy file (`FFB_SKILL_POLICY`) by content -- CRLF read as LF, which neither parser sees, so the
  main checkout and an autocrlf worktree of the same commit share entries;
- the java executable (path, size, mtime) and `JAVA_TOOL_OPTIONS`;
- `FFB_SERVER_REVISION` and every other `FFB_*` variable of the request (game options, stars,
  coverage bias, inducement cash, cards, ...); only path-only variables (`FFB_PARITY_ROOT`,
  `FFB_JAVA_SERVE_DIR`, `FFB_COVERAGE_JSON`, ...) are left out, so an unknown variable can only
  cause a miss, never a wrong hit;
- the ParityRunner arguments: team ids, first seed, `--seed-end`, tier, ruleset, agent, scale,
  class mask (output paths reduced to file names).

**Hit:** the entry `D:/ffb_java_cache/<key[:2]>/<key>/` has its manifest (which repeats the full
key material and must equal it), every file, and every file's sha256 right: the Java logs
(`seed_N_java.jsonl`, `seed_N_java_reports.jsonl`) are written where the harness reads them, Java's
recorded output lines are replayed (the workers count `UNHANDLED_DIALOG` in them), and no JVM
starts. **Anything else is a miss**: a partial or corrupt entry is deleted, the batch goes to the
worker's persistent JVM (`FFB_JAVA_SERVE_DIR`, started exactly as `runner.rs` starts it) and is
stored only if it returned rc 0 with a log for every seed. An entry is built in a temp dir and
renamed into place; nothing is stored with less than 5 GB free on the disk. A cell that makes Java
write other files (`FFB_CLIENT_VIEW_DIR`, `FFB_GAMESTATE_DIR`, ...: the view suites) is passed
through uncached, and a traced cell starts its own JVM as before.

**Every cell says where Java came from:** the wrapper prints `JAVA-CACHE hit|miss|bypass|none ...`
after the harness, and the verdict lines of `sweep_worker.ps1`, `cross_worker.ps1`,
`star_worker.ps1`, `sksweep.py` and `gate.py` end with `java=hit|miss|bypass|none`.

**Where it is on:** `cert_chain.ps1 -javaCache D:/ffb_java_cache` is the default (mirror, bias,
cross, star through the workers' `-javaCache`; skill and options through `FFB_JAVA_CACHE`);
`-javaCache none` turns it off and `-fresh` does too (fresh seeds never repeat). `gate.py` and
`sksweep.py` use it when `FFB_JAVA_CACHE` is set and the seeds are fixed. Not used by the view
suites, the replay suite (it has its own fingerprint) or `repro_cell.py`. Size: see
`python -I scripts/java_cache.py stats`; delete entries of jars no longer in use with the jar's
sha256 from a manifest (`material.jar_sha256`).

Why this is safe where `--reuse-java` was not: `--reuse-java` trusted a jar's size and mtime and
the data files' stamps, kept one manifest per matchup directory, and did not cover the game
options, stars, bias or server revision -- a stale log could be compared and turn a red green
(2026-08-27, "--reuse-java can be silently stale"). The cache keys on the jar's bytes and the data
files' content, carries every `FFB_*` input, is per (cell, seeds), and fails closed.

## The iteration loop

1. **Recompile** the release binary.
2. **Smallest failing seed** — run the range, take the first `PARITY FAIL`.
3. **First divergence** — the reported step is the first hash mismatch. If the *chosen action*
   already differs there, the divergence is that step; if only the hash differs (same action),
   the real divergence is in the *previous* step's resolution (its `post_hash`). When the chosen
   actions match for many steps but a hash differs, the cause is usually an RNG desync a few
   steps earlier — locate its onset by diffing per-step `rng_calls` (it jumps by the extra/missing
   dice at the offending step).
4. **Root-cause ONE divergence** — read the Java step/behaviour that produces the ground-truth
   value, read the Rust translation, and find the single point they differ. No guessing, no hacks.
5. **Rust test** — add a colocated `#[cfg(test)]` test that pins the corrected behaviour.
6. **Verify** — `cargo test -p ffb-engine --release` green; the failing seed advances past the
   frontier; **no regression** (lineman tier 100/100, and the already-green seeds still pass).
   **REVERT immediately if anything regresses.**
7. **Commit** with an explicit path list (never `git add -A`, which would sweep regenerated
   `parity/*.jsonl` and worktrees), message `Parity(<tier>): …`, and append the diagnosis +
   result to `docs/BACKLOG.md`. Delete any temp trace files first so the tree stays clean.
8. **Chain** to the next frontier.

## Tracing toolkit (environment variables)

All are read by the `ffb-parity` binary; combine as needed. `strings` is unavailable on this
box — pipe binary-ish output through `tr -cd '[:print:]\n'` first.

| Var | Effect |
|-----|--------|
| `FFB_TRACE=1` | Rust `RUST_STEP i=N` (one per logged step, `i` == the comparator step index), `RUST_ACT_PICK` (action choice), `RUST_SMA`/`RUST_PICK` (move-target prompt + pick), `DRC_DRAW` (decision-rng draws) **and** Java `JSTEP i=N` / `JAVA_P2` / `JAVA_SMA` / `JAVA_PICK` / `JAVA_PASS` (via `-Dffb.parityDebug=true`). |
| `FFB_DICE_TRACE=1` | Per-die `DICE_TRACE pos=N sides=S result=R`; the Java lines carry a full `caller=` stack (which step/behaviour rolled it) — the ground truth for "what is this die". |
| `FFB_DRIVE_TRACE=1` | `DRIVE step=<StepId> stack_len=…` — one line per Rust step the driver runs; the primary tool for silent stalls / wrong step ordering. |

Both engines share one `GameRng` (game dice) seeded per game; the agent's two streams
(`decision_rng`, `action_rng`) are separate and must be consumed identically by both agents.

### Two diagnostic patterns that recur

- **RNG desync (dice differ / hashes differ but the earlier dice matched):** diff the die
  *positions* — `DICE_TRACE pos=` for the same roll is off by one between engines. Walk back the
  per-step `rng_calls` to find where the count first diverges (0→1); that step rolled one extra
  (or one fewer) die. Then find which roll is spurious/missing and why (a skill re-roll not
  used, a negatrait rolled in the wrong branch, a step that shouldn't run, etc.).
- **State-only divergence (dice match, `post_hash` differs):** compare the state STRINGS at the
  post-step. `FFB_TRACE` emits the Rust `state=` field and the Java `JSTEP state=` line; match on
  the turn marker and diff player by player. Format:
  `h<half>t<turnH><turnA>a<active> b<x>,<y>,<inplay> pa00:x,y,State|a01:…|h00:…`, where
  `away_N = a(N-1)`, `home_N = h(N-1)`.

## Discipline (non-negotiable)

- Fix ONLY the Rust engine / agent / co-editable harness; the Java engine stays stock.
- Root-cause every divergence to a specific Java-vs-Rust difference; add a Rust test; verify
  advance **and** no regression before committing; REVERT if regressed.
- Single-threaded. Never let a subagent mutate git in a shared working dir (a prior parallel
  agent ran `git stash` and wiped work).
- Own the *how*; surface only genuine requirement/goal questions.

## Tiers

The campaign runs progressively richer rosters so each tier exercises new mechanics:
- **lineman v lineman** (`docs/HISTORY.md (formerly PARITY_TIER1.md)`) — movement, dodge, GFI, blocks, pickup, kickoff.
- **full human v full human** (`docs/HISTORY.md (formerly PARITY_TTM.md)`) — adds Block, Dodge/Catch (catchers), Pass, and
  an **Ogre** (Big Guy: Bone Head, Throw Team-Mate) → negatrait rolls, pass/catch re-rolls,
  blitz/foul edge cases.
- **ogre v ogre** — exercises Throw Team-Mate (no human roster has a Right-Stuff/throwable
  player).

## Coverage

`docs/COVERAGE_REPORT.md` (+ `coverage_report.html`) show which mechanics a parity run actually
exercised — actions, dice, injuries, kickoff events, the `GameEvent` catalog. Coverage is a
*breadth* check (did we touch mechanic X), separate from the per-step hash *correctness* check.

## A sweep is only VALID if the run exits 0 and prints `rust_total`

`grep -c "^PARITY FAIL"` counts the ABSENCE of failure lines, which is also what you get when the
harness dies before comparing anything. On 2026-08-14 a whole bb2020 matrix was reported green this
way: the Rust engine panicked on the first game of every roster
(`bb2020/stand_firm_behaviour.rs:37`), the process exited 101, and every roster read "0 fails".

### The harness now makes this failure mode impossible (2026-08-14)
A Rust panic no longer aborts the process. Each game runs inside `catch_unwind`; a panic is recorded
as a **parity FAILURE for that seed** (Java played the game, Rust could not — that *is* a divergence),
the sweep continues, and the verdict line names it:

    RUST PANIC seed=1 (human vs human): StandFirmStepModifier: step_state must be StepPushbackHookState
    PARITY: 0/3 passed, 3 FAILED. [3 RUST PANIC(S) — counted as failures]

So a dead engine now reports `0/N passed` instead of producing zero output for a
`grep -c "PARITY FAIL"` to misread as success.

**Use the POSITIVE signal the harness already prints — do not count the absence of failures.**

    PARITY: 100/100 games match[, but required coverage items are MISSING]

That line states how many games were actually COMPARED. Grep for it, and check the denominator is
the seed count you asked for:

    out=$(./target/release/ffb-parity --home R --away R --edition E --tier 3 --seeds 1-100 --no-abort 2>&1)
    echo "$out" | grep -oE "PARITY: [0-9]+/[0-9]+ games match"   # empty => NOTHING RAN

Supporting guards:
- **exit code**: a panic is **101**. Note a clean parity run still exits **1** when the tier-3
  coverage checklist has missing items, so exit != 0 does NOT mean parity failed — but 101 does mean
  the process died.
- **the combined timing line** `TIMING java_total=… rust_total=… (N seeds; batched JVM)`. A run that
  prints only the java-only `TIMING java_total=… (batched JVM, N seeds)` never finished its Rust
  loop.
