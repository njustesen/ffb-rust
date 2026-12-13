# Upstream merge (backlog §U1)

Upstream: `https://github.com/christerk/ffb`, branch `master`. A history-only clone for this work
lives at `D:/ffb_upstream` (not version-controlled here; re-create with
`git clone --no-checkout https://github.com/christerk/ffb.git D:/ffb_upstream`).

## U1.1 The base (2026-12-13)

**`ffb-java/ffb` derives from upstream `1888d61294e7a0fe0efd3bf0154c413a2a91c6a7`**
(2026-03-31, "Filter out config records with null entries as those result from unknown
skills/injuries e.g. from a different ruleset"), on upstream `master`, project version 3.2.0.
Upstream `master` was 875 commits further on 2026-12-13 (head `25e2eec3e`).

How it was found (`scripts/upstream_base.py`): the git blob of every `src/main` file of
`ffb-common` and `ffb-server` at our import commit `60ad6f0fd` (2026-06-01) against the tree of
each of the 1,219 upstream commits from 2025-10-01 to 2026-06-02. `1888d612` differs in 8 of
2,310 files; the next best commits differ in 9. At our HEAD 17 files differ, all listed below.

The earlier note that "our engine differs from `../ffb` in 66 server and 10 common files"
compared against a later upstream checkout; it is not a measure of local patches.

## Every local engine patch

As a patch series on the base: `ffb-java/upstream_patches/0001..0005` (built by
`scripts/upstream_patches.py`, branch `local-hooks` in `D:/ffb_upstream`). Base plus the series
equals our HEAD in every engine file (`upstream_base.py --list local-hooks` prints nothing).

| # | Kind | Files | What |
|---|---|---|---|
| 0001 | hook | `util/rng/Fortuna`, `DiceRoller` | `Fortuna.IDiceRoller` delegate (the seeded Xoshiro256** of the parity harness), `getCallCount()`; `DiceRoller` die probe behind `ffb.parityDebug` |
| 0002 | hook | `GameState` | step-chain depth guard (200) for MCTS rollouts; off unless `setStepDepthLimitEnabled(true)` on the thread, so the normal flow is unchanged |
| 0003 | debug | `mechanics/mixed/StatsMechanic` (common); bb2016 / bb2020 / bb2025 `StepApplyKickoffResult`, bb2025 `StepEndTurn`, `StepKickoffScatterRoll`, `StepGoForIt`, `StepPickUp`, `StepCatchScatterThrowIn`, mixed `StepPassBlock`, `StepSpectators`, `prayers/PlayerSelector` | stderr probes only, no state change and no die. Most are behind `ffb.parityDebug`, `FFB_TRACE` or `FFB_ET_TRACE`; four print unconditionally (bb2025 kick-off pitch invasion, kick-off scatter, pick-up, spectators). `StepPickUp` calls `getCallCount()`, which reads and rolls nothing |
| 0004 | upstream fix | bb2025 `foul/StepEndFouling` | imports the bb2025 `Move` generator where the base imports bb2020's: upstream `421834c89` (2026-04-17, "Reference correct generator") taken early. Upstream head has it, so the head oracle needs no switch; a FUMBBL server from before 2026-04-17 ran the bb2020 `Move` here (a revision point for U1.2) |
| 0005 | local, engine-neutral | `factory/DodgeModifierFactory` (common) | Prehensile Tail counted for the `DodgeContext`'s acting player instead of `game.getActingPlayer()`, 0 when there is none. All 13 engine sites (`StepMoveDodge` ×3 editions, `DivingTackleBehaviour` ×3, `UtilServerPlayerMove`) build the context from `game.getActingPlayer()`, so the engine path is unchanged; the harness's path finder asks for other players |

No other engine file differs. The merge (U1.4) rebases 0001-0003 and 0005 onto the upstream
head; 0004 drops out as already upstream.

## U1.2 The delta

Not started.
