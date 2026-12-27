# Fast core: speed (F15, 12-27)

Branch `fast-core-start` (worktree `ffb-fast-start-wt`), on `origin/fast-core` at `39fd9264a`
(m31). Other agents' builds and runs shared the machine (16 logical CPUs) the whole time. So
every number comes with the existing engine's time from the same run (`alone_mean`) and the
ratio, and each A/B pair ran back to back. The engine's own time moved by up to 40 % between
runs on the same code, so read the ratios and the per-kind rows, not the absolute ns.

Executables (kept under `D:/ffb_fast/runs_start/`): `p1_bench_A.exe` is m31 as merged,
`p1_bench_F.exe` is the kept state. `B` to `E` are the intermediate builds named below.

## Baseline (m31, exe A)

`fast-bench --speed --verify-fastpath --reps 100`; sizes: Position 4,520 B, Machine 3,368 B, Ctx
4,648 B.

| Matchup | seeds | decisions | apply mean / min ns | copy ns | engine alone_mean ns | ratio | fast path |
|---|---|---|---|---|---|---|---|
| lineman v lineman | 1-20 | 18,885 | 122.0 / 118.1 | 46.7 | 59,627 | 488.6 | 87.5 % |
| nurgle_sk mirror (`@data/teams_skills`, skill-heavy) | 31001-31010 | 9,548 | 218.0 / 211.1 | 51.3 | 75,644 | 347.0 | 80.6 % |
| chaos_dwarf+star.akhorne v khorne+star.max_spleenripper (stars) | 1-10 | 108,986 | 39.8 / 36.4 | 54.1 | 8,652 | 217.3 | 6.9 % |

The star row is dominated by 99,937 `Juggernaut <- UseSkill Block true` decisions: a loop of the
random agent. The diff harness stops it after 1,000 decisions ("no progress"); `--speed` does
not. Without that loop, the star games' rows are like the others.

