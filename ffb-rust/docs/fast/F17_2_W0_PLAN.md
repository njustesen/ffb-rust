# F17.2 W0: measurement plan (draft, 01-01)

Before the model view commits to building a whole `ffb_model::Game` per apply
(F17_2_MODEL_VIEW.md section 3.3), W0 measures the three numbers that design guessed:

1. the size of one `Game` JSON;
2. the cost of building a `Game`;
3. the fill time of the side file of model hashes.

W0 also measures the number of model snapshots per apply, which decision 1 added. Nothing here
is built yet. This page says what is measured, how, on what, and what each result decides.

## Ground rules

- Rust only. Never Java, never `ffb-parity` parity mode, never a script under `scripts/`.
- Timings on a quiet machine: one thread, the `fast` profile (the certified build's profile),
  5 interleaved rounds, the median reported, with min and max. Differences under about 2 % are
  layout noise (the m39 speed work measured 0.8-1.5 % between builds of the same code).
- Positions: the same three sets as SPEED.md, so the numbers sit beside the fast core's:
  - lineman mirror, seeds 1-20;
  - k1_scope;
  - star, Morg v Varag.

  Both agents play each set. Every decision of every game is measured, not a sample.
- The probe code goes in its own `fast-bench` mode (`--model-probe`) and in bridge functions
  used only by it. It changes nothing a certified run executes. The slow cache key does not
  move, because the probe is in neither key's files (build.rs `SLOW_FILES`, the conversion
  closure).

## 1. Size of one `Game` JSON

At every decision, on the existing engine's `Game`:

- `serde_json::to_vec(&game.to_json_value())`: total bytes.
- The bytes of each top-level section: the field model, each team, each turn data, the game
  result, the acting player, the report list, the options, the scalars. These are the
  sections the side file hashes one by one (F17_2 section 4.4).
- The same for the snapshots inside an apply (item 4): a snapshot is a whole `Game` too.

Reported: min, median, p99 and max per set, overall and per section, and bytes per decision
including the snapshots.

This decides:

- The side file's size. Section 4.4 estimates about 100 B per decision of hashes, and
  140-280 GB for full JSON. The measured JSON size confirms or replaces the second figure,
  which is the case for hashes.
- Whether the report list dominates the JSON. If it does, the model comparison may hash the
  reports apart from the rest, since F17.1 already compares them.

## 2. Cost of building a `Game`

The builder does not exist before W1-W3, so W0 brackets its cost:

- **Lower bound:** `Game::clone` of the engine's game at every decision. A build writes at least
  as much memory as a clone.
- **Upper bound:** `Game::from_json_value(&game.to_json_value())`: a full rebuild through JSON,
  which is how a naive adapter would make a `Game` from a table.
- **For scale:** on the same decisions, `convert::position_of` (about 75 us today), the
  engine's `state_hash`, and the engine's own time per decision (about 99 us at m38, SPEED.md).
- **Per part:** `Team` (two per build, mostly static: a candidate for the `MatchStatic` copy),
  `FieldModel`, `TurnData`, `GameResult`. This shows which parts an incremental build would
  keep between applies.

This decides:

- If the lower bound plus the measured fill of the fields the position holds (the board, the
  scalars, the acting player: estimated from the per-part clone times) stays under about half
  the engine's 99 us per decision, build a `Game` per apply (section 3.3) as designed.
- If it comes near 99 us: come back with the incremental design for a decision. That design
  keeps one persistent `Game` per game, copies the static parts once, and writes only the parts
  an apply dirtied (flags set by the recorder behind `RECORDS`, nothing on the path without
  records).
- The snapshot count of item 4 multiplies this cost on the GUI path. On the agent path only the
  decision's `Game` is needed.

## 3. Fill time of the side file

The side file holds, per recorded decision (and per snapshot), one 64-bit hash per JSON
section. It is filled by replaying the recorded actions on the existing engine, the same replay
`Recorder::rerun` does, with no agent and no fast core.

- Measure the replay alone, then replay plus the section hashes, on three cert sets: options
  (1,000 games), scenes (72 games, long), and a 500-game slice of star.
- Reported: seconds per game, seconds per 1,000 decisions, the hash share of the time, and
  bytes per decision written.
- Extrapolate to every m39 cert set from its decision count: the table in CERTIFICATION.md.
  The fill runs once per cache and again only when the model key changes.

This decides:

- Whether the gate on every cert set (decision 3) is cheap enough to fill in one pass. A guess
  from the m39 run: recording ran at about 3 games/s at 4 threads. A replay without the agent
  and the fast core should be faster.
- The model key's contents: the files the side file depends on (the canonicaliser, the
  section split, ffb-model's JSON). This is the same rule as the slow key: nothing of the fast
  core.

## 4. Model snapshots per apply (decision 1)

At every apply: the number of steps that added reports, which is the number of
`DriverGameState::report_snapshots` the server would sync. Counted on the existing engine with
`begin_report_snapshots` / `take_report_snapshots` around the apply.

Reported: the distribution per set (0, 1, 2, ..., max) and the mean.

This decides:

- The cost of the GUI path: (snapshots + 1) times the build cost of item 2.
- The side file's size: (snapshots + 1) times the hashes per decision.
- Whether the recorder keeps whole snapshots, or only the sections an apply changed, when
  snapshots are frequent.

## Output

A section "W0 measurements" in F17_2_MODEL_VIEW.md:

- the four tables above;
- the build-a-`Game` go or no-go, against the rule in item 2;
- the side-file size and fill time for the cert sets.

The measurement log goes under `D:/ffb_fast/f17_2_w0/`.

Size: 1-1.5 days, inside W0 (F17_2 section 6.1).