Self-play on the legal lists (`--selfplay --matchups lineman:lineman --seeds 1-20 --reps 0
--kinds 2`): `legal()` takes 8.7-9.7 µs a decision, about 90 % of a decision. The hash takes
260 ns (hot: the fastest of four batches of 16), copy about 31 ns, apply 0.8-1.0 µs (this
column carries the clock's own cost). BlockRoll is 37 % of the decisions and InitMoving is
16.7 % of the `legal()` time (234 codes a decision).

In the nurgle games one row stood out: `InitSelecting <- EndTurn`, 207 times at 2,121 ns, all
of them off the fast path (`MISS TurnEndPlayer` 190, `NewHalf` 17). That was about 21 % of all
apply time, and it came from any Pick-me-up player on the pitch.

## Changes

| # | Change | Files | Measured (A/B back to back) | Kept |
|---|---|---|---|---|
| 1 | The end-of-turn fast path holds a Pick-me-up player only when PickMeUp's own search finds a prone team-mate within three squares (`pick_me_up::eligible`, taken out of `start` unchanged). Before, any Pick-me-up player on the pitch sent the turn end to the machine. | `fastpath.rs` (`turn_end_players`), `steps/pick_me_up.rs` | nurgle: apply mean 242.4 → 219.3 ns (−9.5 %), min 234.5 → 210.1; second pair 223.0 → 198.5 (−11.0 %), min 215.2 → 189.8 (−11.8 %). Ratio 352 → 429 and 360 → 437. `EndTurn` row 2,306 → 758 ns and 2,175 → 719 ns. Fast path 80.6 → 82.6 %. lineman: no change (no Pick-me-up players; 87.5 % both; the apply pairs were within noise, ±10 %). | yes |
| 2 | Hash: a stack carrying a fast-path mark (Select or Move constant) hashed as one cached digest of its constant. The board was hashed in one branch-free pass that packs the squares and states of the occupied slots only. Used skills were hashed as a mask plus the non-empty sets. | `state_hash.rs` | Hot hash 261 vs 260 ns (exes D vs E: the same bench, only `state_hash.rs` differs). A first version: 408 vs 408 ns (B vs A, mean of 16). | no: no measurable win |
| 3 | `Stack::copy_from` does nothing when the target and source carry the same mark other than 0 | `stack.rs` | Self-play copy 31 → 96 ns (slower). `--speed` copy 59.5 vs 61.7 (no change). | no |

## Tooling added (bridge, no cache key)

- `fast-bench --speed` takes the skill-directory and star matchup names (`nurgle_sk@data/...`,
  `team+star.x`), so the heavier matchups can be timed. Set `FFB_TEAMS_DIR` and
  `FFB_STARS_DIR`.
- `fast-bench --selfplay --kinds 2` adds a `hash_ns` column: per decision, the fastest of four
  batches of 16 `Game::hash` calls.
- `fast-bench --selfplay --scaling 1,2,4,8,14`: N threads each play the whole job list `--reps`
  times. The output is a `SELFPLAY-SCALING` line with decisions/s, per thread and efficiency.
- A test: at every decision of random games on the legal lists (lineman, human/orc,
  skaven/lizardman, undead/chaos), a fork hashes as its source. A fork whose stack lost its
  fast-path mark also hashes the same.
- The random action-tail test now plants a Pick-me-up player next to a prone team-mate in one
  case in ten, so the "moved on to PickMeUp" shape still occurs often enough to judge.

## Parity of the kept state (exe F)

- Tests: ffb-fast 1,499 passed, 4 ignored, plus 3 source checks; ffb-fast-bridge 102 passed,
  6 ignored, plus 2 source checks; ffb-fast-start 7 and ffb-fast-io 2 passed.
- The ten sets from `D:/ffb_fast/cache2` with `--ledger` (output `D:/ffb_fast/runs_start/p1_<set>`):

| Set | Games | Decisions | Differences | Panics | Outs | Hits | Wall |
|---|---|---|---|---|---|---|---|
| full | 13,612 | 10,310,090 | 0 | 0 | 0 | 100 % | 110.1 s |
| bias | 492 | 339,903 | 0 | 0 | 0 | 100 % | 3.7 s |
| skill_dir | 862 | 655,604 | 0 | 0 | 0 | 100 % | 6.8 s |
| options | 1,000 | 762,361 | 0 | 0 | 0 | 100 % | 8.4 s |
| star | 6,560 | 4,994,937 | 0 | 0 | 0 | 100 % | 48.2 s |
| inducement | 200 | 149,218 | 0 | 0 | 0 | 100 % | 1.4 s |
| inducement_same | 20 | 14,177 | 0 | 0 | 0 | 100 % | 0.2 s |
| forced | 720 | 497,443 | 0 | 0 | 0 | 100 % | 4.5 s |
| forced2 | 760 | 534,282 | 0 | 0 | 0 | 100 % | 5.0 s |
| options2 | 280 | 228,187 | 0 | 0 | 0 | 100 % | 2.1 s |

  The cache keys did not change (full: `afd7d2349f4804c7`, conversion `955629022686dde5`), and
  nothing was reconverted or recorded. No file that feeds a cache key was changed.
- `--verify-fastpath`: 0 mismatches on lineman (18,885 decisions), nurgle_sk (9,548) and the
  star games (108,986).
- Engine self-play (`--legal-engine-selfplay --no-cache`, f1_matchups18, 720 games): 0
  differences, 0 panics, 37.5 s.

## Scaling (exe F, lineman self-play, `--reps 20`, shared machine)

| Threads | decisions/s | per thread | efficiency |
|---|---|---|---|
| 1 | 57,920 | 57,920 | 1.00 |
| 2 | 111,870 | 55,935 | 0.97 |
| 4 | 196,533 | 49,133 | 0.85 |
| 8 | 218,366 | 27,296 | 0.47 |
| 14 | 299,790 | 21,414 | 0.37 |

Up to 4 threads the scaling is close to linear. From 8 threads on, the other lanes' runs and the
SMT siblings share the cores. The fast core has no shared mutable state on the hot path:
`Game` owns its position, machine and dice, and the per-match tables are read-only. So no
bottleneck inside the fast core was found. Re-measure on an idle machine before reading the
8/14 points as a limit.

## Not done, and why

- PGO: no `llvm-profdata` on the machine. Installing `llvm-tools-preview` changes the rustup
  components file, which is part of every lane's slow cache key: a whole-cache miss for all
  lanes. It needs a decision across the lanes first. The steps, once allowed: `rustup component
  add llvm-tools-preview`; build with `RUSTFLAGS=-Cprofile-generate=D:/pgo`; run `fast-bench
  --selfplay` and `--speed` on the ten matchup sets; `llvm-profdata merge -o D:/pgo/m.profdata
  D:/pgo`; rebuild with `-Cprofile-use=D:/pgo/m.profdata`; then all tests and the ten sets.
  Note that the slow key also covers RUSTFLAGS, so a PGO build needs its own cache.
- `target-cpu=native`: RUSTFLAGS are in the slow key, so the whole cache misses. It needs its
  own target dir and cache; not measured.
- Copy size and layout: the used-skill sets are about 2 KB of the 4,520 B Position. Compacting
  them, or moving the rarely written parts out of what is copied, changes `state.rs`. That file
  is in the conversion key, so every set reconverts. Left to the lane that owns the cache
  (another agent was re-recording it during this work).
- Precomputed per-player masks for the hot scans: `players.rs` is in the conversion key, same
  as above.
- `legal()` route-search reuse: `legal.rs` belongs to the legal lane. It is the biggest cost
  by far (about 90 % of a self-play decision; InitMoving at 31 µs and InitBlocking at 53 µs a
  decision), so it is the next place to win.

## Next steps

1. In `legal()`, reuse one route search per mover across the codes of a decision (InitMoving
   and InitSelecting (declared)). Also cut the copy and apply trial per code for BlockRoll and
   Pushback (`avg_trials` 9 and 48).
2. An agreed cache-key change across the lanes, for the Position layout (used skills compacted)
   and per-player masks. Then re-run the ten sets once.
3. The remaining misses at the end of the turn and at activation in skill-heavy games
   (`NotMoveDeclaration` for Blitz, `NegatraitFailed`, `BlockSkill`), each about 0.4-1 % of
   decisions at 1-2 µs.
4. PGO and target-cpu, once a second cache is acceptable.
