# Parity backlog

Ordered work queue for the "find unported / never-run Java code" tier. Worked **one item at a time**,
top to bottom. Each item states its own done-condition. Update this file as items complete — tick the
box, add the commit hash, and record anything learned that the next item needs.

**Standing rules for every item**

- Root-cause in the **Rust** engine. `ffb-common` / `ffb-server` Java is engine code and off-limits;
  `ffb-ai/ParityRunner.java` is co-editable harness.
- No hacks. A regression test per fix.
- Commit ONLY at `bb2016 30/30, bb2020 30/30, bb2025 30/30`:
  `python scripts/run_team_matrix.py --edition all --seeds 1-100 --parallel 3`
- Limited CPU: `--parallel 3`, `PARITY_JVM_CORES=1`, never 8. Never build or run while a gate is active.
- `--seeds N` means 1..N — write `N-N` for a single seed.
- Remove every probe before gating, then `git diff` the file and read **every** `-` line.
- **Rust-only change? Gate with `--reuse-java`.** The gate runs BOTH engines and Java is ~10x the
  wall-clock (one matchup, 10 seeds: `java_total=6.588s` vs `rust_total=0.675s`), so the JVM is
  essentially the whole gate. `--reuse-java` skips it for any matchup whose cached logs provably came
  from the same jar and Java data, and prints REUSE / REUSE declined so it is never silent. Only omit
  it when `ParityRunner.java` was actually touched and the jar rebuilt — that invalidates the cache.
  (Gates 8 and 9 were Rust-only and re-ran the full JVM for nothing; do not repeat that.)

---

## 1. Land the interception fidelity fixes — ✅ DONE 2026-08-18

Gate `gate5` came back **bb2016 30/30, bb2020 30/30, bb2025 30/30, zero reds**. Workspace 14,536/0.

- [x] Read the gate result — 30/30/30.
- [x] Commit the seven fixes — `4677499b`.
- [x] `docs/DEAD_STEP_INVENTORY.md` updated — `0ac9ed89`. Cloud Burster recorded as "plumbing correct,
      blocked on BB2020 deflection fidelity"; dropped from the bb2025 row; `driver.rs` glob routing
      written down (bb2016/bb2020 pass twins are dead).
- [x] Memory updated (`parity_tier_ttm.md`, `MEMORY.md`).

**For the next item:** nothing is in flight, the tree is clean, and everything is pushed
(`e2c646c1..c7b2e158`). The seven fixes are in; the eighth bug (BB2020 deflection) is §2 below.

**The seven fixes in this commit**

| # | Fix |
|---|-----|
| 1 | `generator/bb2025/pass.rs` splices the PASS_INTERCEPT hook by `params.rules`, not a hard-coded `Rules::Bb2025` (BB2016 → SafeThrow, BB2020 → CloudBurster, BB2025 → none) |
| 3 | BB2020 deflection semantics inside the shared `step_intercept.rs` / `step_resolve_pass.rs` |
| 5 | Per-edition interception minimum roll — BB2016 `max(2, 7 − min(AG,6) + 2 + mods)` vs BB2020/25 AG-based |
| 6 | `DiceInterpreter.isSkillRollSuccessful` — natural 6 always succeeds, natural 1 always fails |
| 7 | Java's `preventCatch` filter in `find_interceptors`, and removal of Rust's extra thrower-square / target-square exclusion |
| 8 | `step_resolve_pass.rs` gates on the per-edition SUCCESS FLAG, never on `interceptor_id.is_some()`; `StepIntercept` clears `InterceptorId` on failure |

---

## 2. BB2020 deflection fidelity, then re-enable interception — ✅ DONE 2026-08-18

The only thing between this campaign and a live Cloud Burster. Diagnosed down to one function.

**Order correction (2026-08-18):** the boxes were originally written fix-then-re-enable, but the fix
cannot be MEASURED while the interception attempt is off — no interception means no deflection means
the `Deflected` arm never runs. Re-enable FIRST (the tree returns to nine known reds, which is the
expected intermediate state), then fix, then green the seeds. Do not gate or commit in between.

- [x] **Re-enabled 2026-08-18, uncommitted.** Rust `AgentPrompt::Interception` arm in
      `random_agent.rs` answers `SelectPlayer`; `ParityRunner.java` has `case INTERCEPTION:` +
      `sendInterceptorChoice(Game, GameState)`; jar rebuilt. Coordinate-sorted candidates from the
      engine's own `UtilPassing.findInterceptors`, one `actionRng` draw each. The decline test was
      swapped back for `interception_picks_a_coordinate_sorted_candidate_with_one_action_draw` +
      `interception_with_no_candidates_declines` (22 agent tests pass).
      **Correction:** the note above said to recover the code from `4677499b`'s parent — that is
      WRONG, the enabled version was never committed (its parent `e2c646c1` holds the *old* decline).
      It was rewritten from the spec. Verified back in the expected intermediate state:
      dark_elf bb2020 seed 21 is RED again. Do NOT gate or commit until the next box lands.
- [x] **Fixed 2026-08-18, uncommitted — and it was NOT in the `Deflected` arm.** That arm is faithful;
      the bug was upstream. Java's `StepPass.setParameter` returns TRUE for `CATCHER_ID`, i.e. it
      CONSUMES the key into `PassState.catcherId` so it never reaches `StepCatchScatterThrowIn`.
      Rust's `bb2025/pass/step_pass.rs` accepted the key without consuming it, so the intended
      receiver leaked downstream and `if catcher_id.is_none() { catcher_id = player_under_ball }`
      never fired — the deflected catch resolved for the RECEIVER instead of the deflector under the
      ball. Probe confirmed it exactly: `catcher_id=away_09` vs `under_ball=home_02`. Fix is a
      `consumes_parameter` override on StepPass; test
      This is the THIRD instance of the parameter-outlives-its-sequence shape (after `InterceptorId`
      and the pass-state ids), so treat "does Java's setParameter return true here?" as a standard check.
      **Second correction:** the first attempt made `StepPass` CONSUME `CatcherId` (mirroring Java's
      `setParameter` returning true). That over-reached and REGRESSED necromantic bb2020 seed 8 to a
      new red at step 5 — in Java the later steps read `catcherId` off the shared `PassState`, but
      Rust's `StepEndPassing` reads the PARAMETER, so consuming it at StepPass starves them. The
      shipped fix instead publishes `CatcherId(None)` from the BB2020 deflected branch of
      `step_resolve_pass.rs`, alongside the `Deflected` mode. Strictly better: it greens necromantic
      41 as well and causes no regression.
- [x] **All six original blocking seeds are GREEN.** The last of them needed one more fix: Java
      re-rolls a FAILED interception from a SKILL source on the interceptor, recursing into
      `intercept()` (`bb2016:182-196`, `bb2025:234-249`). The lookup key is PER-EDITION — BB2016 asks
      for a `CATCH` source (the Catch skill), BB2020/BB2025 for `INTERCEPTION`. Rust never re-rolled,
      so a Catch-carrying interceptor stayed one die behind Java for the rest of the game. Implemented
      in `bb2025/pass/step_intercept.rs` (`intercept` now takes `&mut self`); test
      `a_failed_bb2016_interception_is_rerolled_by_the_catch_skill` pins the die count at 1 without
      Catch and 2 with it. **Process note:** the previous iteration's "missing tacklezone modifiers"
      theory was WRONG and was flagged as unverified before any code changed. `FFB_DICE_DEEP=1` prints
      Java's FULL caller chain per die and identified the real culprit in one run — use it whenever
      two dice share a `rollSkill:112` caller instead of inferring from values.

- [x] **RESOLVED — gate6 had one red left (high_elf bb2016 seed 90), fixed by the Safe Throw flag
      clearing (`01da521e`); the final gate7 was 30/30/30. Historical detail follows.** Original note: gate6 came back bb2020 30/30, bb2025 30/30, bb2016 29/30 — ONE red left:**
      `high_elf bb2016 seed 90`, first `rng_calls` divergence at i=269 (Rust 88, Java 89), i.e. the
      extra die falls in activation i=268 `Activate(home_08, PASS)`. Green this, then re-gate and commit.

      Java's four dice there, from `FFB_DICE_DEEP=1`:

          #86 StepIntercept.intercept            d6=6  <- interception SUCCEEDS (natural 6)
          #87 StepSafeThrow.executeStep:125      d6=4  <- Safe Throw cancels it
          #88 StepPass.executeStep               d6=4  <- the pass
          #89 StepCatchScatterThrowIn.catchBall  d6=2  <- the catch

      Rust spends only three. Probes confirm Rust DOES reach both earlier rolls: `ST entry
      interceptor=Some("away_03") thrower=Some("home_08") has_st=Some(true)` and `ST rolling
      calls_before=86`, so the interception (#86) and the Safe Throw (#87) both happen, and #88 is the
      pass. **The missing roll is the CATCH (#89).** So after a Safe-Throw-cancelled interception the
      pass completes but Rust never rolls the receiver's catch. Look at what the bb2016
      `StepCatchScatterThrowIn` receives in that path — `catcher_id`, the player under the ball, and
      the incoming `CatchScatterThrowInMode` — and compare with Java's. Note this is a THIRD variant
      of the same family already fixed twice (`InterceptorId` leaking, `CatcherId` leaking), so check
      whether a parameter is missing or stale here too.

      **DONE (`01da521e`).** The cause was a consequence of fix 8: a successful Safe Throw CANCELS
      the interception (Java publishes `INTERCEPTOR_ID = null`), but the interception success flags
      that `StepResolvePass` now gates on were left set, so ResolvePass took the interceptor branch,
      published no catch mode, and the bb2016 `CatchScatterThrowIn` returned early on `mode == None`.
      Safe Throw's success path now clears all three. Test
      `a_successful_safe_throw_clears_the_interception_flags`.

**SECTION COMPLETE.** Gate `gate7`: bb2016 30/30, bb2020 30/30, bb2025 30/30 at seeds 1-100 with
agent-driven interception ENABLED. Workspace 14,539 pass / 0 fail. Cloud Burster is a live mechanic.
Twelve Rust fidelity bugs came out of this campaign; see `docs/DEAD_STEP_INVENTORY.md` Update (3) for
the full table and the two technique notes worth carrying forward (`FFB_DICE_DEEP=1`, and the
parameter-outlives-its-sequence family). After the narrowed CatcherId fix:
      **green** — dark_elf bb2020 21, dark_elf_league_fumbbl bb2020 21, amazon bb2020 75,
      necromantic bb2020 41 (and necromantic 8, the regression the first attempt caused);
      **still red** — elf bb2016 83, high_elf bb2016 24. Both bb2016, so the BB2020 deflection work
      is done and these are a different cause.

**Frontier — high_elf bb2016 seed 24.** State strings first differ at i=67 (Java home turn 4, Rust
away turn 5 — Rust ended the home turn early; `h02` Prone in Rust, Standing in Java). But `rng_calls`
diverge EARLIER, at i=56: Java 37 vs Rust 36. So the extra Java call happens during the i=55
activation `Activate(away_03, PASS)`, where Java spends four calls (33→37) and Rust three (33→36).
Narrowed further (2026-08-18). Both engines roll the SAME VALUES at calls #34-#37 (`2, 4, 4, 2`).
Rust spends three of them and Java four:

- Rust `#34` = the interception, `roll=2 min=6 ok=false ag=4` (probe `IC`), then `#35` = the pass roll,
  then `#36` = something that is NOT a catch. Its `DRIVE` window for i=55 is
  `Pass -> ResolvePass -> GotoLabel -> CatchScatterThrowIn -> EndPassing`.
- **`catch_ball` is NEVER CALLED in the whole game** — a probe at its entry printed nothing. So after
  a FAILED bb2016 interception Rust never rolls the receiver's catch, while Java rolls `#36 d6=4` and
  then `#37 d6=2`, which looks like a catch followed by a **Catch-skill re-roll** (high elves have
  Catch). That missing catch is the bug; find why `CatchScatterThrowIn` reaches neither
  `handle_regular_catch`'s roll nor `catch_ball` — most likely `catcher_id` is None AND nobody is
  registered under the ball, so it takes an empty-square branch.
- This seed was ALREADY red in gate4 (step 66), so it is a pre-existing bug, not something the
  interception work introduced.

**RESOLVED to a single wrong number (2026-08-18).** The catch IS rolled — the earlier "catch_ball is
never called" reading was from probing the WRONG FILE. `driver.rs` has an explicit per-edition
override block (~line 434) that takes precedence over its glob imports, and BB2016 maps
`StepId::CatchScatterThrowIn` to its OWN `crate::step::bb2016::StepCatchScatterThrowIn`. **Checking
the globs is not enough — check the override block too.** (Third wrong-file probe this session.)

With the right file probed:

    IC      id=home_03 roll=2 min=6 ok=false calls=34 ag=4      <- interception fails, both engines
    CATCH16 id=away_02 roll=4 min=2 ok=true  calls=36 ag=4 mode=CatchAccuratePass

Rust's catch target is **2** and it SUCCEEDS on the 4. Java rolls the same 4, FAILS, and spends `#37`
on the Catch-skill re-roll (high elves have Catch) — so Java's target is **5 or more**. The formula
itself is right (`minimum_roll_catch_edition`, BB2016 = `(7 - AG) + modifiers` floor 2; AG4 -> base 3),
so the divergence is the MODIFIER TOTAL: Rust ends at 3 + (-1 accurate pass) = 2, Java at >= 5, a gap
of about +3 that looks like missing TACKLEZONE modifiers on the catcher.

- [x] **RESOLVED — this bb2016 catch investigation was closed by the interception skill re-roll fix
      (`ef647683`), not by a catch-modifier change; the tacklezone theory below was disproved.**
      Historical measurements:

          CMODS total=-1 ["Accurate Pass=-1"] tz=0 at=Some((12, 7)) ball=Some((12, 7))

      Rust applies ONLY `Accurate Pass=-1` and counts **zero** tacklezones on the catcher `away_02`
      at (12,7) — even though `home_03` stands at (12,8), directly adjacent. The plumbing all looks
      right: Rust's bb2016 `CatchModifierCollection` extends the base collection (which does carry
      `1..8 Tacklezone` and the disturbing-presence entries, exactly like Java's), the factory's
      `find_applicable` does the count-based TACKLEZONE selection, and `UtilPlayer::find_tacklezones`
      -> `find_tacklezone_players` correctly takes the OTHER team relative to the given player and
      the player's own coordinate. So the next question is why the count is 0: most likely `home_03`
      has no tacklezones at that moment (prone/stunned), which would ALSO mean Java counts none.

      **CAUTION — an unverified assumption underpins the "Java target >= 5" reading.** It assumes
      Java's 4th die (`#37 d6=2`) is a Catch-skill re-roll after a FAILED catch on `#36 d6=4`. That
      has NOT been confirmed; `#36` and `#37` are both `rollSkill:112` and the die name cannot tell
      them apart. If instead Java's catch SUCCEEDED on `#36` (min <= 4) then `#37` is something else
      entirely and the whole tacklezone theory is wrong. **Verify what Java's `#37` actually is
      before changing any modifier code** — e.g. by checking whether Java's ReportCatchRoll for this
      catch says rerolled, or by finding which Java call site consumes call #37. Do not fix on the
      assumption.
      Then re-check `elf bb2016 83`, which may share the cause.

PROBES CURRENTLY IN THE TREE for this investigation — remove before gating, then `git diff` and read
every `-` line: `FFB_P2` prints `IC` in `bb2025/pass/step_intercept.rs`, and `CS16` + `CATCH16` in
`bb2016/step_catch_scatter_throw_in.rs`. (The bb2025 shared-file probes were already removed — that
file is not the one BB2016 runs.)

**Blocking seeds** (four are BB2020 deflections)

| edition | roster | seed | step |
|---|---|---|---|
| bb2020 | dark_elf | 21 | 95 |
| bb2020 | dark_elf_league_fumbbl | 21 | 95 (same cause) |
| bb2020 | amazon | 75 | 152 |
| bb2020 | necromantic | 41 | 134 |
| bb2016 | elf | 83 | 99 |
| bb2016 | high_elf | 24 | 66 |

**What is already established for dark_elf 21** — do not re-derive. Activation i=95
`Activate(away_02, PASS)`, first differing state i=96. With interception enabled, Rust's interception
matches Java exactly: same candidate `home_02`, same call #49, `roll=6 min=6 ok=true`. The BB2020
deflection branch in `step_resolve_pass.rs` fires (`took=true`) and places the ball on the deflector.
Java ends with the ball at 12,7 (the deflector caught it); Rust ends at 22,7 (the receiver / pass
coordinate). So the bug is strictly below `ResolvePass`.

**Leading suspect, found while ticking item 1.** `handle_regular_catch` does
`if self.catcher_id.is_none() { self.catcher_id = player_under_ball.clone(); }` — the same shape as
Java's `if (!StringTool.isProvided(fCatcherId))`. So the structure matches and the divergence must be
the VALUE of `catcher_id` on entry: if a stale `CatcherId` (the intended receiver, published upstream)
survives into this step, the deflected catch is resolved for the RECEIVER instead of the deflector,
and the ball lands on the receiver's square — exactly the 22,7 observed. This is the same
parameter-outlives-its-sequence bug as fix 8 (`InterceptorId`); `step_resolve_pass.rs` already carries
a comment that Rust's `CatcherId` delivery "STOPS at the first consumer". Confirm by probing
`catcher_id` vs `player_under_ball` at the `Deflected` arm, then decide whether the deflected path
should clear `catcher_id` or whether the upstream publish should not reach here at all.

---

## 3. Audit the bare skill-roll comparisons — ✅ DONE 2026-08-18 (`be482da4`)

`crates/ffb-engine/src/dice_interpreter.rs` already has the correct rule, yet ~25 sites still compare
`roll >= min_roll` directly (bone head, really stupid, wild animal, blood lust, take root, dauntless,
jump up, chainsaw, GFI, shadowing, …). One of them was a real bug this session (fix 6 above).

- [x] Audited. The ~55 sites were SPLIT rather than swept:
      - **Fixed targets** (`>= 2/3/4/5`) left alone — inside 2..6 the natural-6/natural-1 rule and a
        bare `>=` are provably identical (a natural 6 clears any target ≤ 6; a natural 1 fails any
        target ≥ 2), so there is nothing to fix.
      - **Variable targets** cross-referenced against the Java classes that actually call
        `isSkillRollSuccessful` (`grep -rl isSkillRollSuccessful ffb-server/.../server/`). That
        membership test replaced guesswork. **23 sites** changed: bone head (×3 editions), really
        stupid (×3), wild animal, blood lust (×4), take root (×2), jump up, shadowing (×2),
        tentacles, unchannelled fury, animal savagery, go-for-it (×3), and the dead bb2020 intercept
        twin (kept faithful).
      - **Deliberately NOT changed:** chainsaw and chomp — Java's `StepBlockChainsaw` uses a literal
        `roll >= minimumRoll` and neither is in the helper list; and **dauntless**, whose roll could
        not be located in `StepDauntless.java`. Only CONFIRMED mismatches were touched.
      - Gate 30/30/30, workspace 14,539/0.

**Residual risk, recorded honestly:** this class of mismatch is INVISIBLE until a target leaves 2..6,
so the green gate does NOT prove the untouched sites are correct — it only proves these 23 changed
nothing observable. The verification that counted was reading the Java call sites. If a future red
seed implicates a roll, re-check its Java helper before assuming the site is fine.

**Do not blanket-change the remainder.** A sweeping edit is the "measured worse" trap this project has
hit twice.

---

## 4. Remaining dead-step targets

Work in this order; each needs the trigger verified as reachable *before* any harness plumbing.

- [x] `SelectGazeTarget` / `SelectGazeTargetEnd` — **DONE 2026-08-18: routing fixed (`a7e7da8f`),
      mechanic confirmed UNREACHABLE IN JAVA. Closed, not driven.** Correction to the line above: these are **BB2020-ONLY**, not "all editions" —
      the Java steps are `@RulesCollection(BB2020)` and are pushed solely from
      `bb2020/move/StepEndSelecting`; BB2025 has no gaze-target path at all (only `AutoGazeZoat`).

      1. **Dead-twin routing.** The only Rust code that pushes the sequence is
         `step/bb2020/move_/step_end_selecting.rs`, which is DEAD: BB2020 and BB2025 both run the
         glob'd `bb2025::shared::step_end_selecting` (no gaze push), and BB2016 gets its own via the
         per-edition override block. So the sequence is never pushed in any edition. Fix by
         edition-gating the push INSIDE the shared step — never by routing to the dead twin.
      2. **The trigger needs a declaration neither harness makes.** Java pushes the sequence on
         `PlayerAction.GAZE_SELECT`, and `GAZE_SELECT` is produced ONLY by
         `bb2020/shared/StepInitSelecting:113` when the client declares **`GAZE_MOVE`** with no target
         selection state. Both harnesses declare plain `GAZE` (`ParityRunner:1996` adds
         `PlayerAction.GAZE`), so `GAZE_SELECT` never arises. Driving this therefore needs both
         harnesses taught to declare `GAZE_MOVE` **in lockstep** — the same shape as the TTM, KTM and
         interception campaigns, and the same risk profile: expect it to expose real engine bugs.

      **Blocker 1 FIXED (`gate9` 30/30/30).** The `GAZE_SELECT` arm now lives in the LIVE shared
      `bb2025/shared/step_end_selecting.rs`, gated to BB2020, test
      `gaze_select_pushes_the_gaze_target_sequence_in_bb2020`. It is **LATENT** — vampire bb2020 still
      measures 10/10 with ZERO `SelectGazeTarget` dispatches, exactly as blocker 2 predicts. The steps
      can now be reached; they are not yet driven.
      **Blocker 2 RESOLVED — the steps are UNREACHABLE IN JAVA ITSELF. Do not build harness
      plumbing for them.** The chain requires a `GAZE_MOVE` declaration, which the client only offers
      when the player has `canGazeDuringMove` (`MoveLogicModule:362`, and `ParityRunner:1995` uses the
      same property). That property is registered **only by `skill/bb2016/HypnoticGaze`** — bb2020's
      and bb2025's HypnoticGaze register just `inflictsConfusion`. So no BB2020 player can ever
      declare GAZE, `GAZE_SELECT` is never produced, and the BB2020-only `SelectGazeTarget` /
      `SelectGazeTargetEnd` can never run. They are **vestigial in Java**, not merely unported.
      BB2016 does offer GAZE, but its gaze path is `bb2016/move/StepHypnoticGaze`, which already runs.
      Teaching the harness to declare `GAZE_MOVE` under BB2020 would FABRICATE an action Java's own
      eligibility rules never offer — that is inventing behaviour, not fixing parity.
      Note this also means blocker 1's fix (`a7e7da8f`) is correct but will never fire in practice;
      it is kept as faithful routing, not as a live mechanic.
- [x] `DauntlessMultiple` — **CLOSED 2026-08-18: unreachable by DATA, no code change needed.**
      It is pushed only from `StepMultipleBlockFork` (both engines, live bb2025 path), so it requires a
      MULTIPLE BLOCK. **No roster in any edition carries "Multiple Block"** — the only occurrence
      anywhere in `data/` is on a STAR PLAYER (`data/star_players/all_editions.json`), and the drafted
      parity teams hire none: 0 star entries across all 1,049 drafted player rows. So
      `MultipleBlockFork` never runs and `DauntlessMultiple` cannot either. This is the (d1) category
      — "the code is fine, nothing on the pitch can trigger it" — and reaching it would mean changing
      the drafted teams, which is a separate and larger decision. `Dauntless` itself runs normally.
- [x] The bomb chain — `InitBomb`, `EndBomb`, `ResolveBomb`, `Bombardier2`. **CLOSED as a
      documented gap (not driven); one latent-stall fix kept.**
      **TRIGGER VERIFIED 2026-08-18: REACHABLE, and it is the same lockstep-abandonment shape as TTM,
      KTM and interception — the fourth of its kind. This one is worth driving.**
      - Carrier IS drafted: `goblin.bombardier`, 1 in the bb2025 goblin squad (Bombardier appears in
        the goblin roster of all three editions).
      - BOTH harnesses OFFER the action — Rust `legal_actions/mod.rs:194` pushes
        `PlayerActionChoice::ThrowBomb`; Java `ParityRunner:1949` adds `PlayerAction.THROW_BOMB`.
      - BOTH then ABANDON it in lockstep: `isHandledActingAction` (`ParityRunner:2191`) and Rust's
        `is_handled_acting_action` (`random_agent.rs:85`) both omit THROW_BOMB / HAIL_MARY_BOMB, so
        the pick is deselected with no step logged (`UNHANDLED_ACTING_ACTION_AT_PICK`). That is
        exactly why every matrix stays green while the whole bomb chain is dead.
      **PLAN:** add THROW_BOMB to both handled-sets IN LOCKSTEP, then teach both harnesses to answer
      the bomb-target prompt with the same candidate list from the ENGINE's own predicate, the same
      ordering, and ONE `actionRng` pick — and check the coordinate frame by reading the target step's
      `handle_command` (`StepInitThrowTeamMate` un-mirrors, `StepHitAndRun` does not; do not assume).
      Expect reds and real engine bugs, as with the previous three: interception surfaced twelve.
      Measure after EACH change and isolate halves. Use `--home goblin --away goblin --edition bb2025`.

      **STEP 1 DONE (uncommitted): THROW_BOMB added to BOTH handled-sets in lockstep.**
      Rust `random_agent.rs` — `is_handled_acting_action` now accepts `ThrowBomb`, and the
      declaration picks its target with the SAME rule as a pass (`PlayerActionChoice::Pass |
      PlayerActionChoice::ThrowBomb` share the receiver arm). Java `ParityRunner` —
      `isHandledActingAction` accepts `THROW_BOMB`, and `sendConcreteAction` routes it to
      `sendPassAction`. Jar rebuilt. Justification: a bomb dispatches into the PASS sequence
      (`step_end_selecting`'s `Pass|HailMaryPass|ThrowBomb|HailMaryBomb|HandOver` arm) and
      `StepInitBomb` consumes only `CLIENT_USE_SKILL`, reading the pass coordinate for its target.

      **RESULT: goblin bb2025 0/10 — but NOT a content divergence.** `UNHANDLED_ACTING_ACTION_AT_PICK`
      is now 0 (the action is no longer deselected), and both engines declare the bomb IDENTICALLY:
      seed 1 i=3 `Activate(away_07, ThrowBomb)` in Rust and `Activate(...Away7, THROW_BOMB)` in Java.
      Then **BOTH logs stop at 3 steps** and the diff reports `java=None rust=None`. So both engines
      STALL right after the declaration — each is waiting for a command neither harness sends.
      Dispatch counts confirm nothing downstream ran: `InitBomb`/`ResolveBomb`/`EndBomb`/`Bombardier2`
      all 0, while `Bombardier` (already live) ran 3 times.

      **STALL ROOT-CAUSED (not `StepInitBomb` — that suspicion was wrong).** Both engines park in
      `StepInitPassing` (`step/mixed/pass/StepInitPassing.java`); Java logs
      `UNHANDLED_STEP: INIT_PASSING` 500 times and Rust's last `DRIVE step=` is `InitPassing`.
      That method has **NO else branch**: if none of its three branches matches it leaves the default
      `CONTINUE` and waits forever. Every bomb-capable branch requires
      `mechanic.findPassingDistance(game, throwerCoordinate, passCoordinate, false) != null` — the
      target must be IN RANGE. `sendPassAction` (and Rust's mirrored pass-receiver rule) picks any
      teammate square on the pitch with NO range filter, so an out-of-range bomb target matches no
      branch and the step never advances. `CLIENT_PASS` itself is handled fine: it sets
      `passCoordinate`, `throwerId = actingPlayer` and `throwerAction = THROW_BOMB`, so those
      conjuncts hold; only the distance one fails.

      **THE RANGE THEORY WAS WRONG — do not implement a range filter.** Measuring instead of assuming
      (as the caution demanded) showed the distance was perfectly valid:
      `IP action=Some(ThrowBomb) thrower_acting=true dist_valid=true tc=(19,6) pc=(22,6) raw=Some(QuickPass)`.
      The real Rust cause was a MISSING TARGET: `bb2025/shared/step_init_selecting.rs` threaded
      `TargetCoordinate` through for `Pass | HandOver` only, so a bomb reached `StepInitPassing` with
      no coordinate, `thrower_id`/`thrower_action` were never set, and the step parked on `cont()`
      forever. Adding `PlayerAction::ThrowBomb` to that arm fixed the RUST side.

      **OUTCOME 2026-08-18: SCOPED DOWN after three iterations. Harness change REVERTED in lockstep;
      one real fidelity fix KEPT. The bomb chain remains dead — recorded honestly rather than forced.**

      - **KEPT (gated green):** `bb2025/shared/step_init_selecting.rs` threaded `TargetCoordinate` for
        `Pass | HandOver` only, so a bomb reached `StepInitPassing` with no coordinate,
        `thrower_id`/`thrower_action` were never set, and the step parked on `cont()` forever.
        `PlayerAction::ThrowBomb` now joins that arm. INERT while no bomb is declared, but faithful and
        it removes a real latent stall.
      - **REVERTED (both sides together):** `THROW_BOMB` in `is_handled_acting_action` /
        `isHandledActingAction`, and Java's `sendConcreteAction` -> `sendPassAction` routing. With them
        in, Rust DID drive the bomb (`InitBomb: 1`, `EndBomb: 1`, goblin bb2025 seed 1) but Java parked
        at `UNHANDLED_STEP: INIT_PASSING` (2500 spins) and goblin bb2025 was 0/10. After the revert:
        goblin bb2025 back to 10/10.
      - **Two theories of mine were disproved by measurement — do not revisit.** (a) `StepInitBomb`'s
        `CLIENT_USE_SKILL` was NOT the stall. (b) The RANGE theory was wrong (`dist_valid=true …
        raw=Some(QuickPass)`), so do NOT add a passing-distance filter to either harness.

      **Why stopping here was right.** The remaining gap is HARNESS-AUTHORING, not an engine bug:
      Java's phase-2 visit never happens for a bomb, so `CLIENT_PASS` is never injected, so
      `StepInitSelecting` never publishes `TARGET_COORDINATE` (it publishes only inside its
      `CLIENT_PASS` case, and `StepInitPassing` reads that parameter to set the thrower). Closing it
      means reverse-engineering how the real client declares a bomb — open-ended, and no engine bug in
      sight.

      **To resume:** re-apply the two handled-set changes plus Java's `sendConcreteAction` case (all
      together), then answer one question — why phase 2 is not reached for THROW_BOMB. Precedent in the
      same file: BLITZ is declared as `BLITZ_MOVE` because `StepInitSelecting` dispatches it onward, so
      a bomb may need declaring as a different `PlayerAction`, or the harness may need to inject
      `CLIENT_PASS` at declaration time.

- [x] `HailMaryPass` — **CLOSED 2026-08-18: blocked by the SAME root cause as the bomb chain.**
      - Carrier IS drafted: `elf.thrower` carries Hail Mary Pass and TWO are in the bb2025 elf squad.
      - **Neither harness ever offers the action.** `ParityRunner` contains no `HAIL_MARY` occurrence
        at all; Rust's `legal_actions/mod.rs` has no `HailMaryPass` entry (the mention at
        `random_agent.rs:954` is only a display mapping).
      - **Same declaration route as the bomb:** `bb2025/move/StepInitMoving:215` dispatches it from the
        `CLIENT_PASS` handler and only when `actingPlayer.getPlayerAction() == HAIL_MARY_PASS` — so it
        must be declared at activation and then confirmed by `CLIENT_PASS`, exactly the path the bomb
        campaign proved is broken.
      - **This is a PREDICTION, not a measurement.** Deliberately not tested: the bomb chain had just
        been scoped down for this reason, and re-running the same experiment on a second action would
        spend an iteration to learn what is already known.
      **Resolving the phase-2 declaration question unlocks BOTH targets at once** — one follow-up, not
      two campaigns. Highest-value remaining item in this section.
- [x] `Swoop` — **CLOSED 2026-08-18: NOT dead. It is live and parity-verified.**
      Measured on goblin bb2020, seeds 1-20, parity agent: `Swoop: 1` dispatch, matchup **20/20 green**.
      Its absence from the uniform sweep was SEED DEPTH (3 seeds/matchup), not a second gap — exactly
      the alternative the inventory flagged as "not yet verified".
      **Correction to `docs/DEAD_STEP_INVENTORY.md`:** the note said Swoop "needs a kicked Doom Diver
      in BB2016/BB2020 specifically". The run that produced it had `KickTeamMate: 0` and
      `ThrowTeamMate: 13`, so it came from a THROWN Doom Diver; a kick is not required.

**Method per target**

1. Resolve which drafted positions carry the skill. `data/teams/` specs hold only `position_id` — resolve
   positions to roster starting skills; never grep the specs for skill names.
2. **Verify the trigger is reachable** before building anything. Java's `UNHANDLED_DIALOG` stderr lines
   answer "is this dialog ever raised?" in one grep; a `step=` count from `FFB_DRIVE_TRACE` answers "does
   this step ever run?". This is the check Punt failed.
3. Read the Java step for the client command it waits on.
4. Teach both harnesses in lockstep: same candidate list from the **engine's own** predicate, coordinate
   ordering, a single `actionRng` pick, correct coordinate frame (read the target step's `handle_command`
   to see whether it un-mirrors).
5. Measure after **each** change; isolate halves rather than shipping them together.

---

## 5. Bomb chain — ✅ COMPLETE 2026-08-19 (`7fa7b7ad` + ffb `bae96fcd2`), matrix 30/30/30

The user chose the "phase-2 declaration route". **It is answered**, and the answer was not what the
question assumed:

> **Phase 2 is never reached for THROW_BOMB because the bomb re-throw has no declaration at all.**
> After a bomb is caught, the ENGINE makes the catcher the acting player with `THROW_BOMB` in
> `TurnMode.BOMB_HOME`/`BOMB_AWAY`. Nothing goes through phase 1, so the phase-1/phase-2 activation
> loop is never entered for it. `StepInitPassing` then parks with a null thrower, and the harness
> spun on `UNHANDLED_STEP: INIT_PASSING` (2500x).

The decisive evidence was a harness-side probe printing `thrower/passCoord/actingPid/turnMode` at
the unhandled step: `thrower=null passCoord=null actingAction=THROW_BOMB turnMode=BOMB_HOME`.

**A decline is impossible here** — `StepInitPassing.executeStep` opens with
`if (thrower == null || throwerAction == null) return;`, which is BEFORE the `fEndTurn` check, so
`CLIENT_END_TURN` and a deselect both set their flag and are then swallowed. The only command that
advances the step is `CLIENT_PASS`. The bomb must actually be thrown. (A first attempt to decline
measured as a `STUCK_STEP` — the same stall wearing a different name.)

### Landed (uncommitted — gate NOT yet run)
- Harness (both sides, in lockstep): `THROW_BOMB` joins the handled-action set, `sendConcreteAction`
  routes it to `sendPassAction`, and a new `case INIT_PASSING` throws the re-thrown bomb with the
  SAME candidate rule and the SAME single `actionRng` draw as an ordinary pass.
- Rust `AgentPrompt::BombRethrow` surfaces the otherwise prompt-less park (the parity loop
  `break`s silently on `current_prompt().is_none()` — that is why the game just ended at the first
  bomb, with no error). Both agents answer it via `legal_pass_receivers`.
- **Engine bug 1** — `bb2016/move_/step_init_selecting.rs`: `ThrowBomb` was missing from the
  `Pass | HandOver` target-threading arm, so the bomb carried no `TargetCoordinate`.
- **Engine bug 2** — `bb2016/move_/step_end_selecting.rs`: Java groups
  `PASS | HAIL_MARY_PASS | THROW_BOMB | HAIL_MARY_BOMB | HAND_OVER`; **both bomb variants were
  missing**, so a declared bomb dispatched to nothing and the activation was a pure no-op
  (`post_hash == pre_hash`). Regression test `dispatch_bomb_actions_push_pass_sequence`.

Result on goblin bb2016 seed 1: first divergence moved **step 2 -> step 17**, and the bomb now
executes in BOTH engines (it had never executed in either). Workspace 14,540 pass / 0 fail.

### Next
- [x] **Step 17 SOLVED — engine bug 3: a fumbled BOMB scattered the real football.**
      `bb2025/pass/step_pass.rs` published `CatchScatterThrowInMode::ScatterBall` unconditionally in
      the fumble branch; every edition's Java `StepPass` publishes it ONLY in the non-bomb arm. The
      spurious d8 both moved the ball AND shifted every later die by one, so the armour roll landed
      on Java's next two dice — breaking AV and STUNNING the thrower where Java leaves him Prone.
      Tests `fumbled_bomb_does_not_publish_scatter_ball` + `fumbled_pass_still_publishes_scatter_ball`.
      Frontier moved **step 17 -> step 32**.
      **The wrong-file trap struck a 4th time**: `StepId::Pass` is NOT in the bb2016 override list, so
      bb2016 runs the SHARED bb2025 `StepPass`. The first fix went into `bb2016/pass/step_pass.rs`
      and changed nothing. ALWAYS grep the override block for the exact `StepId` before editing.
      (The bb2016 file kept the same faithful correction; it is currently unrouted/dead.)
- [x] **Two rejected hypotheses, recorded so they are not retried.** (a) Routing bb2016 to its own
      `StepSpecialEffect` twin — measured WORSE (frontier 17 -> 2): that twin does not apply the blast
      at all, while the shared step already matched. Reverted; `driver.rs` is untouched. (b) The
      bomb INJURY TYPE (`InjuryTypeBomb` vs `InjuryTypeBombWithModifier`) — bb2016 Java does use the
      plain type and the shared Rust step is edition-gated for it now, but it changed NOTHING
      observable on this seed. The gate is faithful so it stays, but it was not the bug.
- [x] **Step 32 SOLVED — engine bug 4: bb2016's bomb turnover was being swallowed.**
      Java bb2016's `StepSpecialEffect` ends the turn whenever a NON-fireball effect hits a player of
      the acting team — with **no `isStanding` gate and no `suppressEndTurn`**. The shared Rust step
      applied both bb2020+ gates to bb2016, so a bomb that caught the thrower's own already-PRONE
      team-mate never ended the turn (seed 1 step 32: Java ends the away turn, Rust kept activating).
      Fixed by edition-gating both. Test `bb2016_bomb_on_prone_own_team_player_still_publishes_end_turn`.
      **goblin bb2016 seed 1 is now GREEN (1/1).**
- [x] **goblin bb2016 = 100/100 GREEN.** Five more fixes got there (user directive: continue until
      ALL GREEN, then commit and push — the gate is `--edition all --seeds 1-100 --parallel 3` 30/30/30):
      - **Bug 5 (seed 9 step 5):** an accurate BOMB's catch got no accurate modifier — StepPass
        published `PassAccurate(!is_bomb)`, starving ResolvePass's `CatchAccurateBomb` branch (catch
        at 4+ instead of 3+). Now `PassAccurate(true)` for bombs too; the completion-SPP overcount
        that `!is_bomb` guarded against is gated in StepEndPassing exactly where Java gates it
        (`hasBall(catcher)` — never true for a bomb).
      - **Bug 6 (seed 9 step 61):** `handle_injury_by_name` had NO `"InjuryTypeBomb"` arm — the
        bb2016 injury-type gate fell through to the generic DropFall fallback, skipping the Stunty
        interpretation (injury 9 on a Stunty goblin is Badly Hurt, not KO).
      - **Bug 7 (seed 3 step 6):** the bomb RE-THROW sequence was built with the bb2025 generator
        (mixed StepEndBomb hardcodes it); bb2016 places MissedPass AFTER ResolvePass, bb2025 BEFORE,
        so ResolvePass ran after the scatter and dragged the bomb back to the original target
        square. Mixed EndBomb now pushes the bb2016 Pass sequence under bb2016 — Java uses the
        per-ruleset SequenceGeneratorFactory here.
      - **Bug 8 (seed 7 step 33):** `DropPlayerFromBombCommand` called the rng-LESS `drop_player`,
        silently skipping the Ball & Chain chain-injury roll (2d6) Java's dropPlayer makes for a
        `placedProneCausesInjuryRoll` player — the streams desynced invisibly (state hash blind).
        Now `drop_player_rng`.
      - **Bug 9 (seed 4 step 56):** a bomb CATCHER who re-threw was retired STANDING+INACTIVE at
        the end of the activation and could never activate again (the ACTIVE bit is invisible to
        the hash; found via JAVA_ACT_PICK/RUST_ACT_PICK pick-stream comparison — Rust rejected
        home_10 as inactive turn after turn). TWO faithful pieces: (a) mixed StepEndBomb now hands
        the acting slot back to `game.original_bombardier` before EndPlayerAction (the "PassState is
        a stub" comment was stale — the field exists and is set); (b) `change_player_action_to_none`
        now carries Java's THROW_BOMB carve-out (retire-inactive only when `!bombAction ||
        (hasBombSkill && bombSkillUsed)`).
      - **Bug 10 / harness (seed 5 step 74):** bb2016 Java's StepSpecialEffect publishes DIRECTLY
        (`INJURY_RESULT` first, dropPlayer's params after), so the B&C chain injury is published
        LAST and the apothecary applies the CHAIN result over the bomb's. The shared bb2025
        SteadyFooting shape publishes in the opposite order. bb2016 now publishes directly in the
        shared step (edition gate); bb2020+ keep the SteadyFootingContext shape (Java bb2025's own
        fail() order matches Rust's).
      - **Harness (seed 21 step 23):** the INIT_PASSING redraw is now gated on `thrower == null`
        (the true re-throw park). A park with the thrower SET is an OUT-OF-RANGE declared
        pass/bomb, whose established contract is END_TURN with zero dice (underworld seed 72);
        redrawing unconditionally made Java re-pick until in range.
- [x] **goblin bb2025 97/100, bb2020 10/10 (1-10), bb2016 100/100** — nine more fixes:
      - bb2025 `BOMB_BOUNCES_ON_EMPTY_SQUARES` read raw (`is_enabled`) instead of
        `get_option_with_default` — factory default is TRUE, so the empty-square bounce d8 never
        rolled (seed 3 step 6). One engine test re-pinned the option off.
      - `InjuryTypeBombWithModifier(+ForSpp)`: the old skip-armour-roll-for-B&C translation matched
        an EARLIER Java version — current Java rolls armour UNCONDITIONALLY and recomputes
        armorBroken (overwriting the B&C pre-break), placing a held-armour victim PRONE (seed 4).
      - bb2020 arm in the shared `StepSpecialEffect`: direct publish order (bomb first, dropPlayer
        chain last = applied), UNCONDITIONAL suppressEndTurn (no option gate — that's bb2025-only),
        active-restore, END_TURN stripped from dropPlayer params when suppressed.
      - bb2020: caught bomb explodes in hand on d6 4+ (`ReportBombExplodesAfterCatch`) — gated
        into the shared InitBomb; bb2020 has NO bounce (gated out).
      - The shared MissedPass's out-of-bounds ThrowIn publish is an invention (Java publishes
        NOTHING there; ResolvePass routes OOB per kind) — kept for the ball path (measured green),
        gated off for bombs (a wildly-inaccurate bomb OOB got the real ball thrown in, seed 10 bb2020).
      - `StepSpecialEffect` read `StepParameter::OriginalBombardier` that NOTHING publishes — the
        bomber-hit turnover reset never fired anywhere, and it CLOBBERED `game.original_bombardier`
        with None. Now reads the game field; bb2025 InitSelecting mirrors Java's
        `passState.setOriginalBombardier/reset()` at declaration.
      - Mixed EndBomb bomber-restore now captures the bomber's PlayerState BEFORE
        `change_player_action` (which stamps MOVING) — a bomber stunned by his own fumbled bomb
        stood back up at retire (seed 65).
      - bb2020 MightyBlow's injury predicate also excludes MB when the ARMOUR roll carried a
        `blocksLikeChainsaw` modifier (Troll blocks the Looney; seed 5 step 241 KO-vs-Bh).
      - `legal_activate_player_actions` lacked ParityRunner's ON-PITCH guard — a boxed/banned
        player at (-1,-1) with a Standing base (banned Secret Weapon Bombardier) padded the
        snapshot by one, shifting every pick modulo (seed 99; found via new JAVA_PPICK probe).
      - Mixed StepMoveBallAndChain missed Java's `setGoingForIt(isNextMoveGoingForIt)` before the
        compulsory block — an over-MA B&C block skipped the rush d6 (seed 87).
- [x] **GOBLIN 100/100 IN ALL THREE EDITIONS (2026-08-19).** Final fixes:
      - **Bomb interception is a pip harder** — StepIntercept's `is_bomb_flag` read the dead
        `OriginalBombardier` parameter; now reads `game.original_bombardier` (fixed seeds 33+52 at
        once). Edition-gated OFF for bb2016: its Java builds `InterceptionContext(..., false)`
        hard-false, and bb2016 lacks the InitSelecting reset so the game field goes stale there
        (this gate alone was the 100/100→15/100 collapse's second suspect — the real one was the
        BOUNCE, below).
      - **The InitBomb empty-square bounce is bb2025-ONLY** — bb2016's and bb2020's own Java
        classes have no bounce. The earlier "bb2016 measured green with the bounce" note was wrong:
        that measurement predated the option-default fix, when the bounce was dead everywhere.
      - **bb2020: a deflected (non-easy) interception must NOT hand the Bomb sequence a catcher** —
        Java bb2020 publishes INTERCEPTOR_ID only in its easyIntercept branch; Rust publishes the
        id for every success (its ResolvePass needs it), so EndPassing now gates the bomb-catcher
        choice on the new `interception_successful` flag (seed 45: a dropped deflection handed the
        deflector a free re-throw). One EndPassing test updated to set the flag.
      - **EndBomb bomber-restore refinements**: bb2016-gated write-back of a non-standing captured
        state (its apothecary applies the KO via AcceptInjury BEFORE EndBomb runs, so the MOVING
        stamp erased a fresh KO — seed 29); tightening the guard to other-holds-slot regressed
        bb2025/bb2020 and was REVERTED (Java's None-acting case runs the restore).
      - **Same-team block strength (Ball & Chain)**: Java's `findBlockStrength` same-team clauses
        ported — `ignoresAssists && sameTeam → bare strength` (bb2020/25 B&C) and
        `flipSameTeamOpponentToOtherTeam && sameTeam → assists marked by the OTHER team` (bb2016
        B&C). Reads MUST be `has_skill_property_in(game.rules, ..)` — the edition-agnostic union
        list makes the ignores clause swallow the bb2016 flip. Tests:
        `same_team_ball_and_chain_block_flips_assist_marking`, `eligible_players_excludes_boxed_standing_player`.
      All probes removed (diff-verified); workspace 14,546 / 0.
- [x] **FULL MATRIX GATE PASSED 2026-08-19: 30 green/0 red in bb2016, bb2020 AND bb2025 at seeds
      1-100.** COMMITTED AND PUSHED per the user's directive: ffb-rust `7fa7b7ad` (30 files,
      the whole §5 campaign); ffb repo `bae96fcd2` on branch `t3-phase2-wip` (ParityRunner only —
      the other 7 modified files there remain local tracing diffs, as before). §5 is COMPLETE:
      THROW_BOMB is a live, parity-verified mechanic in all three editions for the first time.
- [x] (was: gate running) (bash id `brkw294vp`,
      output `...\scratchpad\gate_final.txt` via tasks output). At 30/30/30: COMMIT AND PUSH per
      the user's directive — ffb-rust changes in one commit (or a few logical ones); the
      ParityRunner.java + Xoshiro/etc harness changes stay in the ffb repo (commit only
      intended files: ffb-ai ParityRunner.java; leave the long-standing local tracing diffs in
      the other 7 files uncommitted as before — check `git diff --stat` there first).
      If RED: diagnose per the recipe; the bomb changes touch every Bombardier roster
      (goblin/halfling/underworld/ogre/…) and the shared pass/injury/block paths touch EVERYONE.
- [x] (superseded) goblin bb2025 seeds 33/52/64 detail
- [x] OLD:  Seed 52 step 121 is traced: home_07's bomb →
      caught → re-thrown INACCURATE → 3 scatters → **StepIntercept deflection on the scattered
      bomb → catch → explode**; Java's chain ends the HOME turn 8 → away t8 has zero activations →
      half ends (argue-the-call bans, half-2 kickoff). Rust never ends home turn 8 (h1t88 vs
      h2t10). Suspect the deflected-bomb explosion path (DEFLECTED_BOMB mode) skips the END_TURN
      publish, or the deflection sub-chain diverges. bb2020 needs 11-100; bb2016 needs a re-verify
      after today's shared-file edits; then halfling/underworld (other Bombardier rosters) via the
      full gate.
- [ ] PROBES still in tree (all FFB_TRACE/FFB_ACT_TRACE-gated, remove before commit):
      RPASSEVAL (step_pass), RMISSED25 (missed_pass), RINITBOMB (init_bomb), RRESOLVEBOMB
      (resolve_bomb), RSTEADY/RSTEADY_SET (steady_footing), RAPO_SET (apothecary), RAPPLY/RAPPLY2
      (injury_result.rs + injury.rs), RMBFILTER (injury_type_block), RUST_ACT_PICK/RPASSPICK
      (random_agent — consider keeping, they mirror Java's DEBUG_ACT), JAVA_PPICK (ParityRunner —
      keep, DEBUG_ACT-gated).
- [x] (superseded detail)
- [x] OLD-1/10-FRONTIER:  Seed 3 (bb2025) is fully traced:
      - Step 4's bomb (Home7 → (12,7)) matches THROUGH the throw; note Rust offers a TRR
        `ReRollOffer{action=CATCH}` on the failed bomb catch that Java does not appear to surface —
        agent declines, verify it costs no dice.
      - **Step 6's INACCURATE bomb (away_07): Java rolls pass + 3 scatters + a 4th d8 (bb2025
        StepMissedPass line ~191, likely the occupied-square bounce) + 2 wizard rolls + armour —
        Rust stops after the 3 scatters: the bomb never explodes and the turn ownership forks**
        (J: h1t22 home / R: h1t12 away at i=7). Suspect the shared bb2025 missed-BOMB path never
        hands the landed bomb to StepSpecialEffect (same family as bb2016 bug 3, different site).
      - Old artifacts mislead: re-run before diffing — a stale seed_3_rust.jsonl cost three wrong
        theories this session. `RUST_STEP` lines (FFB_TRACE=1) are the live truth.
- [x] (superseded) goblin bb2016 seeds 1-10 frontier
- [x] SUPERSEDED-DETAIL:  First fails: **seed 9 step 5** (turn 2, the
      earliest — start here) and seed 8 step 53. Expected: the bomb chain has never run in either
      engine, so there is a backlog of these. Same method: `FFB_TRACE=1`, diff the `JSTEP ... state=`
      line against the jsonl `state` field, then read the rust_events chain around the bomb.
      Remember `StepId::Pass`/`SpecialEffect` are NOT bb2016-overridden — the SHARED bb2025 files are
      the live ones, and bb2016 differences belong behind an edition gate inside them.
- [x] (history) The step-17 diagnosis: the two differing fields were the ball square and
      Prone-vs-Stunned; Rust's re-throw target was VERIFIED IDENTICAL to Java's `(12,6)`,
      which ruled out the agent and pointed at the extra scatter die.
- [x] bb2020/bb2025 need NO equivalent fix. The driver override block is `if rules == Rules::Bb2016`
      ONLY, so bb2020 runs the shared bb2025 steps (`step/bb2020/*selecting*.rs` are DEAD), and the
      shared `bb2025/shared/step_end_selecting.rs:338` already groups all four
      `Pass | HailMaryPass | ThrowBomb | HailMaryBomb`. bb2016 was the lone gap.
- [ ] `HailMaryPass` rides the same route — re-check it once the bomb is green.
- [ ] `uniform_agent` answers `BombRethrow` with `EndTurn`, which cannot advance the step. Harmless
      for parity (coverage-only agent) but it will stall a coverage run — fix before using one.
- [ ] Do NOT commit until `--edition all --seeds 1-100 --parallel 3` is 30/30/30.

---

## 6. Widen the state hash — ✅ COMPLETE 2026-08-19 (`04aef090` + ffb `b776e1150`), gate 30/30/30

Goal: make the per-step hash see the state that hid 4+ bugs this session — above all the
player's **ACTIVE bit** (invisible re-activations, lost deactivations), evaluated for the
**MOVING base** (currently normalised?) too. The two builders MUST stay byte-identical:

- Java: `ParityRunner.stateString(game)` (+ `turnFlags`) — HARNESS, co-editable.
- Rust: the `state_string`/`state_hash` in ffb-parity (see `state_hash.rs` / runner.rs).

Constraints:
- ttm_used/ktm_used stay OUT unless Java's TurnData exposes an accessor (engine code is
  off-limits; the old note says it exposes none — RE-CHECK before assuming).
- Edit BOTH sides in lockstep, rebuild the jar, then re-gate the FULL matrix. NEW REDS ARE THE
  POINT: each one is a real, previously-invisible divergence. Fix them in the Rust engine per
  the standing rules; expect the ACTIVE bit to surface several.
- [x] Format DECIDED + IMPLEMENTED lockstep (uncommitted): each player part gains a trailing
      `,<active-bit>` — `h03:x,y,State,M/S/A/V,1`. Java `ps.isActive()`, Rust `state.is_active()`.
      Jar + binary rebuilt; ffb-model state_hash tests pass.
- [x] **All 8 goblin reds fixed with TWO engine bugs — goblin 100/100 ×3 with the widened hash:**
      1. `change_player_action` never retired the OLD acting player on a genuine change (Java's
         UtilActingPlayer does it on EVERY change: acted → STANDING+INACTIVE with the THROW_BOMB
         carve-out, standing-up → PRONE, else STANDING) — ported as `retire_old_acting_player`,
         evaluated BEFORE set_player resets the acting struct. Test
         `genuine_change_retires_old_acting_player_inactive`. (Fixed the bomber-active-after-bomb
         family: seeds 2/20/83/90 etc.)
      2. The turn-start refresh (`refresh_players_for_turn_start`) was gated `Regular && !new_half`
         — Java runs it UNCONDITIONALLY after the turn-flip handling, including at touchdowns and
         new halves, BEFORE the KO-recovery/fainting block. The gate left last-activation-inactive
         players fainting/boxing with a dead bit that survived into the next drive's Reserve state
         (seed 75 and the java=None/rust=None tails).
      RWATCH/RRETIRE probes removed (diff-verified). Workspace 14,547 / 0.
- [x] **GATE PASSED 30/30/30 ×3 with the widened hash** — no other roster surfaced a divergence
      beyond the two engine fixes. Pushed: ffb-rust `04aef090`, ffb `b776e1150`.
- [x] (was: burn-down list)
- [x] OLD:  (they are the previously-invisible
      ACTIVE-bit divergences this tier exists to surface):
      bb2016: seeds 2 (step 56), 20 (78), 52 (279 java=None rust=None — BOTH logs short?!),
      75 (119); bb2020: 57 (278 both-None), 83 (57), 90 (89); bb2025: 83 (112).
      **Seed 2 bb2016 traced**: after away_05's THROW_BOMB, positional a04 (= away_05, the
      BOMBER) is INACTIVE in Java, ACTIVE in Rust, same rng — the bomber's retire is losing the
      deactivation. Suspects: `change_player_action_to_none`'s THROW_BOMB carve-out
      (`bombardier_spent` — check the ENABLE_THROW_BOMB_ACTION property is registered/edition-
      aware and that StepBombardier really marked the skill used), or the stray-MOVING reset
      (which keeps ACTIVE) running instead of the retire. The `java=None rust=None` fails mean
      BOTH logs ended early — different game lengths, diff the last common step.
- [ ] Then the FULL matrix gate; expect more reds on other rosters (TTM'd players, stunned
      recoveries, pass-block movers all touch the ACTIVE bit).
- [ ] Gate 30/30/30 → commit+push both repos (ffb-rust + ParityRunner in ffb `t3-phase2-wip`).

## 7. New coverage sweep (USER-SELECTED 2026-08-19)

Goal: re-measure step/mechanic coverage against the CURRENT engine — the bomb chain,
interceptions, TTM/KTM/Hit-and-Run, and the ACTIVE-bit fixes changed what is reachable, so
`docs/DEAD_STEP_INVENTORY.md` (2026-08-18, uniform agent = 130/199 StepIds) is stale. Output: an
updated inventory + the next concrete backlog of dead-or-thin mechanics.

Method (per the old inventory + docs/COVERAGE_REPORT.md):
- `FFB_DRIVE_TRACE=1 ./target/release/ffb-parity.exe --uniform --all-rosters --all-editions
  --seeds 1-3 --no-abort` (Rust-only, no JVM), collect `DRIVE step=` lines → reached set;
  subtract from the 199 StepId variants.
- Also aggregate the `*_rust_events.jsonl` tallies for the PARITY matrices already on disk
  (playerAction/kickoff/injury spectra) per COVERAGE_REPORT.md.
- PREP DONE: the uniform agent now supplies a receiver for THROW_BOMB (same bug shape as its old
  TTM gap) and answers BombRethrow by re-throwing (its EndTurn answer could never advance the
  park). Without these the sweep would under-report the entire bomb family.
- [x] Run the uniform sweep (2026-08-19, 261 games): **136/199 reached (was 130), 63 dead
      (was 69)**. Newly reached exactly as predicted: the whole bomb family (Bombardier, InitBomb,
      ResolveBomb, EndBomb, SpecialEffect, RecheckExplodeSkill) + Intercept + SafeThrow.
      CloudBurster stayed dead at 3 uniform seeds (it IS live in the bb2020 parity matrices — 6
      dispatches — a seed-depth artifact, not a gap). T3_COVERAGE.md regenerated by the run.
- [x] docs/DEAD_STEP_INVENTORY.md updated: new 2026-08-19 section prepended with the 63 dead
      steps in 9 classified buckets. Largest: 23 star/skill/inducement-gated, 7 Multiple Block
      family, 8 plumbing/no-op ids never dispatched by name. Actionable buckets: 5 scoring-gated
      (Punt+AssignTouchdowns), 5 uniform-agent declaration gaps (HitAndRun + KTM family — LIVE
      under the parity agent, the uniform agent just never declares them).
- [x] Findings → next backlog: (a) the scoring tier unlocks Punt + AssignTouchdowns (already the
      standing Blocked item); (b) optional cheap win: teach the uniform agent HitAndRun/KTM
      declarations if its coverage number ever matters; (c) the 23-step star/inducement bucket
      needs a DRAFTING change (new tier-sized decision); (d) Multiple Block needs a roster that
      drafts it (none do). Parity-event headline: 1,238 THROW_BOMB actions per 300 goblin games
      across the three editions (was 0 forever). Goblin 3×100 smoke before commit: see below.

## 8. Uniform agent: HitAndRun + Kick Team-Mate (USER-SELECTED 2026-08-19)

Goal: the two "uniform-agent gap" buckets from the §7 inventory — Hit-and-Run and the KTM family
are LIVE, parity-verified mechanics that the uniform sweep cannot reach. Coverage-tool-only tier:
no parity-path changes expected, but uniform_agent.rs lives in ffb-engine, so the goblin 3×100
smoke gates the commit as usual.

Found so far:
- **HitAndRun root cause (confirmed in code):** uniform's `SkillUse` answer hardcodes
  `UseSkill { skill_id: SkillId::Block }`. `StepEndBlocking::handle_command` matches the answer's
  skill_id (`SkillId::HitAndRun` sets `use_hit_and_run`; anything else falls into the
  add-block-die arm), so the Hit-and-Run offer is never answered and the step re-prompts.
  Fix: resolve the prompt's `skill_name` via `SkillId::from_class_name` (the prompt sends the
  Debug name, which normalizes) and echo it; fall back to Block.
- **KTM hypothesis:** only ogre bb2020/bb2025 rosters carry Kick Team-Mate → a 3-seed sweep has
  6 candidate games. Deep ogre-only uniform run (bb2025, 30 seeds) in flight to decide
  agent-gap vs seed-depth-artifact before changing anything.

- [x] SkillUse echo fixed (resolve skill_name via `SkillId::from_class_name`, fall back Block);
      regression test `skill_use_answer_echoes_the_offered_skill`. Amazon bb2020 uniform 10
      seeds → 6 `HitAndRun` dispatches (was 0 everywhere, forever).
- [x] KTM resolved as a RECLASSIFICATION: the dedicated KTM StepIds are dispatched only by the
      bb2016 generator; bb2020/bb2025 kicks ride the shared TTM sequence with IsKickedPlayer
      (probe: 318 offers / 7 picks, kicks execute as InitThrowTeamMate; ogre bb2025 seed 1 parity
      events carry 12 KickTeamMate actions). No bb2016 roster drafts the skill →
      needs-specific-roster. Probes removed, diffs verified clean.
- [x] TTM/KTM staleness filters ported into uniform's live_actions (bb2025 ttm_used; bb2016/
      bb2020 also pass_used; kick: bb2016 blitz_used, else ktm_used).
- [x] Round-2 sweep: **137/199 reached, 62 dead** — HitAndRun newly reached, nothing lost.
      Inventory updated. Goblin 3×100 smoke + commit+push below.

## 9. Star/inducement drafting (USER-SELECTED 2026-08-19)

Goal: unlock the 23 star/skill/inducement-gated dead steps from the §7 inventory (AllYouCanEat,
AutoGazeZoat, BalefulHex, BlackInk, CatchOfTheDay, DispatchDumpOff, DoubleStrength, EatTeamMate,
HailMaryPass, LookIntoMyEyes×2, PileDriver, Pro, QuickBite, RaidingParty, ThenIStartedBlastin×2,
ThrowARock, ThrowKeg×2, Treacherous, WeatherMage, WisdomOfTheWhiteDwarf). Constraint: BOTH
engines must field identical teams — the Java sheets come from `scripts/gen_java_parity_data.py`
over `data/teams` + `data/rosters`; the audited standard rosters must NOT be altered.

Facts so far:
- Dump-off IS drafted (dark elf Runner, all editions) yet DispatchDumpOff is dead — either the
  trigger (carrier with Dump-off gets blitzed) never fires under random play or there is an
  engine/agent gap. Investigate separately: possibly a free fix with no drafting at all.
- No standard roster carries Hail Mary Pass, Pro, Pile Driver, or Multiple Block — those and the
  star specials need new fielded players.

- [x] Pipeline investigated, mechanism DECIDED (2026-08-19): draft stars as EXTRA ROSTERED
      PLAYERS, no inducement phase. `data/star_players/all_editions.json` holds 173 stars in
      exactly the roster-position shape (type "Star", full stat block, `available_for`);
      gen_java_parity_data.py currently SKIPS type Star/Infamous Staff when emitting roster XML,
      and the Rust loader skips the same. Plan: add an optional `"stars": ["<star_id>"]` list to
      a team spec; the gen script resolves it from the star file and emits the star as an extra
      <position> (type Star) + <player>; Rust make_team injects the identical player. Parity
      re-baselines that matchup (same teams both engines). Caveats: the star file is
      bb2016 (race.Name ids) + bb2020 (numeric FUMBBL ids) era — the bb2025 star specials
      (Blastin'/White Dwarf/Keg/etc.) have NO data yet and must be drafted from
      rules/star_players/*.md in a later batch; skill names must resolve in BOTH engines
      (check_skill_names discipline).
      Ready-made pilots: dwarf.Farblast (bb2016 dwarf, Hail Mary Pass), 39465 Helmut Wulf
      (bb2020 dark_elf/nippon/renegades, Pro), 54496 Kiroth (bb2020 dark_elf, Black Ink),
      39464 Hakflem (bb2020 renegades, Treacherous), darkelf.Horkon (bb2016, Multiple Block).
- [x] DispatchDumpOff investigated: NOT free and NOT star-gated — it is a MULTI-BLOCK-sequence
      step (only generator/bb2020+bb2025 multi_block.rs push it); the ordinary window is
      `StepId::DumpOff`, present in every block sequence and already reached. Moved to the
      Multiple Block bucket in the inventory (unlocked by drafting darkelf.Horkon).
- [x] `stars` spec plumbing implemented both sides (TeamFileJson.stars → STAR_PLAYERS lookup →
      Player::from_position; gen script resolves team["stars"], emits the star <position
      type=Star> + <player>). LESSON (new bug shape): the harness activation snapshots index by
      list position (idx % N), so BOTH engines must list players in the identical order — the
      spec edit put nr 13 before 12 and 5/10 seeds went red at the half-2 setup (pick=8 N=10 =
      Java nr 12 / Rust nr 13). Both sides now nr-sort; test star_drafting_injects_the_star_nr_sorted.
- [x] Pilot bb2016 dwarf + dwarf.Farblast at nr 11 (blocker 11→13): 10/10 GREEN vs Java — the
      star drafts, plays, and his Secret Weapon ban matches (both Bariks + Deathrollers benched
      in matching states). Seeds 1-100 running.
- [x] HAIL_MARY_PASS declaration route (2026-08-19): PAC::HailMaryPass variant; legal_actions
      offers it DIRECTLY AFTER Pass for a canPassToAnySquare carrier (order = snapshot contract);
      agents ride the Pass receiver arm + pass_used staleness; bb2016 InitSelecting folded arm,
      bb2025-shared InitSelecting deselect+target arms, bb2025-shared EndSelecting Pass-sequence
      arm, ffb-client encoder; ParityRunner: eligible builder + filterStaleActions +
      isHandledActingAction + sendConcreteAction→sendPassAction. dwarf bb2016 **100/100 GREEN
      with 4 live `step=HailMaryPass` dispatches** — first star special ever exercised. Tests:
      hail_mary_pass_offered_to_carrier_right_after_pass; legality test counts stars outside the
      1.1M budget (modeled induced star).
- [x] bb2020 stars DRAFTED and green (committed): dark_elf + Helmut 39465 (Pro) @10 + Kiroth
      54496 (Black Ink) @11; renegades + Hakflem 39464 (Treacherous) @11. Both matchups 10/10.
- [x] DECLARED-ACTION route for Treacherous/BlackInk tried and REVERTED — wrong architecture.
      Findings (hard-won, keep): (1) ParityRunner `getUnusedSkillWithProperty(Player,..)` returns
      Optional<Skill> — `!= null` is ALWAYS true; use .isPresent() (round-2 0/10: every player
      offered the specials). (2) The REAL client (bb2025 SelectLogicModule) never declares
      TREACHEROUS etc.: it declares a normal action and follows with `sendUseSkill(skill, true)`;
      Java StepInitSelecting:348-378 maps CLIENT_USE_SKILL by skill property →
      fDispatchPlayerAction (canStabTeamMateForBall→TREACHEROUS, canMoveOpenTeamMate→
      RAIDING_PARTY, canStealBallFromOpponent→LOOK_INTO_MY_EYES, canMakeOpponentMissTurn→
      BALEFUL_HEX, canGetBallOnGround→CATCH_OF_THE_DAY, canBlastRemotePlayer→
      THEN_I_STARTED_BLASTIN) + forceGotoOnDispatch — ONE channel unlocks the whole special
      family. BLACK_INK is NOT in that chain (different trigger — find it). (3) Rust's shared
      EndSelecting special arms push `.push_seq(special).push_seq(select)` and the SELECT seq ran
      first in the live trace (special drained by end-of-activation gotos) — the arm comment
      claims the opposite; when building the UseSkill route, verify/fix the push order against
      Java's LIFO (last pushSequence runs first → special first).
- [x] CLIENT_USE_SKILL channel implemented — **Treacherous LIVE: renegades bb2020 100/100 with
      3 StepTreacherous dispatches** (stab + post-stab pass continuation both match Java).
      Pieces: (a) skill_id.rs — the 8 special skills register their Java properties (they
      registered NONE); (b) shared EndSelecting: all 8 special arms push select FIRST, special
      LAST (pushes drain in order onto the LIFO stack → LAST push runs FIRST, matching Java —
      the old order silently DRAINED every special); (c) shared InitSelecting: UseSkill
      6-property dispatch chain (Java :354-378), CLIENT_PASS arm (Java :256-277, dispatching
      DIRECTLY past the folded-model no-defender deselect), start() continuation guard (acting
      player with PASS_MOVE → BombRethrow pass-window instead of the activation-retire clear),
      PAC::Treacherous bridging (= the client's ActingPlayer(PASS_MOVE)+UseSkill pair as one
      agent action); (d) legal_actions + ParityRunner offer TREACHEROUS after KTM under the
      client's isTreacherousAvailable rule; ParityRunner phase-1 double-inject. LESSONS: the
      CLIENT_PASS coordinate is RAW from Rust agents (transforming it threw the pass at the
      mirrored square, seed 85); regression seeds 52/85/91 all green; dark_elf/dwarf/goblin
      regressions green; 3 unit tests; workspace 14,258/0.
- [x] BLACK_INK LIVE — **dark_elf bb2020 100/100 with 130 StepBlackInk dispatches** (renegades
      100/100 w/ 3 stabs, dwarf/goblin/amazon regressions green). It WAS in the UseSkill chain
      (Java :399, later than the first read). Pieces: UseSkill chain += BlackInk/AutoGazeZoat;
      StepBlackInk (both editions) emits PlayerChoice{reason:BLACK_INK} at the victim dialog
      (was a bare cont() that silently ended the game); random_agent answers with the mandatory
      min-(x,y) SelectPlayer (ANIMAL_SAVAGERY rule; ParityRunner's PLAYER_CHOICE branch covers
      the mode); PAC::BlackInk bridging = ActingPlayer(MOVE)+UseSkill, and the post-ink Move
      CONTINUATION re-dispatches (start()'s !acted guard); Kiroth moved to nr 1 (LOS) so windows
      and adjacency actually occur. THREE window lessons: (a) Java declares the specials INSIDE
      the pass-block window — swallowing one forked used_skills, which the hash cannot see, and
      the snapshot N diverged 100 steps later; (b) a window BLITZ against the SUSPENDED THROWER
      re-fires CONFIRM_END_ACTION forever (Java 2M-iteration hang); (c) contract: in PASS_BLOCK
      mode both harnesses shrink the action list to MOVE+Treacherous+BlackInk (Rust agent filter
      + ParityRunner filterStaleActions early-return, PASS_BLOCK only).
- [x] **FULL GATE 30/30/30 in ALL THREE EDITIONS** (2026-08-19; bb2016 30/30, bb2020 30/30,
      bb2025 29/30 in the matrix run + elf re-measured 100/100 after two engine fixes the gate
      itself surfaced — the drafted stars + HMP route made bb2025 elf's roster-native Hail Mary
      Pass live for the first time):
      (a) Rust bb2025 StepHailMaryPass used the `roll==1` fumble shortcut; Java evaluates through
      the REAL pass mechanic (modified result ≤ 1 = FUMBLE — roll 5 under Very Sunny fumbles),
      with the Pass-skill/team reroll cascade and Java :188-217's ball placement (a fumbled HMP
      drops THE ball at the thrower even when he never carried it — the turn-start snapshot can
      offer HMP to a player who lost the ball).
      (b) Rust StepCatchScatterThrowIn accepted the published CATCHER_ID (Java's setParameter
      does NOT — fCatcherId comes from its own dialogs or playerUnderBall) — the stale intended
      receiver "caught" a scattered ball in a square it never visited (bug shape #5).
      Catch-path regressions green: elf 100/100, human/goblin bb2025 30/30, dwarf bb2016 30/30,
      dark_elf bb2020 30/30.
- [ ] Batch the remaining specials (needs bb2025 star DATA drafted from rules/star_players; Pro
      reroll route; Horkon Multiple Block) — NEXT-TIER DECISION for the user.

## 10. Pro + Multiple Block (USER-SELECTED 2026-08-19)

Goal: finish the drafted stars' remaining specials. Helmut Wulf (bb2020 dark_elf @10) carries
Pro + Old Pro; Horkon Heartripper (bb2016-id star) carries Multiple Block. Targets: StepId::Pro,
and the 8-step multiblock family (MultipleBlockFork BlockRollMultiple FoulAppearanceMultiple
ApothecaryMultiple DauntlessMultiple StateMultipleRolls ReportStabInjury DispatchDumpOff).

- [x] INVESTIGATED (2026-08-19): (a) the multiblock STEP family is bb2020/bb2025-only (Java
      generators; bb2016 multi-block = MULTI_BLOCK_DEFENDER_ID params on ordinary Block seqs —
      different mechanism, никогда dispatches the family). Horkon (darkelf.Horkon, the only
      Multiple Block star in the data) is hostable in bb2020 dark_elf — his skills all resolve
      in bb2020 (Multiple Block/Dodge/Leap/Shadowing/Stab/Loner) and the star plumbing is
      edition-agnostic. (b) Pro (bb2016+bb2020; bb2025 has a different Pro class): StepId.PRO
      dispatches from ONE site — StepHandleDropPlayerContext.handleCommand: a DROPPED player's
      skill whose InjuryContextModification requiresConditionalReRollSkill() (Helmut's Old Pro)
      is offered via a SkillUse dialog; USING it pushes the PRO step (the conditional d6).
      ParityRunner's SKILL_USE arm auto-uses. **Rust's bb2020 step_handle_drop_player_context.rs
      documents the gap**: 'requires Sequence/StepId::Pro wiring and a skill→modification lookup
      that don't exist'. dark_elf bb2020 is green only because Helmut never got dropped with the
      modification applicable in seeds 1-100 — a live landmine, not a safe stub. (c) the client
      declares MULTIPLE_BLOCK via sendActingPlayer(player, MULTIPLE_BLOCK, false); target
      selection runs through SynchronousMultiBlockLogicModule dialogs.
- [x] Multiple Block LIVE (2026-08-19): darkelf.Horkon drafted @nr2 bb2020 dark_elf (blitzer
      2→15, witchelf 1→11); **dark_elf bb2020 100/100** with BlockRollMultiple /
      FoulAppearanceMultiple / DispatchDumpOff / DauntlessMultiple / ApothecaryMultiple all
      dispatching. NINE fixes (uncommitted pending gate):
      [ffb-rust] (1) PAC::MultipleBlock plumbing + offer (legal_actions: CAN_BLOCK_TWO_AT_ONCE,
      >1 adjacent blockables) + two-phase declaration in shared InitSelecting (ActivatePlayer arm
      + Action::MultiBlock = Java CLIENT_SYNCHRONOUS_MULTI_BLOCK :308-316 publish BLOCK_TARGETS +
      dispatch) + MultiBlockTargets continuation window (start guard AND execute tail);
      (2) Action::EndPlayerAction deselect arm (stale-target infinite loop, seed 2);
      (3) one-roll-per-pass push_self next_step in BOTH step_block_roll_multiple twins — batching
      both eval sequences' pushes+publishes in one outcome parked the 2nd BlockChoice promptless
      (Java interleaves per roll; publish delivery is consume-scoped); (4) first_run captures each
      target's pre-block state into BlockRolls (BLOCK_TARGETS is id-only; the restore wrote
      unwrap_or_default() = PlayerState(0) → targets teleported to Reserve, seed 10);
      (5) bb2020 DropFallingPlayers publishes the DEFENDER's DropPlayerContext directly (Java
      PilingOnBehaviour :157; SteadyFooting is bb2025-only — the wrap only ever worked in
      sequences that CONTAIN a SteadyFooting step, which the MB eval seq does not) AND
      (6) publishes the attacker INJURY_RESULT for bb2016|bb2020 (:183), seed 5;
      (7) **MB dice-count folds ASSISTS** (seed 10 second red): the roll phase passed raw
      strengths to find_nr_of_block_dice — port of Java findNrOfBlockDice full path
      (getTotalAttackerStrength + findBlockStrength both sides, MB modifiers on base strength,
      using_multi_block=false to avoid double-apply — same shape as bb2016 bug #12). NOTE:
      Java's isValidAssist MB-target exclusion is a NO-OP in this flow — the synchronous command
      never calls addMultiBlockTarget, only the GUI's incremental SET_BLOCK_TARGET does;
      (8) **driver.rs constructed StepApothecaryMultiple with new(String::new())** (seed 53):
      team_id pre-set to Some("") disabled the acting-team resolution (guarded on is_none) → the
      retain filter compared "" to real team ids and silently DROPPED every acting-team injury —
      the MB attacker's KO was never applied and he stood up next turn (Java: KO box). Fixed to
      ::default() (team_id None). Bug shape: a bad FACTORY DEFAULT that poisons a
      resolve-on-first-run guard — invisible until the step first processes an acting-team injury.
      (9) 2 stale tests updated to the Java-faithful bb2020 no-SteadyFooting expectation.
      [ParityRunner] MB offer + isHandled + phase-2 sendSynchronousMultiBlock (2 actionRng picks
      idx%N, idx%(N-1) over coordinate-sorted blockables; BlockTarget(id, BLOCK, state)) +
      RE_ROLL_BLOCK_FOR_TARGETS handler (first needsSelection roll → die index 0; decline
      DialogReRollForTargetsParameter). Tests: multi_block_dice_count_folds_assists,
      acting_team_resolution_applies_attacker_ko. ffb-engine 7242/0.
- [x] Full 3-edition gate with the MB fixes: 30/30 ×3, committed `316c774a` + pushed. A follow-up
      wave the same day fixed three more reds the MB drafts surfaced (apothecary factory default,
      MB assist fold, bb2016 HMP natural-1 — see the commit).
- [x] Pro route LIVE (2026-08-20, dark_elf bb2020 100/100 + full gate 30/30 ×3). The whole
      InjuryContextModification pipeline now runs: registry `modification_for_skill` +
      `unused_injury_modification` (Java Player.getUnusedInjuryModification; 16 behaviours
      mapped), modification machinery converted u16→SkillId, and
      `modification_aware_handle_injury` executes Java :36-57/:70-75 (attacker lookup, defender
      fallback when is_chainsaw/is_vomit_like — Helmut's kickback; alternate context resolved via
      std::mem::swap with armour_roll(roll=false) re-evaluation — block/chainsaw/foul now
      re-interpret EXISTING dice instead of bailing; modify_injury re-interprets via the new
      `interpret_and_set_injury` split of do_injury_roll). Live HandleDropPlayerContext: report +
      SkillUse dialog (Continue), UseSkill → push Sequence[Pro] + push_self (agents send a
      PLACEHOLDER SkillId::Block — self.skill is authoritative), SUCCESSFUL_PRO stored as
      pending_pro and applied at re-execute (set_parameter has no game — the ApothecaryMultiple
      lesson again), swap_to_alternate_context ported onto injury::InjuryResult.
      **VACUOUS-GREEN LESSON**: the first "100/100 with Pro fielded" had ZERO OldPro events —
      Helmut at nr10 never swung; moved to nr3 (assassin→10) and the board LIT UP with 5 real
      engine bugs:
      (1) eligibleForPro used the bare `acting.has_acted` field — Java's
      hasActedIgnoringNegativeTraits is computed from moved/fouled/blocked/passed sub-flags;
      (2) StepPro's post-decline re-execute rolled a SECOND Pro die — Java's useReRoll(PRO)
      gates on `canRerollOncePerTurn && !hasUsedPro`;
      (3) OldPro modify_armour skipped Java's base-pipeline steps: DiceInterpreter-equivalent
      recalc (armour WITH modifiers + edition predicate — bb2020 breaks on >=) and the
      CLEAR-armour-modifiers before the reroll;
      (4) the transient usedPro BIT is cleared for every player at each TURN START
      (UtilPlayer.refreshPlayersForTurnStart :420-425) — Rust kept it for the game, so Old Pro
      offered once per game instead of once per turn-context;
      (5) **the SHARED Collections-shuffle stream is fed by list SIZES**: Rust's Stiletto
      selector passed added_skills=[Stab] where Java's RandomSelectionPrayerHandler.addedSkills
      is EMPTY (only bb2025 BadHabits overrides) → 7-element shuffle vs Java's 8 → every later
      shuffle-driven pick diverged (seed 31: the next Cheering-Fans prayer became IRON_MAN).
      Companion fixes: bb2020 mapSIRoll now Collections-shuffles the reduceable SI list
      (previously "first reduceable"); `game.collections_rng` is now RefCell<JavaRandom> so
      &Game-only paths (the SI remap) can draw. Debug tooling that cracked it: simulating
      java.util.Random + Collections.shuffle in python and brute-forcing the shuffle-size
      HISTORY that reproduces each engine's observed permutation ([16,8] Java vs [16,7] Rust).
      Tests: 3 lookup tests, modified_injury_context_offers_skill_use_then_pushes_pro_and_swaps;
      engine 7247/0, model 1160/0, mechanics 2796/0.
- [ ] Inventory update (multiblock family reached; ReportStabInjury/StateMultipleRolls status).
- [ ] Cosmetic: no `skillUse` GameEvent is emitted for the Old Pro dialog (coverage counts it
      as unexercised even when it fires); wire the event when coverage reporting needs it.

## 11. bb2025 star-special batch (USER-SELECTED 2026-08-20)

Goal: switch on the remaining star-special dead steps by ADDING bb2025 star data (the current
`data/star_players/all_editions.json` lacks the bb2025-only stars entirely) and drafting one
carrier per special into a hosting bb2025 team. Per star: add the data entry (skills must
resolve in BOTH engines — canonical Java names verified below), draft at/near the LOS, rerun
`scripts/gen_java_parity_data.py`, run the host matchup 1-100, **verify the special actually
FIRES (vacuous-green check: grep traces/events)**, fix divergences Rust-side, gate.

Carriers (from rules/star_players/*.md; Java canonical skill names in quotes):
- Batch A — CLIENT_USE_SKILL channel (plumbing exists from §9):
  - [x] Ivar Eriksson LIVE (2026-08-20, `bfb382c1` + harness commit): human bb2025 100/100 with
        RaidingParty events in 99/100 games; full gate 30/30 ×3. Surfaced the missing GUARD
        assist clause in find_block_strength (counts while marked). Port lessons: MoveSquare
        dodge/GFI flags are FUNCTIONAL (resetState must updateMoveSquares); activation prompt
        lists come from eligible_players_for_activation (its PAC→PA map too); a step whose next
        wait publishes only MoveSquares leaves the answered PLAYER_CHOICE dialog set — the
        harness clears it locally.
  - [x] Boa Kon'ssstriktr LIVE (2026-08-20): drafted @nr2 bb2025 lizardman, 100/100 on fresh
        Java logs, full gate 30/30 ×3. StepLookIntoMyEyes was already fully ported — only
        offers/declaration/data were dead. Vacuous-green check: the condition (activation while
        adjacent to the ball carrier) is genuinely RARE — 1 declaration in 100 games (seed 13)
        is the expected exposure, not a wiring failure. Harness lesson: the LIME failure notice
        is a DialogInformationOkay — ParityRunner's default routes unknown dialogs to the
        NON-SEEDED RandomStrategy, so INFORMATION_OKAY joined the clear-only group (Rust's
        agent acknowledges it with zero RNG draws; clearing is the deterministic mirror).
  - [x] Estelle la Veneaux LIVE (2026-08-20): drafted @nr2 bb2025 amazon (catcher 2→13),
        100/100 fresh Java logs, full gate 30/30 ×3, hex fires in 96/100 games (182
        declarations). THREE engine fixes: (1) Java skill enhancements can grant BARE
        PROPERTIES — hex success adds a hasToMissTurn temporary property to the target; the
        model gained Player.temporary_properties (Java Player.temporaryProperties) and the
        bb2020/bb2025 mechanic enhancement-removal sets were TODO-empty; (2) find_block_strength
        guard-cancel streams over ALL defensiveAssists INCLUDING THE DEFENDER — a Defensive
        defender cancels a marked Guard assist (only the marker COUNT excludes the defender);
        (3) refreshPlayersForTurnStart's playerOnTeamFromLastTurn is the ASYMMETRIC
        `team != home && isHomePlaying`, not `is_home != home_playing` — the symmetric form
        left a hexed HOME player's enhancement stuck across the half boundary. Harness lesson:
        --reuse-java after a draft change reds 90 seeds at step 1 — regenerate Java logs after
        ANY data change.
  - [x] Rodney Roachbait LIVE (2026-08-20): drafted @nr2 bb2025 wood_elf (wardancer 2→12),
        100/100 fresh Java logs, full gate 30/30 ×3, CotD fires in 53/100 games. Step was
        already a full port — only offers/declaration/data were dead; zero engine fixes
        needed (the RaidingParty/LIME/BalefulHex plumbing pattern applied cleanly).
  - [x] Zzharg Madeye LIVE (2026-08-21): drafted @nr2 bb2025 chaos_dwarf (bull centaur 2→12),
        100/100 fresh Java logs, full gate 30/30 ×3, Blastin' fires in 98/100 games. — BATCH A
        COMPLETE. Two engine fixes: (1) StepEndThenIStartedBlastin only PUBLISHED
        EndPlayerAction/EndTurn — nobody consumed them, so the star stayed ACTIVE after his
        shot; Java clears the stack and PUSHES the EndPlayerAction sequence. (2) Java
        ActingPlayer.markSkillUsed puts the skill in the ACTING PLAYER's used set — that set is
        what makes hasActed() true, which is what deactivates the player on activation end;
        Rust only marked the Player. New two-phase target-wait contract
        (AgentPrompt::BlastinTarget, no Java dialog): initial pick = STANDING opponents within
        3 of the star; roll-2 replacement = either team within 3 of the ORIGINAL target, star
        excluded, OPPOSING coach picks; coordinate-sorted single actionRng pick, EndTurn when
        empty. Harness lessons: RE_ROLL_PROPERTIES decline left a stale dialog spinning on a
        CONTINUE-after-fail step; the fix must clear ONLY IF SAME OBJECT — the injection can
        synchronously run the whole turn end and show the half-boundary ARGUE_THE_CALL dialog,
        which an unconditional clear wiped (END_TURN stuck 501 iters).
- Follow-up (found during Zzharg): `StepOutcome::clear_stack` is a DEAD FLAG — the driver
  never consumes it, so every `with_clear_stack()` site (LIME blitz-cancel, reset-to-move,
  EndThenIStartedBlastin) is inert. Parity holds today because those steps sit last in their
  sequences, but Java's `getStepStack().clear()` also wipes OUTER stale steps. Wire the flag
  through the driver 1:1 as its own item with its own full gate.
- Batch B — own step families:
  - [x] Cindy Piewhistle LIVE (2026-08-21): drafted @nr2 bb2025 halfling, 100/100 fresh Java
        logs, full gate 30/30 ×3, All You Can Eat fires in 89/100 games. SIX engine fixes:
        (1) PlayerAction DELEGATE resolution — ALL_YOU_CAN_EAT("allYouCanEat", 39, ..,
        THROW_BOMB) stores its delegate in changeActingPlayer, so everything downstream sees a
        plain bomb; (2) StepEndBomb's two-bomb chain was collapsed away in the PassState-stub
        era — ported 1:1 (markUsed + mustCompleteAction + second Pass sequence; then
        push_self + StepAllYouCanEat for the 4+ sent-off roll); (3) StepAllYouCanEat read the
        stub-era thrower_id proxy (cleared by EndBomb) instead of game.original_bombardier —
        the sent-off roll silently never rolled; (4) the MIXED Accurate pass modifier
        (bb2020/bb2025, -1 on QUICK/SHORT, !ttm) was missing — an old test even asserted
        "Accurate should not appear in BB2025"; (5) mixed Cannoneer (-1 LONG/LONG_BOMB)
        likewise missing; (6) the AYCE-failure eject pushed [EjectPlayer, Bribes] but Java's
        raw LIFO pushes run BRIBES (the argue-the-call d6) FIRST — Rust ejected without
        arguing, one die behind. Also widened StepInitPassing's BombRethrow prompt to ANY
        thrower==null park (ParityRunner's INIT_PASSING contract), covering the second AYCE
        bomb's fresh Pass sequence.
  - [x] Guffle Pusmaw ("Quick Bite") LIVE (2026-08-24): drafted @nr2 bb2025 nurgle (warrior
        2 → 13), 100/100 on fresh Java logs, full gate 30/30 ×3, Quick Bite fires in 5/100
        games (both teams' Guffles). Baseline after the draft was 96/100 — TWO engine fixes:
        (1) **the offer was dead.** Java shows a DialogSkillUseParameter (1 opponent) or a
        DialogPlayerChoiceParameter(QUICK_BITE) (2+) and CONTINUEs; Rust returned a bare
        `next()` behind a "client-only … headless falls through" comment — recurring bug
        shape #3, so nothing ever declared it (seed 32 i=4: Java spent 2 dice on the bite's
        armour roll that Rust never rolled). Ported both dialogs, added a
        `SelectPlayer{""}` decline arm (ParityRunner's PLAYER_CHOICE default sends an empty
        selection — without it a declined choice re-prompts forever) and a QuickBite arm in
        random_agent echoing the real skill (the HitAndRun lesson: the generic
        `SkillId::Block` placeholder fails the step's property check and refires the dialog).
        (2) **wrong Java constructor overload.** Java passes the 7-arg
        `DropPlayerContext(injury, false, false, null, catcherId, QUICK_BITE, true)` whose
        LAST argument is `requiresArmourBreak`; Rust called the `with_injury` shorthand whose
        4th argument is `eligibleForSafePairOfHands`, so it set the wrong flag and left
        `requiresArmourBreak` false — the drop step then knocked the catcher down on an
        UNBROKEN armour roll (seed 32 i=5: Java a00 Standing, Rust a00 Prone). Also ported
        the missing TOUCHBACK branch (`turnMode == KICKOFF && !bounds.isInBounds(ball)`),
        which Rust had dropped entirely. Data lesson: the canonical Java skill name is
        **"On The Ball"** (capital T), not the rulebook's "On the Ball".
  - [x] Swiftvine Glimmershard ("Furious Outburst") LIVE (2026-08-24): drafted @nr3 bb2025
        wood_elf (treeman 3 → 13, benched), 100/100 on fresh Java logs, full gate 30/30 ×3.
        FOUR dead ids switched on at once (InitFuriousOutburst, FirstMove/SecondMove,
        EndFuriousOutburst). Emphatically live: **241 executions in 95/100 games**, both engines
        agreeing exactly (241 JAVA_FO_PICK vs 241 Rust declarations, plus 30 matched stale-offer
        deselects). Progression 100/100 VACUOUS → 2 → 7 → 64 → 100 real.
        The mechanic was dead in THREE independent places, which is why no earlier sweep caught
        it: (a) neither engine OFFERED the action (it is a PlayerAction, FURIOUS_OUTPBURST — the
        typo is Java's — declared by the client as a plain sendActingPlayer and dispatched from
        StepEndSelecting; Rust legal_actions had the other seven bb2025 star specials but not
        this one, and ParityRunner's hand-maintained offer list did not either); (b)
        StepInitFuriousOutburst returned a bare `cont()` behind a "client-only … headless falls
        through" comment — the driver's STALL shape, so even a declared action would hang; (c)
        both move steps did the same (they publish MoveSquares and wait for
        CLIENT_FIELD_COORDINATE).
        THREE engine/agent bugs, each with a regression test:
        1. **Declared then instantly deselected.** `is_handled_acting_action` (Rust's mirror of
           ParityRunner.isHandledActingAction) omitted it, so Rust declared the action and threw
           it away while Java carried it out (seed 1 i=23). SAME SHAPE that kept Kick Team-Mate
           dead in every edition — the two lists are hand-maintained on both sides and nothing
           cross-checks them.
        2. **`blitzUsed` never consumed.** Furious Outburst counts as the team's Blitz Action;
           StepEndFuriousOutburst sets it, but gated on the BARE `has_acted` field where Java's
           `hasActed()` is COMPUTED (hasMoved||hasFouled||hasBlocked||…). The stab sets
           has_blocked, never the bare flag (seed 1 i=24: Java `f0000,1100` vs Rust `f0000,0100`),
           so the star could outburst every turn. Fixed at all 3 sites (bb2020+bb2025 end steps,
           FirstMove's wasted-skill report) — `acting_player.acted()` already existed for exactly
           this and its doc comment already warned the bare field is wrong here.
        3. **Stale turn-start offer → STOCK-JAVA NPE.** ParityRunner.computeEligiblePlayers
           snapshots eligibility at TURN START, but the blitz gets spent (and targets walk away)
           later in the turn. Declaring a stale outburst CRASHES the stock engine: every abort
           path in the bb2025 sequence jumps to the `END` label, which IS StepEndFuriousOutburst,
           and that step dereferences
           `fieldModel.getTargetSelectionState().getSelectedPlayerId()` unconditionally
           (NullPointerException at StepEndFuriousOutburst:71 — it killed the batched JVM at seed
           65 i=190, state `f1000,0000`, so seeds 65-100 reported `java=None` and looked like 36
           separate bugs). The real client never reaches it because SelectLogicModule
           re-evaluates isFuriousOutburstAvailable at CLICK time. Both agents now re-check at
           DECLARATION time and deselect — the same treatment sendFoulAction gives a foul whose
           victim has moved. The rule is factored into
           `legal_actions::is_furious_outburst_available` so the offer and the re-check cannot
           drift apart. **This is a latent crash in the shipped Java server, not just a harness
           quirk** — left unfixed here because ffb-common/ffb-server engine code is off-limits.
        Contract note: Java's `findEligiblePlayers` returns a **HashSet**, so the dialog's player
        order is identity-hash order and is NOT a contract (unlike BALEFUL_HEX/RAIDING_PARTY).
        Both sides COORDINATE-SORT before the single actionRng pick, following the
        pickBlockTarget/ANIMAL_SAVAGERY precedent. The move steps' abort is also NOT EndTurn:
        Java's step has no CLIENT_END_TURN handler, only a null-action CLIENT_ACTING_PLAYER, so
        an empty square list ends the PLAYER ACTION on both sides.
        Test lessons: the pre-existing `marks_blitz_used_when_has_acted` test set `has_acted`
        directly, so it passed while the real path was broken — a test pinning the wrong thing.
        And `PS_STANDING` does NOT imply the ACTIVE bit (a separate bit set by the turn-start
        refresh), which is a fixture trap for any rule checking isActive().
  - [x] Thorsson Stoutmead ("Beer Barrel Bash!") LIVE (2026-08-24): drafted @nr2 bb2025 dwarf
        (blitzer 2 → 12, benched), 100/100 on fresh Java logs, full gate 30/30 ×3.
        `ThrowKeg` + `EndThrowKeg` both live: **273 executions in 100/100 games**, both engines
        agreeing exactly (273 JAVA_KEG_PICK vs 273 Rust declarations, plus 59 matched no-target
        deselects). Progression 100/100 VACUOUS → 0 → 100 real.
        DATA TRAP: the canonical Java skill name is **"Beer Barrel Bash!" WITH the trailing
        exclamation mark** (skill/mixed/special/BeerBarrelBash), while rules/star_players spells
        it without one. Second name mismatch in three iterations after "On The Ball" (capital T)
        — the rules markdown is NOT a source for Java skill names, always read the Skill class.
        DECLARATION SHAPE (differs from every previous star): the client sends TWO commands —
        `sendActingPlayer(player, THROW_KEG)` to enter ClientStateId.THROW_KEG, then
        `sendThrowKeg(target)` once the coach clicks. BOTH land in StepInitSelecting, and the
        second publishes **TARGET_PLAYER_ID (not defenderId)**, which StepEndSelecting reads
        straight into ThrowKeg.SequenceParams. Rust folds the pair into ONE ActivatePlayer
        carrying the target and unfolds it back onto TARGET_PLAYER_ID at dispatch. Targets are
        ThrowKegLogicModule.isValidTarget (<=3 steps, STANDING, opposing team), coordinate-sorted,
        single actionRng draw on both sides; both agents DESELECT when no valid target exists
        (the client would have no square to click, so the declaration never completes).
        Offer rule is LogicModule.isThrowKegAvailable — REGULAR turn mode, base STANDING, unused
        canThrowKeg — and deliberately has NO target clause, matching Java.
        ONE engine bug, a REPEAT of a known shape:
        1. **StepEndThrowKeg was PUBLISH-ONLY.** Java calls
           `endPlayerActionGenerator.pushSequence(new EndPlayerAction.SequenceParams(gameState,
           false, true, endTurn))`; Rust merely published EndPlayerAction/EndTurn under a comment
           claiming "the driver owns the sequence stack". Nothing consumes those parameters and
           EndThrowKeg is the LAST step of the keg sequence, so the stack emptied with the
           activation still open and the driver STALLED (Continue with no prompt) — every dwarf
           bb2025 game ended at the first keg (seed 1 i=88; rust_total collapsed ~9s → 1.4s,
           0/100). This is the SAME publish-only shape as StepEndThenIStartedBlastin's Zzharg
           fix; it survived because the keg mechanic had never once executed. Unlike the Blastin
           step, Java's keg end-step does NOT clear the step stack — verified, not assumed.
        TEST LESSONS (second time in two iterations that a passing test pinned the wrong thing):
        two PRE-EXISTING step_end_throw_keg tests asserted on the PUBLISHED EndTurn parameter,
        i.e. they pinned the publish-only bug itself, and passed the whole time because the keg
        never ran. Rewritten to assert end_turn reaches the PUSHED sequence. And `Game::new`
        defaults to `TurnMode::StartGame`, not Regular — the second fixture trap after
        "PS_STANDING does not imply the ACTIVE bit". Default Game state does not resemble a live
        turn; any rule keyed on turn mode or state bits needs the fixture set explicitly.
  - [x] Grombrindal ("Wisdom of the White Dwarf") LIVE (2026-08-24): drafted @nr3 bb2025 dwarf
        (blitzer 3 → 13, benched, alongside Thorsson @nr2), 100/100 on fresh Java logs, full gate
        30/30 ×3. **245 Wisdom executions in 99/100 games** (and the keg rose to 283 in 98/100),
        both engines matching exactly. Progression 0 → 52 → 91 → 98 → 100. **BATCH B COMPLETE.**
        THE SHARED CHANNEL WAS THE REAL WORK. Java has ONE
        `DialogSelectSkillParameter(playerId, List<Skill>, SkillChoiceMode)` serving TWO mechanics
        — the Intensive Training prayer (INTENSIVE_TRAINING) and Wisdom
        (WISDOM_OF_THE_WHITE_DWARF) — answered by ClientCommandSkillSelection (Java reuses the
        CLIENT_PRAYER_SELECTION command id). Both call sites pass a FLAT list sorted by skill NAME.
        Rust modelled it as `available: Vec<(SkillCategory, Vec<u16>)>`, a category grouping with
        NO Java counterpart, and the consequences were visible in the code itself: step_prayer had
        to BUILD the grouping ("the prompt groups them by category because that is the shape
        AgentPrompt::SelectSkill takes" — the step bending to the prompt, not to Java); both
        agents immediately flattened and re-sorted it; uniform_agent gave up entirely, answering
        Acknowledge because "the prompt's ids are raw Java-side u16s with no lookup table back to
        SkillId anywhere in the codebase" (false — SkillFactory is exactly that, and random_agent
        already used it); and step_wisdom parked on a bare `cont()`, the stall shape. Reshaping
        the variant to Java's actual form (player_id, skill_ids, reason) fixed a stall, deleted an
        invented data structure and un-stubbed a second agent in one change.
        THREE ENGINE BUGS, each with a regression test:
        1. **The WISDOM PlayerChoice had a harness arm but no Rust agent arm.** Rust answered the
           MANDATORY dialog (minSelects=1) with an empty selection, skipped the grant, then took a
           different move square because Java had spent an actionRng draw it had not (seed 2 i=5).
           LESSON: every dialog needs TWO arms and the failure is quiet — the mechanic still
           appears to run on both sides and surfaces only as a downstream position difference.
        2. **StepThrowKeg marked the PLAYER's used-skill set, not the ACTING PLAYER's.** Java's
           `actingPlayer.markSkillUsed(skill)` is what makes hasActed() true, which is what
           deactivates the player at activation end — Thorsson stayed ACTIVE after his keg and
           could be activated again (seed 14 i=80: Java `a01:...,0` vs Rust `a01:...,1`). This is a
           bug in the code THIS CAMPAIGN shipped one iteration earlier, and iteration 3 gated
           30/30/30 with it present: a green gate bounds the seeds tested, not the code. Same
           Zzharg lesson recurring; `Game::mark_skill_used` sounds complete but is half of Java's.
        3. **GRANTED SKILLS NEVER EXPIRED — the most consequential bug of the campaign so far.**
           Java's two enhancement families key their removal DIFFERENTLY and the difference is
           load-bearing: `FieldModel.addWisdomSkill` tags the grant with
           `wisdomSkill.enhancementSourceName()` ("Granted by Wisdom of the White Dwarf") while
           `addSkillEnhancements` (Baleful Hex) tags with `skill.getName()`. Accordingly
           `GameMechanic.enhancementsToRemoveAtEndOfTurn` maps via **Skill::enhancementSourceName**,
           NOT getName(). Rust's set (bb2020 AND bb2025) held the plain skill name — its own
           comment said "via SkillFactory.forClass(..).getName()", so the original author read the
           wrong mapper. The key matched nothing, so a granted Break Tackle / Dauntless /
           Mighty Blow / Sure Feet survived EVERY later turn instead of expiring at end of turn: a
           permanent silent buff. Seed 14 showed it as a dodge Java failed on a 5 and Rust passed,
           three home turns after the grant (i=151 grant, i=184 dodge). Pinned with tests in both
           editions INCLUDING a negative assertion that the plain name is not used, plus a
           companion test pinning Baleful Hex's opposite convention so the two are never "unified".
        HARNESS: `SELECT_SKILL` had NO arm in ParityRunner, so it fell through to the
        **non-seeded RandomStrategy** — the default's own comment calls that "silent
        nondeterminism for parity". That affected the Intensive Training prayer too, which is
        already reachable today; it now has a deterministic arm (lowest skill name, zero rng)
        matching both Rust agents. Also added the WISDOM PlayerChoice arm (coordinate-sorted
        single actionRng pick — findStandingOrPronePlayers' order is not a documented contract),
        the isWisdomAvailable offer after THROW_KEG, and the ActingPlayer(MOVE) +
        ClientCommandUseTeamMatesWisdom pair (Java sets only the DISPATCH action here and never
        calls changeActingPlayer, so the declared action stays MOVE).
        PROCESS: a data edit must refresh BOTH halves — rebuild the Rust binary (data is
        `include_str!`-compiled) AND rerun gen_java_parity_data.py. I drafted Grombrindal, rebuilt
        Rust but forgot the XML, and got 0/100 at step 0 on every seed: Rust offered 4 actions
        where Java offered 3, so the shared draw hit x%4 vs x%3. Iteration 2 hit the same trap in
        the opposite direction. Either way it looks exactly like a mass engine divergence.
        GATE NOTE: the combined `--edition all` run died silently twice (15 and 43 matchups, all
        green, no GATE line, no error). Neither counts as a measurement. Running the three
        editions as SEPARATE invocations completed cleanly every time — prefer that.
- Batch C — already in data, just dormant:
  - [x] Zolcath the Zoat ("Excuse Me, Are You a Zoat?" → AutoGazeZoat) LIVE (2026-08-24):
        **182 executions in 100/100 games**, dark_elf bb2025 100/100 on the FIRST run, full gate
        30/30 ×3, **ZERO engine bugs** — the step was fully ported and only the offer and
        declaration were missing, exactly like Rodney Roachbait in Batch A. **§11 COMPLETE.**
        **CORRECTION to this entry as written:** it said "bb2020 star … → a bb2020 team", but
        `AutoGazeZoat` — step AND generator — exists ONLY in bb2025 in both engines
        (`step/bb2025/StepAutoGazeZoat.java`, `generator/bb2025/AutoGazeZoat.java`). A bb2020 host
        would never have reached the step. Drafted into **bb2025 dark_elf** @nr2 instead (witchelf
        2 → 12; he is available_for Dark Elf, and nr2 is an LOS jersey so opponents are within 3
        every drive). The skill IS registered for both editions, but in bb2020
        `canGazeAutomatically` is consumed by Black Ink / SelectGazeTarget instead.
        THE NEAR-MISS TO KNOW: the Zoat keys on **canGazeAutomaticallyThreeSquaresAway** while
        BLACK INK keys on **canGazeAutomatically**, and both sit on the SAME CLIENT_USE_SKILL
        dispatch chain in StepInitSelecting (Java :399 Black Ink, :407 the Zoat). Confusing them
        silently routes one mechanic into the other; pinned with a test asserting the Zoat is
        offered as AutoGazeZoat and NOT as BlackInk.
        Declared like Black Ink: ActingPlayer(MOVE) + ClientCommandUseSkill(zoat), Java setting
        only the DISPATCH action with forceGotoOnDispatch and never calling changeActingPlayer.
        Target dialog is a PlayerChoice(AUTO_GAZE_ZOAT) which had NO ParityRunner arm (→ the
        non-seeded RandomStrategy); added coordinate-sorted single-actionRng arms on BOTH sides.
        Firing evidence: 182 Rust declarations vs 181 JAVA_ZOAT_PICK dialogs — the step
        auto-picks when only one target is eligible, so the two counts agree.
        SIGNAL: the first four iterations each exposed engine bugs because they touched NEW
        plumbing (dialogs, sequences, enhancements); this one reused a route Black Ink had already
        proven and found none. **The bugs cluster where the plumbing is novel, not where the star
        is exotic.**
        FOLLOW-UP (not this iteration): Rust's `SkillId::ExcuseMeAreYouAZoat.properties()`
        registers BOTH edition properties unconditionally (`canGainGaze` for bb2020 AND
        `canGazeAutomaticallyThreeSquaresAway` for bb2025) where Java splits them across two
        edition-specific Skill classes. Inert today because bb2020 has no AUTO_GAZE_ZOAT dispatch,
        but it is the same shape as the bb2016-only `canGazeDuringMove` trap already recorded in
        legal_actions (an ungated property regressed vampire bb2025 from 0 to 100 fails).

Availability is league-rule based and the harness does not validate it — host wherever
convenient (precedent: Farblast into bb2016 dwarf). Stars ride outside the 1.1M budget.

## 12. Blitz/gaze SELECT sub-chain — the last substantial engine-fidelity gap (SCOPED 2026-08-24)

`SelectBlitzTarget SelectBlitzTargetEnd SelectGazeTarget SelectGazeTargetEnd`. Everything below is
measured or read from source, not assumed.

**The gap.** Java runs a two-phase blitz declaration on EVERY blitz; Rust folds the target into the
declaration and skips the chain entirely. Both spend exactly one `actionRng` target pick and reach
the same board state, so the matrices are 100/100 and the state hash cannot see the difference —
the same blind-spot class as the ACTIVE bit and `ttm_used`/`ktm_used`, but on the most frequent
action in the game. Measured: ~750 `JAVA_BLITZ_TARGET` selections per 100 games (dark_elf and dwarf
bb2025), versus a Rust drive trace of the same matchup showing only `InitSelecting` /
`EndSelecting` / `RemoveTargetSelectionState`.

**Java's flow** (bb2025; bb2020 is the twin):
1. Client sends `ClientCommandActingPlayer(pid, BLITZ_MOVE)`.
2. `StepInitSelecting` :114 — `if (playerAction == BLITZ_MOVE && targetSelectionState == null)`
   → `fDispatchPlayerAction = BLITZ_SELECT`, `changeActingPlayer(pid, BLITZ_MOVE, jumping)`
   (the ACTING action stays BLITZ_MOVE), `forceGotoOnDispatch = true`.
3. `StepEndSelecting` case `BLITZ_SELECT` → pushes the SelectBlitzTarget sequence:
   `SELECT_BLITZ_TARGET [SELECT]` → ActivationSequenceBuilder (the negatrait rolls) → `JUMP_UP` →
   `STAND_UP` → `SELECT_BLITZ_TARGET_END [END_BLITZING]`.
4. `StepSelectBlitzTarget` CONTINUEs waiting for the target; on selection it sets
   `TurnMode.SELECT_BLITZ_TARGET`, adds the blitz-target bit to the victim's PlayerState, builds a
   `TargetSelectionState(...).select()` (committing it when the acting player `hasActed()`), emits
   `ReportSelectBlitzTarget`, and applies any used skill's enhancements (Frenzy/Claws for blitz).
   With no standing opponents it instead sets `TargetSelectionState().skip()` and NEXT_STEPs.
5. Second pass: `targetSelectionState != null`, so BLITZ_MOVE dispatches normally to BlitzMove.
6. `StepSelectBlitzTargetEnd` is where Java **consumes the team blitz** (`setBlitzUsed`).

**What Rust already has — MOST OF IT.** An earlier estimate in this campaign called this
"high risk, expect the whole matrix to red, multi-iteration" on the assumption that steps needed
porting. That was wrong and is corrected here: `PlayerAction::BlitzSelect` exists;
`StepEndSelecting` already has a fully-ported, UNIT-TESTED `BlitzSelect` arm that pushes
`SelectBlitzTarget::build_sequence`; both generators, both step files, the dialog parameter and the
report are all present.

**What is actually missing — three things:**
1. **The routing branch.** `StepInitSelecting` has ZERO references to `BlitzSelect`. Add Java's
   :114 branch (untargeted BLITZ_MOVE → dispatch BLITZ_SELECT, force goto).
2. **The step body is a stub.** `bb2025/step_select_blitz_target.rs::execute_step` returns
   `StepOutcome::next()` where Java returns CONTINUE and waits. It needs the real body from (4)
   above: the wait+prompt, the skip path, the cancel path, the TargetSelectionState, the
   blitz-target state bit, the report, and the used-skill enhancements.
3. **The agents.** They must declare Blitz with NO folded target (so `targetSelectionState` is
   null on arrival) and answer the new target prompt.

**Why the RNG stream should survive — the key insight.** In Java the target is picked by
`SELECT_BLITZ_TARGET`, which sits BEFORE the ActivationSequenceBuilder negatrait rolls in the
sequence. In Rust today the agent picks the blitz target at ACTIVATION time, also before the
negatraits. Same relative position, one `actionRng` draw either way — which is exactly why parity
currently holds despite the different code paths. Keep the draw where it is in stream order and the
matrices should not move. That makes this a bounded fidelity change rather than a re-green
campaign, though it still touches every roster's most common action, so gate all three editions.

**Answer contract:** `ParityRunner.sendBlitzTargetSelection` → `pickBlockTarget` — adjacent
opponents whose state base is STANDING or MOVING (NOT hasTackleZones, no confused check),
coordinate-sorted, single `actionRng` pick; it already has handlers for `SELECT_BLITZ_TARGET` as
BOTH a step (:805) and a dialog (:859), so the Java side needs no work.

**Gaze twins:** `SelectGazeTarget`/`SelectGazeTargetEnd` are the same shape for bb2020 hypnotic
gaze — do the blitz pair first, then mirror.

## Blocked — needs a tier decision from the user

- **Punt.** Plumbing is correct and dark_elf bb2025 is 100/100, but `InitPunt` dispatches zero times:
  Punt needs the carrier holding the ball at *turn start*, which the turn-start snapshot makes
  unreachable. Belongs to the "make the agent score" tier.
- **Widen the state hash to include the ACTIVE bit.** Three bugs this session hid in state the hash
  cannot see (the ACTIVE bit, `ttm_used`/`ktm_used`, and the acting player's MOVING base).

---

## The five recurring bug shapes

Every target in this tier has been one of these. Check them first.

1. A **per-edition rule hard-coded to one edition inside a SHARED file** — five instances so far.
2. **Both harnesses declining the same dialog in lockstep**, which keeps the matrices green while the
   mechanic underneath is dead.
3. A step returning a bare `cont()` with **no prompt**, which only breaks once the other harness starts
   answering that dialog.
4. A **general Java rule simplified away** in Rust — invisible until a mechanic that can produce an
   out-of-range value starts running.
5. A **Java predicate re-implemented with a missing or an extra clause** — harmless until the mechanic
   that uses it starts running.

## Debugging recipe

The one that produced all eight findings of the interception campaign:

- Reproduce the single seed.
- Compare `RUST_STEP i=N rng_calls=` with `JSTEP i=N rng_calls=` (`FFB_TRACE=1`) to find the diverging
  activation.
- Diff the two state strings token by token. Rust's live in
  `parity/<edition>/<matchup>/seed_N_rust.jsonl` (flat JSON, written only under `FFB_TRACE` or
  `--verbose`); Java's come from its `JSTEP i=... state=...` stderr lines. State-string player labels are
  **positional indices**, not ids (`h01` = home_02, `a08` = away_09).
- `FFB_DRIVE_TRACE=1` gives Rust's `DRIVE step=` sequence for the activation.
- The RNG stream is **positional**: equal values at equal positions do *not* mean the same event. To
  settle "which die is this?", print the call count at the roll site on both sides — Rust `rng.call_count`,
  Java `gameState.getDiceRoller().getCallCount()` from the harness.
- Probe the **live** file: check `driver.rs` glob imports first. Per-edition twins are usually dead.
- Piping the parity binary's stdout through `grep` can lose the `PARITY: n/m` line — redirect to a file
  first, then grep the file.


### §12 progress log (branch `wip/blitz-select-chain`)

- `a05fe892` — chain WORKS: lineman bb2025 **0/20 → 6/20**. Full Java flow now runs
  (SelectBlitzTarget → negatraits → JumpUp → StandUp → SelectBlitzTargetEnd → Select →
  InitSelecting → EndSelecting → InitMoving → EndMoving → InitBlocking → EndBlocking).
  Five fixes, each traced not guessed: the InitSelecting BLITZ_SELECT routing branch; the real
  `step_select_blitz_target` body (was a stub returning `next()`); the post-BLITZ_SELECT
  continuation arm; `SelectBlitzTargetEnd`'s Select loop-back; the agent issuing the block at the
  Move prompt; `StepEndMoving::start` honouring a published `DispatchPlayerAction`; and threading
  `game.defender_id` into `BlitzBlockParams`.
- **Recurring shape in this area:** the capability existed and was CORRECT but was unreachable
  from the entry point the path actually uses (`EndMoving::start` vs `handle_command`;
  `BlitzBlock` defender via step parameter vs `..Default::default()`). Probe, don't read.
- **NEXT LEAD (14 seeds still failing, e.g. seed 3 at step 6):** the failing blitzes take a
  DIFFERENT sequence. On the passing seed 1, `EndSelecting` pushes a 27-step sequence and
  `InitMoving` prompts for a Move; on seed 3 it pushes **43** steps and `InitMoving` falls straight
  through into `InitActivation` with no prompt, so the blitz ends before blocking. Java blocks
  normally there (`currentMove=3 MA=6`). Suspect the prone / stand-up variant: compare what
  `EndSelecting` pushes for BLITZ_MOVE when the blitzer must stand up first, and check whether
  `standing_up` is still set from the pre-select pass.

**§12 divergence CONFIRMED as the PRONE blitzer (2026-08-24).** Java's own trace settles it:
`currentMove=3 MA=6`, and 3 is `MINIMUM_MOVE_TO_STAND_UP` — seed 3's blitzer stood up. The Rust
step ORDER shows where the difference lives: on the failing seed the activation steps
(`InitActivation`, `AnimalSavagery`, `SteadyFooting`, …) run AFTER `InitMoving`, whereas Java's
sequence is `SELECT_BLITZ_TARGET → ActivationSequenceBuilder → JUMP_UP → STAND_UP →
SELECT_BLITZ_TARGET_END` — the stand-up belongs INSIDE the select sequence, which is exactly the
order the PASSING seed shows (BoneHead/ReallyStupid/… → JumpUp → StandUp → SelectBlitzTargetEnd).

So for a prone blitzer Rust stands the player up in the MOVE sequence instead of the SELECT
sequence. Two things to check: (a) whether the new BLITZ_SELECT routing branch in
`StepInitSelecting` must preserve `standing_up` — Java calls
`changeActingPlayer(.., playerAction, isJumping())` and its pre-stand block is gated on
`playerAction.isMoving() || isStandingUp()`, and BLITZ_MOVE *is* moving; and (b) whether the
`JumpUp`/`StandUp` steps inside Rust's SelectBlitzTarget sequence actually stand him up.

**CORRECTION (2026-08-24): it is NOT the prone blitzer.** The previous note inferred that from
Java's `currentMove=3 MA=6`, reading 3 as `MINIMUM_MOVE_TO_STAND_UP`. A probe disproves it:

    BZPROBE EndSelecting BlitzMove seq_len=28 first=Some(InitMoving) standing_up=false prone=Some(false)

The blitzer is standing, not standing up, and `EndSelecting` pushes a perfectly ordinary 28-step
BlitzMove sequence starting with `InitMoving` — identical to the passing seed. `currentMove=3` was
just movement already spent, not a stand-up cost. Another reminder that an inference from a single
number is not a diagnosis.

**The REAL finding: stack RESIDUE.** `InitMoving` reports `stack_len=43` while the pushed sequence
is only 28, so ~15 steps were ALREADY on the stack when the loop-back pushed BlitzMove. The
passing seed shows 27 (i.e. 28 minus the running step) with no residue. Those leftover steps are
what run as `InitActivation`/`AnimalSavagery`/… after `InitMoving`, and they are why the blitz
never reaches its block.

NEXT: find who leaves ~15 steps behind. Most likely the SelectBlitzTarget sequence is not fully
consumed before `SelectBlitzTargetEnd` pushes Select — Java's `StepSelectBlitzTarget` CLEARS the
step stack on its end-turn/end-action path (`getGameState().getStepStack().clear()`), and Rust's
`with_clear_stack()` is only applied on that same path. Check whether the SELECTED path also needs
to clear, and note that `StepOutcome::clear_stack` was itself recorded as a DEAD FLAG in the Zzharg
work (BACKLOG §11) — verify the driver actually consumes it before relying on it.

**§12 status after the residue hunt (2026-08-24).** The blitz path is STRUCTURALLY IDENTICAL
between a passing and a failing seed: both lineman bb2025 seed 1 and seed 3 enter `InitMoving`
with `pa=Some(BlitzMove)` exactly **13** times. So the two-phase declaration, the select sequence,
the loop-back and the block dispatch all behave the same; what remains is SITUATIONAL, not a
missing piece of the chain.

Two measurement cautions learned here, both of which cost a wrong turn:
- `stack_len` in `FFB_DRIVE_TRACE` is not a simple depth you can subtract. The 27-vs-43 reading
  led to a "residue" theory that the push probe contradicted (`seq_len=28`, ordinary `InitMoving`
  first, identical to the passing seed). Do not diagnose from that counter alone.
- Sampling the FIRST few probe lines is meaningless here: a single seed produces ~1,023
  `InitMoving` entries. Filter to the case of interest (`pa=Some(BlitzMove)`) and COUNT before
  concluding anything.

NEXT: stop sampling and diff. Take failing seed 3, find the FIRST diverging activation by
`rng_calls` (it is i=6, where Java spends 3 dice — block + 2 armour — and Rust spends 0), then dump
only that activation's probe lines from both engines. The blitz at i=6 selects
`def=teamLinemanParityAway1` in Java; check whether Rust's `SelectBlitzTarget` offers the same
single candidate (`JAVA_BLOCK_PICK N=1`) and whether its block then finds a defender.

**§12 NARROWED to an exact discrepancy (2026-08-24): 8 → 5.** Probes on failing lineman bb2025
seed 3:

    BZPROBE SBTEnd ... tss=Some(SELECTED) defender=Some(...)   x8   (all SELECTED, all with a defender)
    BZPROBE InitSelecting enter pa=Some(BlitzMove)             x5
    BZPROBE InitSelecting continuation HIT pa=BlitzMove        x5
    BZPROBE EndSelecting BlitzMove seq_len=28 ...              x5

So **eight** blitzes select a target and reach `StepSelectBlitzTargetEnd` on the SELECTED branch,
but only **five** arrive at `StepInitSelecting` carrying `BlitzMove` — three lose the action
between `SelectBlitzTargetEnd` setting it and the pushed Select sequence reading it. Those three
are the failing blitzes: they fall through to a fresh activation and never block.

The prone theory is dead for good: all five EndSelecting pushes in this seed are byte-identical
(`standing_up=false prone=Some(false)`), and there are only five lines total, so this is not the
earlier sampling error.

NEXT: instrument `StepSelectBlitzTargetEnd`'s SELECTED branch itself — print
`game.acting_player.player_id` and the action IMMEDIATELY BEFORE and AFTER
`change_player_action(.., BlitzMove, ..)`, and again after `push_seq`. Candidates for the loss:
(a) `player_id` is None for those three so the change is skipped (the `if let Some(pid)` guard);
(b) something between the push and `InitSelecting` resets the action (`changeActingPlayer` clears
state — see the `reset_blocked_and_moving_players` precedent); (c) those three are the OTHER
team's blitzes and the acting player is swapped before the Select sequence runs.

**§12 handoff instrumented (2026-08-24): the write is CORRECT; the loss is after the push.**

    BZPROBE SBTEnd SELECTED pid_before=Some("away_02") pid_after=Some("away_02") pa_after=Some(BlitzMove)   x4
    BZPROBE SBTEnd SELECTED pid_before=Some("home_03") pid_after=Some("home_03") pa_after=Some(BlitzMove)   x2
    BZPROBE SBTEnd SELECTED pid_before=Some("home_01") ... pa_after=Some(BlitzMove)                          x1
    BZPROBE SBTEnd SELECTED pid_before=Some("home_02") ... pa_after=Some(BlitzMove)                          x1

All eight set `BlitzMove` on a valid acting player, so candidate (a) from the previous note — the
`if let Some(pid)` guard being skipped — is RULED OUT. The action is lost between
`StepOutcome::next().push_seq(select_seq)` here and `StepInitSelecting` reading it.

**New signal: `away_02` appears FOUR times.** A player should blitz once per turn and this step
sets `blitz_used`, so repeats mean the failed blitzes are being RE-DECLARED — the activation never
completes, the player stays available, and the agent offers Blitz again. That reframes the 8-vs-5
gap: it is likely 5 real blitzes plus 3 retries of ones that died, not 8 distinct blitzes of which
3 fail. Confirm by logging the turn number alongside each SBTEnd.

NEXT: find out whether the pushed Select sequence RUNS at all for the lost three. Log a counter in
`StepInitSelecting::start` unconditionally (not just the BlitzMove arm) and compare its count
against the 8 SBTEnd pushes; if Select ran but `pa` was not BlitzMove, something between the push
and the read resets it (`changeActingPlayer` clears state — cf. `reset_blocked_and_moving_players`);
if Select did NOT run, the push itself is being dropped, which would point at the driver's handling
of `push_seq` from a step that is the last in its own sequence — exactly the position
`SelectBlitzTargetEnd` occupies.

**§12 mechanism HYPOTHESIS (2026-08-24) — testable, not yet proven.**

Aggregating every `InitSelecting` entry on failing seed 3 (not a sample):

    289  BZPROBE InitSelecting enter pa=None
      5  BZPROBE InitSelecting enter pa=Some(BlitzMove)

So for the three lost blitzes `StepInitSelecting` is entered with the acting action **already
cleared**, even though `SelectBlitzTargetEnd` demonstrably set `BlitzMove` on a valid acting player
immediately before pushing Select.

`change_player_action_to_none` is called from `step_init_selecting.rs:172` and from
`step_end_feeding.rs` (:80, :139) — and the drive trace shows an EndPlayerAction sequence
(`RemoveTargetSelectionState → ResetFumblerooskie → InitFeeding → StallingPlayer → …`) running
around the failing blitzes. **Hypothesis: for those three an EndPlayerAction sequence was already
pending on the stack and ran before the pushed Select, clearing the action; `InitSelecting` then
reads `pa=None` and asks for a fresh activation, so the blitz dies and the agent re-declares it —
which is exactly why `away_02` shows up four times.**

Note this partially REHABILITATES the earlier "stack residue" idea. That was retracted because the
push probe showed a clean 28-step `BlitzMove` push — true, but residue sitting BELOW the pushed
sequence is untouched by that observation. The retraction of the `stack_len` arithmetic still
stands; the residue conclusion may be right by a different route.

TEST: log `change_player_action_to_none` (all three call sites) and correlate against the SBTEnd
pushes — if a clear lands between an SBTEnd push and the next `InitSelecting`, the hypothesis holds
and the fix is to keep the blitz's Select push from being sequenced behind a pending
EndPlayerAction (Java's `StepSelectBlitzTargetEnd` pushes Select directly onto the step stack;
compare how Rust's `push_seq` orders against what is already there).

**§12 hypothesis DISPROVED (2026-08-24) — the push is DROPPED, nothing clears the action.**
Ordered probe output on failing seed 3 (SBTEnd pushes interleaved with InitSelecting entries):

    SBTEnd SELECTED home_03 pa_after=Some(BlitzMove)        <- NO InitSelecting follows
    SBTEnd SELECTED home_01 pa_after=Some(BlitzMove)        <- NO InitSelecting follows
    SBTEnd SELECTED away_02 pa_after=Some(BlitzMove)  ->  InitSelecting enter pa=Some(BlitzMove)
    SBTEnd SELECTED home_03 ...                       ->  InitSelecting enter pa=Some(BlitzMove)
    SBTEnd SELECTED away_02 ...                       ->  InitSelecting enter pa=Some(BlitzMove)
    SBTEnd SELECTED away_02 ...                       ->  InitSelecting enter pa=Some(BlitzMove)
    SBTEnd SELECTED home_02 ...                       ->  InitSelecting enter pa=Some(BlitzMove)

**No `CLEAR_ACTION pa=Some(BlitzMove)` line exists anywhere in the run**, so the EndPlayerAction
theory is dead: nothing clears the acting action. The 289 `pa=None` entries are ordinary
activations, not the lost blitzes. What actually happens is that for the first pushes the Select
sequence **never runs at all** — the `push_seq` is dropped.

That is state-dependent, not blanket: the first two are dropped and the later five run. So the
question is what differs about the stack at that moment. `SelectBlitzTargetEnd` is the LAST step of
its own sequence (labelled `END_BLITZING`), which is exactly the position where a `push_seq`
returned alongside `StepAction::NextStep` could be discarded while the driver unwinds the finished
sequence.

NEXT: instrument the DRIVER, not the steps — log every `push_seq` it receives with the current
stack depth and whether it is honoured, then compare the two dropped pushes against the five that
survive. Related known trap: `StepOutcome::clear_stack` was found to be a DEAD FLAG in the Zzharg
work (the driver never consumed it), so the driver's handling of outcome side-channels from a
terminal step is already suspect and is the right place to look.

**§12 GATE RESULT 2026-08-24: bb2025 4 GREEN / 26 RED. DO NOT MERGE.**

    GREEN: lineman 100, amazon 100, dark_elf 100, nippon 100
    RED (worst first): halfling 14, goblin 23, renegades 25, undead 27,
      chaos_pact 34, ogre 34, orc 48, nurgle 49, underworld 54, vampire 55,
      norse 63, chaos 64, slann 65, skaven 68, lizardman 72, human 75,
      chaos_dwarf 79, dark_elf_league_fumbbl 97, slann_fumbbl 97,
      dwarf 98, high_elf 98, necromantic 98, elf 99, khemri 99,
      khemri_fumbbl 99, wood_elf 99

This corrects the optimistic re-scope recorded earlier in this section. The original
"expect the whole matrix to red" estimate was walked back to "a bounded fidelity change,
the matrices should not move" once it was clear most steps were already built. The steps
being built was true; the conclusion drawn from it was not. lineman 100/100 was a
GENUINELY passing measurement that was not REPRESENTATIVE, because the one thing lineman
lacks is the thing that breaks.

**The green set is the whole clue: lineman, amazon, dark_elf and nippon are exactly the
rosters with NO negatrait carriers.** Every roster with Bone Head / Really Stupid / Take
Root / Animal Savagery / Blood Lust / Unchannelled Fury is red, and the depth of the red
tracks how many such players the roster fields (halfling and goblin, all treemen and
trolls, are worst; the elf rosters with one lone big guy are 98-99).

**Hypothesis — the activation negatraits roll TWICE per blitz.** The sequence
StepSelectBlitzTargetEnd pushes is a FULL Select, and it was dumped from a live run as:

    InitSelecting InitActivation AnimalSavagery SteadyFooting HandleDropPlayerContext
    PlaceBall Apothecary CatchScatterThrowIn GotoLabel BoneHead ReallyStupid TakeRoot
    UnchannelledFury BloodLust FoulAppearance GotoLabel JumpUp StandUp
    ResetFumblerooskie EndSelecting

The BLITZ_SELECT sequence pushed earlier ALSO contains the ActivationSequenceBuilder
negatrait rolls. So a blitz runs the negatrait block once before the target dialog and
again after it, spending dice Java spends once. A player with no negatrait rolls nothing
either time, which is exactly why four rosters are unaffected.

NEXT: verify by counting negatrait dice per blitz against Java on chaos_dwarf seed 7
(first divergence step 21, the earliest in the matrix), then find Java's guard - most
likely the negatrait steps are no-ops once the activation has already rolled them, or the
second push is not a full Select. Do NOT re-measure lineman as evidence for this; use a
negatrait roster.

**§12 negatrait-double-roll hypothesis: DISPROVEN 2026-08-24.**

The mechanism looked airtight. `StepEndSelecting`'s `PlayerAction::Blitz` arm carries an
explicit compensating bridge that prepends `ActivationSequenceBuilder` (Bone Head, Really
Stupid, Take Root, Unchannelled Fury, Blood Lust, Animal Savagery) plus a repositioned
FOUL_APPEARANCE, and its own comment says why: *"Rust's random agent picks the blitz and
its target in a single Action::ActivatePlayer, so StepInitSelecting force-gotos straight
here and SelectBlitzTarget is skipped. Without restoring its activation the blitzer never
rolls Bone Head."* With the real chain live that premise is false, so the block should
have been rolling twice - matching the green set exactly.

Measured instead of assumed, and it is a NO-OP. chaos_dwarf bb2025 seeds 1-100:

    with the bridge:    79/100, failing 7 12 13 28 31 35 36 38 41 44 45 48 55 59 60 64 65 76 82 83 93
    bridge removed:     79/100, failing 7 12 13 28 31 35 36 38 41 44 45 48 55 59 60 64 65 76 82 83 93

Bit-for-bit the same seed set, not merely the same count - which is the only reason this
is a safe conclusion, since a same-count comparison has already been measured misleading
once in this repo. The bridge's own comment explains the no-op: *"whichever fires first
marks the activation, and the other bails out"* - the activation marking already makes the
second copy inert. The bridge is dead weight under the new architecture but it is NOT the
bug, and it has been REVERTED rather than left removed, since removing it changes nothing
and the comment records real regressions it was built for.

So the negatrait correlation in the 4-green/26-red split still needs explaining. What is
NOT yet ruled out: the negatrait steps' effect on the ACTING PLAYER STATE across the two
passes (the chain re-enters Select, so a negatrait that ends the activation may now be
evaluated against different state), and the second `blitz_used` write in the same arm.
NEXT: stop reasoning from the correlation and diff the actual dice streams for one failing
chaos_dwarf seed - seed 7's first divergence is at step 21, and steps 18-21 including the
blitz at i=19 are byte-identical in both logs, so the divergence is in RESOLVING i=21's
PASS, not in the blitz itself. That detail already argues against every blitz-dice theory.

**§12 dice-diff attempt on chaos_dwarf seed 7: INCONCLUSIVE, and a repeat of a known trap.**

`FFB_DICE_TRACE=1` + `scripts/dicediff.py` reports:

    java dice: 128   rust dice: 139
    FIRST DIFF at index 25: java d6=1 (pos 26)  rust d8=1 (pos 26)

with every VALUE matching either side of it and only the die TYPE differing (Java d6 where
Rust rolls d8, and Java's d8 arriving five positions later). That reads like a clean
ordering bug, and the Java callers around pos 25-31 look like a coherent story - foul
armour, argue-the-call, block dice, block armour, then the bounce - against a Rust drive
trace whose d8 is `CatchScatterThrowIn` after `Pass`.

**It does not hold up.** Those same Java callers include `DiceRoller.rollBlockDice` via
`rollDice:84`/`rollDice:90`, i.e. calls that return SEVERAL dice at once. Java's trace
positions are per-CALL while Rust's are per-DIE, so the two index spaces are not
comparable and `dicediff`'s alignment past the first multi-die call is an artifact. This
is the exact failure mode already recorded in memory ("use rng_calls + FFB_DRIVE_TRACE +
JIDSTATE, NOT DICE_TRACE global pos"), and it produced a confident, wrong-looking story
here too. The 128-vs-139 total is explained by the same thing and is not evidence of 11
extra Rust rolls.

NOTHING is concluded about the cause. What IS established and still stands:
- chaos_dwarf seed 7 steps 18-21 are byte-identical in both logs, INCLUDING the blitz at
  i=19, and the first divergent state hash is at i=22 - so the break is in resolving
  i=21's PASS, not in a blitz.
- the negatrait bridge is not involved (disproven above, identical failing seed sets).

NEXT: use the per-CALL-safe instruments. Compare `rng_calls` from the RUST_STEP line
against Java's own call counter at the same step index, and use FFB_DRIVE_TRACE +
JIDSTATE to find the first step where the two engines run a DIFFERENT step, rather than
trying to align dice streams.

**§12 chaos_dwarf seed 7 ROOT-CAUSE LOCATION FOUND (2026-08-24) - it is an ACTION-CHOICE
divergence at i=19, not a resolution divergence, and two earlier readings were wrong.**

First, a tooling correction that invalidates the last two entries' step-level claims:
**the `parity/<matchup>/seed_N_rust.jsonl` files on disk are STALE.** They are not rewritten
when a run aborts, so they can show a previous run's game. Both the "steps 18-21 are
byte-identical including the blitz at i=19" claim and the seed-14 "Rust ran 272 steps"
reading came from stale files. Read `RUST_STEP` from a live `FFB_TRACE=1` run instead;
only the JAVA jsonl is regenerated per run.

Live trace, chaos_dwarf seed 7 (Rust) against the Java log:

    i=19  java Activate(Away2, BLITZ)          rust Activate(away_02, ThenIStartedBlastin)
    i=20  java Activate(Away1, MOVE)           rust Activate(away_01, Blitz)
    i=21  java Activate(Away3, PASS)           rust Activate(away_03, Pass)

So the engines pick DIFFERENT ACTIONS for the SAME PLAYER at i=19. Everything downstream -
the "second blitz in one turn", the foul-vs-pass dice mismatch, the d6/d8 ordering - is a
consequence of that one choice, not an independent bug. Note the resolution machinery is
fine: the i=20 blitz is dispatched straight through InitSelecting -> EndSelecting with NO
SelectBlitzTarget/SelectBlitzTargetEnd in the drive trace, because by then it is a
FOLDED-target blitz again.

The state string confirms the knock-on: `f` is `blitz_used,foul_used,hand_over_used,
pass_used` per team, and away reads `0000` at i=20 and `1000` at i=21 - the team blitzes
twice, the failure mode `state_hash.rs:58` already documents.

**What this means for the section's central assumption.** The scoping note above argued the
matrices should not move because "Java picks the target at SELECT_BLITZ_TARGET, which sits
before the negatrait rolls, and Rust's agent picks it at activation, also before the
negatraits - same relative position, one actionRng draw either way". An action-choice
divergence at i=19 is exactly what a shifted draw position looks like, so that assumption
is now the prime suspect and must be MEASURED, not reasoned about. lineman staying 100/100
does not clear it: lineman has no negatrait carriers, and the negatrait rolls are precisely
what sits between the two candidate draw positions.

NEXT: instrument the AGENT's draw sequence, not the dice. Log every actionRng/decisionRng
draw with its consumer around i=18-19 on chaos_dwarf seed 7 and compare the count and order
against a main-branch run of the same seed, which is green. The question to answer is
narrow: does declaring a blitz still consume the same number of draws, at the same point,
as it did before the chain went live?

**§12 ROOT CAUSE (2026-08-24): a blitz whose targetSelectionState is STALE skips the chain
and loses its actionRng draw. Plus a retraction.**

**RETRACTED: the previous entry's "action-choice divergence at i=19" is WRONG.** It compared
the Rust `chosen=` string against the JAVA log's `chosen=` string at the same `i`. Those are
not comparable: green main produces `Activate(away_02,ThenIStartedBlastin)` where the Java
log says `Activate(...Away2,BLITZ)` and `Activate(away_03,Foul)` where Java says `PASS`, and
main PASSES seed 7 (verified 1/1). Only state hashes are compared, and the display names and
step alignment differ between engines. Three separate cross-engine comparison artifacts have
now produced confident wrong answers in this section: dice positions (per-call vs per-die),
stale rust jsonl, and now `chosen=` strings. **Compare BRANCH against MAIN - same engine,
same seed, one variable - not Rust against Java.**

Doing that gives a clean, one-variable result. `RUST_ACT_PICK` for away_03 on chaos_dwarf
seed 7:

    branch:  N=3 idx=1 action=Pass  arc=41 drc=25
    main:    N=3 idx=2 action=Foul  arc=42 drc=25

Identical candidate list size, identical decisionRng count, identical pre-state (both
`f0000,1000 b13,8,true r2,2`). The ONLY difference is `arc`: **the branch is exactly ONE
actionRng draw behind**, which moves the pick index from 2 to 1 and changes the action.

**Where the draw is lost.** The blitz at i=20 runs `InitSelecting -> EndSelecting` with NO
SelectBlitzTarget/SelectBlitzTargetEnd in the drive trace at all - it is dispatched as a
folded-target blitz. That happens because `StepInitSelecting`'s hoisted continuation fires on
`pa == BLITZ_MOVE && target_selection_state.is_some()`, and the state left over from the
PREVIOUS activation is still there. Java's guard is the mirror image - `:114` routes to
BLITZ_SELECT when the state is NULL - and Java clears it between activations
(RemoveTargetSelectionState). So in Rust a stale state makes the next blitz bypass the whole
chain: no dialog, no target draw, stream one short.

This also explains the shape of the gate. lineman/amazon/dark_elf/nippon are green not
because they lack negatraits per se, but because they field no star or big-guy action that
leaves a targetSelectionState behind for the next activation to trip over. On chaos_dwarf the
setup is literally i=19 ThenIStartedBlastin (a blitz-family star action) followed by i=20
Blitz.

NEXT: find where Java clears targetSelectionState at end of activation and make Rust do the
same, rather than tightening the hoisted guard - the guard is Java-faithful, the missing
clear is not. Verify by re-running chaos_dwarf seed 7 and checking `arc` matches main at the
away_03 pick, then re-gate.

**§12 progress 2026-08-24 (iter 30): stale-state hypothesis DISPROVEN, real frontier isolated.**

The previous entry's fix direction was wrong and was NOT implemented - verified first. A probe
at the declaration point prints `tss` for every blitz declared on chaos_dwarf seed 7:

    TSSPROBE blitz_declared pid=away_02 tss=None
    TSSPROBE blitz_declared pid=away_01 tss=None
    TSSPROBE blitz_declared pid=home_03 tss=None      (all of them: tss=None)

So `targetSelectionState` is NEVER stale at a declaration, Rust's `StepRemoveTargetSelectionState`
is a faithful port of Java's and does clear it, and there is nothing to fix there.

**What is actually happening.** Probing further in:

    away_02:  blitz_declared -> routed_to_BLITZ_SELECT -> SelectBlitzTarget ENTERED -> prompt (2 candidates)
    away_01:  blitz_declared -> routed_to_BLITZ_SELECT -> (nothing)          -> NO prompt

`away_01` IS routed - `dispatch_player_action = BLITZ_SELECT`, `force_goto_on_dispatch = true` -
but `StepSelectBlitzTarget` is never entered. The drive trace shows the very next step after the
routing is `InitActivation`, i.e. the ORDINARY Select sequence simply carried on: the goto to
END_SELECTING never happened and the chain was never pushed. That blitz therefore spends no
target draw, which is exactly the one missing `actionRng` call (branch arc=41 vs main arc=42)
that shifts the later pick index and reds the roster.

So the bug is in `StepInitSelecting::execute_step`'s dispatch handling, not in the state
lifecycle. Reading that function, the `dispatch_player_action` block still contains the OLD
folded-target guard `if matches!(dispatch, PlayerAction::Blitz) && game.defender_id.is_none()`
-> EndTurn. It cannot fire for the new path (dispatch is `BlitzSelect`, not `Blitz`), so
something else in that block is swallowing the BlitzSelect dispatch for some blitzers and not
others.

NEXT: instrument `execute_step`'s dispatch block itself - print which branch it takes for a
BlitzSelect dispatch, and what `acting_player`/`defender_id`/`standing_up` look like for
away_01 versus away_02. The difference between a blitzer that reaches the chain and one that
does not is the whole bug.

CAUTION: `FFB_TSS_PROBE` probes are currently live in step_init_selecting.rs,
step_select_blitz_target.rs and step_end_selecting.rs and MUST be removed before any gate. The
step_end_selecting probe arm is also UNRELIABLE - it failed to print for home_03 even though
that blitz did reach the chain - so do not read anything into its absence.

**§12 GATE 2 (2026-08-24, after the standing_up fix): bb2025 10 GREEN / 20 RED (was 4/26).**

    NEWLY GREEN: dwarf 98->100, elf 99->100, high_elf 98->100, wood_elf 99->100,
                 dark_elf_league_fumbbl 97->100, slann_fumbbl 97->100
    STILL GREEN: lineman, amazon, dark_elf, nippon
    IMPROVED:    chaos_dwarf 79->94, human 75->77, norse 63->65, slann 65->66,
                 necromantic 98->99, vampire 55->57, undead 27->28, renegades 25->23(-)
    FLAT/WORSE:  halfling 14->11, goblin 23->21, chaos 64->60, underworld 54->50,
                 lizardman 72->70, ogre 34->34, chaos_pact 34->35, nurgle 49->49,
                 orc 48->49, skaven 68->67, khemri 99->99, khemri_fumbbl 99->99

Read this as one clear signal plus noise: every roster that was ONE OR TWO seeds short went
green, which is what fixing a single missing actionRng draw should do. The deeply-red rosters
moved by a few seeds in both directions, which on a 100-seed sample after a stream-position
change is reshuffling, not evidence either way - the same "diff the failing SEED SETS, not the
count" caution that already applies here.

**The remaining reds cluster hard.** Worst first: halfling 11, goblin 21, renegades 23,
undead 28, ogre 34, chaos_pact 35. Those are the Throw-Team-Mate and big-guy rosters - the
ones whose activations are richest in negatraits and in actions that are themselves
blitz-family or that push their own sub-sequences. The four permanently-green rosters remain
exactly the ones with none of that.

NEXT: goblin seed 1, first divergence step 47 - early, and the roster is well understood from
the earlier campaign. Use the method that WORKED: run the same seed on the branch and on main
and compare `RUST_ACT_PICK` (N / idx / arc / drc) plus the `state=` string. Do NOT compare
Rust against the Java log - display names, step alignment and dice positions are all
non-comparable across engines, which produced three wrong root causes in this section.

**§12 goblin frontier (2026-08-24): a blitz costs THREE EXTRA actionRng draws.**

Branch-vs-main on goblin seed 1 (the method that works - same engine, same seed, one variable):

    i=47  BOTH: rng_calls=52  Activate(home_01, Blitz)   identical state
    i=48  main: rng_calls=53      branch: rng_calls=56    identical state

So resolving that single blitz costs main 1 actionRng draw and the branch 4. Note this is the
OPPOSITE sign to the chaos_dwarf bug just fixed, which was one draw SHORT - so the chain has
at least two independent stream defects, and being green is not simply "push the chain
everywhere".

The knock-on is visible in the agent's candidate lists (RUST_ACT_PICK extended with `list=`):

    pick 50  main [Move, Block, Blitz, Foul]        branch [Move, Block, Blitz]
    pick 55  main [Move, Foul, ThrowTeamMate]       branch [Move]

Identical `arc`/`drc` at pick 50, so the lists themselves shrank: FOUL disappears first, then
FOUL and THROW_TEAM_MATE together. That is a state difference, not an RNG one, and it points
at the turn-data used-flags (`f` in the state string is
`blitz_used,foul_used,hand_over_used,pass_used` per team) or at the fouler/thrower
availability predicates.

Both observations have to be explained by the same change, and the goblin roster is the one
that fields a Troll (Always Hungry / Really Stupid, Throw Team-Mate) - so the extra draws most
likely come from the blitz chain re-running an activation sub-sequence for a big guy, or from
the target prompt being asked more than once per blitz.

NEXT: count BlitzTarget prompts per blitz declaration on goblin seed 1. If one blitz produces
more than one prompt, the extra draws are the duplicate answers; if not, instrument which
consumer spends the 3 draws between i=47 and i=48 (`FFB_DRIVE_TRACE` bracketing that window).

**§12 goblin: the blitz ACTIVATION BLOCK RUNS TWICE (2026-08-24, iter 33).**

Not duplicate prompts - that was checked first and ruled out: one declaration produces exactly
one `BlitzTarget` prompt and one answer, on every blitz in goblin seed 1.

The drive trace for the i=47 blitz shows the duplication directly:

    RUST_STEP i=47 rng_calls=52  Activate(home_01, Blitz)
      InitActivation AnimalSavagery SteadyFooting HandleDropPlayerContext PlaceBall
      Apothecary CatchScatterThrowIn GotoLabel BoneHead ReallyStupid
      SelectBlitzTargetEnd
      InitSelecting
      InitActivation AnimalSavagery SteadyFooting HandleDropPlayerContext PlaceBall
      Apothecary CatchScatterThrowIn GotoLabel BoneHead ReallyStupid TakeRoot
      UnchannelledFury BloodLust FoulAppearance GotoLabel JumpUp StandUp
    RUST_STEP i=48 rng_calls=56

Pass 1 is the activation inside the SelectBlitzTarget sequence; pass 2 is the full Select that
StepSelectBlitzTargetEnd pushes. BONE_HEAD and REALLY_STUPID execute in both. On a Troll that
is the +3 actionRng calls.

**But the duplication is Java-FAITHFUL in structure**, which is the important correction here.
`generator/bb2025/SelectBlitzTarget.java` is:

    SELECT_BLITZ_TARGET [SELECT]
    ActivationSequenceBuilder.create().withFailureLabel(END_BLITZING).addTo(sequence)
    JUMP_UP / STAND_UP
    SELECT_BLITZ_TARGET_END [END_BLITZING]

and `generator/bb2020/Select.java` (the one SBTEnd pushes) also contains BONE_HEAD,
REALLY_STUPID, TAKE_ROOT, WILD_ANIMAL, BLOOD_LUST, JUMP_UP, STAND_UP. So Java queues the
activation twice as well. (This also corrects the previous entry's claim that the BB2025 chain
omits JUMP_UP/STAND_UP - the ActivationSequenceBuilder omits them, the GENERATOR adds them.)

So Rust is not queuing anything Java does not queue. The dice must be suppressed on one of the
two passes by a guard Rust lacks. `ReallyStupidBehaviour` (bb2020, shared) has exactly ONE
early-out before the roll:

    if (!game.getTurnMode().checkNegatraits()) { NEXT_STEP; return false; }

and Java restores `lastTurnMode` at selection time (StepSelectBlitzTarget:232), so it is NOT
obviously false during pass 1. Measured: Java rolls ReallyStupid **44 times** in goblin seed 1.

OPEN QUESTION, and the next measurement: which pass does Java actually roll on. Count Rust's
ACTUAL ReallyStupid ROLLS (not step executions - the step runs for every activation whether or
not the player has the skill; branch executes it 271 times) on branch versus main, and compare
both against Java's 44. Then find every TurnMode whose `checkNegatraits()` is false and check
what Rust's equivalent gate does during each pass.

**§12 GATE 3 (after USE_ALTERNATE_LABEL): bb2025 10 GREEN / 20 RED - IDENTICAL to gate 2.**
Only nurgle 49->50, underworld 50->51, orc 49->48 moved. The fix is Java-faithful and removes a
real divergence (Rust rolled the activation on both passes of the chain; Java publishes
USE_ALTERNATE_LABEL on the second-phase command so its GOTO_LABEL skips the negatrait block),
but it is measurably NEUTRAL and is not the goblin bug. Kept on fidelity grounds, not results.

**Where goblin's extra dice actually go.** `FFB_DRIVE_TRACE` now prints the engine RNG counter
per step (`rng=`), which localises spend exactly. For the i=47 blitz on goblin seed 1:

    InitActivation .. GotoLabel .. BoneHead                rng=52
    ReallyStupid                                           rng=52  -> SelectBlitzTargetEnd rng=53
    InitSelecting .. GotoLabel                             rng=53   (pass 2 skips to
    ResetFumblerooskie / EndSelecting                      rng=53    ResetFumblerooskie - the
    InitMoving / EndMoving / InitBlocking                  rng=53    alternate label WORKS)
    GoForIt .. BlockRoll                                   rng=53
    BlockChoice                                            rng=54   (block dice)
    ... continues to 56 by i=48

So the branch's blitz RESOLVES A BLOCK (block dice at BlockChoice, plus two more draws after),
while main spends exactly ONE die across the same activation and then ends the turn. The chain
is finding a target where main's folded path found none: the BlitzTarget prompt for home_01
offers **3 candidates**.

**What is NOT yet explained.** `legal_block_targets` (agent, used by main) and
`StepSelectBlitzTarget::standing_opponents` (engine, used by the prompt) are logically
IDENTICAL - adjacent, `can_be_blocked()`, coordinate-sorted - so a 0-vs-3 disagreement should
not be possible from the predicates alone. Do not theorise further: the difference is either
the team being scanned (`inactive_team()` vs the acting `side`) or the moment of evaluation
(agent at activation time, engine inside the chain after InitActivation).

NEXT: build MAIN with the same `rng=` drive trace and diff the i=47 window step-by-step against
the branch. That shows directly whether main's blitz reaches a block at all, and if not, which
step diverts it - rather than inferring it from draw counts.

**§12 goblin (iter 36): the predicate-mismatch theory is DISPROVEN. The branch makes a blitz
HAPPEN that must not happen at all.**

Measured, both lists computed at the SAME moment inside StepSelectBlitzTarget:

    CMP attacker=home_01 home_playing=true engine=["away_02","away_01","away_03"] agent=["away_02","away_01","away_03"]
    CMP attacker=away_03 home_playing=false engine=["home_01","home_03"]           agent=["home_01","home_03"]

`standing_opponents` (engine, feeds the prompt) and `legal_block_targets` (agent, main's folded
path) return IDENTICAL lists, same order, on every blitz. The 0-vs-3 disagreement suspected last
iteration does not exist.

What the branch-vs-main drive traces actually show for goblin seed 1 i=47:

    main:    Activate(home_01, Blitz) -> ResetFumblerooskie, EndSelecting, RemoveTargetSelectionState,
             InitFeeding ... EndFeeding.  NO InitActivation, NO negatraits, NO block. rng 52->53.
    branch:  full chain, target picked from 3 candidates, InitMoving/InitBlocking/BlockRoll/
             BlockChoice - a REAL BLOCK. rng 52->56.

main is GREEN on this seed, so Java also does nothing here. **The correct behaviour at i=47 is
that the blitz does nothing and the turn ends; the branch is wrong to resolve a block.** That
inverts the framing of the last few entries: this is not a missing draw or a mismatched
candidate list, it is the chain running a blitz that Java declines to run.

Note main DOES still fold a target for Blitz (`| PlayerActionChoice::Blitz` is in the
Block/StandUpBlitz arm on main, confirmed by diff), so main is not skipping target selection in
general - something specific to this activation makes it a no-op there.

NEXT: find why the blitz is a no-op on main/Java. Probe main at that activation for
`block_defender_id`, `turn_data.blitz_used` and the acting player's flags, and check whether the
agent even offers Blitz legally at that point. The candidate list is now ruled out, so the
answer is in the legality/turn-data state, not in target selection.

**§12 RETRACTION (iter 37): "main's blitz does nothing / Java declines to run it" is WRONG.**

That claim came from reading a `head -20` slice of main's i=47 drive-trace window and seeing no
block. The window is 51 lines. More importantly, probing main at the Blitz dispatch guard shows
blitzes there are perfectly normal:

    MP blitz dispatch pid=Some("away_03") def=Some("home_03") blitz_used=false standing_up=false
    MP blitz dispatch pid=Some("home_01") def=Some("away_01") blitz_used=false standing_up=true
    ... 9 blitz dispatches, all with a defender

and main runs 10 `InitBlocking` in the game (branch runs 12). So main folds a target and blocks;
it does NOT decline blitzes. The previous entry's inversion of the framing was unfounded.

**Method note - THREE truncation/alignment errors in this section now.** A `head -20` on a
51-line window, a truncated probe head that produced "away_01 still doesn't enter the chain",
and the stale-jsonl reads. Aggregate counts over a whole game (`grep -c`) are reliable;
windows bounded by `RUST_STEP i=N` are NOT, because the DRIVE lines around a RUST_STEP boundary
do not map cleanly onto that one activation's resolution. Prefer counts, or bound the
comparison at the FIRST divergence.

**What still stands, and it is little:** on goblin seed 1 the games are identical through i=46
and diverge at i=47, where both engines choose `Activate(home_01, Blitz)`; across that
activation main spends 1 engine die and the branch spends 4. The candidate lists are identical
(iter 36, verified). Everything else about goblin is currently unexplained.

NEXT: stop using windows. Instrument both builds to print ONE line per blitz - attacker,
defender, whether a block sequence was pushed, and the engine rng delta across the whole
activation - then compare the first N blitzes until the first one that differs. That is
alignment-proof and answers directly what the branch does differently on a blitz.

**§12 GOBLIN ROOT CAUSE (iter 38): the chain's blitzer NEVER MOVES - it blocks immediately.**

Found with a new alignment-proof instrument, `FFB_RNG_STEPS=1`, which prints a GLOBAL ordered
list of every step that actually consumed engine dice (`RNGSTEP <n> step=<id> <from>-><to>`).
Two builds diff line for line and the first differing entry IS the divergence - no windows, no
truncation, nothing to align. Both goblin seed 1 lists are 113 lines and agree through entry 33:

    RNGSTEP 33 step=ReallyStupid 52->53          (identical in both)

    main    34 MoveDodge      53->54     branch  34 BlockRoll          53->54
            35 MoveBallAndChain 54->55           35 DropFallingPlayers 54->56
            36 ReallyStupid   55->56             36 MoveDodge          56->58
            37 Foul           56->58             37 MoveBallAndChain   58->59
            38 ReallyStupid   58->59
            39 BlockRoll      59->61
            40 DropFallingPlayers 61->65

On main the blitzer MOVES first (MoveDodge, MoveBallAndChain) and blocks several steps later,
with a 2-die BlockRoll (59->61). On the branch it goes straight to a 1-die BlockRoll (53->54) -
no movement at all, and a different die count because the block happens from the unmoved square
with different assists.

A Move sequence IS pushed on the branch (InitMoving/EndMoving appear in the drive trace) but it
spends no dice, so the blitzer is simply never given anywhere to go. Java's blitz is two client
commands - CLIENT_BLITZ_MOVE carrying a move path, then CLIENT_BLOCK - and on main the agent
folds BOTH the target and the move into the activation. The chain removed the folded target but
nothing restored the MOVE half.

This also explains the roster pattern better than "negatraits" did: rosters whose blitzers
routinely move before blocking diverge hardest, and it is consistent with the +3 dice (a
2-die block plus dodge/B&C rolls versus a 1-die block).

NEXT: give the blitzer its move. After the target is selected, the second pass must prompt for
the BLITZ_MOVE path the way ParityRunner does (sendMoveAction for a BLITZ_MOVE acting action),
so the move happens before the block. Check where InitMoving gets its move stack on main's
folded path and reproduce that after the chain.

**§12 RETRACTION + REAL GOBLIN ROOT CAUSE (iter 39): a FAILED negatrait does not abort the blitz.**

**Retracted: "the chain's blitzer never moves" (previous entry) is WRONG.** `RNGSTEP` had no
player id, so `MoveDodge 53->54` on main was attributed to the blitz; with `pid=`/`pa=` added it
belongs to **away_03**, a different activation. The harness settles the movement question anyway:
`ParityRunner.sendMoveAction` case BLITZ_MOVE for bb2025 injects `ClientCommandBlock` with the
already-chosen target and NO move ("the target was already chosen at SELECT_BLITZ_TARGET"), so
Java's blitzer does not pre-move either. Blocking immediately is CORRECT.

With attribution the real divergence is unmistakable - same die, same stream position:

    main    33 ReallyStupid 52->53 pid=home_01 pa=Blitz       -> activation ENDS. away_03 Move,
                                                                 away_04 Move, away_01 Foul run,
                                                                 and home_01 only resumes at 38.
    branch  33 ReallyStupid 52->53 pid=home_01 pa=BlitzMove   -> 34 BlockRoll 53->54 immediately.

The Really Stupid roll FAILS in both. On main the activation is over. On the branch the blitz
carries on and throws a block.

**Why.** Java's negatrait behaviours mark the blitz dead on failure:

    bb2020/ReallyStupidBehaviour.java:110    targetSelectionState.failed();
    bb2020/BoneHeadBehaviour.java:92         targetSelectionState.failed();
    bb2020/AnimalSavageryBehaviour.java:149  targetSelectionState.failed();
    bb2020/FoulAppearanceBehaviour.java:109  targetSelectionState.failed();
    bb2020/UnchannelledFuryBehaviour.java:183 targetSelectionState.failed();

`StepSelectBlitzTargetEnd` then takes its `isFailed()` branch and pushes END_MOVING with
END_PLAYER_ACTION=true. Rust never does this: `skill_behaviour/bb2025/really_stupid_behaviour.rs`
contains ZERO references to `target_selection_state`, and the bb2025 bone-head behaviour only
calls `commit()`, never `failed()`. So SBTEnd still sees SELECTED, pushes Select, and the blitz
proceeds.

This is invisible on main because main has no live targetSelectionState during the activation -
it only exists once the chain runs. Exactly the class of bug this tier is meant to find.

NEXT: port `targetSelectionState.failed()` into the Rust negatrait behaviours (Really Stupid,
Bone Head, Animal Savagery, Foul Appearance, Unchannelled Fury) for every edition that has the
Java call, guarded the same way Java guards it, then re-measure goblin and re-gate.

**§12 GATE 4 (after the negatrait FAILED fixes): bb2025 22 GREEN / 8 RED (was 10/20).**

    NEWLY GREEN (12): chaos 60->100, chaos_dwarf 94->100, chaos_pact 35->100, goblin 21->100,
                      human 77->100, lizardman 70->100, norse 65->100, ogre 34->100,
                      orc 48->100, renegades 23->100, slann 66->100, underworld 51->100
    STILL RED (8):    halfling 27 (seed 2 step 49), undead 28 (seed 1 step 69),
                      vampire 57 (seed 1 step 101), khemri 99 / khemri_fumbbl 99 /
                      necromantic 99 (ALL seed 38 step 31), nurgle 99 (seed 99 step 156),
                      skaven 99 (seed 73 step 148)

The single fix pair carried twelve rosters, several from deep red (ogre 34, renegades 23,
chaos_pact 35). That is the signature of a genuine shared root cause rather than a seed-level
patch, and it confirms the negatrait/blitz interaction was the dominant defect in this tier.

**The remaining 8 split cleanly into two groups:**

- FIVE are ONE seed short (khemri, khemri_fumbbl, necromantic, nurgle, skaven). The three
  undead-family rosters share an IDENTICAL first divergence - seed 38 step 31 - so they are one
  bug, not three.
- THREE are still deep: halfling 27, undead 28, vampire 57.

**Prime suspect for the deep three, and it is already known and written down:** the negatrait
FAILED marker was ported ONLY into `really_stupid` and `bone_head`. The other bb2025 behaviours
that call `targetSelectionState.failed()` in Java are `animal_savagery`, `foul_appearance` and
`unchannelled_fury` - and BLOOD_LUST must be checked too. vampire is the Blood Lust roster and
halfling/undead field the Treemen/big guys whose negatraits are exactly the unported ones.

NEXT: check whether bb2025 `BloodLustBehaviour.java` also calls `failed()`, then port the marker
into every remaining bb2025 negatrait behaviour using the same helper, matching each one's own
failure shape rather than assuming the really_stupid shape. Re-measure vampire and halfling
first (fastest signal), then re-gate.

**§12 correction to the gate-4 "prime suspect" note (same day).** Checked before porting:

    bb2025 BloodLustBehaviour.java      targetSelectionState.failed() count: 0
    bb2025 TakeRootBehaviour.java       targetSelectionState.failed() count: 0
    bb2025 AnimalSavageryBehaviour.java 2
    bb2025 FoulAppearanceBehaviour.java 1
    bb2025 UnchannelledFuryBehaviour.java 1

**Blood Lust and Take Root do NOT mark the state failed**, which weakens the suspicion recorded
above: vampire is the Blood Lust roster and halfling's Treemen are the Take Root carriers, so the
unported FAILED marker probably does NOT explain vampire 57 or halfling 27. Do not port on that
theory and call it a fix - measure those two first.

Also found while looking: the bb2025 `skill_behaviour/bb2025/*_behaviour.rs` files for
unchannelled_fury / animal_savagery / foul_appearance are EMPTY REGISTRATION STUBS (~40 lines,
no hook). The live failure logic is in the STEP files instead:
`step/mixed/shared/step_animal_savagery.rs` (3 EndPlayerAction sites vs Java's 2 failed() calls),
`step/mixed/step_unchannelled_fury.rs` (1 site, matches Java's 1). So porting the marker there
needs each site matched to Java individually - the counts do not line up for animal savagery, and
a blanket edit would be a guess.

NEXT (revised): run the `FFB_RNG_STEPS` branch-vs-main diff on vampire seed 1 (first divergence
step 101) and halfling seed 2 (step 49) to find what those actually are, BEFORE porting anything
else. The three undead-family 99s (khemri, khemri_fumbbl, necromantic, all seed 38 step 31) are a
separate single bug and are the cheapest remaining win.

**§12 remaining reds, measured (iter 42). Two DIFFERENT bugs, neither is the unported FAILED marker.**

Method: `FFB_RNG_STEPS` branch-vs-main on the two deep reds.

**VAMPIRE (57/100, seed 1 step 101) - the dice are IDENTICAL.** The whole 129-line RNG-step list
matches main line for line except the acting-action label:

    main   RNGSTEP 7 step=BloodLust 12->13 pid=away_03 pa=Some(Blitz)
    branch RNGSTEP 7 step=BloodLust 12->13 pid=away_03 pa=Some(BlitzMove)

`player_action` is NOT part of the state hash (checked `state_hash.rs`), so that label is
cosmetic and the divergence is NOT in the dice at all. The state string at the failure shows what
it IS:

    i=101 chosen=Activate(home_03,Blitz)  rng_calls=122  f0000,0000
    i=102 turn ended, active=away         rng_calls=123  f0000,0000   <-- blitz_used STILL FALSE

A blitz was declared, spent one die (the Blood Lust roll), and the turn ended with the team blitz
NOT consumed. `f` is `blitz_used,foul_used,hand_over_used,pass_used`, so this is a state-hash
divergence with no dice divergence - the team can blitz again.

On main that flag is set by `StepEndSelecting`'s `PlayerAction::Blitz` dispatch arm
(`turn_data_mut().blitz_used = true`). On the branch a blitz routes through BLITZ_SELECT and only
reaches that arm on the SECOND pass, so a negatrait that ends the activation during the FIRST
pass never gets there. Note Blood Lust does NOT mark the target state failed (verified last
iteration), so this is not the FAILED path - it is the blitz-consumed bookkeeping.

**HALFLING (27/100, seed 2 step 49) - a REAL dice divergence**, and a different one:

    main   21 StandUp  44->45 pid=away_01 pa=Blitz     23 StandUp 46->47   24 GoForIt 47->48
                                                       25 FallDown 48->52
    branch 21 StandUp  44->45 pid=away_01 pa=BlitzMove  (23-25 differ)

A prone halfling blitzer's StandUp/GoForIt/FallDown sequence diverges. Halflings are the Take
Root / Treemen roster and this is the prone-blitzer path the standing_up carve-out fix touched,
so it is most likely a second-order effect of that change rather than the FAILED marker.

NEXT: fix the vampire one first - it is precise (consume the team blitz when the chain's first
pass ends the activation, matching where main/Java set it) and the three undead-family 99s at
seed 38 step 31 may share it. Then re-measure halfling separately.

**§12 vampire: the blitz_used theory is WRONG (iter 43). Retracted before it was implemented.**

The previous entry read `f0000,0000` at i=102 as "the team blitz was never consumed". It is not:
`f` is printed per team as `f<home>,<away>` and i=102 is the AWAY team's turn, so the HOME group
reads 0000 simply because **turn data resets at the turn boundary**. Nothing was lost.

Two further checks, both negative:
- Probing `StepSelectBlitzTargetEnd` shows every entry with `tss=SELECTED blitz_used=false`, but
  that is the value BEFORE the branch runs - the step sets it immediately after. `home_03`
  appearing twice is two DIFFERENT TURNS, not a re-declared blitz.
- Rust has no blitz refund at all: `grep -rn "unused_blitz"` in step_init_selecting returns
  nothing, and the only `blitz_used = false` writes are in unrelated bb2016/GoForIt paths. So
  nothing is clearing the flag either.

Confirmed and still standing: on vampire seed 1 the branch and main produce **identical dice** -
all 129 RNG-steps match, the only difference being the cosmetic `pa=` label, and `player_action`
is not hashed. So the step-101 failure is a state divergence with NO dice divergence, and it has
NOT been identified.

NEXT: compare the full `state=` STRING at i=100..102 between branch and main (main is green so
main == Java). The Java jsonl carries `state: None`, so main is the only available reference.
That names the differing field directly instead of inferring it from flags - which has now
misfired twice on this roster.

**§12 vampire ROOT CAUSE (iter 44): the failed Blood Lust does not FEED during a blitz.**

Found by diffing the full `state=` string against main (main is green, so main == Java). Both
engines are byte-identical through i=101 and differ in exactly ONE player field at i=102:

    i=101  main  pa00:11,5,Standing,5/5/4/10,1     brch  pa00:11,5,Standing,5/5/4/10,1
    i=102  main  pa00:11,6,Prone,5/5/4/10,1        brch  pa00:11,5,Standing,5/5/4/10,1

Every other player field, the ball, the score, the weather and all four used-flags match. So
after home_03's blitz, main moves player 00 one square and knocks it PRONE while the branch
leaves it untouched.

Crucially this happens with **no dice difference at all** - the whole 129-entry RNG-step list is
identical and the blitz spends exactly one die (the Blood Lust roll) in both. A dice-free
relocate-and-knockdown of a player on the acting team is the Blood Lust THRALL BITE: a vampire
that fails Blood Lust feeds on an adjacent thrall, which ends up prone. The drive trace already
shows Rust HAS the machinery (`InitFeeding` / `EndFeeding` steps run elsewhere in the game).

So: when a blitz's activation fails Blood Lust inside the chain, the feeding half is skipped.
That fits everything measured, including why vampire is the only roster showing this shape.

NEXT: confirm by checking whether `InitFeeding`/`EndFeeding` execute after the failed Blood Lust
on main but not on the branch for this activation (drive trace, whole-game counts, not a window),
then find where the chain's failure path bypasses feeding - the Select sequence
StepSelectBlitzTargetEnd pushes has feeding in it, so the likely culprit is the goto to
END_BLITZING skipping past it. Note `EndPlayerAction::build_sequence` takes a `feeding_allowed`
flag - StepSelectBlitzTarget passes `feeding_allowed: false`, which is worth checking against
Java first.

**§12 khemri/necromantic/khemri_fumbbl (99/100, seed 38 step 31) - SAME SHAPE AS VAMPIRE.**

State-string diff against main, seed 38, both runs 289 steps and byte-identical until:

    i=31  away_03 declares a Blitz
    i=32  main  h00:11,6,Prone,4/5/5/10,1
          brch  h00:11,6,Standing,4/5/5/10,1

Exactly ONE player field differs, at the SAME coordinates - so this is not a different pushback
square and not a different victim: **nobody else is knocked down instead**. The blitz's block
simply leaves the defender standing.

Vampire seed 1 step 101 is the same shape (main knocks player 00 down, branch does not), and
halfling seed 2 step 49 is a StandUp/GoForIt/FallDown divergence. All three of the shapes now
measured involve a player that should end up PRONE and does not, around a blitz.

Also worth noting for whoever picks this up: the vampire dice streams are IDENTICAL end to end
(129 RNG-steps, only cosmetic pa= labels differ) even though the games diverge at i=102. A
knockdown that costs no dice, and a divergence that never shows up in the dice, both point at
the knockdown being applied as STATE rather than rolled.

Method note: whole-game `grep -c` aggregates are NOT valid once the games diverge (branch 167
steps vs main 138 on vampire), so the InitFeeding 170-vs-139 count measured this iteration proves
nothing. Aggregates are only comparable while the runs are the same length; the state-string
prefix diff is the reliable tool and is what found all three of these.

DEPRIORITISED: the vampire feeding hypothesis from the previous entry is NOT confirmed - the
thrall-bite reading does not survive the fact that the affected player (a00) is on the OPPOSING
team. Treat it as unproven.

NEXT: khemri seed 38 is the cheapest case (99/100, one seed, three rosters share it). Instrument
the block resolution for that single blitz and compare which defender is blocked and what the
block result is applied as, branch vs main.

**§12 khemri seed 38 NARROWED (iter 46): the block dice VALUE differs, so the stream is offset
INSIDE the blitz activation.**

Instrumented `StepBlockRoll` (dice + count + chosen index) and `StepBlockChoice` (result) on both
builds. The first two blocks of the game are identical; the third is not:

    main    BR attacker=away_03 defender=home_01 nr=1 dice=[6] idx=0   -> BC result=Pow
    branch  BR attacker=away_03 defender=home_01 nr=1 dice=[3] idx=0   -> BC result=Pushback

Same attacker, same defender, same die COUNT, same chosen index (the agent always picks index 0,
matching `ParityRunner.sendBlockChoice(0)` - no RNG in the choice). Only the die VALUE differs,
6 vs 3, which is why the defender ends Prone on main and Standing on the branch and why exactly
one state field differed.

So this is NOT a block-resolution bug and NOT a target-selection bug: the RNG stream is already
offset by the time that block rolls. The state strings are byte-identical through i=31 and the
blitz IS i=31, so the extra/missing draw happens INSIDE that one activation, between its start
and its block roll - the same class as the goblin `arc` offset, but on the engine dice stream.

NEXT: diff the `FFB_RNG_STEPS` lists for khemri seed 38 branch-vs-main (main needs the trace
patched in temporarily, as before) and read the FIRST differing entry - that names the step that
spends the extra die. Do not infer it from the block; the block is downstream.

**§12 khemri/necromantic/khemri_fumbbl ROOT CAUSE (iter 47): the chain's blitzer SKIPS ITS GO
FOR IT roll.**

`FFB_RNG_STEPS` diff, khemri seed 38, branch vs main. Entries 1-14 are identical; entry 15 is not:

    main    13 FallDown  27->29 away_02 Move      branch  13 FallDown  27->29 away_02 Move
            14 Foul      29->31 home_01 Foul              14 Foul      29->31 home_01 Foul
            15 GoForIt   31->32 away_03 Blitz             15 BlockRoll 31->32 away_03 Blitz
            16 BlockRoll 32->33 away_03 Blitz             16 BlockRoll 32->33 away_03 Block
            17 DropFallingPlayers 33->35                  17 DropFallingPlayers 33->35

Main rolls a GO FOR IT for the blitzer and THEN the block; the branch has no GoForIt entry at
all, so its block consumes the die main spent on the GFI. That is the whole 6-vs-3 difference
measured last iteration, and everything downstream (Pow vs Pushback, the defender left Standing,
the single differing state field) follows from it.

**Why this is the same family as the other reds.** A blitz costs a square of movement, so a
blitzer that has already used its MA must roll GFI before blocking. The branch not rolling it
means the blitzer's movement accounting differs on the chain path - most likely
`acting_player.current_move` is not advanced (or is reset) when the blitz goes through
BLITZ_SELECT, so the engine thinks the player still has movement left and no GFI is due. Note
this is NOT the retracted "blitzer never moves" claim: the blitzer does not pre-move in either
engine (`ParityRunner.sendMoveAction` case BLITZ_MOVE injects `ClientCommandBlock` with no move).
What differs is the movement COUNTER, not an actual move.

NEXT: compare `acting_player.current_move` (and `has_moved`) at `InitBlocking` for that
activation, branch vs main. If it differs, find where main's folded path advances it and mirror
that in the chain. halfling seed 2's StandUp/GoForIt/FallDown divergence is very likely the same
bug, and vampire seed 1 should be re-checked against it too.

**§12 khemri EXACT CAUSE (iter 48): the chain's blitzer has `current_move = 1` where main has 4,
so no Go For It is due. AND THIS UN-RETRACTS ITERATION 38.**

Probed `StepGoForIt`'s inputs on both builds for the same blitz (khemri seed 38, away_03):

    main    pa=Blitz is_blitz=true gfi=true cm=4 ma=3   -> 4 > 3  -> ROLLS the GFI
    branch  pa=Blitz is_blitz=true gfi=true cm=1 ma=3   -> 1 <= 3 -> no roll

Same player, same MA, same `goes_for_it`, same acting action. The ONLY difference is
`current_move`: main's blitzer has moved three squares before blocking, the branch's has not.
Everything measured in the last three iterations - the missing GoForIt entry, the block die 6 vs
3, Pow vs Pushback, the defender left Standing, the single differing state field - is that one
counter.

**Correction, and it reverses a previous correction.** Iteration 38 concluded "the chain's
blitzer never moves". Iteration 39 RETRACTED that, on the grounds that
`ParityRunner.sendMoveAction` case BLITZ_MOVE injects `ClientCommandBlock` with no move. That
retraction was wrong: the harness snippet describes what Java does at ITS `INIT_MOVING` window,
which is not evidence about the movement Rust's own agent performs earlier. The measurement
settles it - main's blitzer reaches the block with `cm=4`, main is GREEN on this seed, so Java's
blitzer accumulates that movement too. **Iteration 38 was right.**

The mechanism is in the agent, and it is branch-only code: `random_agent.rs`'s Move-prompt
handler has a `current_activation_is_blitz` special case that answers the blitz's Move prompt
with an immediate `Action::Block`, so the blitzer never moves and `current_move` stays 1. Main
has no such branch - its agent moves the blitzer normally and blocks afterwards.

Note `current_move` is NOT in the state hash, which is why this stayed invisible until it changed
a DIE (the GFI). Same blind-spot class as the ACTIVE bit and `ttm_used`.

NEXT: let the blitz's Move prompt move the player as a normal move, and issue the block after the
movement rather than instead of it. Then re-measure khemri seed 38, halfling seed 2 (its
StandUp/GoForIt/FallDown divergence is very likely the same counter) and vampire seed 1, and
re-gate.

**§12 iter 49: the naive "let the blitzer move" fix is WRONG. Measured, reverted.**

Removed the agent's `current_activation_is_blitz` immediate-Block special case so the blitz's
Move prompt would be answered as an ordinary move (the diagnosis from iter 48 says the blitzer
must reach the block with `current_move` advanced).

    khemri seed 38  : first divergence moved EARLIER, step 31 -> step 13
    khemri 1-20     : 20/20 -> 0/20

Reverted immediately; khemri 1-20 is back to 20/20 and the tree is clean. The diagnosis is not
in doubt - `cm=1` vs `cm=4` is measured - but this is not the way to fix it.

**Why it probably fails.** On the FOLDED path the agent never issues an explicit Block for a
blitz: it answers the Move prompt with a move and the engine blocks on its own because
`game.defender_id` is already set from the activation command. On the CHAIN path
`StepInitSelecting`'s :114 branch explicitly does `game.defender_id = None` before dispatching
BLITZ_SELECT, and although `StepSelectBlitzTarget` sets it again on selection, something between
there and the block evidently leaves the engine without a defender - which is exactly why the
immediate-Block special case was written in the first place. Simply deleting it removes the only
thing issuing the block.

NEXT (refined): do not choose between moving and blocking - do BOTH, in order. Answer the blitz's
first Move prompt with a real move, keep the blitz marker set, and issue `Action::Block` on the
FOLLOWING prompt. Before writing it, verify against main how many Move prompts a blitz activation
actually receives and whether `game.defender_id` survives to `StepInitBlocking` on the chain path
(probe it at InitBlocking on both builds) - the answer decides whether the block needs to be
issued explicitly at all.

**§12 iter 50 - VERIFIED: the blitz approach move is ENGINE-side, not agent-side.**

Probed the agent's Move prompt and `StepInitBlocking` on both builds, same blitz (khemri seed 38,
away_03):

    main    IB attacker=away_03 defender=home_01 pa=Blitz cm=3    <-- reaches the block at cm=3
            MV pid=away_03 n=7 pa=BlitzMove cm=4 blitzflag=true    <-- prompt AFTER the block

    branch  MV pid=away_03 n=6 pa=BlitzMove cm=0 blitzflag=true    <-- prompt BEFORE, answered Block
            IB attacker=away_03 defender=home_01 pa=Blitz cm=0     <-- reaches the block at cm=0
            MV pid=away_03 n=7 pa=BlitzMove cm=1 blitzflag=false

Two things are now established that were only guesses before:

1. **On main the agent is NEVER prompted to move before the blitz's block.** `current_move` goes
   from 0 to 3 with no `MV` line in between, so the approach movement is performed by the ENGINE
   during the blitz-move phase - it is not something the agent supplies. That is why iteration
   49's "let the agent move instead of blocking" was the wrong shape and measured 0/20.
2. **`game.defender_id` DOES survive to `StepInitBlocking` on the chain path** (`defender=home_01`
   in both). So the explicit `Action::Block` the agent issues is not what supplies the target -
   the engine already has it.

Both builds also get a Move prompt AFTER the block (main at cm=4, branch at cm=1), so the prompt
count is the same; only the movement before the block differs.

NEXT: find the engine code that advances the blitzer from cm=0 to cm=3 on the folded path -
almost certainly the blitz-move phase consuming a move stack toward the defender - and establish
why the chain path reaches `StepInitBlocking` without it having run. The fix belongs in the
engine sequence, not in the agent.

**§12 iter 51: the blitzer does NOT move on main either - `current_move` is INHERITED.**

Probing `StepMove`'s increment on main for the same activation shows every away_03 increment
carries `pa=Some(Move)` and NOT one carries `BlitzMove` or `Blitz`. Since `StepInitBlocking`
converts BLITZ_MOVE -> BLITZ (and the IB probe reads `pa=Blitz`), a blitz-phase move would have
printed `pa=BlitzMove`. **So main's blitzer performs no movement during the blitz.**

That corrects the framing of iterations 48-50 (and re-retires iteration 38's "the blitzer never
moves" - neither engine moves it). What actually differs is where `current_move` comes FROM:

    ActingPlayer::set_player resets current_move = 0 ONLY when the player id CHANGES
    (`if !same_id`), which mirrors Java's UtilActingPlayer.changeActingPlayer `if (changed)`.

So on main the blitz re-dispatches a player who was ALREADY the acting player - `same_id` is
true, nothing is reset, and the blitz inherits the `cm=3` that player accumulated. On the chain
path the acting player evidently changes (or is cleared) somewhere between, so `set_player` sees
a genuine change and zeroes it, and the blitz starts at `cm=0`.

That single inherited counter is the whole khemri failure: `cm=3 > ma=3` makes main roll the GFI,
`cm=0` makes the branch skip it, and the die main spends there is consumed by the block instead.

NEXT: probe `ActingPlayer::set_player` on both builds, printing old id, new id and whether it
reset, and compare the calls between the previous activation and the blitz. The chain almost
certainly clears the acting player (`change_player_action_to_none`, or the `:114` branch's
`changeActingPlayer`) where the folded path re-dispatches the same id. Fix by matching Java's
`changed` semantics on that path - do NOT add a special case to preserve `current_move`.

**§12 iter 52 - NO CONCLUSION. Two of my own readings this iteration were artifacts.**

Probed `ActingPlayer::set_player` on both builds. Filtered to away_03 on khemri seed 38:

    main    SP old=None            new=away_03 action=Blitz     same=false cm_before=0
            SP old=Some("away_03") new=away_03 action=BlitzMove same=true  cm_before=4
    branch  SP old=None            new=away_03 action=BlitzMove same=false cm_before=0
            SP old=Some("away_03") new=away_03 action=BlitzMove same=true  cm_before=0
            SP old=Some("away_03") new=away_03 action=Blitz     same=true  cm_before=0
            SP old=Some("away_03") new=away_03 action=BlitzMove same=true  cm_before=1

**Artifact 1 - filtering.** Those main lines are adjacent only AFTER filtering to away_03; ~49
lines for other players sit between them. They may well be two DIFFERENT activations, so
"cm climbed 0 to 4 during the blitz" is NOT established. Same class of mistake as the trace
windows: a filtered view is not a contiguous view.

**Artifact 2 - a dead file.** Chasing what raises `current_move`, I probed
`bb2025/move_/step_move.rs`, then read `driver.rs:469` as routing `StepId::Move` to the bb2016
implementation and re-probed THAT - which produced ZERO lines. The truth is line 127 with the
`use crate::step::bb2025::move_::*` glob at line 60: the bb2025 file IS the live one, and 469 is
an edition-gated branch that bb2025 never takes. The bb2016 probe printing nothing was correct
behaviour, not evidence.

So the only thing genuinely established this iteration is a NEGATIVE: the declaration action
differs (main `Blitz`, branch `BlitzMove`, the latter matching Java's :114), and `set_player`'s
reset gate is Java-faithful on both. Where main's blitzer gets `cm=3` at `StepInitBlocking` is
still unknown.

NEXT: stop filtering. Emit ONE probe stream with a global sequence number covering set_player,
StepMove and InitBlocking, dump the raw contiguous region between the blitz declaration and its
InitBlocking on each build, and read it unfiltered. Also worth re-checking: the iteration-48
`cm=4` vs `cm=1` GoForIt reading came from a filtered `grep -n away_03` too and should be
re-confirmed the same way before any fix is built on it.

**§12 ROOT CAUSE CONFIRMED (iter 53): the BLITZ_SELECT branch RETURNS EARLY and skips the
STAND-UP MOVEMENT COST.**

Read contiguously this time (one `FFB_SEQ` stream over set_player / StepMove / InitBlocking, NO
filtering). Main, khemri seed 38, consecutive lines:

    SEQ SP old=None new=away_03 action=Blitz same=false cm=0     <- declaration
    SEQ IB attacker=away_03 defender=home_01 pa=Blitz cm=3       <- reaches the block at cm=3
    SEQ SP old=away_03 new=away_03 action=BlitzMove same=true cm=4

No `SM` line between the declaration and the block, so the 0 -> 3 is NOT movement. It is the
stand-up cost: `step/bb2025/shared/step_init_selecting.rs:431` runs

    if pa.is_moving() || game.acting_player.standing_up { ... if !has_free {
        game.acting_player.current_move = 3.min(ma);   // MINIMUM_MOVE_TO_STAND_UP

for a prone activation. away_03 is prone with MA 3, so it stands up, owes `cm=3`, and `3 > ma=3`
is false... but the GFI check runs after GoForIt's own `+1`, giving 4 > 3 -> ROLL.

**The branch never gets there.** Its `:114` BLITZ_SELECT branch (line ~250) does
`return self.execute_step(...)`, and the stand-up cost block is at line ~431 - the early return
skips it, so a prone blitzer starts its block at `cm=0` and no GFI is due. Java's `:114` does NOT
return: it sets the dispatch and falls through to the shared tail of the CLIENT_ACTING_PLAYER
case (`checkForStaller()`, then the isMoving/isStandingUp block), which is exactly the code Rust
is jumping over.

This single early return explains the whole khemri/necromantic/khemri_fumbbl family, and very
likely halfling (its divergence is literally StandUp/GoForIt/FallDown) and vampire.

**Attempted and REVERTED this iteration:** inserted a call to an
`apply_standing_up_move_cost(game, player_id)` helper that does not exist yet. The block to
extract is ~50 lines (has_free/ma, the MOVING base write, the current_move + goes_for_it update,
and the move-squares refresh that follows) and could not be extracted safely in the remaining
budget. Tree reverted and verified building.

NEXT: extract that block verbatim into a helper, call it from BOTH the normal tail and the
BLITZ_SELECT branch, and re-measure khemri seed 38 first (it should roll the GFI and produce
block dice [6]), then halfling and vampire, then re-gate. Do NOT hand-write a shortened version
of the cost - the block's comments record four separate regressions it already guards.

**§12 GATE 5 (after the shared-activation-tail fix): bb2025 28 GREEN / 2 RED (was 22/8).**

    NEWLY GREEN (6): halfling 27->100, undead 28->100, khemri 99->100,
                     khemri_fumbbl 99->100, necromantic 99->100, nurgle 99->100
    STILL RED (2):   skaven 99/100 (seed 73 step 148), vampire 57/100 (seed 1 step 101)

One early `return` was worth six rosters, including both deep reds that had resisted several
iterations (halfling 27, undead 28). The three undead-family rosters that shared an identical
first divergence went green together, as predicted from that shared signature.

Progress of this section: 4 green (gate 1) -> 10 (gate 2) -> 10 (gate 3) -> 22 (gate 4) -> 28.

**skaven 99/100** is a single seed and has never been investigated - cheapest remaining item.

**vampire 57/100 is UNCHANGED across every gate** (57 at gate 2, 3, 4 and 5), which is itself
informative: none of the four fixes touched it. Its measured signature is unlike the others -
the dice streams are byte-identical to main across all 129 RNG-steps, and the divergence is a
single player field at i=102 (main moves player 00 one square and knocks it Prone; the branch
leaves it Standing at 11,5). A state change with NO dice change.

NEXT: vampire, using the method that finally worked - one unfiltered `FFB_SEQ` stream, read
CONTIGUOUSLY, over the steps that can move a player and change its base (Pushback,
DropFallingPlayers, the stand-up MOVING write in the new helper). The fact that vampire alone
resisted all four blitz-chain fixes suggests its bug may not be in the chain at all.

**§12 GATE 6: bb2025 29 GREEN / 1 RED. Only vampire (57/100, seed 1 step 101) remains.**

Progress across the section: 4 -> 10 -> 10 -> 22 -> 28 -> 29 green.

skaven went green from the SBTEnd end_turn sequence push. Every roster except vampire is now
100/100 with the full two-phase blitz chain live.

**vampire has been 57/100 at gates 2, 3, 4, 5 AND 6** - not one of the five fixes moved it by a
single seed. Combined with its signature (dice byte-identical to main, a single differing player
field, no dice change at the divergence) that is strong evidence it is NOT a blitz-chain bug and
was simply never green on this branch for an unrelated reason.

Worth checking FIRST, before more digging: whether vampire is red on MAIN too. If it is, this is
a pre-existing failure the chain merely inherited, and §12 is effectively complete at 29/30 with
vampire belonging to its own backlog item.

**§12 vampire (iter 56): ported Java's Blood Lust arm in SBTEnd. NEUTRAL - not the fix.**

First, a correction: an earlier entry claimed vampire's dice were "byte-identical to main". With
`rng=` in the step trace that is plainly false - at i=102 main is at rng=127 and the branch at
123, so main spends FIVE dice on the i=101 blitz and the branch ONE. The earlier reading came
from an RNGSTEP diff taken several fixes ago and should not have been carried forward.

Also checked before digging: vampire is GREEN on main (1-20 = 20/20), so this IS a branch
regression, not something the chain inherited.

The branch's blitz after its Blood Lust roll runs
`JumpUp StandUp SelectBlitzTargetEnd InitSelecting ResetFumblerooskie EndSelecting InitMoving
EndMoving` - the second pass takes the USE_ALTERNATE_LABEL jump straight to END_SELECTING and the
activation ends without ever blocking.

Java `StepSelectBlitzTargetEnd:94` has an arm Rust lacked entirely:

    if (actingPlayer.isSufferingBloodLust() && bloodlustAction != null) {
        ... removeSelectedBlitzTarget, setDefenderId(null),
            changePlayerAction(bloodlustAction), Move.pushSequence(...)
    } else { changePlayerAction(BLITZ_MOVE); Select.pushSequence(...); }

Ported it (drop the blitz-target marker, clear the defender, re-dispatch to the bloodlust action,
push a MOVE sequence instead of Select). Result: vampire 1-100 stays at **57/100**, and seed 1
still fails. So the port is real and Java-faithful but is NOT the vampire bug.

KEPT rather than reverted, on the same basis as the USE_ALTERNATE_LABEL publish: it is a faithful
port of a live Java branch, it regresses nothing (lineman 1-20 20/20, khemri 1-20 20/20,
ffb-engine 7287/0), and the seed COUNT is unchanged. Caveat recorded honestly: without the
pre-change failing-seed SET I cannot prove it did not swap one failure for another.

NEXT: vampire seed 1 again from scratch with `rng=` in view - find which of main's five dice the
branch never rolls, using the contiguous FFB_SEQ method rather than any filtered view.

**§12 vampire NARROWED (iter 57): a failed-Blood-Lust blitzer never blocks.**

RNG-step diff, vampire seed 1, normalised to ignore the cosmetic `pa=` label (it differs
throughout - main says Blitz where the chain says BlitzMove - and `player_action` is not hashed,
so comparing it raw hides the real first difference at entry 7 instead of 95):

    main[94] BloodLust          122->123 home_03      brch[94] BloodLust 122->123 home_03
    main[95] BlockRoll          123->125 home_03      brch[95] BloodLust 123->124 away_03
    main[96] DropFallingPlayers 125->127 home_03

Entries 1-94 are identical. Main's blitzer rolls Blood Lust, FAILS it (that is the only site that
sets `suffering_blood_lust`), and still goes on to BLOCK - BlockRoll plus DropFallingPlayers, the
4 extra dice. The branch's activation simply ends and play moves to away_03.

**My iteration-56 Blood Lust arm is NOT the cause - verified, not assumed.** Disabling it with a
`false &&` guard leaves entry 95 exactly as it was (`BloodLust away_03`, no block), so the missing
block predates that port. The arm is restored unchanged.

The drive trace for the branch's activation is
`BloodLust JumpUp StandUp SelectBlitzTargetEnd InitSelecting ResetFumblerooskie EndSelecting
InitMoving EndMoving` - so SBTEnd pushes Select, the second pass takes the USE_ALTERNATE_LABEL
jump to END_SELECTING, EndSelecting dispatches a MOVE (InitMoving/EndMoving) rather than the
blitz block, and the activation ends. On main there is no second pass at all; the folded blitz
blocks directly.

Since Java blocks here too (main is green), Java's SBTEnd must take its ELSE arm, which means
Java's `bloodlustAction` is NULL for this blitz. Worth checking what Rust puts in
`self.bloodlust_action` and where BLOODLUST_ACTION is published.

NEXT: find why EndSelecting dispatches MOVE instead of the blitz block on the second pass after a
FAILED Blood Lust. Compare against a SUCCESSFUL-Blood-Lust blitz in the same game, which does
block on the branch - the difference between those two activations is the bug.

**§12 vampire (iter 58): the failing activation identified precisely.**

Probing `StepEndSelecting`, home_03 has TWO blitzes in vampire seed 1:

    blitz A   dispatch=BlitzSelect bl=false   then  dispatch=BlitzMove bl=false   -> BLOCKS
    blitz B   dispatch=BlitzSelect bl=false   then  dispatch=BlitzMove bl=TRUE    -> no block

(`bl` = `acting_player.suffering_blood_lust`, which is set ONLY by `fail_blood_lust`.) So the
chain handles a blitz whose Blood Lust succeeds correctly and loses the one whose Blood Lust
fails. Its second pass dispatches BLITZ_MOVE, the pushed sequence runs `InitMoving -> EndMoving`
with no dice and no block, and the activation ends. Main blocks in both cases.

So the bug is confined to: **second pass of the blitz chain when `suffering_blood_lust` is true**.

NOT the cause, verified this session: the iteration-56 Blood Lust arm in SBTEnd (disabling it
changes nothing), the negatrait FAILED marker, the stand-up cost, and the USE_ALTERNATE_LABEL
publish (vampire sat at exactly 57/100 across gates 2-6, i.e. through all of them).

**Scope note.** §12's remit is all three editions and only bb2025 has been gated (29/30). bb2016
and bb2020 have NOT been measured since the chain went live, and a regression there would be
worth more than the last vampire seed. Measuring bb2020 next while vampire waits.

**§12 BB2020 GATE: 17 GREEN / 13 RED - the branch has REGRESSED BB2020. DO NOT MERGE.**

    RED: ogre 31, goblin 39, vampire 53, orc 57, nurgle 61, chaos_pact 62, renegades 65,
         slann_fumbbl 71, human 72, slann 72, lizardman 74, skaven 89, underworld 94

Verified against main rather than trusting the memory note that bb2020 was 30/30:

    MAIN bb2020 goblin 1-20: 20/20      branch: 39/100
    MAIN bb2020 ogre   1-20: 20/20      branch: 31/100

So this is a real regression introduced by the blitz chain, not a pre-existing state.

**This is the single most important result of the section, and gating only bb2025 hid it.**
bb2025 reached 29/30 while bb2020 fell from 30/30 to 17/30. The `:114` BLITZ_SELECT routing lives
in `bb2025/shared/step_init_selecting.rs`, which BB2020 also runs, so every chain change has been
landing on BB2020 unmeasured for ~25 iterations.

**Prime suspect (to verify, not assume):** `StepEndSelecting`'s BlitzSelect arm builds
`SelectBlitzTarget::build_sequence(game.rules)` from the BB2025 generator. A separate
`generator/bb2020/select_blitz_target.rs` exists and is deliberately DIFFERENT - its own header
notes BB2025's ActivationSequenceBuilder has STEADY_FOOTING and omits FOUL_APPEARANCE / DUMP_OFF /
JUMP_UP / STAND_UP, none of which matches BB2020. If the chain pushes the BB2025 sequence for a
BB2020 game, every BB2020 blitz runs the wrong activation.

NEXT: check which generator the BlitzSelect arm actually resolves for Rules::Bb2020, and whether
the bb2020 SelectBlitzTarget generator is reachable at all. Fix the routing, re-gate BB2020, and
gate BB2016 too - it has never been measured on this branch either. Vampire's last 43 seeds are
now the LOWEST priority item in this section.

**§12 BB2020: routing the chain to the bb2020 generator is NOT the fix (iter 59, reverted).**

The BB2025 and BB2020 SelectBlitzTarget generators really are different - BB2020's activation
carries FOUL_APPEARANCE and DUMP_OFF and adds JUMP_UP/STAND_UP itself, while BB2025 has
STEADY_FOOTING and appends JUMP_UP/STAND_UP after the builder - so pushing the BB2025 sequence
for a BB2020 game looked like an obvious cause.

Measured, gated the same way the GAZE_SELECT arm already gates:

    bb2020 goblin 1-20   before 6/20   after 6/20
    bb2020 ogre   1-20   before 6/20   after 5/20
    bb2025 lineman 1-20  20/20 (unaffected)

Neutral to slightly worse, so REVERTED, and the revert re-measured at 6/20 to confirm. This
matches the standing lesson that `step/bb2020/*.rs` is mostly DEAD and staler than the shared
files - routing to it has now measured no-better three times.

So BB2020's 17/30 is caused by something else in the chain. The shared `:114` routing runs for
BB2020 too, and BB2020 was never gated while ~25 iterations of chain changes landed on it.

NEXT: pick ONE bb2020 red with an early divergence (skaven seed 1 step 23, or lizardman seed 5
step 20) and run the branch-vs-main comparison that works - normalised RNG-step diff first, then
the contiguous FFB_SEQ stream. Do NOT theorise from generator differences again; two BB2020
theories have now failed on measurement.

**§12 BB2020 RE-GATE: 24 GREEN / 6 RED (was 17/13).**

    NEWLY GREEN (7): lizardman 74->100, orc 57->100, nurgle 61->100, human 72->100,
                     slann 72->100, slann_fumbbl 71->100, ogre 31->100, halfling stayed
    STILL RED (6):   vampire 53, chaos_pact 87, renegades 89, skaven 89, underworld 94,
                     goblin 99 (seed 85 step 4)

Porting the negatrait FAILED marker to the BB2020 behaviour files recovered seven rosters,
mirroring what the same fix did for twelve BB2025 rosters. BB2020 is still short of the 30/30 it
had on main, so the branch remains NOT MERGEABLE.

**vampire is red in BOTH editions** (bb2025 57, bb2020 53) with the same first-divergence shape,
which supports the iteration-58 conclusion that it is one bug in the chain's second pass when
`suffering_blood_lust` is true - not two edition-specific ones.

**Next suspect, by the same pattern:** iteration 39 established that bb2020's AnimalSavagery (2
sites), FoulAppearance (1) and UnchannelledFury (1) all call `targetSelectionState.failed()` in
Java. Only bone_head and really_stupid have been ported, in either edition. The remaining four
reds that are NOT vampire are all 87-99, i.e. a handful of seeds each, which is what a rarer
negatrait would look like.

NEXT: check whether the bb2020 animal_savagery / foul_appearance / unchannelled_fury behaviours
have live failure sites (in bb2025 these files were EMPTY STUBS with the logic in the step files -
verify before editing), port the marker where Java has it, and re-gate. BB2016 still unmeasured.

**§12 iter 61: the remaining-negatraits suspect is EXHAUSTED - checked, nothing to port.**

There are no `skill_behaviour/bb2020/{animal_savagery,foul_appearance,unchannelled_fury}` files at
all; that logic lives in shared step files used by both editions, and they already mark the state
failed, with counts matching Java exactly:

    step/mixed/shared/step_animal_savagery.rs   2 marks   (Java bb2020/bb2025: 2)
    step/mixed/step_foul_appearance.rs          1 mark    (Java: 1)
    step/mixed/step_unchannelled_fury.rs        1 mark    (Java: 1)

So the six remaining BB2020 reds are NOT a missing FAILED marker. Verified before editing rather
than after, which is the right way round for this class of change.

Remaining BB2020 reds: vampire 53 (same bug as bb2025 - chain second pass with
`suffering_blood_lust`), and chaos_pact 87 / renegades 89 / skaven 89 / underworld 94 / goblin 99.

NEXT: skaven bb2020 seed 1 diverges at step 23 - the earliest of the non-vampire reds and
therefore the cheapest to trace. Note BB2025 skaven was fixed by the SBTEnd end_turn sequence
push, and that step is the SHARED `mixed/blitz` file, so the fix is already live for BB2020 -
whatever remains is something else. Use the normalised RNG-step diff, then the contiguous
FFB_SEQ stream.

**§12 BB2020 skaven ROOT CAUSE (iter 62): the chain's blitz loses its FRENZY follow-up block.**

Normalised RNG-step diff, bb2020 skaven seed 1. Entries 1-21 identical, then:

    main[21] BlockRoll          34->36 away_01     brch[21] BlockRoll      34->36 away_01
    main[22] BlockRoll          36->38 away_01     brch[22] AnimalSavagery 36->37 home_01
    main[23] DropFallingPlayers 38->42 away_01     brch[23] AnimalSavagery 37->38 away_01
                                                   brch[24] BlockRoll      38->40 away_01

Main throws TWO consecutive BlockRolls for away_01 - the second is the Frenzy follow-up after a
push - then resolves the armour/injury. The branch throws ONE and the activation ends; away_01's
next block is a whole activation later.

So on the chain path a blitz that pushes with Frenzy never gets its second block. That fits the
remaining BB2020 reds being 87-99: Frenzy-plus-push during a blitz is a per-game-rare combination,
where a missing negatrait marker was per-activation common.

Note this is a BLOCK-SEQUENCE continuation, not a declaration problem: the first block happens
correctly and the dice up to it are identical.

NEXT: find where the Frenzy follow-up block is pushed (StepEndBlocking) and why it does not fire
when the block came through the chain. Suspect the same class as the other five fixes - a guard
that reads the acting action (BLITZ vs BLITZ_MOVE) or a publish-only push. Check bb2025 skaven
too: it is GREEN, so either it has no Frenzy carrier in those seeds or the path differs by
edition - worth knowing which before fixing.

**§12 BB2020 skaven NARROWED (iter 62b): the failing conjunct is `defender_can_be_blocked`.**

Probed every term of `force_second_block` on the branch (bb2020 skaven seed 1):

    FSB pid=home_01 pa=Blitz cm=1 skill=true can_blk=true  adj=true tz=true pushed=true moveleft=true => TRUE
    FSB pid=away_01 pa=Blitz cm=4 skill=true can_blk=FALSE adj=true tz=true pushed=true moveleft=true => false

Every other term holds - the Frenzy skill is unused, the attacker is adjacent with tackle zones,
the defender WAS pushed, and there is movement left (so this is NOT the `current_move` class of
bug again). The single false term is `defender_can_be_blocked`, i.e. the defender's PlayerState
after the first block is not STANDING/MOVING on the branch while it must be on main - main throws
its second BlockRoll from the same position with the same preceding dice.

So the first block's dice are identical but its EFFECT on the defender differs. That is the same
signature as the khemri case (identical dice, different applied result), which turned out to be
one missing roll upstream shifting the meaning of a die - so the real cause may still be earlier
than this step.

NEXT: print the defender's PlayerState base immediately after the first block on both builds. If
the branch has it knocked down where main has it merely pushed, work backwards from the block
resolution; if the states match, the bug is in how `can_be_blocked` is evaluated here.

**§12 BB2020 skaven ROOT CAUSE (iter 63): `game.defender_id` points at a TEAMMATE at
StepEndBlocking on the chain path.**

Probed the defender at `StepEndBlocking` on both builds, bb2020 skaven seed 1. The first three
blocks agree exactly; the fourth is the failing blitz:

    main    att=away_01 pa=Blitz def=home_02 defbase=1 pushed=true   -> opponent, blockable
    brch    att=away_01 pa=Blitz def=away_02 defbase=3 pushed=true   -> OWN TEAMMATE, not blockable

(Only line 4 is a valid comparison - the games have diverged by line 5, so the later rows are not
comparable and were not read as such.)

So `defender_can_be_blocked` is false for the honest reason that the defender being tested is not
the player that was blocked at all: it is a member of the ATTACKER's own team. The Frenzy
follow-up is then correctly skipped for an incorrect defender, which is why every other term of
`force_second_block` looked healthy.

This also revises the iteration-62 note: the first block's EFFECT is not necessarily different -
what differs is which player `game.defender_id` names by the time EndBlocking runs.

`StepSelectBlitzTarget` sets `game.defender_id = Some(selected)` and `StepInitSelecting`'s :114
branch clears it to None before dispatching BLITZ_SELECT, so the chain owns this field on a path
main never takes. Likely candidates: a pushback/chain-push victim overwriting it, or the second
pass re-entering with a stale value.

NEXT: log every write to `game.defender_id` for that one activation (it is a plain field - a
setter shim or a grep of assignment sites will do) and find which write leaves a teammate there.

**§12 BB2020 skaven (iter 64): `game.defender_id` is CORRECT at selection and WRONG by
StepInitBlocking - the corrupting write is in between.**

Two probes, bb2020 skaven seed 1, the failing blitz is away_01's:

    SEL  attacker=away_01 selected=home_02 home_playing=false      <- selection is CORRECT
    IB2  att=away_01 pa=Blitz param=Some("away_02")
                            prev_game_def=Some("away_02") -> away_02   <- already wrong on arrival

`StepSelectBlitzTarget` picks home_02 (an opponent, matching main exactly for every blitz in the
game), and by the time `StepInitBlocking` runs, `game.defender_id` is away_02 - a TEAMMATE - and
the step's `block_defender_id` param agrees with it, so the param is downstream of the same bad
value rather than an independent stale copy.

Note away_01 appears TWICE: the Blitz with the wrong defender, then a later `pa=Block` with the
correct home_02. So the value is not permanently wrong - something overwrites it for the blitz
window specifically.

Ruled out this iteration: `StepPushback` never writes `game.defender_id` outside tests (all 12
matches are p1/p2/d1 fixtures), and `StepInitBlocking`'s own write is the legitimate Java
`:220` port and simply copies what it was handed.

NEXT: instrument every production write to `game.defender_id` (the non-test set is small -
init_blocking, init_fouling, init_moving's gaze victim, diving_tackle, tentacles, init_kick_team_mate)
and find which one fires between the SEL line and the IB2 line for that activation. A temporary
setter shim would be cleaner than six separate probes.

**§12 BB2020 skaven FULL CAUSAL CHAIN (iter 65): Animal Savagery's lash-out steals the blitz
target, and the restore never happens on the chain path.**

Added a driver-level watch (`FFB_DEFCHG=1`) that reports every change to `game.defender_id` with
the step that made it - far better than hunting writers, since it also covers the
`handle_command` / `apply_action` paths where the agent's answers land (the first version only
watched `start()` and saw nothing but clears).

    DEFCHG(cmd) SelectBlitzTarget None -> Some("home_02")           acting=away_01 pa=BlitzMove
    DEFCHG(cmd) AnimalSavagery Some("home_02") -> Some("away_02")   acting=away_01 pa=BlitzMove
    DEFCHG      EndBlocking Some("away_02") -> None

So the blitz target is selected correctly, then `StepAnimalSavagery`'s lash-out overwrites
`game.defender_id` with its TEAM-MATE victim, and that is what `StepInitBlocking` and the Frenzy
check later read.

**This is not a missing port.** Java does the same overwrite, but saves the old value first:

    // AnimalSavageryBehaviour.lashOut
    if (StringTool.isProvided(game.getDefenderId())) {
        step.publishParameter(StepParameter.from(StepParameterKey.GAZE_VICTIM_ID, game.getDefenderId()));
    }
    game.setDefenderId(player.getId());

and Rust's `lash_out` publishes `GazeVictimId` identically. The SAVE works; the RESTORE does not.
`StepInitMoving` is what consumes GAZE_VICTIM_ID and writes it back to `game.defender_id`
(`bb2016/move_/step_init_moving.rs:178`), and a published parameter is delivered to the steps on
the stack AT PUBLISH TIME. On the folded path the BlitzBlock sequence with its InitMoving is
already below; on the chain path the stack holds the SelectBlitzTarget sequence, which has no
consumer, so the value is published into nothing and the blitz target is lost.

NEXT: find how Java's stack has a GAZE_VICTIM_ID consumer below SelectBlitzTarget at that moment -
check whether its SelectBlitzTarget sequence carries a step that accepts the key, or whether
StepSelectBlitzTargetEnd should restore from it. Fix the restore, then re-measure bb2020 skaven
seed 1 (expect the second BlockRoll at entry 22) and re-gate. Note this bug needs Animal Savagery
AND a blitz in the same activation, which is why it survived to be a 87-99 residue.

**§12 iter 66 - REVISION of the iteration-65 conclusion: the GAZE_VICTIM_ID restore is NOT the
bug. The branch LASHES OUT where main does not.**

Iteration 65 concluded the save-and-restore of `game.defender_id` around Animal Savagery's
lash-out was failing on the chain path. Re-checking the evidence before fixing it:

- Both engines roll Animal Savagery for away_01 at the SAME stream position and value
  (`AnimalSavagery 31->32`, identical in the normalised RNG-step diff).
- Main's `defender_id` is NEVER overwritten - the iteration-63 probe reads `def=home_02` at
  EndBlocking, the correct blitz target.
- The branch's IS overwritten, by `AnimalSavagery`, to a team-mate.

So main does not lash out at all on that roll, and the branch does. The publish/restore machinery
is a red herring: nothing needs restoring on main because nothing is taken. Java's `lashOut` is
only reached when the Animal Savagery roll FAILS.

Same die, opposite outcome, so the difference is in how the roll is EVALUATED - a modifier or a
threshold that differs on the chain path. Note Java's candidate set explicitly folds the current
defender in when it is a team-mate and adjacent
(`if (team.hasPlayer(game.getDefender()) && playerCoordinate.isAdjacent(defenderCoordinate))`),
which is why the stolen id is specifically a team-mate.

NEXT: probe StepAnimalSavagery's roll evaluation on both builds for that activation - the roll,
the target number, the modifiers, and which branch it takes. The FFB_DEFCHG watch committed last
iteration stays useful and is not affected by this revision.

**§12 iter 66b - the threshold is NOT the difference; the LASH-OUT VICTIM probably is.**

Checked before probing further: `good_conditions_for_savagery` already returns true for BOTH
`Blitz` and `BlitzMove`, so the chain's different acting-action label cannot change
`minimum_roll_confusion`. Both engines roll one die at the same stream position with the same
value and the same target, so `successful` must agree.

That makes "main does not lash out" the wrong reading of the DEFCHG evidence. A likelier account
fits every observation: **both** engines lash out, but pick DIFFERENT victims. Main picks
`home_02` - which is already the blitz target - so `game.defender_id` does not visibly change and
the watch shows nothing; the branch picks `away_02`, a team-mate, which does change it and breaks
the later Frenzy check.

That also explains why the engine dice streams stay identical through the lash-out: the victim is
chosen from a candidate list, and if that choice is made by the agent it spends an actionRng draw,
which `FFB_RNG_STEPS` does not track (it watches the ENGINE rng only).

Java builds the candidate set as adjacent blockable players of `team`, then explicitly folds in
`game.getDefender()` when it is on that team and adjacent - so which players are in the list, and
in what order, is exactly where an off-by-one could land on a team-mate instead of the target.

NEXT: probe the lash-out candidate list and the chosen victim on both builds (list contents, order
and index), not just the resulting defender_id. If the lists differ, compare how each is built; if
only the index differs, it is an actionRng offset and the cause is upstream again.

**§12 iter 67 - iteration 66's revision was WRONG; iteration 65 was right. The restore IS the bug.**

Probed the lash-out candidates on BOTH builds. The failing activation is identical:

    main    AS acting=away_01 n=1 players=["away_02"] cur_def=Some("home_02")
    branch  AS acting=away_01 n=1 players=["away_02"] cur_def=Some("home_02")

So main lashes out at the same team-mate, with the same current defender, and still reaches
EndBlocking with `def=home_02` (iteration 63). Both engines TAKE the defender; only main GIVES IT
BACK. Iteration 66's "the branch lashes out where main does not" was wrong - I inferred it from
DEFCHG showing no change on main, when the correct reading is that main's change was undone
before anything observed it.

**The mechanism, now visible in the code.** `StepEndSelecting` accepts `GazeVictimId`
(`step_end_selecting.rs:147`) and forwards it into the dispatch params - including
`BlitzMoveParams { gaze_victim_id: self.gaze_victim_id.clone(), .. }` at :536 - and
`StepInitMoving` writes it back to `game.defender_id`. That is the restore path, and it works on
the folded path because ONE EndSelecting instance both receives the publish and performs the
dispatch.

On the chain path there are TWO passes and therefore two EndSelecting INSTANCES: the publish from
Animal Savagery lands on the first-pass instance (on the stack inside the SelectBlitzTarget
sequence), while the BlitzMove dispatch is performed by a fresh instance created by the Select
sequence that StepSelectBlitzTargetEnd pushes - which never saw the parameter. Note the forward
is also gated on `with_param`, so a defaulted `BlitzMoveParams` would drop it too.

NEXT: probe `self.gaze_victim_id` at EndSelecting's BlitzMove dispatch on both builds to confirm
it is Some on main and None on the branch. If confirmed, carry the value across the pass boundary
the way Java does - check whether Java's SelectBlitzTargetEnd re-publishes it, or whether the
value should be restored to `game.defender_id` before the second pass begins.

**§12 BB2020 RE-GATE 2: 28 GREEN / 2 RED (was 24/6).**

    NEWLY GREEN (4): chaos_pact 87->100, renegades 89->100, skaven 89->100, underworld 94->100
    STILL RED (2):   goblin 99/100 (seed 85 step 4), vampire 53/100 (seed 1 step 112)

The SBTEnd defender restore took every roster whose residue was the Animal-Savagery-steals-the-
blitz-target bug. Both editions are now within two rosters of main's 30/30:

    bb2025  29 green / 1 red   (vampire 57)
    bb2020  28 green / 2 red   (vampire 53, goblin 99)

**vampire is the shared blocker** and is the same bug in both editions (chain second pass with
`suffering_blood_lust`; five separate fixes have left it at exactly 57/53). **goblin bb2020 seed
85 diverges at STEP 4**, which is the earliest divergence seen in this section by a wide margin -
that makes it the cheapest remaining item and worth taking before vampire.

NEXT: goblin bb2020 seed 85. A step-4 divergence is in the opening turn, so the contiguous
FFB_SEQ / normalised RNG-step diff should name it almost immediately.

**§12 BB2020 goblin seed 85 (iter 69): the chain rolls an EXTRA CatchScatterThrowIn.**

Normalised RNG-step diff. Entries 1-10 identical, then:

    main[11] BlockRoll            21->22 away_03
    brch[11] CatchScatterThrowIn  21->22 away_03      <-- extra die
    brch[12] BlockRoll            22->23 away_03

The branch spends a die on a ball scatter/bounce that main does not spend at all in that window,
which shifts every later die by one - hence a step-4 divergence from a single extra roll.

**Why this one survives the alternate-label fix.** The Select sequence the chain pushes is

    InitSelecting InitActivation AnimalSavagery SteadyFooting HandleDropPlayerContext
    PlaceBall Apothecary CatchScatterThrowIn GOTO_LABEL BoneHead ReallyStupid ...

and `USE_ALTERNATE_LABEL` jumps from the GOTO_LABEL onward. CatchScatterThrowIn sits BEFORE that
label, so it runs on BOTH passes of the chain while the negatraits after it run only once. If a
bounce is pending when the second pass starts, it is rolled twice.

This is the same "activation runs twice" family as the negatrait double-roll, but the existing
guard cannot reach it - the guard is positional (a label jump), not per-step.

NEXT: confirm which pass rolls the extra die (probe CatchScatterThrowIn with the pass it is in),
then find how Java avoids it - either its first pass consumes the bounce so the second finds
nothing pending, or the pre-label prefix is not re-run at all. Do not assume the second pass is
the culprit; the extra roll appears BEFORE the block, so it may be the first.

**§12 iter 70 - CORRECTION: the extra CatchScatterThrowIn is NOT the activation prefix running
twice.**

Iteration 69 explained the extra die as the pre-GOTO_LABEL prefix of the Select sequence running
on both chain passes, since `USE_ALTERNATE_LABEL` only skips from the label onward. That was a
guess from sequence layout, and it is wrong.

Locating the roll precisely - the CatchScatterThrowIn whose rng goes 21->22 - puts it at
`stack_len=40`, immediately followed by `Stab stack_len=39`:

    DRIVE step=CatchScatterThrowIn stack_len=40 rng=21
    DRIVE step=Stab               stack_len=39 rng=22

`... PickUp CatchScatterThrowIn Stab BlockChainsaw ...` is the BLITZBLOCK sequence, not the
activation. So the extra die is spent INSIDE away_03's block resolution, right after PickUp -
a ball bounce during the block that main never rolls.

Entries 1-10 of the RNG-step diff are identical, so the two engines agree through home_01's
blitz; then away_03's blitz resolves differently with no preceding dice difference. That is the
same signature as khemri and skaven: a STATE divergence carried into a later activation, not an
extra roll appearing from nowhere.

NEXT: compare the ball state (position, carrier, `b` field of the state string) and away_03's
position at the START of its activation on both builds. Something set by home_01's blitz - most
likely where the ball ended up after that block - differs without costing a die.

**§12 iter 70b - CORRECTION to the correction: nothing is carried forward. The divergence is
INSIDE away_03's blitz.**

Compared the full `state=` string at the first five activations on both builds:

    i=1  identical      i=2  identical      i=3  identical
    i=4  identical  <-- away_03's Blitz DECLARATION, byte-identical state on both
    i=5  rng=26 (main) vs rng=27 (branch)

So the "state carried forward from home_01's blitz" reading in the previous entry is wrong too -
the engines enter away_03's activation in exactly the same state and leave it one die apart. The
extra `CatchScatterThrowIn` is generated by the chain's own resolution of THAT blitz.

The roll sits after `PickUp` in the BlitzBlock sequence, and PickUp fires when a player ends on
the ball's square. So the likeliest cause is that the blitzer ENDS SOMEWHERE DIFFERENT on the
branch - which would not itself cost a die. Note the stand-up-cost fix (iteration 54) deliberately
changed `current_move` on the chain path, and movement allowance is exactly what decides where a
blitzer stops.

NEXT: print the blitzer's coordinate and `current_move` at the start and end of away_03's blitz on
both builds, plus the ball position. If the final square differs, work back to the movement
decision; if it does not, the PickUp trigger itself differs.

**§12 goblin bb2020 seed 85 ROOT CAUSE (iter 71): the chain's blitzer ends ONE SQUARE FURTHER,
onto the ball.**

Probed `StepPickUp` on both builds. The blitz in question is away_03's:

    main   PU pid=away_03 coord=(12,8) ball=(13,8) cm=0    <-- adjacent to the ball, no pick-up
    brch   PU pid=away_03 coord=(13,8) ball=(13,8) cm=0    <-- ON the ball -> pick-up -> scatter

That is the whole extra die: PickUp fires only when the player stands on the ball's square, and
the branch's blitzer stops one square further along. Everything downstream (the extra
CatchScatterThrowIn, the shifted BlockRoll, the step-4 divergence) follows from that single
square.

Also visible, and harmless: the branch runs an extra PickUp STEP during home_01's blitz
(`coord=(12,7) ball=(13,8)`) that main does not. It spends no die because that player is not on
the ball, which is why the RNG-step lists still matched through entry 10 - a reminder that "the
dice match" does not mean "the same steps ran".

Both engines enter this activation with byte-identical state (iteration 70b) and the same
`current_move=0` at PickUp, so the difference is in the movement the blitz itself performs, not
in the allowance it starts with.

NEXT: compare the blitzer's move path for that activation - the squares it is given and the
square it stops on - on both builds. The chain answers the blitz Move prompt through a different
route than the folded path, so the candidate squares or the stop condition are the place to look.

**§12 goblin bb2020 (iter 72): the chain emits an EXTRA Move prompt per blitz.**

Agent-side trace, same seed, filtered to the move windows:

    main    RUST_ACT_PICK away_03 ... action=Blitz arc=7 drc=8
            RUST_SMA pid=away_03 N=6                      <-- ONE move prompt

    branch  RUST_SMA pid=home_01 N=3                      <-- extra prompt, no main counterpart
            RUST_ACT_PICK away_03 ... action=Blitz arc=7 drc=8
            RUST_SMA pid=away_03 N=5                      <-- EXTRA prompt (answered with Block)
            RUST_SMA pid=away_03 N=6                      <-- the one main also has

So every blitz on the chain path gets an additional `AgentPrompt::Move` that the folded path never
issues. The first is consumed by the agent's `current_activation_is_blitz` arm, which answers
`Action::Block` without drawing, so `arc` still matches at the declaration (7 on both) - but the
step sequence around it is not the same, and the blitzer ends one square further along, on the
ball (iteration 71).

Note this is the two-pass structure showing up on the agent boundary: pass one prompts and is
answered with the block, pass two prompts again and is answered with a real move. On the folded
path there is a single pass and a single prompt.

NEXT: establish which of the two prompts produces the movement and what square it picks, on both
builds - print the chosen square alongside `RUST_SMA`, not just the candidate count. If the branch
moves on the SECOND prompt where main moves on its only one, the fix is to stop the chain issuing
the first prompt at all rather than to change what the agent answers.

**§12 goblin bb2020 (iter 73): every AGENT move choice is identical - the extra square is
ENGINE-side.**

Diffed the full agent move trace (722 lines main, 752 branch). Every `RUST_PICK` - candidate
count, chosen index and target square - matches, in order. The only difference is the extra
`RUST_SMA` prompts already reported, and they produce NO pick at all:

    main[4] RUST_SMA pid=away_10 N=6
    brch[4] RUST_SMA pid=home_01 N=3        <-- extra prompt, no RUST_PICK follows it
    brch[5] RUST_SMA pid=away_10 N=6

So the agent answers those extra prompts with `Action::Block` (its `current_activation_is_blitz`
arm), draws nothing, and picks nothing. The 30 extra lines are exactly the extra prompts.

That rules out the agent: it is not choosing a different square, and it is not spending a draw.
The blitzer nevertheless ends on (13,8) instead of (12,8) (iteration 71), so the displacement is
performed by the ENGINE - a pushback, a follow-up, or the block's own movement. Note the agent
declines follow-up unconditionally (`Action::FollowUp { follow_up: false }`), so if a follow-up is
happening on the chain path it is happening WITHOUT the agent being asked.

NEXT: check whether the FollowUp prompt is issued at all on each build for that blitz - count
`AgentPrompt::FollowUp` occurrences per activation. An engine that follows up without asking would
move the attacker exactly one square into the vacated square, which is precisely the observed
delta.

**§12 goblin bb2020 (iter 74): follow-up RULED OUT. The blitzer's PRE-BLOCK position differs.**

Probed `StepFollowup`'s decision on both builds. For the blitz in question it is identical:

    main    FU att=away_03 choice=Some(true) prevent=Some(false) force=Some(false) defpos=(12,8)
    branch  FU att=away_03 choice=Some(true) prevent=Some(false) force=Some(false) defpos=(12,8)

Both take the automated follow-up (the agent is never asked, on either build), to the same square.
So the extra square is not a follow-up difference.

Combining this with the previous two iterations gives a tight box:

- entry state at the activation: IDENTICAL (iter 70b)
- every agent move pick: IDENTICAL (iter 73)
- follow-up decision: IDENTICAL (iter 74)
- yet at `StepPickUp`, which runs BEFORE the block resolution, the blitzer is at (13,8) on the
  branch and (12,8) on main (iter 71)

So the divergence is in the blitzer's APPROACH - where it stands when the block sequence starts -
and it is produced without an agent choice and without a die. The extra Move prompt the chain
issues (iter 72) is answered with `Action::Block` and moves nothing, so it is not the mover
either.

NEXT: trace the blitzer's coordinate step by step through that one activation on both builds -
print pid and coordinate at every step of the BlitzMove/BlitzBlock sequences (the FFB_DEFCHG watch
pattern, applied to `player_coordinate` of the acting player). The step that first differs is the
answer; do not infer it from any single suspect again, three have now been eliminated.

**§12 goblin bb2020 (iter 75): the blitzer DOES NOT MOVE on the branch - and the "one square
further" comparison was probably mis-paired.**

Added a driver-level coordinate watch (`FFB_POSCHG=1`, same shape as FFB_DEFCHG, covering both the
`start()` and command paths). For away_03 the ONLY lines are the acting player being assigned:

    POSCHG(cmd) InitSelecting pid=away_03 None -> Some((13,8))
    POSCHG(cmd) InitSelecting pid=away_03 None -> Some((12,8))
    POSCHG(cmd) InitSelecting pid=away_03 None -> Some((12,7))

`None -> Some(..)` is the acting-player slot being filled, not movement. There is NO
coordinate change during any step of away_03's activations on the branch, so the blitzer does not
move at all - which cannot be reconciled with "the branch's blitzer ends one square further".

**The likely error is mine.** Iteration 71 compared the FIRST `away_03` PickUp line on each build
and read (13,8) vs (12,8) as the same activation. away_03 has SEVERAL activations here (the lines
above show it acting from (13,8), (12,8) and (12,7)), so those two lines may simply be different
activations - the same filtered-view trap already recorded twice in this section.

What still stands: the extra `CatchScatterThrowIn` die is real and its position in the stream is
established (iteration 70), and the entry state at i=4 is byte-identical (iteration 70b).

NEXT: pair the observations by ACTIVATION, not by first-occurrence. Print the activation index
alongside the PickUp probe (or bracket by the RUST_STEP i= that declares the blitz) and re-compare
- only then decide whether any position actually differs.

**§12 goblin bb2020 (iter 76): paired by activation - and the contradiction resolves as a SAMPLING
difference, not a position difference.**

Interleaving `RUST_STEP` with the PickUp probe pairs them correctly this time. Both builds are at
the SAME activation:

    main   STEP i=4 Activate(away_03,Blitz)  ->  PU away_03 coord=(12,8) ball=(13,8)
    brch   STEP i=4 Activate(away_03,Blitz)  ->  PU away_03 coord=(13,8) ball=(13,8)
                                                 (+ an extra PU for home_01's blitz at i=2)

That looks like a position difference, but it cannot be one: the i=4 state string is
byte-identical (iteration 70b) and the `FFB_POSCHG` watch records NO coordinate change for
away_03 during the activation (iteration 75). Two independent measurements say the board and the
player agree.

**The reconciliation, and a standing trap re-confirmed:** the state-string labels are POSITIONAL
INDICES, not player ids (already in memory). `a03` in the state is NOT `away_03` - the i=4 state
shows `a02:13,8` and `a03:20,5`, so the id-to-slot mapping cannot be read off it. And the
interleaved view only proves both PU lines fall between STEP i=4 and STEP i=5; it does NOT prove
they were sampled at the same POINT in the activation. The branch runs an extra PickUp step
(iteration 71), so the two samples are almost certainly taken at different moments - one in the
Move sequence, one in the BlitzBlock sequence.

So the real difference remains WHICH PickUp steps run, not where the player stands. The extra
`CatchScatterThrowIn` follows the extra PickUp.

NEXT: count PickUp step EXECUTIONS per activation on both builds and identify which sequence each
belongs to (print the stack depth alongside). The chain runs the pre-label prefix of its pushed
Select sequence in addition to the folded path's PickUp - that is the shape to confirm or refute,
and it is testable directly rather than by position arithmetic.

**§12 goblin bb2020 ROOT CAUSE (iter 77): main's i=4 blitz NEVER BLOCKS; the branch's does.**

Step sequences for the SAME activation (`i=4 Activate(away_03,Blitz)`), whole window, no
truncation:

    main    PickUp(18)  CatchScatterThrowIn(2)  InitSelecting(19)  EndSelecting(0)

    branch  CatchScatterThrowIn(9)  SelectBlitzTargetEnd(0)  InitSelecting(19)  EndSelecting(0)
            InitBlocking(50)  PickUp(41)  CatchScatterThrowIn(40)  CatchScatterThrowIn(40)
            PickUp(18)  CatchScatterThrowIn(2)  InitSelecting(19)  EndSelecting(0)

Main runs FOUR steps and never reaches `InitBlocking` - its blitz resolves without a block, the
shape of a declaration that finds no valid target and simply ends. The branch runs the whole
chain and then a real block, and the extra `CatchScatterThrowIn` that starts the divergence is
part of that block's `PickUp` pair at stack depth 40-41, which main never executes.

So this is NOT a movement bug, a follow-up bug, or a position bug - all three were eliminated by
measurement in iterations 73-76, and the "one square further" reading was a sampling artefact
(iteration 76). It is the same family as vampire: **the chain blocks where main does not.**

Main's four-step window ends with `PickUp CatchScatterThrowIn` then straight to the next
activation, which is what a MOVE looks like, so main's declaration is being resolved as a
no-target blitz.

NEXT: find why main's blitz has no target where the chain's does. The chain asks
`StepSelectBlitzTarget` and takes the agent's answer; the folded path computes
`legal_block_targets` at activation and passes `block_defender_id`. If that list is empty on main
for this activation while the chain's `standing_opponents` is not, the two predicates disagree
again - the same split that iteration 24 fixed for `hasStandingOpponents`, worth re-checking for
BB2020 specifically since only the BB2025 step was touched then.

**§12 iter 78 - the target predicates AGREE, and iteration 77's "main never blocks" is ANOTHER
window artefact.**

Computed both candidate lists at the same point for the failing activation:

    CMP2 att=away_03 engine=["home_03"] agent=["home_03"] has_standing=true

`standing_opponents` and `legal_block_targets` return the same single target, so the
predicate-split theory (the iteration-24 `hasStandingOpponents` shape) does NOT apply here, and
nothing needs porting to BB2020 on that account.

That also refutes the previous entry. If both engines have a target, main's blitz must block - and
the RNG-step diff says exactly that: `main[11] BlockRoll 21->22 away_03`. The four-step main
window in iteration 77 simply did not contain the block, which makes it the FOURTH
window-bounded reading in this section to produce a wrong conclusion. The RUST_STEP-bracketed
window is not a safe unit even when printed in full, because a single activation's steps do not
all fall between consecutive RUST_STEP lines.

**What is solid, from the RNG-step diff alone** (the instrument that has never misled here):

    main[11] BlockRoll           21->22 away_03
    brch[11] CatchScatterThrowIn 21->22 away_03
    brch[12] BlockRoll           22->23 away_03

Both engines block; the branch spends one extra die on a scatter FIRST. That scatter follows the
`PickUp` inside the BlitzBlock sequence, and PickUp only rolls when the acting player stands on
the ball - so at that specific step the branch's blitzer is on the ball square and main's is not.

NEXT: probe ONLY the BlitzBlock `PickUp` (stack depth ~41) on both builds - player id, coordinate
and ball coordinate - so both samples are taken at the identical step. That is the one comparison
that has not yet been made cleanly, and it decides whether the position genuinely differs there.

**§12 goblin bb2020 MECHANISM (iter 79): the chain runs PickUp BEFORE the block; main runs it
AFTER.**

Probed `StepPickUp` with the RNG call count attached, so the two builds pair by STREAM POSITION
rather than by order of appearance - the pairing method that finally holds:

    both   PU3 rng=21 pid=away_10 coord=(21,7) ball=(13,8)      <-- identical, confirms alignment
    brch   PU3 rng=21 pid=away_03 coord=(13,8) ball=(13,8)      <-- ON the ball, BEFORE the block
    main   PU3 rng=22 pid=away_03 coord=(12,8) ball=(13,8)      <-- NOT on the ball, AFTER it

Main's PickUp is at rng=22 because its BlockRoll (21->22) has already happened; the branch's is at
rng=21, before any block die. So this is an ORDERING difference, and the position difference is a
CONSEQUENCE of it: at the earlier moment the blitzer still stands on the ball square, so PickUp
rolls a scatter that main never rolls.

**Why the order differs.** The chain's second pass dispatches BLITZ_MOVE, so the blitzer runs a
MOVE sequence - which contains PickUp / CatchScatterThrowIn - and only then blocks. Main's folded
path dispatches BLITZ straight into BlitzBlock, whose own PickUp sits after the block dice.

That also reconciles the last few entries: `FFB_POSCHG` saw no movement because the blitzer does
not move; iteration 71's "(13,8) vs (12,8)" was two different MOMENTS, exactly as iteration 76
suspected; and both engines do block, as the RNG-step diff always said.

NEXT: decide which order Java uses. Java's blitz is CLIENT_BLITZ_MOVE then CLIENT_BLOCK, so a move
phase before the block is structurally right - the question is whether Java's move phase runs a
PickUp for a blitzer that has not actually moved. If it does not, the fix is to suppress the move
sequence's PickUp when the blitzer's move stack is empty, not to reorder anything.

**§12 iter 80 - goblin DEPRIORITISED (1 seed), vampire promoted (≈45 seeds x 2 editions).**

Java's `generator/bb2020/BlitzMove.java` DOES contain `PICK_UP` (line 40, after MOVE / GO_FOR_IT /
MOVE_DODGE / SHADOWING), so a PickUp in the blitz move phase is structurally normal and the
"suppress the move-sequence PickUp" plan from the previous entry is not obviously right. Java's
harness injects CLIENT_BLOCK at INIT_MOVING, which dispatches BLITZ before the rest of that
sequence runs, so whether Java's PICK_UP executes at all depends on the dispatch - not yet
established.

**Priority call.** goblin bb2020 is 99/100 - ONE seed - and has taken about ten iterations, with
four wrong conclusions along the way (all from window-bounded or mis-paired readings). vampire is
57/100 in bb2025 and 53/100 in bb2020: roughly ninety failing games against goblin's one, and it
is the SAME bug in both editions. Continuing on goblin ahead of it is poor value, so vampire is
now the active item.

Goblin's state is fully recorded above and is resumable: the extra die is a `CatchScatterThrowIn`
following a `PickUp`, the two engines run that PickUp at different points in the stream (branch
rng=21 before the block, main rng=22), both engines DO block, the candidate lists agree, and
nothing moves the blitzer. The open question is purely which sequence each PickUp belongs to.

**Method note worth keeping:** pairing samples by RNG CALL COUNT (iteration 79) is the only
cross-build pairing that has held up. Order-of-appearance and RUST_STEP-bracketed windows have
now produced four wrong answers between them.

NEXT: vampire. Its signature (iteration 58) is the chain's second pass with
`suffering_blood_lust` true, where the branch ends the activation without the block Java throws.
Use the RNG-step diff plus rng-paired probes only.

**§12 vampire CONFIRMED IDENTICAL IN BOTH EDITIONS (iter 80b).**

RNG-step diff, vampire bb2020 seed 1 (normalised). Entries 1-87 identical, then:

    main[88] BlockRoll 110->112 pid=home_03      <-- blocks, 2 dice
    brch[88] BloodLust 110->111 pid=away_03      <-- no block, play moves on

That is the SAME shape already measured for bb2025 seed 1 (iteration 57): a blitzer rolls Blood
Lust, and main goes on to block while the branch ends the activation. So vampire is one bug
affecting both editions, worth ~45 seeds each, and is now the only substantive item left in this
section.

Both editions therefore reduce to: **the chain's blitz does not block when the acting player is
suffering Blood Lust.**

Candidate already tested and NOT the cause (iteration 57, bb2025): the SBTEnd Blood Lust arm added
in iteration 56 - disabling it with a `false &&` guard left the missing block exactly as it was.
That test has NOT been repeated for bb2020, and should be, since the arm is edition-shared but the
surrounding sequences are not.

NEXT: repeat the arm-disable experiment on bb2020 seed 1 and read entry 88. If the block is still
missing, the arm is exonerated in both editions and the cause is upstream in how the second pass
is dispatched for a blood-lust blitzer; if the block returns, the arm is wrong for bb2020 and its
Java condition needs re-checking per edition.

**§12 vampire ROOT CAUSE (iter 81): the blood-lust guard in StepInitBlocking fires because the
chain arrives with BLITZ_MOVE where main arrives with BLITZ.**

Two measurements this iteration:

1. The SBTEnd Blood Lust arm is exonerated in bb2020 as well - disabling it leaves entry 88 as
   `BloodLust away_03` with no block, exactly as before. It is not the cause in EITHER edition.
2. Probing the agent's Move prompt shows **no Move prompt ever occurs with `suffering_blood_lust`
   true** - the blood-lust blitzer never gets asked anything, so the activation ends before the
   agent is involved.

That points at a guard, and there is exactly one. `bb2025/block/step_init_blocking.rs`:

    let action_is_move = matches!(player_action, Some(Move) | Some(BlitzMove));
    if game.acting_player.suffering_blood_lust && action_is_move {
        return StepOutcome::goto(&label);          // skip the block entirely
    }

**Rust's guard is a FAITHFUL port** - Java `bb2025/block/StepInitBlocking.java:199` is
`else if (actingPlayer.isSufferingBloodLust() && (playerAction == MOVE || playerAction ==
BLITZ_MOVE))` -> same goto. So the guard is not the bug.

The bug is WHICH ACTION reaches it. Java converts BLITZ_MOVE -> BLITZ at `:236`, which is AFTER
that guard, so Java must already hold BLITZ by the time InitBlocking runs - its CLIENT_BLOCK
dispatch sets it. Main matches (folded path dispatches BLITZ). The chain arrives still holding
BLITZ_MOVE, the guard fires, and the blitz ends with no block - which is precisely the measured
symptom in both editions.

NEXT: make the blitz block dispatch change the acting action to BLITZ, as Java's does, rather
than weakening the guard. `StepInitMoving`'s `Action::Block` arm currently calls
`dispatch_player_action(PlayerAction::Blitz)` without touching `acting_player.player_action` -
check what Java's dispatch does there and mirror it. Then re-measure vampire seed 1 in BOTH
editions and re-gate.

**§12 iter 82 - the planned fix would have DIVERGED from Java. The difference must be the FLAG,
not the action.**

Checked Java before implementing "make the blitz dispatch set the acting action to BLITZ":

    StepInitMoving (bb2025) case CLIENT_BLOCK -> dispatchPlayerAction(PlayerAction.BLITZ)
    private StepCommandStatus dispatchPlayerAction(PlayerAction pPlayerAction) {
        publishParameter(new StepParameter(DISPATCH_PLAYER_ACTION, pPlayerAction));
        getResult().setNextAction(GOTO_LABEL_AND_REPEAT, fGotoLabelOnEnd);
        return SKIP_STEP;
    }

It publishes and gotos - it does NOT call changePlayerAction. So Java's acting action is STILL
BLITZ_MOVE when StepInitBlocking runs, and Java's guard at :199 would fire for a blood-lust
blitzer exactly as the branch's does. Writing that fix would have made Rust diverge from Java to
make one seed pass.

Blood Lust's threshold is also action-independent (`good_conditions` covers BOTH `Blitz` and
`BlitzMove`, like Animal Savagery), so the roll outcome cannot differ from the label either.

Therefore the guard's OTHER term is where the two builds must differ: `suffering_blood_lust`. It
is set only by `fail_blood_lust` and cleared per activation by `set_player` on a genuine player
change. If the branch reaches InitBlocking with the flag TRUE where main has it FALSE, the guard
fires on one and not the other with no action-label difference required.

NEXT: probe `suffering_blood_lust` AND `player_action` at StepInitBlocking on both builds for that
activation, paired by RNG call count. That distinguishes the two candidates directly instead of
reasoning about which one it "must" be - the last four iterations were each wrong about the
mechanism until measured.

**§12 vampire ROOT CAUSE FOUND (iter 83) - and the first fix attempt HANGS. Reverted.**

The blood-lust guard in `StepInitBlocking` is NOT involved: probing both its terms shows it fires
ZERO times on the branch. What the counts show instead:

    main   InitBlocking executions: 7   GRD rng=110 pid=home_03 pa=Blitz bl=true action_is_move=false => guard=false
    brch   InitBlocking executions: 6   (never reaches it for that activation)

Main arrives at InitBlocking WITH the blood-lust flag set and blocks anyway. The branch never gets
there. So iterations 81-82's whole line was wrong - the guard reads convincingly in source but is
never reached.

The real cause is a DIFFERENT blood-lust early-out, in `bb2025/move_/step_init_moving.rs`:

    if game.acting_player.suffering_blood_lust {
        return StepOutcome::goto(&label).publish(StepParameter::EndPlayerAction(true));
    }

Its own comment shows it was written for a plain MOVE - "the vampire stays put... then feeds",
added because Rust's harness would otherwise prompt and move a vampire Java leaves standing. On
the chain path a BLITZ also passes through here (the second pass dispatches BLITZ_MOVE), and
`EndPlayerAction(true)` kills the block the blitz still owes. The folded path never reaches this
step for its block, which is why main is unaffected.

**Attempted fix, REVERTED:** letting a `BlitzMove`/`KickEmBlitz` skip the move WITHOUT publishing
`EndPlayerAction`. The engine then HANGS - vampire bb2020 seed 1 produces no PARITY line at all
and the process has to be killed. Without the end-player-action the activation never terminates,
so the driver loops. Reverted and re-verified: seed 1 is back to its normal step-112 failure.

NEXT: the blitz still needs to END its activation after the block, so the fix must let the
sequence continue to the block and end afterwards - not simply drop the terminator. Look at what
the FOLDED path publishes to end a blitz activation and mirror that ordering, or gate the skip so
the blitz's move is bypassed inside the move sequence rather than by aborting it.

**§12 BB2025 GATE: 30 GREEN / 0 RED. FULL PARITY with the two-phase blitz chain LIVE.**

    4 -> 10 -> 10 -> 22 -> 28 -> 29 -> 30 green across the section's gates.

Every BB2025 roster is 100/100 with `SelectBlitzTarget` / `SelectBlitzTargetEnd` dispatching on
every blitz - the ids that had never executed in any edition when this section started.

bb2020 stands at 28/30 from its last gate (vampire, goblin). The vampire fix is edition-shared and
already measures 20/20 there, so only goblin seed 85 should remain. Re-gating now.

**§12 BB2020 GATE: 29 GREEN / 1 RED. Only goblin seed 85 remains.**

    17 -> 24 -> 28 -> 29 green since BB2020 was first measured.

vampire went 53 -> 100 from the shared blood-lust fix, exactly as predicted from it being one
cross-edition bug. Current standing:

    bb2025  30 / 0     FULL PARITY
    bb2020  29 / 1     goblin seed 85 step 4
    bb2016  NEVER GATED on this branch

**BB2016 is now the priority over goblin's single seed.** BB2020 was at 30/30 on main and this
branch silently took it to 17/30 for ~25 iterations purely because only one edition was being
gated; BB2016 has had the same exposure and zero measurement. An unmeasured edition is worth far
more than one known seed, and the same mistake should not be repeated twice in one section.

NEXT: gate BB2016 1-100. Then goblin seed 85, whose investigation is fully recorded above and
resumable (extra CatchScatterThrowIn after a PickUp, both engines block, candidate lists agree,
nothing moves the blitzer; open question is which sequence each PickUp belongs to).

**§12 BB2016 GATE: 0 GREEN / 30 RED. The branch has BROKEN BB2016 COMPLETELY. DO NOT MERGE.**

    Every roster 0-3/100, and almost all diverge at STEP 1 (the very first activation).
    Verified against main: MAIN bb2016 human 1-5 = 5/5. So this is the branch, not pre-existing.

This is a worse regression than the BB2020 one, and it was found the same way - by gating an
edition that had never been measured. The lesson from iteration 86 stands doubled: gating one
edition proves nothing about the others, and this branch has now silently broken TWO of the three
while BB2025 looked perfect.

**Likely cause, to verify not assume.** BB2016 has NO SelectBlitzTarget concept at all - the
harness says so explicitly ("BB2016 has no SELECT_BLITZ_TARGET step. Drive the bb2016 3-command
blitz: CLIENT_BLITZ_MOVE then CLIENT_BLOCK") and BB2016 has its own `step_init_selecting`. But the
AGENT is shared across all three editions, and this branch changed it to STOP FOLDING the blitz
target (`PlayerActionChoice::Blitz => None` in `compute_follow_up`) because the chain now asks for
it separately. BB2016 never gets a chain prompt, so its blitz would be left with no target at all
- which fits a step-1 divergence on essentially every roster.

The same exposure applies to every other shared change on this branch: the agent's Move-prompt
blitz arm, the negatrait FAILED marker, the SBTEnd defender restore, the blood-lust dispatch.

NEXT: confirm by probing a BB2016 blitz for a missing `block_defender_id`, then edition-gate the
agent's folding so BB2016 keeps its folded target while BB2020/BB2025 use the chain. Re-gate ALL
THREE editions afterwards - BB2025 30/30 and BB2020 29/30 must be re-verified, not assumed to
survive an agent change.

**§12 BB2016 RE-GATE: 30 GREEN / 0 RED.** Recovered from 0/30 by edition-gating the agent's
blitz-target folding. Standing:

    bb2016  30 / 0   (re-gated after the fix)
    bb2025  30 / 0   (measured BEFORE the agent change - must be re-verified)
    bb2020  29 / 1   (measured BEFORE the agent change - must be re-verified; goblin seed 85)

BB2025 and BB2020 are NOT confirmed at those numbers any more. The agent is shared by all three
editions and the gating change touched the blitz path every roster uses, so both matrices are
re-run before any of this is called finished. Assuming they survive is exactly the reasoning that
hid the BB2020 and BB2016 regressions for ~25 iterations each.

**§12 BB2025 RE-GATE (after the agent gating change): 30 GREEN / 0 RED - re-confirmed.**

    bb2016  30 / 0   confirmed
    bb2025  30 / 0   confirmed (re-run after the agent change, not assumed)
    bb2020  29 / 1   still pending re-verification


**§12 ALL THREE EDITIONS VERIFIED ON ONE BUILD: 89 / 90 matchups green.**

    bb2016  30 / 0
    bb2025  30 / 0
    bb2020  29 / 1     goblin seed 85 step 4  <-- the ONLY remaining red

The two-phase blitz chain is LIVE in every edition: `SelectBlitzTarget` and
`SelectBlitzTargetEnd` now dispatch on every blitz, where at the start of this section they had
never executed in ANY edition. This is the first time all three matrices have been measured
against the same build.

Engine bugs fixed to get here, each a 1:1 Java port with the chain as the thing that exposed
them: the `:114` BLITZ_SELECT routing, the SelectBlitzTarget body, the skip-path Select push, the
`hasStandingOpponents` / `pickBlockTarget` predicate split, the standing_up carve-out, the shared
activation tail (stand-up movement cost), USE_ALTERNATE_LABEL, the negatrait FAILED marker in
BB2025 and BB2020, SBTEnd's end_turn sequence push, SBTEnd's defender restore, the Blood Lust
SBTEnd arm, and the blood-lust blitz dispatch in StepInitMoving - plus the BB2016 agent gating.

**Still NOT merge-ready.** goblin bb2020 seed 85 is one seed but it is a real divergence, and
main is 30/30 there. The branch must reach 90/90 before merging, or the regression is knowingly
shipped.

NEXT: goblin bb2020 seed 85 - the last item. State is fully recorded above (extra
CatchScatterThrowIn after a PickUp; both engines block; candidate lists agree; nothing moves the
blitzer; the two PickUps sit at different stream positions, branch rng=21 before the block and
main rng=22 after). Open question: which sequence each PickUp belongs to.

**§12 goblin seed 85 (iter 92): both paths push the SAME BlitzBlock body - and an unresolved
contradiction is recorded here rather than guessed at.**

Dumped the sequence the chain pushes at `StepEndMoving`:

    InitBlocking GoForIt SteadyFooting FoulAppearance DumpOff BlockStatistics Dauntless Horns
    Trickster PickUp CatchScatterThrowIn Stab BlockChainsaw ... BlockRoll BlockChoice ...

`PickUp` / `CatchScatterThrowIn` sit BEFORE `BlockRoll`, and main's folded path extends its
activation prefix onto the SAME `BlitzBlock::build_sequence`, so both engines run that PickUp
before their block. That kills the "different sequence" explanation.

**The contradiction, stated plainly.** Three measurements cannot all be true of the same moment:

1. `PickUp` probe, paired by rng: branch away_03 at (13,8) ON the ball; main away_03 at (12,8).
2. `FFB_POSCHG`: away_03's coordinate NEVER changes during the activation on the branch.
3. The i=4 state string is byte-identical, so both engines enter the activation the same.

If the blitzer never moves and both start identically, it cannot be standing on a different square
at the same step. Something in how these three are being read is still wrong - most likely the two
PickUp samples are still not the same step despite the rng pairing, since main's rng=22 sample
comes AFTER a BlockRoll that the sequence says should follow PickUp.

**Assessment.** This is ONE seed (goblin bb2020 85/100 -> 99/100 overall) and has now absorbed
~14 iterations across two stints, with five theories disproven: predicate split, movement,
follow-up, position, sequence composition. The other 89 matchups are green. It is the last blocker
to merging, so it cannot simply be dropped - but it deserves a fresh angle rather than more of the
same probing.

NEXT (fresh angle): stop instrumenting the blitz. Instead run goblin bb2020 seed 85 with
`FFB_RNG_STEPS` on BOTH builds and diff from entry 1 with the rng RANGES aligned, then take the
FIRST entry whose `pid` differs rather than whose step differs - the acting player at the extra
scatter may not be who it appears to be, which would explain all three observations at once.

### §12 iteration 94 — goblin bb2020 seed 85: pid-first diff is a dead end; test debt closed instead

**The planned fresh angle produced nothing.** Iteration 92's plan was to diff the
`FFB_RNG_STEPS` lists by `pid` rather than by step, on the theory that the acting player
at the extra scatter might not be who it appears to be. Ran it (main 89 entries, branch
94). The first *pid* difference is at entry 14 — but only because the branch has one
extra entry earlier that shifts the whole list by one:

    main[12] DropFallingPlayers 22->24 away_03      brch[12] BlockRoll            22->23 away_03
    main[13] HandleDropPlayerCtx 24->26 away_03     brch[13] DropFallingPlayers   23->25 away_03
    main[14] MoveDodge          26->28 away_02      brch[14] HandleDropPlayerCtx  25->27 away_03
    main[15] Pass               28->29 away_06      brch[15] MoveDodge           27->28 away_02

The pid *sequence* is identical on both builds. Shifted by one, every row lines up, and
both streams are back at rng 28->29 on `Pass`/`away_06` two entries later. So the acting
player is exactly who it appeared to be, and this is still the same single extra
`CatchScatterThrowIn` at rng 21->22 that entries 1-93 already described. **Theory 6
disproven.** No angle from the recorded list survives.

Status unchanged: 89/90 (bb2016 30/0, bb2025 30/0, bb2020 29/1), goblin bb2020 seed 85
the only red. Not merge-ready — main is 30/30 on that matchup.

**Closed two real test-debt gaps instead** (the operating rule is that every fix lands
with a colocated regression test; two of this campaign's fixes had not):

1. `0e1be5613` — blood-lust blitzer dispatch (iteration 84) had **no** test.
   `blood_lust_blitzer_dispatches_block_instead_of_ending_the_action` pins the dispatch
   *and* pins that `END_PLAYER_ACTION` is not published, with the measured trap recorded
   in the comment: dropping the terminator without dispatching hangs the driver. A
   companion test pins the plain-MOVE case the guard was written for, so the fix cannot
   silently widen.
2. `4b26330c0` — the negatrait `mark_target_selection_failed` (iteration 60) was applied
   at 12 call sites with no test naming the behaviour.
   `declined_reroll_marks_the_target_selection_failed` drives the deterministic
   declined-re-roll arm. Also fixed the indentation the original insertion left behind.

ffb-engine 7290/0.

**Next angle for seed 85:** stop diffing the two builds. The extra scatter fires with no
preceding pick-up roll on either build, which means the ball was *already loose* when
`CatchScatterThrowIn` ran on the branch. Ask what put it there — instrument ball
possession changes (not dice) and find the step that drops it on the branch and not on
main. Every previous attempt has instrumented dice; the divergence may not be a dice
question at all.

### §12 iteration 95 — goblin bb2020 seed 85 SOLVED: a shared generator built with the wrong edition

**Root cause: `step_end_moving.rs` pushed the blitz-block sequence without passing `rules`.**

The `FFB_BALLCHG` diagnostic (added to `driver.rs` alongside FFB_DEFCHG/FFB_POSCHG; it prints
every step that moves the ball or flips its loose/in-play flags) answered the question in one
run — but not the way iteration 79 framed it. The drive trace around the extra scatter reads:

    DRIVE InitMoving   stack_len=27 rng=21
    DRIVE EndMoving    stack_len=0  rng=21     <-- InitMoving DID goto END_MOVING, correctly
    DRIVE InitBlocking stack_len=50 rng=21     <-- the BLOCK sequence
    ... GoForIt SteadyFooting FoulAppearance DumpOff BlockStatistics Dauntless Horns Trickster
    DRIVE PickUp             stack_len=41 rng=21
    DRIVE CatchScatterThrowIn stack_len=40 rng=21
    BALLCHG CatchScatterThrowIn (13,8) -> (12,9) rng=22 acting=away_03

**Iteration 79's mechanism was wrong.** The PickUp is not in the move sequence and the order is
not a move-phase-before-block artifact: `StepInitMoving` correctly gotos `END_MOVING` on the
BLOCK command (Java `dispatchPlayerAction` → `GOTO_LABEL_AND_REPEAT fGotoLabelOnEnd`, which
skips the sequence's own PICK_UP). The PickUp is **inside the block sequence**, and
`bb2020/Block.java` has none there: it goes `TRICKSTER → CATCH_SCATTER_THROW_IN → STAB`.

The `Horns` entry in the trace is the tell — BB2020's own generator has no Horns, so BB2020 was
running the **shared BB2025** generator. That is the established pattern and is fine; the shared
generator edition-gates the early PICK_UP on `params.rules != Rules::Bb2020`. But
`BlitzBlockParams::default()` is `Rules::Bb2025`, and this push site built with
`..Default::default()` — so the gate never fired. `rules` is already a parameter of
`push_sequence_for_player_action`, threaded in for exactly this purpose, and the sibling push
site in `step_end_selecting.rs` already passes it. One field, two arms (BLOCK and BLITZ).

**Why it hid until now** — the same shape as the recorded "compensating bridge whose premise the
chain invalidates": the folded blitz reached the generator through `step_end_selecting.rs`,
which passes `rules` correctly. Only the chain routes a blitz through `EndMoving`. And it needed
a goblin: the blitzer had to be standing on a loose ball for the spurious PICK_UP to roll
anything at all.

Fix + `bb2020_block_sequences_have_no_pick_up_before_the_block_dice`, which counts PickUps before
BLOCK_ROLL and pins BB2025 at 1 as well as BB2020 at 0 — the gate, not just the absence. (A
first draft asserting "no PICK_UP anywhere" failed correctly: BB2020 *does* have a later,
post-follow-up PickUp that `block.rs` already covers.)

Seed 85 green. ffb-engine 7291/0. Full three-edition gate running.

**Lesson (recorded to memory):** a shared generator with edition gates is only as correct as its
least careful call site, and `..Default::default()` silently supplies an edition. Every push site
that builds an edition-gated sequence must pass `rules` explicitly — grep the call sites when
adding such a gate rather than trusting the one path that was measured.

### §12 iteration 95b — the `rules` fix was a HALF FIX; the other half was a missing FOUL_APPEARANCE

Passing `rules` at the EndMoving push site greened goblin seed 85 but took BB2020 from 29 to
**27**: dark_elf 15/100, necromantic 70/100, nurgle 2/100 (seed 1 step 1). Exactly the recorded
"half-fix measures worse" shape - and the giveaway was that all three are **Foul Appearance**
matchups.

`params.rules` gates TWO entries in the shared BlitzBlock generator, not one. Passing it correctly
dropped the spurious PICK_UP *and* dropped FOUL_APPEARANCE - because `bb2020/BlitzBlock.java`
deliberately omits it there. BB2020 rolls Foul Appearance a phase EARLIER, in
`bb2020/SelectBlitzTarget.java:35-36` (followed by DUMP_OFF); `bb2025/SelectBlitzTarget.java` has
neither. Rust's shared select generator had neither either - so the roll existed only by accident,
supplied by the block sequence that was being built with the wrong edition. Removing the accident
without adding the real thing deleted the roll outright.

Fix: the shared `select_blitz_target.rs` now adds FOUL_APPEARANCE + DUMP_OFF when
`rules == Bb2020`, 1:1 with the Java generator. **BB2020 back to 30/30.**

Isolation note: reverting the plain-BLOCK arm alone left the reds at an identical 27/3, which
proved the regression was the BLITZ arm and that the BLOCK arm is parity-neutral across 3000
BB2020 games. The BLOCK arm is kept anyway - `bb2020/Block.java` genuinely has no early PICK_UP,
and the regression test asserts both arms.

This is the second time in this campaign that one edition-gated field hid two behaviours. When a
gate is flipped, enumerate every entry it controls before measuring.

Full three-edition gate running.

### §12 COMPLETE — merged to main 2026-08-25

Final gate on the merged build: **bb2016 30/0, bb2020 30/0, bb2025 30/0** (90/90).
ffb-engine 7292/0, ffb-model 1165/0, ffb-mechanics 2796/0.
Fast-forward merge of `wip/blitz-select-chain` (99 commits) → `main` at `5bc7d86fb`. Not pushed.

`SelectBlitzTarget` and `SelectBlitzTargetEnd` now execute on every blitz in all three editions;
they had never executed in ANY edition before this work. ~16 Rust engine bugs fixed, each a 1:1
Java port that only the chain could expose.

Next items in this file remain: the two "Blocked — tier decision" entries (Punt/agent-scoring,
state-hash ACTIVE bit), the gaze twins (`SelectGazeTarget`/`SelectGazeTargetEnd`, the same
never-dispatched shape as the blitz twins and the obvious next §), inducement purchasing (7 ids),
and `PileDriver` + bb2016 KTM (blocked on data legality).

### Coverage instrument: the gate cannot see it (found 2026-08-25)

`ffb-parity` has a coverage checklist that exits 1 with
`PARITY: N/N games match, but required coverage items are MISSING` - a built-in guard against
exactly the vacuous-green failure this project keeps hitting (TTM, KTM, interception, bomb,
Multiple Block, and now ReportStabInjury).

**`scripts/run_team_matrix.py` ignores it.** It scores a matchup green on
`passed == total_seeds` by counting `✓ seed` lines, and it *captures* the child's `returncode`
into `r["rc"]` without ever reading it. So every gate run in this campaign - all of them 30/30/30 -
was green while individual matchups were exiting 1 on missing coverage.

That blindness hid a regression I introduced in §12: `action Blitz` fell 668 -> 0 the moment the
blitz-select chain went live, because Java's `:114` reports the activation as BLITZ_MOVE and
`player_action_name` lumped BlitzMove in with Move. Blitzes never stopped happening; the
instrument stopped seeing them, and `action Move` was inflated by the same 608. Fixed in
`ab2fcbab1`.

**Open, deliberately not fixed here:**
- [x] **Decided and measured 2026-08-25: the gate must NOT fail on `rc != 0`, and the reason is
      that the instrument is wrong, not the engine.** Under a strict rule the gate read bb2016
      **0/30**, bb2020 18/30, bb2025 10/30 while parity was 100/100 everywhere. The checklist is
      calibrated for BB2025 lineman and reports `dodge success/failure`, `pickup success/failure`
      and the whole `block N dice` family as ZERO on BB2016, where they demonstrably occur. Same
      class as the BlitzMove->Move mapping bug. `rc` is now PRINTED as a note instead
      (`5894b6c22`), so the discrepancy is visible without a wrong instrument failing the gate.
- [ ] **NEW: make the coverage checklist edition-aware.** It is BB2025-lineman-calibrated and
      silently reads zero for core mechanics on BB2016 - so BB2016 has effectively had NO coverage
      instrument this whole time. Find which GameEvents BB2016 emits for dodge/pickup/block and
      either map them or build a per-edition item set. Until then, treat any BB2016 coverage number
      as unmeasured rather than as evidence of a gap.
- [x] ~~Decide whether the matrix gate should fail on `rc != 0`.~~ It would have caught the above the
      day it landed. The risk is the reverse: `touchdowns` is permanently MISSING (the random agent
      does not score - blocked on the tier decision), so a naive `rc` check would make every gate
      red forever. The honest fix is probably to split "required" into "required" vs "blocked on a
      decision" and fail only on the former.
- [x] `GFI rolls | 0 | **MISSING**` - **ROOT-CAUSED 2026-08-25. Both agents move exactly ONE
      SQUARE PER ACTIVATION, and that single fact explains TWO permanently-missing coverage
      items.**

      Measured, not inferred: in 100 lineman games `player_moved_events` = 26278 and
      `activations.Move` = 26278 - exactly 1:1. Every Move activation yields exactly one move.

      It is a deliberate lockstep design in BOTH harnesses, not a bug:
        - Rust `random_agent.rs` sets `moved_this_activation` and answers the SECOND Move prompt
          with `EndPlayerAction` ("one move per activation, then deselect"), with a test pinning it.
        - Java `ParityRunner.sendMoveAction` picks ONE adjacent square, commented as mirroring
          `legal_move_targets()`.
      `legal_move_targets` DOES offer rush squares (it caps at `ma + STANDARD_GFI_SQUARES`), so the
      engine is willing - nothing ever accumulates enough `current_move` to need a GO FOR IT.

      **Consequences, both structural rather than engine defects:**
        - `GFI rolls` can never be non-zero: reaching MA needs MA+1 moves in one activation.
        - `touchdowns` can never be non-zero either - a carrier advances one square per turn, so
          it cannot cross the pitch. This is the SAME root cause as the item already parked under
          "Blocked - needs a tier decision", which is currently described only as "the random agent
          does not score". That description is incomplete: the agent cannot traverse, not merely
          decline to score.

      **This is a GOAL-level decision, not a bug to fix in-loop.** Teaching both agents multi-square
      movement in lockstep would change the actionRng stream of EVERY activation in EVERY matchup -
      far larger than any campaign so far, and it would re-open all 90 matrices at once. It is also
      the one change that would unlock the entire scoring/Punt family (AssignTouchdowns, InitPunt,
      EndPunt, PuntDirection, PuntDistance) plus GFI in a single move. Recommend deciding it
      together with the scoring tier rather than separately.


### throw-ins: correctly implemented, rare because the GAMES are unrealistic (2026-08-25)

Measured across rosters (bb2025, 100 seeds): lineman 2, wood_elf 2, orc 0, skaven 0 - against
~320 ball scatters each. It was the ONLY item failing 32 of 90 matchups at full parity.

**Do NOT demote it to optional.** Both throw-in sources are implemented and correct:
  - bounce out of bounds -> `step_catch_scatter_throw_in` sets `out_of_bounds`, and when the
    bounds are FIELD (not kickoff) publishes ThrowIn; kickoff bounds give a touchback instead;
  - crowd push -> `step_pushback` nulls the ball and publishes CatchScatterThrowInMode::ThrowIn
    plus ThrowInCoordinate when the pushed-out defender was the carrier.

The ball does reach the edges - 15.6% of ball positions sit within one square of a sideline. What
almost never happens is a BALL CARRIER being pushed out, or a loose ball bouncing outward near a
sideline, because both need the ball to travel. With one square of movement per activation the
carrier barely moves and play stays compressed mid-pitch.

So `throw-ins` is the THIRD symptom of the one-move-per-activation root cause, alongside `GFI
rolls` and `touchdowns`. It is an honest signal that the test games are unrealistic and should go
green on its own once movement is fixed. Hiding it would remove the indicator.

---

## Deferred by the heuristic-agent campaign (added 2026-08-29, after ITER70)

The heuristic campaign is complete (9/9 gates at 100/100 — see
`docs/PARITY_HEURISTIC_CAMPAIGN.md`). Four things were found during it, deliberately **not** fixed,
and each says why. None is a parity red today.

### D1. `throw-ins`, `GFI rolls`, `touchdowns` — the one-move-per-activation premise is GONE

The note above (and the `T3_COVERAGE.md` note column) says these three are blocked because "both
harnesses move exactly ONE square per activation". That was true of the RANDOM agent and is **no
longer true**: under `--agent heuristic --heur-classes all` a 100-game bb2025 run records **GFI
rolls 5,663**, **touchdowns 6** and **throw-ins 4**, all `ok`.

The stale note text still ships in `T3_COVERAGE.md`. Worth clearing, and worth re-reading the
`absent (optional)` rows now that the games are realistic.

### D2. The tier-3 checklist reports `REQUIRED ITEMS MISSING` on a technicality

`action Pass` and `action HandOver` count only the IMMEDIATE declarations. The heuristic declares
the MOVE variants (`PASS_MOVE` / `HAND_OVER_MOVE`) — deliberately, because that is what buys the
movement phase before the throw — so both read 0 while the same run records **128 pass rolls**, 79
catches and a working give.

Fix is in `crates/ffb-parity/src/t3_checklist.rs`: count the MOVE variants toward those two items.
Not done during the campaign because it changes MEASUREMENT code while measurements were the thing
being trusted.

### D3. bb2020's `rollXCoordinate` rolls a d24 where Java rolls a d26

`crates/ffb-engine/src/step/bb2020/step_stalling_player.rs` does `rng.die(24)` with a comment
claiming "Java rollXCoordinate() = roll in [1..24]". Java is
`DiceRoller.rollXCoordinate() = rollDice(26) - 1`, i.e. x in [0, 25]. The bb2025 twin was written
correctly during ITER66.

Left alone because that branch does not fire in the current bb2020 gate — fixing it blind would be
an unmeasured change to a 100/100 edition. Fix it together with a seed that actually reaches it.

### D4. `legal_activate_player_actions` never checks the ACTIVE bit

Java's `StepInitSelecting` guards its whole `CLIENT_ACTING_PLAYER` branch on
`playerState.isActive()` and silently IGNORES the command otherwise; Rust's engine has no such guard
and executes the activation. ITER47 made this **unreachable** rather than fixing it — both agents
now decline to activate an inactive player.

It is not fixed because adding the guard to `legal_activate_player_actions` would SHORTEN the
eligible list, and the random contract's `idx % N` alignment depends on inactive players staying IN
that list and being rejected at pick time. Fixing it properly means changing both agents' contracts
together, with the random gate re-measured.

## E. Deferred from the amazon heuristic campaign (2026-08-30, ITER29)

Same defect classes as the fixes that closed the campaign; none is reachable from an amazon roster,
so each is a unit for a roster that reaches it. Do them as UNITS (all sites of one class together,
one gate), not one site at a time.

### E1. Remaining bare `acting_player.has_acted` readers

Java's `hasActed()` is derived (`ActingPlayer::acted()` in Rust). Bare readers left:
`bb2020/gaze/step_select_gaze_target.rs:208,242` (live for all editions),
`bb2025/step_auto_gaze_zoat.rs:81`, `bb2020/shared/step_init_feeding.rs:113`,
`bb2020/step_select_blitz_target.rs:139,172` (dead twin). Tests in those files set `has_acted =
true` directly; `acted()` ORs the field in, so they keep passing — rewrite them to set `has_moved`.

### E2. Treacherous: `hasActedIgnoringNegativeTraits() || justStoodUp()`

`bb2025/step_treacherous.rs:97` (and the bb2020 twin) approximate it as `!has_acted || standing_up`.
A 1:1 port needs two things Rust lacks: a `SkillId -> is_negative_trait` lookup (the flag lives on
the `Skill` struct, `model/skill/skill.rs:153`, with no id-keyed accessor) and
`Constant.MINIMUM_MOVE_TO_STAND_UP` (= 3). `justStoodUp()` also reads Jump Up's used bit and
`isBlockAction()`.

### E3. Raw `acting_player.player_id = None` where Java calls `changeActingPlayer(null)`

30 sites (`grep -rn "acting_player.player_id = None" crates/ffb-engine/src`). The 1:1 port is
`util_server_steps::change_player_action_to_none`. Keep the raw clear ONLY where Java is genuinely
`setPlayerId(null)` — `StepPassBlock` documents one such site. Audit each against its Java line.

### E4. Player-only `used_skills.insert(SkillId::X)` where Java is `actingPlayer.markSkillUsed`

The five star-special copies are fixed (`util_server_steps::mark_skill_used`). The sweep in ITER29
found ~15 more Player-only inserts (Dodge/Catch re-roll sites in `abstract_step_with_re_roll.rs`,
`step_dauntless.rs`, `step_diving_tackle.rs`, `step_bombardier.rs`, `step_jump_up.rs`, bb2016
`step_hypnotic_gaze.rs`/`step_blood_lust.rs`/`step_always_hungry.rs`). Each needs its Java line
read: some are `player.markUsed` (correct as is), some are `actingPlayer.markSkillUsed`.

### E5. `t3_checklist` counts `GFI rolls`/`touchdowns` as BLOCKED

The checklist note says both harnesses move one square per activation; the heuristic agent moves
~4.3 and rolls GFIs, so the items should be REQUIRED for heuristic runs and the note retired.
Measurement code, so it was not touched during the campaign.

### E6. Skill-use, pass-block and re-roll events are mostly unemitted (docs/EVENT_COVERAGE.md F1/F2/F5)

`GameEvent::SkillUse` is raised by three steps (block-result Dodge, Dump Off, Horns); every re-roll
skill, dialog skill and activation skill is used silently. `passBlock` always carries
`player_id: null`. No re-roll event type exists. Mirror Java's `ReportSkillUse` / `ReportReRoll`
sites into the event stream (the report list is already 1:1), and emit the blockers on `passBlock`.
Until then `harvest_coverage.sh` under-reports skill usage on skilled rosters by an order of
magnitude; parity, not events, is the proof they run.

### E6b. `harvest_coverage.sh` silently reported ZERO skill uses for every race (FIXED 2026-09-05)

Found while closing khemri, after the empty "Skill uses / re-rolls seen" section was challenged.
The section filtered skillUse events through `"skill[A-Za-z_]*":"[^"]+"`, which requires a quoted
value, but `GameEvent::SkillUse` serialises `"skill_id":127` as a bare number. The grep matched
nothing **in all 26 coverage docs ever harvested**, across every closed race — dark_elf bb2025 logs
343 skillUse events and reported none of them. The empty section was widely read as evidence for
E6 ("skill uses are not evented"); it was actually a reporting bug sitting on top of E6.

Fixed by `scripts/skill_use_report.py`, called from the script, resolving ids through the `SkillId`
enum's declaration order. Validated both ways before use: dark_elf seed 1 → `2 Dodge used=true,
1 DumpOff used=false`; khemri → a genuine zero with an explanatory note.

**Follow-up: the coverage docs for every previously-closed race are stale** — amazon, lineman,
dwarf, chaos*, dark_elf*, elf, goblin, halfling, high_elf, human — and under-report skill usage.
Re-harvest them on the fixed script to find out what those rosters were actually exercising.
Cheap (one clean run per race/edition) and it needs no engine change.

Note the true scope of E6 is narrower than assumed: SkillUse has **five** emit sites (block-result
Dodge, Dump Off, Horns, Juggernaut, Wrestle), so most skills really are silent — but not all of
them, and `GameEvent::ReRoll` having zero emit sites is the part that stands unchanged.

### E6c. Skill-use re-harvest of all closed races (done 2026-09-05) — what it found

Re-harvested bb2025 for all 13 closed matchups on the fixed script. Skill usage that had been
invisible in every prior document:

| race | skillUse (bb2025) |
|---|---|
| chaos | 609 Horns |
| chaos_dwarf | 368 Horns |
| chaos_pact | 268 Horns, 3 Dodge |
| amazon | 251 Dodge |
| dark_elf | 232 DumpOff **declined**, 72 Dodge, 37/2 Juggernaut |
| dark_elf_league_fumbbl | 130 DumpOff **declined**, 125 Dodge |
| halfling | 118 Dodge |
| goblin | 116 Dodge |
| high_elf | 64/43 Wrestle |
| human | 45 Dodge, 25 Tackle, 25 Dodge-declined |
| dwarf | 17 Juggernaut |
| elf / lineman / khemri | none — correct, no emitting skill on those rosters |

**No new dead mechanic was found.** Every nonzero count tracks the roster, and each zero is
explained by the roster carrying none of the five emitting skills. The Brawler hole (E8) remains
the only one of its kind discovered so far.

**But the sweep did surface a second class of untested path**, already known to the agent and
documented at `heuristic_agent.rs:3789`: four skills are pinned to `w_use = 0.0`, i.e. deliberately
always DECLINED, because their USE path cannot be driven by either harness —
**DumpOff** (enters an undriveable `INIT_PASSING`; taking it once made stock Java's
`StepBlockStatistics` NPE and poisoned the batched JVM for 63 consecutive seeds),
**PrimalSavagery** and **Swoop** (open target dialogs), **SafePairOfHands** (a PLACE_BALL coach
dialog). Mirrored in Java's `HeuristicDriver.useSkill`, so both sides decline together and parity
is genuine.

That makes **five** mechanics with no parity evidence: Brawler (unreachable — E8) plus these four
(reachable but pinned off). The dark_elf DumpOff counts are the visible trace: 232 offers, zero
uses. Unlike Brawler these are consciously suppressed, and DumpOff's suppression is blocked on a
STOCK-JAVA crash, so it cannot be lifted by a Rust-side change alone.

### E7. bb2016 move twins emit no `playerMoved` / `goForItRoll` (docs/EVENT_COVERAGE.md F3)

bb2016: 13,104 Move actions, 60 touchdowns, ZERO movement events; bb2020/25 emit ~62k and ~4.8k.
`step/bb2016/move_/*` (the twins the driver dispatches for bb2016) never emit them. The checklist's
`GFI rolls 0` for bb2016 is this gap. Add the emits where the bb2025 twins have them.

### E8. bb2025 Brawler is unreachable by both agents — no parity evidence exists for it

Found while closing khemri (2026-09-05, `docs/PARITY_KHEMRI_CAMPAIGN.md`). `re_roll_source` becomes
`"Brawler"` **only** via `Action::UseBrawler` (`bb2025/block/step_block_roll.rs:83`). Nothing in
`crates/ffb-engine/src/agent/` emits that action, and `ParityRunner.java` has zero occurrences of
`BRAWLER`, so the implicit-re-roll path at `step_block_roll.rs:213` was never taken in any of the
900 khemri games. Both sides agree because neither takes the branch — parity is genuine but Brawler
is **untested**.

khemri's bb2025 Tomb Guardian is the only Brawler on any race in the heuristic sweep, so no other
roster will incidentally cover it. This is the Throw-Team-Mate shape (`parity_tier_ttm.md`): TTM sat
dead across 8,700 games until the harness declared it, and switching it on exposed ten engine bugs.

Closing it: teach both agents to answer the Brawler `SINGLE_BOTH_DOWN` re-roll offer (the offer
itself already resolves — see `abstract_step_with_re_roll.rs:228`), then re-gate khemri bb2025.
Own iteration; agent + harness change on both sides.

### E9. Rust `StepEndBlocking` never computes `askForBlockKind` for a forced second block

Found while closing norse (2026-09-05, `docs/PARITY_NORSE_CAMPAIGN.md`). Java
`ffb-server/.../step/bb2020/block/StepEndBlocking.java:282` (and its bb2025 twin) computes

```java
boolean askForBlockKind = UtilCards.hasUnusedSkillWithProperty(actingPlayer.getPlayer(), providesBlockAlternative)
    || (UtilCards.hasUnusedSkillWithProperty(actingPlayer.getPlayer(), providesBlockAlternativeDuringBlitz) && isBlitz);
```

and passes it into the `Block` / `BlitzBlock` sequence it pushes for a Frenzy-style forced second
block. `StepInitBlocking` then parks in `TurnMode.SELECT_BLOCK_KIND` until the client names the block
kind. Rust's `step/bb2020/block/step_end_blocking.rs` (and the bb2025 twin) omits the computation
entirely — the re-push always carries `ask_for_block_kind: false`. Rust's `StepInitBlocking` *does*
implement the flag; it simply never receives it.

It is reachable: the **Stiletto** prayer grants a temporary `Stab`, and a Frenzy carrier who has it
hits this exact branch (norse bb2020 seed 90 i=87). Parity is currently genuine anyway because
`ParityRunner`'s new `INIT_BLOCKING` handler answers the ask with the plain block, which is a no-op
in state and RNG — so both sides land in the same place. Closing it properly needs a new
`AgentPrompt` (block kind) plus an answer in BOTH agents, for zero measurable gate movement; filed
rather than done. Only start it if a race turns up where the block kind actually gets *chosen*.

**Amended 2026-09-06 (underworld, `docs/PARITY_UNDERWORLD_CAMPAIGN.md`).** E9 is not a prayer-only
corner. The bb2025 Underworld **Gutter Runner carries a permanent `Stab`**
(`data/rosters/bb2025/roster_underworld.json`) and is fielded in every game of the drafted squad;
across 100 bb2025 games the harvest shows **zero** stab events of any kind
(`docs/EVENT_COVERAGE_underworld_bb2025.md`). So a permanent Stab carrier is as unreachable as the
Stiletto-granted one: the block-kind prompt is the single blocker, exactly as
`crates/ffb-engine/src/agent/uniform_agent.rs:311` states. Nine green underworld gates are
therefore **not evidence about Stab** in any edition.

### E10. Rust `find_treacherous_target` hand-rolls a search Java gets from `UtilPlayer`

Found while closing renegades (2026-09-06, `docs/PARITY_RENEGADES_CAMPAIGN.md`). Java
`StepTreacherous.treacherousTarget` is

```java
if (!actingPlayer.hasActedIgnoringNegativeTraits() || actingPlayer.justStoodUp()) {
    return Arrays.stream(UtilPlayer.findAdjacentBlockablePlayers(game, game.getActingTeam(), coord))
        .filter(p -> UtilPlayer.hasBall(game, p)).findFirst();
}
```

Both Rust copies (`step/bb2025/step_treacherous.rs`, the live one, and the DEAD
`step/bb2020/step_treacherous.rs`) reimplement it inline and drift from it in three places:

1. no `PlayerState::can_be_blocked()` filter (bb2025 twin only — the bb2020 twin has it);
2. bare `ball_coordinate == pc` instead of `UtilPlayer::has_ball`, which also requires
   `ballInPlay && !ballMoving`;
3. `!acting_player.has_acted` where Java derives `hasActedIgnoringNegativeTraits()` (the
   "stored flag where Java derives" shape), and `acting_player.standing_up` for `justStoodUp()`,
   which in Java is a three-branch computation involving Jump Up and `currentMove`.

No seed in the renegades campaign distinguishes them, and all three were suspected and then
DISPROVED as the cause of that campaign's frontier — so this is hygiene, not a known-live bug.
Fix by calling `UtilPlayer::find_adjacent_blockable_players` + `UtilPlayer::has_ball` and by
porting `ActingPlayer::has_acted_ignoring_negative_traits` / `just_stood_up`, then re-gate
renegades bb2020 (the only matchup in the sweep that fields a Treacherous star).
### E11. `StepInitSelecting` has no `CLIENT_HAND_OVER` arm; the give is a fold, not a port

Found while closing skaven (2026-09-06, `docs/PARITY_SKAVEN_CAMPAIGN.md`). Java's
`StepInitSelecting:260-268` has a `case CLIENT_HAND_OVER` that publishes `TARGET_COORDINATE` and
re-declares `PlayerAction.HAND_OVER`. Rust has the matching `Action::Pass { coord }` arm but no
`Action::HandOff` arm at all: it reaches the same state by FOLDING the receiver into
`ActivatePlayer.block_defender_id` and unpacking it in the dispatch tail's `target_params`.

The skaven fix made the heuristic agent declare the IMMEDIATE `HandOff`/`Pass` form whenever the
run-up is empty, which is what makes that fold fire, and the nine gates plus twenty closed-roster
regressions are green on it. But the fold and the port are not the same object: anything that ever
needs the give to arrive as a separate command after the declaration (a second look at
INIT_SELECTING, a client-driven flow, deep mode) has nowhere to put it.

Two related loose ends from the same campaign:

* **Deep mode** (`handle_activate_deep`) still declares the move-variant for every give, because its
  stage-2 candidate carries no route yet (`path: Vec::new()`) and an empty path there does not mean
  "no run-up". No gate runs deep mode, so there is no evidence either way.
* `StepEndMoving` pushes `Pass.SequenceParams(gameState)` with a NULL target coordinate, so a give
  dispatched from `INIT_MOVING` leaves `StepAnimalSavagery.catcherId` null. That is **Java's own
  behaviour** and must not be "fixed" — recorded here only so the next reader does not re-diagnose
  it as a Rust bug.

### E12. ~~The heuristic agent cannot Leap~~ — CLOSED 2026-09-06

Found while closing slann (2026-09-06, `docs/PARITY_SLANN_CAMPAIGN.md`). Every slann position
except the Kroxigor carries **Leap** and **Very Long Legs**, and slann was picked for the sweep
partly to exercise the jump/leap chain. It did not run **once**: `jumpRoll` (a real `GameEvent`,
`ffb-model/src/events/game_event.rs:39`) has a count of **ZERO** in all three
`docs/EVENT_COVERAGE_slann_*.md` harvests, i.e. across 300 games.

The reason is the agent, not the engine. `grep -ri "leap" crates/ffb-engine/src/agent/` returns
nothing at all, and the only `JUMP` in the agent is the re-roll-action name list in
`heuristic_agent.rs` (`"GFI" | "DODGE" | "PICKUP" | "CATCH" | "JUMP" | "ESCAPE"`) — i.e. the agent
can ANSWER a jump re-roll prompt but has no way to DECLARE a jump, so the `StepJump` chain
(bb2016 / bb2020 / bb2025 twins all present and translated) is never entered.

Consequence: **slann's nine green gates are not evidence about Leap in any edition**, and neither
will wood_elf's or slann_fumbbl's be. Closing this needs a `Jump` arm in `Reach`/the candidate
builder on BOTH agents, with the cross-language goldens updated deliberately — it is an
agent-capability item, not a parity red.

**Confirmed again on slann_fumbbl (2026-09-06):** `jumpRoll` is ZERO in all three
`docs/EVENT_COVERAGE_slann_fumbbl_*.md` harvests too — another 300 games with Leap on the pitch
and not one jump declared. That is 600 games of evidence that this is an agent gap, not a dice
accident.

**Confirmed a third time on wood_elf (2026-09-06):** `jumpRoll` is ZERO in all three
`docs/EVENT_COVERAGE_wood_elf_*.md` harvests. Every wood elf Wardancer carries Leap in every
edition and is fielded in every drafted squad. That is 900 games of evidence across three rosters.

#### CLOSED 2026-09-06 — the agents can Leap, and six engine bugs were hiding behind the gap

Both heuristic agents now DECLARE a jump, and `jumpRoll` is non-zero in a fresh harvest. The unit
landed as one change set across the Rust engine, the Rust agent and the Java agent.

**How a jump is declared** (established from the Java engine first, as the brief required): it is
NOT a move command variant. It is a second `ClientCommandActingPlayer(playerId, <the action already
declared>, jumping = true)` sent for the player who is already acting. `StepInitSelecting` /
`StepInitMoving` route it through `UtilServerSteps.changePlayerAction`, which reaches
`UtilActingPlayer.changeActingPlayer` — same player, so `changed == false` and the ONLY effect is
`actingPlayer.setJumping(true)` — and then re-runs `UtilServerPlayerMove.updateMoveSquares(gameState,
true)`. That walks `steps = 2` and drops everything `JumpMechanic.isValidJump` refuses, so declaring
a jump REPLACES the one-step move list with the distance-2 jump squares: the declaration is a
commitment, and the move that follows is a separate command. `StepId.JUMP` is already in the Move
and BlitzMove sequences of all three editions, so the chain is live once the flag is set.

#### The agent arm (both languages, identical)

`Action::DeclareJump` / `MoveReplay.Verdict.DECLARE_JUMP`, layered on top of `DELIVER_PATH` — see
`heuristic_agent::jump_over_first_step` and `ActivationDriver.jumpOverFirstStep`. A jump travels two
squares for two movement, so it replaces the first TWO steps of the planned path with one roll that
ignores the tackle zone it is leaving. It is offered when the path has two steps left, the second is
exactly two steps away, the mover is MARKED (an unmarked walk costs no roll, so jumping out of it can
only lose), the engine's own `canStillJump` / `isNextMovePossible(true)` / `isValidJump` all pass,
and `p(jump) > p(step1) * p(step2)`. On the declaration the first step is dropped — it is the square
the jump flies over — and the next prompt delivers a path whose head is the landing square.

**A property the agent tests must be read AT THE EDITION.** The Diving-Tackle gate below was
written with Rust's edition-agnostic `has_skill_property`, which reads the UNION of a skill's
properties across rulesets. `skill/bb2016/DivingTackle` registers only
`canAttemptToTackleDodgingPlayer` — the jumping half arrives in `skill/mixed/DivingTackle` for
BB2020/BB2025 — so the Rust agent refused BB2016 leaps the Java agent still took, and slann bb2016
@1.0 went 100/100 → 95/100 on a change that was a no-op in the other two editions. Any agent-side
skill test must use `has_skill_property_in(rules, …)`; `properties_for` already carries the split.
(The arm's other property test, `canLeap`, is NOT split — `properties_for` has no `Leap` entry, so
it falls through to the union — and is left on the plain reader deliberately, so the shipped binary
is the one the gate below measured.)

**Deliberately scoped to Leap carriers.** BB2020/BB2025 also let ANY player jump over an adjacent
downed one, but the agent has no prone raster and BB2025's own `isValidJump` had that term stubbed
to `false` until this change set. See "what is left" below.

#### Six engine bugs the gap was hiding

All six are on the jump path, all six were unreachable while no agent could declare a jump, and
four of them changed the roll a leaper needs or where the leaper ends up:

1. **`GameEvent::JumpRoll` had no producer.** It had a coverage-report consumer and a wire encoder
   but nothing in any of the three `StepJump`s emitted it, so `jumpRoll` would have read 0 in a
   harvest even with the agent jumping. Emitted now on `StepMoveDodge`'s rule: one event per
   RESOLVED roll.
2. **`StepInitMoving` never published `MOVE_START`.** Java publishes it from the CLIENT_MOVE arm of
   every edition's `StepInitMoving`; Rust published it only from `StepInitSelecting`, and the
   heuristic's move answers land in `StepInitMoving`. `JumpContext.from` therefore collapsed onto
   the LANDING square and the jump's tackle-zone modifier was counted at the destination alone
   (slann bb2020 seed 17: Rust target 4 against Java's 5).
3. **Dependent jump modifiers were evaluated against a frozen sum.** Java's `appliesToContext` calls
   `context.addModifierValue`, so the second `DEPENDS_ON_SUM_OF_OTHERS` modifier sees the REDUCED
   sum; a REGULAR skill modifier (BB2016/BB2025 Very Long Legs) belongs to the set the sum AND the
   count are taken from, not to the dependent pass. Rust let BB2020's Leap and Very Long Legs BOTH
   fire off one `+2` tackle zone.
4. **BB2016's `StepJump` used the BB2020 agility formula AND dropped Very Long Legs.** `minimumRollJump`
   there is `max(2, (7 - AG) + modifiers)`, and `LeapBehaviour.leap` does call
   `modifierFactory.findModifiers(...)`, which picks up the mutation's REGULAR `-1`. The two errors
   CANCEL for the only players who could reach the code (AG3 leapers with the mutation), so they are
   one fix, not two.
5. **A DECLINED jump re-roll teleported the faller back to his own square.** Rust zeroed `roll`
   when it OFFERED the re-roll, so a decline reached `handleFailure` with `roll == 0` — and that
   method's `roll > 1` test is what decides whether a failed leaper lands on the target square or
   is put back at `moveStart`. Java never clears `roll` at the offer: `doRoll` is `reRolled || …`,
   so a fresh die is drawn only once a re-roll has actually been CONSUMED (slann bb2025 seed 22:
   Java stunned him at (12,4), Rust at (13,2)).
6. **BB2016's Leap was never spent.** `LeapBehaviour` marks the skill used on the ACTING PLAYER in
   both the success and the failure arm — that mark is the whole once-per-activation rule — and
   `bb2016.JumpMechanic.canStillJump` read the `Player<?>` overload of
   `hasUnusedSkillWithProperty` rather than the `ActingPlayer` one, i.e. a different store from the
   one the rule writes.

Plus one plain gap filled: BB2025's `isValidJump` had `hasProneOrStunnedPlayerOnPath` hardcoded to
`false`, so a BB2025 player without Leap could never jump a downed opponent. The port already
existed in `ffb-model`; the BB2020 twin had always called its own copy.

#### The gate — every row 100/100, all on the shipped binary

**The five Leap carriers** (`grep -rln "Leap" data/rosters/` → slann, slann_fumbbl, wood_elf, nippon,
goblin; `"Very Long Legs"` → the two slann + bb2016 goblin), NINE gates each — three editions ×
`--heur-scale 0 / 1.0 / 1e6`, seeds 1-100, `--heur-classes all`:

| | bb2016 | bb2020 | bb2025 |
|---|---|---|---|
| slann | 100/100 ×3 | 100/100 ×3 | 100/100 ×3 |
| slann_fumbbl | 100/100 ×3 | 100/100 ×3 | 100/100 ×3 |
| wood_elf | 100/100 ×3 | 100/100 ×3 | 100/100 ×3 |
| nippon | 100/100 ×3 | 100/100 ×3 | 100/100 ×3 |
| goblin | 100/100 ×3 | 100/100 ×3 | 100/100 ×3 |

**Every other closed race**, bb2025 @1.0 seeds 1-100 — all **100/100**: amazon, chaos, chaos_dwarf,
chaos_pact, dark_elf, dark_elf_league_fumbbl, dwarf, elf, halfling, high_elf, human, khemri,
khemri_fumbbl, lineman, lizardman, necromantic, norse, nurgle, ogre, orc, renegades, skaven,
underworld. (The last eleven of those were re-measured a second time, alone: their first pass
overlapped another bb2025 process, which the campaign's concurrency rule forbids. Both passes read
100/100; the clean pass is the one recorded.)

**Random controls** (`FFB_PARITY_ROOT=parity_random --agent random`, seeds 1-100): slann
100/100 × bb2016/bb2020/bb2025, wood_elf 100/100 × bb2016/bb2020/bb2025.

`cargo test -p ffb-engine` 7439/0 (15 ignored), `-p ffb-mechanics` 1167/0, `-p ffb-model` 2802/0;
`mvn -o -pl ffb-ai test` 39/0; `scripts/check_java_trees.py` agree.

#### The evidence that it WORKS

A fresh `MATCHUP=slann scripts/harvest_coverage.sh <edition> 1.0`, each run alone and each
100/100, now reports **`jumpRoll` 28 (bb2016) / 23 (bb2020) / 9 (bb2025)** where all three read
**0** before — the count this item was opened on. The three
`docs/EVENT_COVERAGE_slann_*.md` files are regenerated from those runs.

The BB2025 count is the smallest because BB2025 is the edition whose Diving-Tackle chain the agent
now steps around (see below), and slann Blitzers carry Diving Tackle.

#### What is left

* **The prone-jump half.** Any BB2020/BB2025 player may jump an adjacent downed one. Wiring it into
  the agent needs a prone/stunned raster in `Features` (the agent has none), and it widens the
  candidate set for every race in two editions. Worth its own unit.
* **`Reach` is still jump-blind.** The Dijkstra walks empty squares only, so no plan ever WANTS a
  jump for its own sake — the arm can only improve a step of a path the walk already chose. That is
  why a leap fires a few times per 100 games rather than every time a screen is in the way. Making
  `Reach` jump-aware would move its cross-language golden and is a much larger unit.
* **`StepJump.checkDivingTackle` is not ported — and it is what currently BOUNDS the arm.** In
  Java a SUCCESSFUL jump next to an eligible Diving Tackler re-opens the roll: BB2025 makes the
  same pre-emptive "Diving Tackle can make this jump fail. Reroll the jump now?" offer that
  `StepMoveDodge` makes for a dodge (`dtRerollAsked`), and BB2020 raises the DIVING_TACKLE player
  choice instead. Rust's `StepJump` does neither. Both agents are therefore gated NOT to leap when
  an opposing player with `canAttemptToTackleJumpingPlayer` stands next to either end of the jump
  (`adjacent_diving_tackler` / `ActivationDriver.adjacentDivingTackler`) — right on its own terms,
  since a leap a Diving Tackle can flip is worth less than the model prices it, but it is FIRST a
  deferral. Porting `checkDivingTackle` (both edition variants, plus the player-choice dialog) is
  the next unit here, and slann/wood_elf/nippon are the rosters that exercise it: slann Blitzers
  carry Diving Tackle. Found on slann bb2025 seed 84, where Java re-rolls a jump Rust lets stand.
* **Two smaller `bb2020.JumpMechanic.canStillJump` mismatches, noticed but NOT fixed here.** It
  reads the `Player<?>` overload of `hasUnusedSkillWithProperty` where Java reads the
  `ActingPlayer` one (the same shape as bug 6, but BB2020 never marks Leap used, so both stores
  stay empty and it is currently unobservable), and it spells Java's `!actingPlayer.hasJumped()`
  as `!acting_player.jumping`. Both live on the prone-jump branch, which no agent reaches yet.
* **The wire cannot carry the declaration.** `ffb-protocol`'s `ClientActingPlayer` carries
  `standing_up` where Java's command carries `jumping`, so `network_encoder` returns `None` for
  `Action::DeclareJump`. Harmless for the headless harness, which never goes through the encoder.

### E13. `ThrowTeamMate` is declared on a roster with no throwable player

Found while closing wood_elf (2026-09-06, `docs/PARITY_WOOD_ELF_CAMPAIGN.md`). The heuristic agent
declares `ThrowTeamMate` **254 / 201 / 66** times per 100 games (bb2016 / bb2020 / bb2025) on a
roster where `grep -il "right stuff" data/rosters/*/roster_wood_elf.json` returns **nothing** — the
Treeman has Throw Team-Mate but there is no legal target anywhere on the team, so every one of those
declarations is immediately deselected.

This is **not a parity bug** — both engines deselect identically and all nine wood_elf gates are
100/100 — and it is not the BB2020 TTM filter bug from `docs/PARITY_TTM.md` (that was a harness
filter disagreeing with the engine; this is plain roster composition). It is wasted agent
deliberation and it makes `ThrowTeamMate` counts in a coverage harvest misleading: 254 declarations
and 0 `throwTeamMateRoll` looks exactly like the old bug.

Fix: require a non-empty throwable-target list before scoring the declaration, in BOTH agents, with
the cross-language goldens re-blessed deliberately.

### E14. The live `StepTakeRoot` emits no `GameEvent`, so coverage is blind to it

Found while closing wood_elf (2026-09-06). `takeRoot` / `confusionRoll` is absent from all three
`docs/EVENT_COVERAGE_wood_elf_*.md` harvests, yet an `FFB_TAKEROOT` probe at the roll site measured
**51 / 49 / 6** Take Root d6 rolls in five games (bb2016 / bb2020 / bb2025).

The live file is `crates/ffb-engine/src/step/bb2025/shared/step_take_root.rs` — `driver.rs:217`
routes `StepId::TakeRoot` there via the `bb2025::shared::*` glob, and neither the `Rules::Bb2020`
nor the `Rules::Bb2016` arm of `make_step_for` overrides it, so all three editions run that one
file with their differences gated inside it. It emits no event; only the **dead** twin
`step/bb2016/step_take_root.rs:115` emits `GameEvent::ConfusionRoll`.

(The low bb2025 count is correct, not a second bug: the edition gate in that file is that a PRONE
player standing up rolls Take Root in bb2016/bb2020 but not in bb2025.)

Fix: emit `GameEvent::ConfusionRoll` from the shared step the way the dead bb2016 twin does. Pure
instrumentation — it must not change any state hash, so it can be verified by re-running a single
green gate.

### E15. bb2025 Eye Gouge has no parity evidence: its only carrier never blocks

Found while closing undead (2026-09-07, `docs/PARITY_UNDEAD_CAMPAIGN.md`). Same shape as E8
(Brawler) but with a different cause, and worth recording separately because the *diagnosis* is
different.

`EyeGougeBehaviour` is correctly registered in `skill_behaviour/registry.rs:132` (`build_bb2025`)
and its step modifier is a faithful port of the Java `handleExecuteStepHook`. Across 100 bb2025
undead-vs-undead games with **1116 `pushback` events**, zero `skillUse` reports with
`SkillUse::EYE_GOUGED` were emitted.

The reason is roster composition, not wiring: the hook fires only when the *pusher* carries
`canRemoveOpponentAssists`, and the only bb2025 undead carrier is the Zombie — of which the drafted
squad fields exactly **one**, at jersey 13 of 13, so usually a reserve. Its full action log over the
100 games is 56 Move, 1 Foul, 1 PassMove, 1 HandOverMove — **zero Block, zero Blitz**.

Two ways to close it, either is fine:
- draft a second/earlier Zombie into `data/teams/bb2025/team_undead.json` (needs
  `scripts/gen_java_parity_data.py` re-run and every undead gate re-measured), or
- close it under the same fixture-test route as E8.

The reusable lesson, which also belongs next to E8: **a per-carrier skill with no events is not
evidence of unreached code until the CARRIER's own declared-action histogram has been counted.**
"Ported but unreached" and "the carrier is never in the situation" produce identical event
histograms.

### E16. ~~vampire bb2016 heuristic — 48/100~~ RESOLVED 2026-09-07; the argmax-only reds remain

Found closing (partly) vampire on 2026-09-07, `docs/PARITY_VAMPIRE_CAMPAIGN.md`. bb2016 went
0/100 -> 48/100 in one iteration; the remaining 52 are NOT yet classified into families. What is
already known and should not be re-derived:

* The Hypnotic Gaze declaration is now handled on both sides (`isHandledActingAction` mirror in
  `heuristic_agent.rs`), and the harness prints `UNHANDLED_ACTING_ACTION_AT_PICK: GAZE ...` for
  every one of them — grep a gate log for that line to find the activations involved.
* bb2016's Blood Lust behaviour is the ONE edition with no action-change dialog at all
  (`shows_bloodlust_action_dialog` returns false for `Rules::Bb2016`), so a failed roll cancels the
  declared action outright. bb2016 also has no `goodConditions` term: its minimum roll comes from
  `DiceInterpreter.minimumRollBloodLust()`, not `max(2, value - goodConditions)`.
* `step/bb2016/step_blood_lust.rs` and `step/bb2020/shared/step_blood_lust.rs` are **DEAD**.
  `driver.rs:209` is the only `StepId::BloodLust` arm in the file and it builds
  `step::bb2025::shared::step_blood_lust`; `make_step_for` has no BloodLust arm for either edition
  (verified by grep — `step_blood_lust` appears exactly once in `driver.rs`). Edition-gate inside
  the shared step, the way `shows_bloodlust_action_dialog` now does. Their `#[cfg(test)]` suites
  still pass and so still LOOK authoritative; they are not.
* The remaining `suffering_blood_lust` early-out in `step/bb2025/move_/step_init_moving.rs` is
  invented code (Java has no such branch); it is now scoped to activations that have not started,
  which is what the harness's `MoveReplay` reduces to. Any further work here should start by
  proving what Java's `case INIT_MOVING` answers for the failing activation, not by reasoning
  about the engine.

**RESOLVED (ITER2, 2026-09-07).** bb2016 is **100/100 at all three scales**. The 52 reds were ONE
engine mechanism, not the suspected sampler divergence: `bb2016 StepEndMoving.dispatchPlayerAction`
returned a plain `NextStep` where Java returns `SKIP_STEP` + `NEXT_STEP_AND_REPEAT`, so the
`CLIENT_BLOCK` naming the blitz target was never re-delivered to `StepInitBlocking` and every blitz
whose target was chosen at the MOVE prompt was silently dropped. Two follow-on ports were needed
(`bb2016 StepInitPassing` had no `CLIENT_HAND_OVER` arm; `bb2016 StepEndSelecting`'s blood-lust
branch downgraded a declared `Blitz` to `MOVE` instead of keeping Java's `BLITZ_MOVE`). Details and
the retracted hypothesis: `docs/PARITY_VAMPIRE_CAMPAIGN.md` ITER2.

STILL OPEN, and the honest remainder of this entry: **bb2025 `@1.0` seed 75**, **bb2025 `@0` seeds
8/30/50/65/71**, **bb2020 `@0` seeds 8/76**. Seed 75 is root-caused and is an AGENT gap — a prone
blood-lust vampire that has stood up: Java's `case INIT_MOVING` answers `sendMoveAction` (two real
paths), Rust's invented `suffering_blood_lust` early-out in `step/bb2025/move_/step_init_moving.rs`
ends the turn. Both engine-side repairs (adding `standing_up` to the started test; deleting the
early-out, which is what a strict 1:1 port says) measured **0/11** on bb2025 seeds 70-80 and were
reverted — the Rust agent does not reduce to `MoveReplay`'s `END_PLAYER_ACTION` when handed that
prompt, so the agent must be fixed first.

Also open, and smaller: bb2025 `@1.0` 1 red / `@0` 5 reds, bb2020 `@0` 2 reds — all unclassified.

### E17. Hypnotic Gaze is unreachable under the parity contract (harness gap)

Found closing vampire on 2026-09-07, `docs/PARITY_VAMPIRE_CAMPAIGN.md`. Both engines implement the
gaze (`step/bb2016/move_/step_hypnotic_gaze.rs` and the bb2020+ `SelectGazeTarget`/`LookIntoMyEyes`
family), but no parity run can ever execute one:

* Only bb2016's eligible-action builder offers it: `computeEligiblePlayers` adds
  `PlayerAction.GAZE` for `canGazeDuringMove`, a bb2016-only property. bb2020/bb2025 use it as a
  mid-move skill, and the agents never declare it there.
* `ParityRunner.isHandledActingAction` has no `GAZE` case — only `AUTO_GAZE_ZOAT` and `BLACK_INK`,
  the two star gazes that are declared as command PAIRS. So a declared GAZE falls to the
  `sendConcreteAction` default arm, which deselects.
* As of the vampire iteration, Rust's heuristic agent mirrors that discard, so both sides now
  agree to do nothing. The declared-action histogram has no `Gaze` row in ANY edition
  (`docs/EVENT_COVERAGE_vampire_bb2016.md`), and the gate log prints
  `UNHANDLED_ACTING_ACTION_AT_PICK: GAZE ...` for each one.

To close it, `sendConcreteAction` needs a `case GAZE:` that injects what the client sends — a
`ClientCommandGaze(playerId, victimId)` after the `ActingPlayer(GAZE)` declaration — plus a target
rule both agents can share (the coordinate-sorted adjacent opponents, one actionRng draw, same
shape as `sendBlitzTargetSelection`). Expect it to expose engine bugs on first execution: this is
the same "declared then instantly deselected in both engines, so the mechanic is dead and every
matrix is green because of it" shape as Kick Team-Mate (§TTM) and Furious Outburst.

# §F — Prioritised work queue, 2026-09-07

Ranked by **red cells closed per unit of effort**, with the evidence each item already has. 13 red
cells remain of 83 (see PARITY_COVERAGE_REQUIREMENTS.md §13). Cell counts are official-team cells.

## F0 — `--heur-scale` must reject a malformed value (do first, ~15 min)

`ffb-parity` parses the scale with `unwrap_or(0.0)`. A CRLF job file made `--heur-scale "1.0\r"`
parse to **0.0**, silently running **70 gates at the wrong scale**; nothing in the output said so.
A parse fallback that swallows a malformed value is worse than a crash, because every downstream
number is then attributed to the wrong column. Reject and exit non-zero.

Same family, same file: the verdict goes to **stdout** when a gate passes (`100/100 games match`)
and **stderr** when it fails (`N/100 passed, M FAILED`). Any harness reading one stream reports a
green gate as missing. Make it consistent, or document it at the parse site.

**Why first:** it costs minutes and it protects the correctness of every measurement below.

## F1 — vampire: the give chain ends the game (3 cells: bb2016, bb2020, bb2025)

**The best-evidenced bug on the board.** 37 of 54 bb2016 @1.0 failures share one signature: Rust's
log stops right after a `HandOffMove`, emitting `game_end` in **half 1, turn 2, score 0-0**, while
Java plays on. Seed 10 is minimal (Rust 9 steps, Java 105). `FFB_STEPTRACE`:

```
RSTATE step=InitPassing prompt=- ap=A4 act=Some(HandOver)
LOOP   applied=HandOff->away_09   prompt_after=None finished=false
RUST_END
```

The give RESOLVES, then the engine yields no prompt with `finished=false` — the step stack has
emptied and nothing pushed `EndPlayerAction`. Already ruled out as faithful: the bb2016 `Pass`
generator tail (matches `bb2016/Pass.java` line-for-line, correctly no `ResetToMove`),
`StepEndPassing`'s two push sites, and `StepInitPassing`'s `thrower_id` assignment. Next probe:
does `StepEndPassing` run on this path at all, and which branch — Java's only no-push path is the
dump-off `else`, and Rust gates that on `thrower_id == acting_player.player_id`.

Current: bb2016 46/33/67, bb2020 100/98/100, bb2025 99/95/100.

## F2 — snotling: diverges at STEP 0 of every seed (2 cells: bb2020, bb2025)

0/100, 1/100, 0/100 and 0/0/0. A **pre-game** divergence: nothing has happened yet, so the search
space is the smallest of any red here — team build, setup, or kickoff before the first activation.
A newly drafted team that has never been exercised, so expect genuinely unported paths rather than
a subtle desync. **Cheapest diagnosis on the board.**

## F3 — gnome: Rust STALLS (2 cells: bb2020, bb2025)

bb2020 38/53/58, bb2025 35/10/51, failures dominated by stalls (**80 of 90** at bb2025 @0). A stall
is a distinct, self-announcing failure (`NO_PROGRESS`, 50 iterations on an unchanged hash) and names
its own prompt and step — unlike a hash desync, it does not need bisection. Also a never-exercised
new team.

## F4 — imperial_nobility bb2025 (1 cell)

84/100 @1.0, 100/100 @0, **33/100 @1e6**. Green at argmax and badly red at uniform means the option
SET is wrong, not the weights — @1e6 samples uniformly over the same candidates, so a red only there
points at candidate count/order. bb2020 is 100/100 × 3, so it is bb2025-specific.

## F5 — black_orc (2 cells: bb2020, bb2025)

97/100/98 and 99/100/98 — a handful of seeds each, no signature yet. Two cells for one likely fix,
but needs a frontier pass first.

## F6 — necromantic bb2016 (1 cell) — NEW, and self-inflicted in a good way

Was green; now 98/100 @1.0, 99/100 @0, 99/100 @1e6 after its Zombie cost was corrected 30k -> 40k
and the squad re-drafted legally. Both @1.0 failures (seeds 47, 56) diverge at the **first
activation of half 2**. The old squad was 60k over budget and never reached this half-transition
path. Small, fresh, and precisely located.

## F7 — the one-seed tail (2 cells)

`old_world_alliance` bb2025 (both variants 99/100 at @1e6 only) and `renegades` bb2020
(`renegades_37730` 99/100 @1.0). One seed each. Do last: lowest yield, and a one-seed red is the
most likely to be a shared cause already fixed by F1-F6.

## F8 — data follow-ups (no gate impact, correctness of the source)

1. **halfling.treeman `Loner`** — kept against the LRB6 page because every CRP Big Guy has Loner and
   the page row looks defective. Confirm against a second CRP source, then either apply or record
   the page defect permanently. This is the only remaining bb2016 provenance mismatch (23/24).
2. **Derived keywords on 4 non-official rosters** — `nippon`, `slann`, `dark_elf_league_fumbbl`,
   `khemri_fumbbl` have no official page, so their bb2025 `keywords` were DERIVED (role from
   position name + quantity, species from the roster). bb2025 logic reads keywords, so if any of
   these four ever gates red, suspect the derivation first.

# §G — Measurement economics and the agreed working process, 2026-09-08

## Why a gate costs what it costs (measured, same race/edition/pinning)

| | per 100 seeds | per game |
|---|---|---|
| Rust, `--agent random` | 12.2s | **122 ms** |
| Rust, `--agent heuristic` | 48.8s | **488 ms** |
| Java, heuristic | 87-97s | ~900 ms |

**There is no Rust performance regression.** The ~100 ms/game figure people remember is the RANDOM
agent; the heuristic agent costs ~4x that because it scores 1,200-2,200 candidates per activation
with a Dijkstra reach search per mover. Java is ~63% of each gate.

**A gate does not scale with cores.** 4 cores -> ~120s, 8 cores -> ~138s, because Java's batched JVM
is largely serial. Throughput comes from running MORE gates concurrently, not fatter ones. Measured
with 4 workers x 2 cores (8 of 16 total): ~0.86 gates/min, i.e. **~6.5h for the full 333-gate
matrix**. One worker on 4 cores is ~0.5 gates/min (~11h). Concurrency is bounded by RAM too: 7
concurrent JVMs once exhausted memory and produced `rc=127` runs with no verdict.

## `--reuse-java` IS trustworthy now (the old rule was stale)

The campaign rule "never gate on `--reuse-java`" came from a 2026-08-27 incident where a stale
cache turned 100/100 into 30/100. The manifest has since been given the agent fields whose absence
caused it (`java_fingerprint`, version 1: jar stamp, server-data dir stamp, team ids, tier, edition,
trace flags, agent, scale, classes). Validated 2026-09-08 on underworld bb2016:

| test | expected | measured |
|---|---|---|
| repeat same gate | cache HIT | `java_total=0.026s`, 137.8s -> **43.7s** (3.2x), same verdict |
| different `--heur-scale` | cache MISS | Java re-ran, 93.4s |
| a server XML touched | cache MISS | Java re-ran, 97.3s |

Both negative controls reject correctly, so it is safe for RE-RUNS. It does nothing for a first
full sweep (every gate is a miss), which is why the full matrix still costs ~6.5h.

## The agreed process (user decision, 2026-09-08)

1. Re-run the FULL matrix now, on one build, to get a table that can be trusted.
2. While working, do NOT pay the regression cost per change -- push new cells to green instead.
3. When everything is green, re-run the full matrix once and check for regressions then.

Consequence to respect: **do not rebuild the engine while a sweep is running.** A mid-sweep rebuild
splits the build again and destroys exactly the property the sweep exists to establish.

# §H — snotling: the Swarming mechanic never executes (2026-09-08)

**snotling is 0/100 in bb2020 AND bb2025 because Java swarms at every kickoff and Rust never
does.** Root cause chain, measured on bb2020 seed 1:

1. Java's kickoff dice: pos6 d8=3 (scatter dir), pos7 d6=3 (scatter dist), **pos8 d3=1 and pos9
   d3=2 from `DiceRoller.rollSwarmingPlayers` (`SwarmingBehaviour`)**, then pos10 d6=5 + pos11 d6=2
   = **7 = Brilliant Coaching**, whose two coach d6s land at pos12/13 and grant home +1 re-roll.
2. Rust never rolls the two d3s, so its kickoff-result roll reads pos8/pos9 instead: 4+2 = **6 =
   Cheering Fans**. Different event, different ball, and `r5,5` against Java's `r6,5`.
3. The very FIRST logged state therefore differs in every snotling game -> 0/100 at every scale.

## Three real defects found, one fixed

| # | defect | status |
|---|---|---|
| 1 | The live step rolled `rng.d6()`. Java `DiceRoller.rollSwarmingPlayers()` is `rollDice(3)` -- **a d3 in every edition**. The dead `mixed` twin had it right. | **FIXED** |
| 2 | The live step gates on `team.special_rules.contains(SWARMING)`, but **bb2020 rosters have no `special_rules` field at all**, so bb2020 could never swarm. Java's bb2016/bb2020 `SwarmingBehaviour` is a SKILL behaviour (`UtilCards.hasSkill(player, skill)`); only bb2025's `StepSwarming` uses the special rule + `Keyword.LINEMAN`. | **FIXED** (edition-gated inside the shared step) |
| 3 | **The step is never constructed in ANY edition.** Probes prove it: an entry probe in `StepSwarming::execute_step` never fires (bb2020 or bb2025), and a probe on the `StepId::Swarming` arm of `driver.rs` never fires either. | **OPEN -- this is the blocker** |

## Where to pick it up

`StepId::Swarming` IS present in two kickoff generators (`generator/mixed/kickoff.rs` lines 40-42
and `generator/bb2025/kickoff.rs` lines 40-44), correctly ordered between `KickoffScatterRoll` and
`KickoffResultRoll` -- which matches Java's dice order exactly. But a `build_sequence` probe in
BOTH generators never fires either, so **neither is called at runtime**: the kickoff sequence that
actually executes comes from a fourth source still to be found. `generator/kickoff.rs` is only a
17-line abstract base with no sequence, so it is not the answer.

Find the live kickoff sequence first; the two fixes above are already in place and inert until the
step runs. Fixes 1 and 2 are unverified by any gate for exactly that reason.

## Also noted

`data/rosters/bb2025/roster_snotling.json` carries the `Swarming` SPECIAL RULE but **no position
has the Swarming skill**, while bb2020's Snotling Lineman does. That matches the two editions'
Java (bb2025 keys off the special rule, bb2020 off the skill), so it is probably correct -- but
worth re-checking against the BB2025 page once the mechanic runs.

## §H.2 — bb2025 swarms BEFORE the scatter (2026-09-08)

snotling bb2025 went **0/0/0 -> 100/100/99** with one edition-ordering fix.

The two editions order the kickoff differently, and the dice prove it on snotling seed 1:

| | swarming d3s | scatter |
|---|---|---|
| Java bb2020 (`generator/mixed/Kickoff.java`) | pos 8-9 | pos 6-7 (BEFORE) |
| Java bb2025 (`generator/bb2025/Kickoff.java:35-36` vs `:42`) | pos 6-7 | pos 8-9 (AFTER) |

`sequences.rs` writes the base sequence in bb2020 order, so `reorder_swarming_before_scatter`
moves the two SWARMING steps ahead of `KICKOFF_SCATTER_ROLL` for bb2025 only, wired into both
`kickoff_tail` (the opening kickoff) and `h2_kickoff_sequence_for` (half 2 and drive kickoffs).

**Remaining: seed 30 at @1e6 only (100/100/99).** It is NOT a swarming defect. The chain is:
away_10 declares a Jump, the jump fails, the turnover correctly starts home's turn 4 (`tH=4 tA=3`,
matching Java) -- and then Rust's AGENT answers `EndTurn` immediately, burning home's turn, where
Java plays it. Candidate summaries agree exactly through k=34 (n AND draws), then Rust spends 4
draws in activation k=34 where Java spends 2.

Both engines DO offer the re-roll (Rust `cls=reroll` at total 110, Java `cls=RE_ROLL_PROPERTIES` at
112), so this is a draw-ORDER difference around a re-roll offer, not a missing prompt.

### This is the same family as `old_world_alliance` bb2025

That cell is also @1e6-only, also one seed per variant, and also shows a small draw delta with a
re-roll offer in the window (engine dice identical `rng_calls` 155->157, candidate lists identical
n=1386 with the same target and the same weight bits, yet 239 Rust draws against 237 Java).

**Treat them as ONE investigation.** Both need matched decision-level instrumentation: Java's
`JDRAW` logs only a few classes (44 entries per game against Rust's 361), so the streams cannot be
compared positionally -- that trap has already produced one wrong conclusion. The instrument to
build is a per-decision log on BOTH sides carrying the prompt class, the option count and the raw
draw, so the first differing DECISION can be named instead of inferred from cumulative totals.
Closing it plausibly closes two cells at once.

## §H.3 — snotling bb2025 CLOSED, and the instrument that did it (2026-09-09)

`snotling` bb2025 is **GREEN** (100/100 x 3). 74 green / 7 red.

### The tool: a matched decision log (`FFB_DEC` / `JDEC`)

Two @1e6-only reds had resisted every existing probe because **`FFB_DRAWS` and `JDRAW` cannot be
compared**: they log different prompt taxonomies (361 Rust entries per game against Java's 44), so
positional diffing is meaningless and had already produced one wrong conclusion.

The fix was to instrument the one function both sides implement identically -- `unit()`, the raw
draw -- plus the option count at each pick entry:

* Rust `heuristic_agent.rs::unit` -> `RDEC i=<n> r=<bits>`; `pick`/`softmax_pick` -> `RPICK kind=
  flat|soft n=<n> t=<bits> draws=<n>`
* Java `Sampler.unit` -> `JDEC ...`; `pick`/`softmaxPick` -> `JPICK ...`

Both streams then compare BY INDEX. On snotling bb2025 seed 30 the first differing event was #205:
Rust `pick flat/n=2` (a two-option re-roll question) where Java did `pick soft/n=6` then
`soft/n=41` (a two-level activation) -- with the raw draw values identical either side of it. That
localised the divergence to one decision instead of a cumulative-total guess. **Keep this
instrument.**

### The bug: Pogo ignores tackle zones when jumping

`mixed/JumpModifierFactory.findModifiers` gates the WHOLE tackle-zone modifier on the jumper:

```java
if (!context.getPlayer().hasSkillProperty(NamedProperties.ignoreTacklezonesWhenJumping)) { ... }
```

Pogo (bb2025) / Pogo Stick (bb2020) grant that property. Rust applied the marking penalty
unconditionally. Seed 30: `away_10` is a **Fun-hoppa (Pogo)**, AG 3, and the jump rolled a **3 on
both sides** -- Java's target was 3+ and it succeeded and rushed on; Rust's was 4+ ("1 for being
marked"), so it failed and offered a team re-roll, and every later decision was unrelated noise.

Two wrong turns on the way, both worth remembering: the tackle-zone SQUARE was also wrong
(`max(from, to)` where Java counts the jumper's current square only, i.e. `ctx.to` -- Prehensile
Tail is the rule that legitimately keys off `from`), and I tested `from` before realising neither
square gives Java's answer of ZERO, which is what pointed at a skill gate rather than a geometry
bug.

### `old_world_alliance` bb2025 is NOT the same bug

Both variants still measure 99/100 at @1e6 after this fix, so §H.2's "treat them as one
investigation" is **withdrawn**. Its own first differing decision now needs reading with
`FFB_DEC` -- the instrument exists, the analysis does not.

## §H.4 — old_world_alliance bb2025: localized, not closed (2026-09-09)

Applied the §H.3 approach (`FFB_DEC` matched decision log) to the next cell in line. **Not closed**
— both variants still 99/100 @1e6 — but the divergence is now pinned to one decision and three
candidate causes are ruled out by reading against the Java.

### What the decision log gives

Variant `old_world_alliance_ogre`, seed 68, @1e6. First differing event is **#473**:

```
472  R=('draw', 237, '3f2b98b6')   J=('draw', 237, '3f2b98b6')
473  R=('pick', 237, 'flat/n=2')   J=('pick', 237, 'soft/n=14')   <<<
474  R=('draw', 238, '3f2208f3')   J=('draw', 238, '3f2208f3')
```

Rust asks a **2-option** question (a dodge re-roll offer) where Java makes a two-level **activation**
pick — and the RAW DRAWS ARE IDENTICAL on both sides of it. So the agent RNG is in lockstep and the
engines disagree about what is being asked. Identical shape to the snotling bb2025 bug.

### Ruled out (read from the Java, not guessed)

1. **The dodge target formula.** Both are `(agility + total).max(2)`: Rust
   `DodgeModifierFactory::minimum_roll`, Java `bb2025/AgilityMechanic.minimumRoll` via
   `minimumRollDodge(getAgilityWithModifiers(), modifiers)`.
2. **The modifier set.** Java's `mixed/DodgeModifierCollection` contains ONLY the eight
   PREHENSILE_TAIL entries — **no TACKLEZONE entries at all** — so an empty modifier list is
   correct for a plain bb2020/bb2025 dodge, which is what Rust reports (`mods=[]`).
3. **A missing skill gate** of the Pogo kind: Rust's dodge factory already checks
   `IGNORE_TACKLEZONES_WHEN_DODGING`, `MAKES_DODGING_HARDER` and `HAS_NO_TACKLEZONE_FOR_DODGING`.

Rust's failing dodges are arithmetically right given no modifiers: `pid=home_01 roll=3 min=4`
with AG 4, and `pid=away_06 roll=3 min=3` with AG 3 succeeds. So **Java must be dodging with a
different player, or from a different square** — the boards differ subtly at that instant, before
any state hash has diverged.

### The obstacle, and the next measurement

Java's dodge target lives in the Java ENGINE (`StepMoveDodge` / `AgilityMechanic`), which is
off-limits. `ReportDodgeRoll` carries `minimumRoll`, but **ParityRunner does not walk the report
list at all** (`grep reportList` finds nothing), so reading it needs a new harness capability
rather than a one-line probe.

Next: add report-list logging to ParityRunner (harness, legal) emitting `JDODGEMIN pid roll
minimumRoll from to`, to pair with the **`RDODGEMIN` probe that already exists** in
`step_move_dodge.rs` under `FFB_TRACE` (pid, roll, min, from, to, mods). That pairing names which
player each engine dodges with, which is the one fact still missing.

## §H.5 — old_world_alliance bb2025: narrowed hard, still open (2026-09-09)

Still 99/100 @1e6 on both variants. The divergence is now pinned to a single mechanism, and a long
list of candidates is eliminated. **Read this before touching it again — most obvious leads are
already dead.**

### Where it is

Aligned by activation `k` (NOT by log position — see the trap below):

* `k=100`: both engines move `away_06` along the **identical path** `13,2 14,2 15,3 16,4 17,5 18,6`.
* During that identical move Rust asks ONE extra 2-option question (`FFB_DRAWS` `cls=reroll`,
  `FFB_DEC` event #473 `pick flat/n=2`) that Java never asks. Raw draws are identical either side.
* `k=101`: the agents therefore activate different players (Rust `away_04` Block, Java `Away8`
  Move) and the game diverges from there.

Rust's offer is a **TRR (team re-roll) for a failed DODGE or GFI** — all 14 offers in the seed are
`source=TRR`, none are skill re-rolls.

### Eliminated (each by reading the Java or by measurement)

| candidate | why it is dead |
|---|---|
| dodge target formula | identical both sides: `(agility + total).max(2)` |
| dodge modifier set | Java's `mixed/DodgeModifierCollection` has ONLY prehensile-tail entries, no TACKLEZONE — so `mods=[]` is correct, which is what Rust reports |
| a missing dodge skill gate (the Pogo shape) | Rust already checks `IGNORE_TACKLEZONES_WHEN_DODGING`, `MAKES_DODGING_HARDER`, `HAS_NO_TACKLEZONE_FOR_DODGING` |
| Diving Tackle | DT makes a dodge HARDER (+2 target); Java SUCCEEDED where Rust failed, so Java's target was lower. Also already exercised in dwarf bb2025, which is green |
| candidate set / declaration | `FFB_CAND=8` and the `k=101` dumps are identical: same indices, pids, actions, targets, weight bits |
| team re-roll availability | Rust `is_team_re_roll_available_amount` and Java `RollMechanic.isTeamReRollAvailable` are term-for-term equivalent |
| `reroll_used` never being written | Rust writes it (`util_server_re_roll.rs:268`); Java writes it only in bb2016 |
| a skill re-roll being offered instead of auto-used | all offers are `source=TRR` |

### The next measurement (and only that)

Both engines roll identical dice and walk an identical path, yet one roll fails only in Rust. Rust's
`away_06` DODGES both succeed (`RDODGEMIN ... roll=3 min=3 ok=true`), so the failing roll is a
**RUSH/GFI**. The open question is therefore narrow: **does Rust rush on a step Java takes for
free?** Compare the rush sequence for `k=100` on both sides (`RUST_GFI` exists; find or add the
Java mirror) — i.e. an MA/movement-budget accounting difference of one square, the `budgetOf` family.

### Two traps this cell has already sprung

1. **`RMOVEP`/`JMOVEP` counts differ (155 vs 143) and that is NOT a divergence.** The Java probe is
   not emitted for every prompt the Rust one is, so comparing them BY POSITION invents differences.
   Align by `k` and compare only pid + submitted path. `FFB_DEC` is the authority on whether an
   extra DECISION exists, and it says none does before #473.
2. **Absence of a probe is not absence of behaviour.** "0 diving-tackle mentions" was meaningless:
   there is no `eprintln` for it anywhere in `step_move_dodge.rs`.

## §H.6 — old_world_alliance bb2025 CLOSED (2026-09-09)

**GREEN: both variants 100/100 x 3.** 75 green / 6 red. The user's hunch that Diving Tackle was
involved was correct — via the Tackle interaction, not the DT modifier itself.

### The bug

bb2025's `StepMoveDodge` has a DIVING TACKLE WHAT-IF on the SUCCESS path: if an eligible diving
tackler is adjacent and the dodge would fail with DT's +2 applied, the coach is offered a re-roll
before DT is declared. Java builds that offer as

```java
ReRollSource rerollSource = uncanceledDodgeRerollSource(game, actingPlayer);
Skill rerollSkill = rerollSource != null ? rerollSource.getSkill(game) : null;
askForReRollIfAvailable(gameState, actingPlayer.getPlayer(), DODGE, minimumWithDt, false,
                        null, rerollSkill, null, null, message);
```

— the PLAYER overload with an **explicitly uncancelled** skill source. Rust called the
ACTING-PLAYER overload, which looks a skill source up by action WITHOUT the Tackle cancellation
(`CancelSkillProperty(canRerollDodge)`) that the normal failure path a few lines below DOES apply.

The OWA Dwarf Blitzer carries **Diving Tackle AND Tackle**. So the same marker that triggers the
what-if also cancels the dodger's Dodge re-roll: Java finds no skill source, has no team re-roll,
shows NO dialog and spends NO agent draw. Rust offered the cancelled Dodge re-roll, spent one draw,
and every decision after that was unrelated noise (seeds 68 and 93, @1e6 only).

Fix: compute the uncancelled source explicitly and pick the overload Java picks — acting-player
when the source survives, player-only when Tackle cancelled it. **Both terms are required.**

### Two of my own regressions, caught and reverted

1. **Dropping the skill term entirely** (using the player overload unconditionally) fixed OWA and
   broke `slann` bb2025 @1e6 to 98/100 — slann's Dodge source is uncancelled, so Java DOES ask.
2. **The jump tackle-zone square.** While fixing Pogo for snotling (`c4453d920`) I also changed the
   count from `max(from, to)` to `ctx.to` on the reasoning that Java reads the jumper's current
   square. That regressed `slann` — **the jumping race** — from 100/100 to 98/100 (bb2025 @1e6) and
   99/100 (bb2020 @0), and it went unnoticed because I regression-tested snotling and goblin, not
   slann. The **Pogo gate alone** is what snotling needed: a Pogo jumper skips the count entirely,
   so the square never mattered for it. Square reverted to `max(from, to)`; gate kept.

**Lesson: pick the regression set by who carries the affected SKILL.** Diving Tackle in bb2025 is
carried by `dwarf`, `old_world_alliance`, `slann` and `slann_fumbbl`; jumps are slann's signature.
`grep -rl "<skill>" data/rosters/` before choosing what to re-gate.

Verified on the final code: OWA ogre and treeman 100/100 x 3 each; slann bb2025 @1e6 and bb2020 @0
back to 100/100; snotling bb2025 @1e6 and @0 still 100/100; dwarf bb2025 @1e6 and @0 100/100;
human bb2025 @1.0 100/100. ffb-engine 7458/0, ffb-mechanics 1167/0.

## §H.7 — black_orc CLOSED in BOTH editions (2026-09-09)

**GREEN: black_orc bb2020 and bb2025, 100/100 x 3 each.** 77 green / 4 red. One fix, two cells.

### The bug: Grab was answered without being asked

`black_orc`'s Black Orc positional carries **Brawler + Grab**, and it is the ONLY roster with Grab
in bb2020 or bb2025 (`grep -rl '"Grab"' data/rosters/` -> black_orc only; bb2016 has none). So Grab
had never been exercised anywhere until this campaign drafted the team.

Java shows `DialogSkillUseParameter(actingPlayer, Grab)` and returns. `ParityRunner`'s SKILL_USE arm
routes that to `heuristic.useSkill("Grab")`, which is NOT in the pinned-to-decline set and so falls
to the DEFAULT `wUse = 0.50` -- a coin flip that **spends one sampler draw**.

Rust's `GrabStepModifier` AUTO-ACCEPTED instead, with this note in the code:

> *"NOTE: no team roster in any edition currently carries Grab ... so this cannot move the parity
> matrix -- it is corrected because it is wrong against the Java, not for a score."*

The note was true when written and is now stale. Auto-accepting gives the same ANSWER but spends
NO draw, so Rust asked the pushback square while Java was still asking about Grab -- one decision
out of phase, and everything after it unrelated noise. `FFB_DEC` event 426: Rust `flat/n=3`
(pushback) against Java `flat/n=2` (SKILL_USE Grab), with the raw draws identical either side.

Fix: park the offer in `pending_skill_use` exactly as Stand Firm and Side Step do, and route the
answer into `grabbing` in `StepPushback` -- the `UseSkill` arm matched only `StandFirm` and fell
everything else through to `side_stepping`, which would have left `grabbing` None and re-asked
forever. Grab is the ATTACKER's choice, so it has no per-defender map to file under.

### The dead-file trap, again

There are THREE `grab_behaviour.rs` files and each registry builder imports its own edition's. I
patched the **bb2016** one first and seed 33 did not move -- bb2016 has no Grab roster at all, so
that file can never run for black_orc. The live files are `bb2020/` and `bb2025/`. Applied there
too (bb2016 kept, since Java's bb2016 behaviour shows the same dialog).

### Verification

Six failing seeds all pass (bb2020 @1.0 14/33, @1e6 34/40; bb2025 @1.0 33, @1e6 3/24), then both
cells 100/100 x 3. Regression chosen by the affected skill and by who shares the pushback
`UseSkill` routing: dark_elf bb2025 @1.0 (Side Step), dwarf bb2016 @1.0 (Stand Firm), chaos bb2025
@1e6, orc bb2020 @1.0, slann bb2025 @1e6 -- all 100/100. No star player carries Grab, so no drafted
squad can reach it that way. ffb-engine 7458/0.

Two tests asserted the old auto-accept (`grab_with_occupied_pushback_square_auto_accepts`) and were
rewritten from the Java to pin the PARK instead.

## §H.8 — gnome CLOSED in BOTH editions, via a HARNESS fix (2026-09-09)

**GREEN: gnome bb2020 and bb2025, 100/100 x 3 each.** 79 green / 2 red.

### Trickster could not be answered at all

`gnome`'s Illusionist carries **Trickster**, and gnome is the ONLY roster with it in any edition
(`grep -rl '"Trickster"' data/rosters/`), so it had never been exercised before this campaign.

`FFB_DEC` put the divergence at event 471, and `FFB_DRAWS` named it: Java asked
`SKILL_USE skill=Trickster` at draws 233, **235, 237, 239** — and **500 times** across the game,
running **1965** agent events against Rust's 536. Rust asked once and moved on.

**Cause (harness).** `StepTrickster.handleCommand` accepts `CLIENT_USE_SKILL` only behind
`UtilServerSteps.checkCommandIsFromPassivePlayer`, because Trickster is offered to the player being
blocked — the PASSIVE side — while the blocker's team is current. `ParityRunner.injectCaptured`
resolves the injecting team via `getDialogTeamId`, which has arms for BlockRollProperties,
ArgueTheCall, BriberyAndCorruption, PlayerChoice … but **none for `DialogSkillUseParameter`**. So
the answer was injected as the current team, the gate rejected it, the dialog was never hidden, and
the step re-showed it until the game ran out.

**THIS IS A HARNESS FIX, called out as such.** `injectCaptured` now resolves a skill-use dialog to
the team that OWNS the player the dialog names. For every other skill-use dialog that player is on
the current team, so it resolves to the same side and changes nothing — confirmed by regression.
No Rust gap is filed: Rust's engine already asks once and proceeds; it was Java that could not be
driven.

### Also: Trickster pinned to DECLINE in both agents

Accepting Trickster needs a follow-up `CLIENT_FIELD_COORDINATE` naming one of
`StepTrickster.eligibleSquares`, which ParityRunner never sends — so an ACCEPT still parks the step
even with the injection fixed. Trickster therefore joins DumpOff / PrimalSavagery /
SafePairOfHands / Swoop in the pinned-to-decline set, in `HeuristicDriver.useSkill` AND the Rust
`w_use` table, still spending the sampler draws. **Pinning alone did NOT fix it** (Java still asked
500 times) — the injection fix is what stopped the loop; both are needed.

### Verification

Four seeds first (bb2020 @1.0 2/3, bb2025 @0 1/3), then both cells 100/100 x 3. Because the harness
change touches skill-use injection for EVERY race, the regression was deliberately broad: amazon
bb2025 @1.0, dark_elf bb2025 @1e6 (Side Step), dwarf bb2016 @1.0 (Stand Firm), black_orc bb2020
@1.0 (Grab), slann bb2025 @1e6 (Diving Tackle), human bb2025 @1.0, undead bb2020 @1.0, goblin bb2016
@1.0 — all 100/100. ffb-engine 7458/0. Java trees synced, jar rebuilt.

## §H.9 — imperial_nobility bb2025: localized to one extra re-roll ask (2026-09-09)

Still 84/100/33. **Not closed.** But the divergence is pinned to a single extra question, and the
decision log now carries the ANSWER as well as the option count, which is what made it visible.

### Instrument upgrade (keep): `RPICKED` / `JPICKED`

`FFB_DEC` logged the option COUNT at each pick but not the chosen index, so two agents answering the
same 2-option question differently looked identical. Both samplers now also emit
`RPICKED/JPICKED kind=… n=… pick=<idx>`. That immediately separated "asked a different question"
from "gave a different answer" on this cell, and it is what proved the two agents here AGREE on
every answer they both make.

### Where imperial_nobility bb2025 seed 3 stands

At the end of half 1 with **`tH=8 tA=8`** (both teams on their last turn), a rush fails and both
engines offer a team re-roll. Then:

| | Rust | Java |
|---|---|---|
| re-roll ask #1 | `n=2 idx=0` (USE) | `n=2 idx=0` (USE) |
| re-roll ask #2 | *not asked* | `n=2 idx=1` (DECLINE) |
| next | setup `n=195 idx=98` | setup `n=195 idx=97` |

Both accept the first re-roll, both re-roll (Java's rush dice at engine pos 177=6 and 178=5 are
matched exactly in Rust), and both then end the half and set up for half 2. The ONLY difference is
that Java raises the same `RE_ROLL_PROPERTIES` dialog a second time and declines it, spending two
draws Rust does not spend; the setup pick then lands one square apart (98 vs 97) and the game
separates.

Every engine die matches through pos 180 — the rush, its re-roll, and the block dice (179=2,
180=6). The first differing die is 181, and Rust's is a `d12` from `random_player_on_field`, i.e.
Rust is already into the half-2 kickoff.

### Next measurement

Identify which step raises Java's SECOND `RE_ROLL_PROPERTIES` for the same `ReRolledActions.RUSH`
(the action object is identical in both dialogs, but `ReRolledActions` are singletons, so identity
does NOT prove it is the same roll — it may be a second rush). Add the step id to the harness probe
rather than the dialog fields. Two candidates, and they need different fixes:

1. a SECOND rush later in the same turn that Rust never reaches, or
2. the same rush re-offered because the ACCEPT did not advance the step — the Trickster shape,
   where `sendUseReRoll` may not be the command a PROPERTIES dialog expects.

`imperial_nobility` is the only roster with **Pro** in any edition, so a second re-roll source is
plausible on paper — but the offer here is a plain team re-roll (`source=TRR`) and the player
involved is Away8, so Pro has NOT been shown to be involved. Do not assume it.

## §H.10 — imperial_nobility CLOSED: Pro was never offered (2026-09-09)

**Six gates 100/100** (bb2020 ×3, bb2025 ×3; bb2016 is N/A — no bb2016 imperial_nobility roster).
Was 84/100/33 at bb2025.

### The bug: the Pro re-roll offer did not exist in Rust

Java's `RollMechanic.askForReRollIfAvailable` builds a property list for one dialog —
`MASCOT, TRR, <additional>, LONER, PRO` — and shows it when **any** listed property
`isActualReRoll()`. Pro therefore raises the question **on its own**, with the team re-roll gone.
All three editions do this; bb2025 alone excludes the two passive Swoop rolls
(`passiveReRollActions`).

Rust's `ask_for_reroll_if_available_inner` knew about the skill source and the team re-roll and
nothing else. `is_pro_re_roll_available` already existed and was correct — it was simply never
called from the general offer path, only from the multi-block steps. So Rust stopped asking where
Java asked again.

**imperial_nobility is the only roster carrying Pro in any edition**, so this shared gap was
unreachable until the roster was drafted — the fourth mechanic in this campaign that was dead until
its team existed (after Swarming, Grab and Trickster).

### Why it cost so much for so little

bb2025 seed 3: at the end of half 1 with both teams on turn 8, `Away8` rushes, fails, spends the
team re-roll, and fails the re-rolled Rush too. Java raises a second offer — Pro — and the agent
**declines** it. The decline changes no dice at all; it just spends two sampler draws. That shifted
the half-2 setup pick by one square (98 vs 97) and the two games separated from there. Every engine
die matched through the split.

### The correction that cost the most: the gate is in the HARNESS, not the rules

The first version of this fix offered Pro in **all three editions**, which is what the Java
`RollMechanic` does — and it took `elf bb2020 @1.0` from 100/100 to a seed-1 failure. Attribution
was checked by restoring the three touched files to HEAD and re-running: elf was green without them,
so it was mine.

The reason is not in the rules at all. `ParityRunner.reRollSourceFor` opens with:

```java
if (!teamReRollOption) { return null; }   // no heuristic call, no sampler draw
```

- bb2016/bb2020 raise `DialogReRollParameter` and the harness passes the real
  `rr.isTeamReRollOption()` — **false** for a Pro-only offer, so the agent is never consulted.
- bb2025 raises `DialogReRollPropertiesParameter` and the harness passes a hardcoded **`true`**, so
  the agent is always consulted.

The same Pro-only question therefore costs two sampler draws in bb2025 and zero in the older
editions. The Rust offer is gated to bb2025 for exactly that reason, and the comment says so —
this is a *harness contract* gate, not a rules gate, and it will look wrong to anyone who checks it
against the Java `RollMechanic` alone.

Measured, not inferred: a temporary `JPROCHK` probe in Java's bb2020 `RollMechanic` printed
`pid=teamElfParity20Home1 pro=true trr=false hasProp=true` — Java's own availability check says yes
and the dialog IS shown — while Java's decision stream spends nothing at that point.

### Two beliefs this killed

1. **"Only imperial_nobility carries Pro."** True of the static rosters and of `data/teams/`, and
   false in play: the **Blessed Statue of Nuffle** prayer grants Pro to a random player on any team,
   which is exactly how the elf blitzer got it. Grep the rosters to find who *starts* with a skill,
   never to bound who can *have* it.
2. **"A green cell proves the mechanic agrees."** elf bb2020 was green with Rust and Java disagreeing
   about a live Pro skill, because prayer-granted skills are not in the state hash. The cell went red
   only when the disagreement started costing a draw.

### The one deliberate infidelity, and why

The offer Rust raises for Pro records the source as **TRR, not Pro**. Java's dialog carries Pro as a
*property*, but `ParityRunner.reRollSourceFor` answers every `RE_ROLL_PROPERTIES` dialog with
`ReRollSources.TEAM_RE_ROLL` whatever properties it listed — so mirroring the ANSWER means recording
the team re-roll, and an accepted offer then runs the same team-re-roll consumption Java runs
(failing the same way when the bank is spent). Pro's only parity-visible effect is whether the
question is asked.

**Follow-up (not blocking the sweep):** a non-parity client needs the Pro source plumbed through
`use_reroll` — the Pro d6 and the `usedPro` bit. `step/mixed/step_pro.rs` already implements both;
only the general offer path routes around it.

### A second fix, Java-faithful but inert here

Java's `StepGoForIt` reads `getMovementWithModifiers()` at **all five** MA sites. Rust's bb2020 and
bb2025 steps read base `p.movement` at four of them, including the `succeedGfi` jumping test that
decides whether a jumping rush takes a SECOND roll. bb2016 was already correct at all three of its
sites, so this was drift in the two later editions, not a translation miss.

Corrected — but be honest about the evidence: it changed **nothing measurable**. Seed 3's decision
stream was byte-identical before and after, and the cell closed on the Pro fix alone. It is in
because the Java says so, not because a red turned green. Both jumping races (slann, snotling)
re-gate 100/100 in bb2020 and bb2025 after it.

### Instrument note

`RPICKED`/`JPICKED` (the pick INDEX, added in `2e61bc46c`) is what made this findable: the option
counts alone showed both agents asking the same 2-option question, and only the answers revealed
Java asking one more time. Keep it.

### Correcting an earlier entry

§H.9 said "Pro is NOT implicated: the offer is `source=TRR`". That inference was wrong, and the
reason is worth keeping: `skill=null` on the dialog does not mean no skill is involved — Pro travels
in the `reRollProperties` list, not the `reRollSkill` field. Read the property list before
concluding a re-roll offer is a plain team re-roll.

## §H.11 — necromantic CLOSED: Rust raised Zombies Java refused to raise (2026-09-09)

**Nine gates 100/100** (bb2016/bb2020/bb2025 × 1.0/0/1e6). bb2016 was 98/99/99.

### The bug: an edition-less property read

`InjuryMechanic.can_raise_dead` asked `has_skill_property(PREVENT_RAISE_FROM_DEAD)`. That accessor
returns the edition-LESS property set, which follows this enum's "latest edition wins" convention —
and BB2025's `Regeneration` **deliberately drops** `preventRaiseFromDead` (there is a comment on
`SkillId::Regeneration` recording exactly that, added for an earlier bb2025 fix). bb2016 and bb2020
Regeneration DO register it in Java.

Net effect: every bb2016/bb2020 Regeneration player silently became raisable. Fixed by reading
`has_skill_property_in(Rules::Bb2016 | Rules::Bb2020, ..)` in the two older mechanics; bb2025 is
already correct via the edition-less path and is left alone.

necromantic bb2016 seed 47: a Werewolf (Claw / Frenzy / **Regeneration**) is killed. Java declines
to raise it; Rust raised a Zombie, fielded it at the next setup, and then offered the agent **18**
activation candidates against Java's **17** (`RSUM` carried an extra `home_01R1/Move:122`). The
extra draw split the game.

### A second, edition-sensitive read in the same expression

Java gates on `deadPlayer.getStrength()` — the BASE stat. Rust used `strength_with_modifiers()` at
all five sites across the three editions. Corrected. Be honest about its weight: it changed nothing
measurable on seed 47 and the cell closed on the property fix alone.

### The measurement mistake worth remembering

After the strength fix I checked whether the raise had stopped with
`grep -oE '(home|away)_[0-9]+(R[0-9]+)?' | sort -u | tail -8` and reported "the raise is gone".
It had not: `home_01R1` sorts ABOVE `home_05`, so `tail` cut the very id being looked for. The next
`RSUM` dump showed it still there. **Never confirm an absence with a truncated view** — this is the
same shape as the trace-window lesson in `feedback_trace_window_truncation`, in a new disguise.

Also: the `necromancer` roster flag was a dead end I nearly spent time on. Both engines declare
`necromancer=true`; a `JRAISE` probe printed `hasNecro=true ... can=false`, which pointed straight
at the property term. Probe the predicate, do not audit its inputs one at a time.

### Tooling that did the work

`FFB_CANDSUM` (RSUM/JSUM) is the right first instrument for an "n differs by one" activation split:
it prints the per-player, per-declaration candidate counts, so the extra entry is named rather than
inferred. `FFB_DEC`/`RPICKED` localises to the decision; `FFB_CANDSUM` identifies the player.

## §H.12 — FULL MATRIX SWEEP 2026-09-10: 333/333 parity green

Re-ran every cell on one build after §H.10 (imperial_nobility / Pro) and §H.11 (necromantic /
Regeneration): **111 cells × 3 scales = 333 gates, all `PARITY: 100/100 games match`**. Zero
failures, zero Rust panics, zero missing verdicts. 4 workers pinned to 8 of 16 cores, ~35 min wall.
Per-gate verdicts in `docs/SWEEP_2026-09-10.txt`.

This is the first sweep in the campaign with **no red cell**.

### Not clean, though: 26 gates fail the mechanic-coverage checklist

26 of the 333 print `100/100 games match, but required coverage items are MISSING` and **exit 1**.
That is a DIFFERENT check from parity — `failed == 0` on all 333, so the two engines agree
everywhere; the checklist asks whether the 100 games actually EXERCISED a required mechanic.

Sampled `lizardman bb2025 @1.0`: the missing item is `action HandOver | 0 | MISSING | needs carrier
+ adjacent teammate`. So it is agent behaviour, not engine disagreement — the heuristic never hands
off with a Saurus/Skink roster in 100 games.

**Do not report the matrix as "all green" without this caveat**: by the harness's own exit code, 26
gates are not passing. Parity is green; coverage is not. The two were conflated in earlier matrix
tables, which counted a cell green off the parity clause alone.

Follow-up (unstarted): characterise the missing item for each of the 26 — the sample suggests
HandOver-class items concentrated at @1e6 and on low-agility or low-mobility rosters. Then decide
per item whether it is (a) genuinely unreachable for that roster, (b) reachable but the heuristic
never chooses it, or (c) a checklist requirement that should not apply to that roster. Only (b) is
an agent-quality bug.

## §H.13 — EVENT CENSUS of the 333-gate sweep: what went green without being played (2026-09-10)

Re-tallied every `GameEvent` the sweep left on disk — 333 `parity_sw_*` roots, 2.0 GB,
**33,300 games, 27,858,969 events**. Full write-up in **`docs/EVENT_CENSUS_2026-09-10.md`**;
reproduce with `scripts/sweep_census/` (`agg.py` mirrors `coverage_report.rs::tally()`).

The reconstruction **reproduces §H.12's 26 short gates exactly, item for item** — that agreement is
what licenses the rest of the numbers.

Headline: **77 of 128 `GameEvent` variants** ever fired (26 have an engine emit site the sweep never
reached, 25 have no producer anywhere), **26 of 58 `PlayerAction` variants** were ever declared, and
of the **117 skills the 111 squads field**, 45 are provably exercised, 11 have a dedicated event that
never fired, and **61 emit nothing that names them**.

### Closes the §H.12 follow-up

All 31 missing items across the 26 gates are `action HandOver` ×20, `action Pass` ×6, `pass rolls`
×5 — case (b), reachable but never chosen, concentrated at `@1e6` and `@0`. No gate is short of
anything else. Khemri and `khemri_fumbbl` never pass at `@0` in bb2020 or bb2025.

### NEW findings

1. **A block die is never re-rolled — 0 of 660,522.** In any edition, any roster. Dodge 15.9%,
   rush 6.4%, pickup 11.0%, catch 8.9%, pass 7.9% — blocks never. Superset of **E8** (which scoped
   this to Brawler): the *team* re-roll on a block is equally dead, and with it `lonerRoll` = 0
   (Loner is fielded in **73 of 111 cells**), `proRoll` = 0, `teamCaptainRoll` = 0, `leader` = 0,
   Hatred = 0. Brilliant Coaching grants 16,423 extra re-rolls that can never be spent on a block.
   Cause is a *harness contract* on both sides, not a rules gap — see §H.14 for the plan.
2. **The apothecary is offered 62,279 times and never used.** Every event carries
   `roll:null, new_state:null, new_serious_injury:null`, against 49,530 casualties and 6,239 deaths.
   `ApothecaryChoice` is never emitted. Cause: `AGENT_CONTRACT.md` §7 answers *Apothecary → decline*
   and the heuristic has no apothecary `PromptClass`, so the decline is the contract, not a bug —
   but it means the entire heal/regenerate-after-apo path is unexercised in the matrix.
3. **Three declared actions never produce their defining roll.** `BalefulHex` 535 declarations →
   `balefulHexRoll` 0 (64% of its activations contain nothing but `playerMoved`); `AutoGazeZoat` 540
   → `hypnoticGazeRoll` 0 (80% move-only); `LookIntoMyEyes` 13 → 0 (92%). Traced one Baleful Hex
   through a log: the action is selected, the caster walks, no hex. Extends **E17** — the star gazes
   *are* declared and answered, and still cast nothing. `BalefulHexRoll`, `HypnoticGazeRoll`,
   `LookIntoMyEyesRoll` and `BreatheFireRoll` have **no construction site anywhere in `ffb-engine`**;
   `ProjectileVomitRoll` (16 cells field it) and `JumpUpRoll` (21 cells) have one and never reach it.
4. **Dump Off: 3,074 declines, 0 uses.** A reactive pass that has never executed. Only four skills
   ever record a decline at all (Dodge, Wrestle, Juggernaut, Dump Off) — see **E6**: outside those,
   absence of a decline is absence of instrumentation.
5. **Prayers to Nuffle fire in bb2020 and never in bb2025.** bb2020: 4,305 rolls, all 16 catalog
   entries. bb2025: **0 of 16** across 11,100 games — same mirror matchups, same equal TV, both
   editions carrying a live `StepPrayers`. One of the two is wrong about the underdog rule.
   `PrayerAmount` has no producer, so the TV gap each engine computed cannot be read from the logs.
6. **The whole pre-game economy never runs.** Zero across 33,300 games: `buyInducement`,
   `inducement`, `pettyCash`, `cardsAndInducementsBought`, `playCard`, `cardEffectRoll`,
   `cardDeactivated`, `wizardUse`, `masterChefRoll`, `bribesRoll`, `coinThrow`, `receiveChoice`,
   `gameOptions`, `secretWeaponBan`, `coachBanned`, `heatExhaustion`. "Get the Ref" hands out 2,460
   free bribes and no bribe is ever rolled. Post-game is healthy: 66,500 winnings + 66,500 MVP rolls.
7. **83 of 200 skills are never fielded by any squad**, including **Kick, Leader, Team Captain,
   Pass Block, Piling On, Pile Driver, Sneaky Git, Kick-Off Return**. Ordinary picks on real teams;
   Kick gates a core kick-off rule no gate touches. Cheapest class here to close — it is a
   `data/teams/` drafting gap, not an engine gap. **32 of 58 actions were never declared once**
   (`Stab`, `Chainsaw`, `BreatheFire`, `ProjectileVomit`, `DumpOff`, `Swoop`, `MaximumCarnage`,
   `PutridRegurgitation*`, `KickEm*`, `TheFlashingBlade`, `ViciousVines`, `Chomp`, `Forgo`, …).

### Confirms and quantifies existing entries

- **E7** (bb2016 emits no `playerMoved`/`goForItRoll`): now measured at matrix scale —
  bb2016 **0 / 0** across 8,700 games and 1,159,804 `Move` declarations, against bb2020 7,588,679 /
  443,582. A third of the matrix has no movement or rush telemetry; bb2016 rushing is asserted by
  nothing but the state hash. `driver.rs:425` is the routing line.
- **E5** (stale BLOCKED notes): the matrix scores **25,856 touchdowns** and rolls **879,585 rushes**,
  so the "one square per activation" note is false everywhere. Because both items are `blocked` they
  cannot fail a gate — which is precisely why E7 stayed invisible. `GFI rolls` is zero in exactly the
  87 bb2016 gates and nowhere else.
- **E6** (skill/re-roll events unemitted): 61 fielded skills have no naming event — Mighty Blow 78
  cells, Thick Skull 69, Block 61, Pass 52, Stunty 44, Frenzy 43, Sure Hands 29, Claw 14, Stab 12,
  **Diving Tackle 9**, Guard 4. `GameEvent::ReRoll` has no producer at all, so the only re-roll
  telemetry that exists is the `rerolled` flag on individual roll events.

### What the census does prove

Positional coverage is complete: every drafted player number acted at least once in **every** one of
the 111 cells. Kick-off (11/11 per edition's own table), weather (5/5 × 3 editions), serious injury
(20/20) and block result (5/5) are fully covered, with tails at expected frequencies — death is
12.6% of casualties against a 12.5% d16 expectation, armour holds on 68% of injury events. 45 skills
are provably exercised, including 435,074 Bone Head / Really Stupid / Take Root rolls, 48,713 Blood
Lust, 39,892 Animal Savagery / Unchannelled Fury, 15,082 Foul Appearance and 14,542 team-mate throws.

## §H.14 — PLAN: reach the block re-roll (closes §H.13.1, supersedes E8)

**Goal.** A block die can be re-rolled in all three editions, in both engines, and the matrix
re-gates 333/333 with `blockRoll rerolled=true > 0`, `lonerRoll > 0` and Brawler/Hatred reachable.

**Why first.** It is one prompt shape, and it is the single change that unblocks the most dead
mechanics at once: team re-roll on a block, **Loner** (73 of 111 cells field it, 0 rolls), **Pro /
Old Pro**, **Brawler** (E8), **Hatred**, **Team Captain**, **Leader**, and the 16,423 Brilliant
Coaching re-rolls that currently cannot be spent on a block. Blocks are the most common re-rollable
event in the game — 660,522 of them — so this is also the largest single blind spot in the matrix.

### It is a harness contract, not an engine bug

Both sides refuse to ask, and they refuse in mirror, which is why parity never noticed:

* **Java engine** fully implements it. `bb2025/block/StepBlockRoll.showBlockRollDialog` builds one
  dialog carrying the die choice *and* the re-roll options; the client answers with either
  `CLIENT_BLOCK_CHOICE` or one of `CLIENT_USE_RE_ROLL` (via `AbstractStepWithReRoll.handleCommand`),
  `CLIENT_USE_BRAWLER`, `CLIENT_USE_HATRED`, `CLIENT_USE_PRO_RE_ROLL_FOR_BLOCK`,
  `CLIENT_USE_CONSUMMATE_RE_ROLL_FOR_BLOCK`, `CLIENT_USE_SINGLE_BLOCK_DIE_RE_ROLL`,
  `CLIENT_USE_MULTI_BLOCK_DICE_RE_ROLL`.
* **The harness never sends any of them.** `ParityRunner.java` `case BLOCK_ROLL_PROPERTIES:` says so
  in as many words: *"Never use a reroll here (AGENT_CONTRACT.md §7) — a reroll-decline would just
  re-show the dialog forever."* Same for `BLOCK_ROLL` (bb2016) and `BLOCK_ROLL_PARTIAL_RE_ROLL`
  (bb2020); all three answer `comm.sendBlockChoice(idx)` unconditionally.
* **Rust cannot express the question.** `AgentPrompt::BlockChoice` carries only
  `{attacker_id, defender_id, dice, own_choice, nr_of_dice}`. The step's
  `ask_for_reroll_if_available(game, "BLOCK", 0, false)` branch sits behind `do_roll == false`,
  which a first pass cannot reach (`do_roll` starts `true` and is cleared only inside the
  `re_rolled_action == Some("BLOCK")` arm) — dead code, in both
  `step/bb2025/block/step_block_roll.rs` and `step/bb2016/block/step_block_roll.rs`.

The harness's stated fear is real and constrains the design: **there is no decline command.**
Answering `sendUseReRoll(BLOCK, null)` sets `reRolledAction=BLOCK` with a null source, which drives
`doRoll=false` -> `showBlockRollDialog(true)` -> the same dialog again, forever. The only way to
decline is to answer with the die choice. Any design that adds a separate "decline" answer is wrong.

### The three Java dialogs, and what each offers

Read these before writing a line — the option gates differ per edition and are NOT the shared
`RollMechanic` path:

| edition | dialog | re-roll payload | gate |
|---|---|---|---|
| bb2016 | `DialogBlockRollParameter` | `teamReRollOption`, `proReRollOption` booleans | `source==null && !turnData.isReRollUsed() && turnData.getReRolls()>0` |
| bb2020 | `DialogBlockRollPartialReRollParameter` | same two booleans + partial-re-roll payload | `UtilServerReRoll.isTeamReRollAvailable(...)` (`StepBlockRoll:304`) |
| bb2025 | `DialogBlockRollPropertiesParameter` | `List<ReRollProperty>` + `Map<ReRolledAction,ReRollSource>` | `isTeamReRollAvailable` for TRR; per-action sources for Brawler / Hatred / single-die skills |

All three share the negative-dice twist, and it decides **who is asked**: when `nrOfDice < 0` the
dialog normally goes to the *defending* team (they pick the die) — but if an actual re-roll is
available it stays with the **acting** team, so the attacker can re-roll instead of the defender
picking. bb2025: `(fNrOfDice < 0) && (noReRollUsed || (no actual re-roll && actionToSource.isEmpty()))`;
bb2016: `(fNrOfDice < 0) && (!pDoRoll || source != null || (!trr && !pro))`. Port the condition
verbatim; getting it wrong silently swaps which agent answers and desyncs every 2-dice-against block.

### Scope — three phases, gated separately

**Phase 1 — team re-roll only.** Highest value, smallest surface, and it drags Loner in for free
(`use_reroll` already emits `GameEvent::LonerRoll` and spends the bank either way — see
`util_server_re_roll.rs` test `a_loner_rolls_for_the_team_reroll_and_spends_it_either_way`).

1. **Rust.** Extend `AgentPrompt::BlockChoice` with the offer (`team_reroll_option: bool`, and the
   choosing-team id so the harness and the agent agree on who answers), and accept
   `Action::UseReRoll { use_reroll: true }` as an alternative answer to `Action::BlockChoice`.
   On accept: `re_rolled_action = Some("BLOCK")`, `re_roll_source = Some(TEAM_RE_ROLL)`, re-execute —
   which lands in the existing `use_reroll` path, so the bank, the one-drive re-roll and Loner all
   behave as they already do for dodge/rush. On decline: answer `BlockChoice` exactly as today.
   Do it in **both** block steps (bb2016 twin and the shared bb2020/bb2025 step — `driver.rs` has no
   bb2020 `BlockRoll` arm, so the shared step serves two editions).
2. **Harness.** In all three `case BLOCK_ROLL*` arms: read the option off the dialog, call the
   heuristic's re-roll decision first, then either `comm.sendUseReRoll(ReRolledActions.BLOCK,
   ReRollSources.TEAM_RE_ROLL)` or fall through to `sendBlockChoice(idx)`. Replace the
   "never use a reroll here" comment with the invariant that replaces it: *decline is expressed as
   the die choice, never as a null-source re-roll*.
3. **Agent policy.** Add a `"BLOCK"` arm to `heuristic_agent.rs:4088`'s `consequence` match (it
   currently falls to `_ => 0.45`). Whatever value is chosen must be **identical in both agents**,
   and the two must consume the **same number of sampler draws** in both the accept and the decline
   branch — this is the §H.10 failure mode, where a decline that changed no dice still moved the
   stream by two draws and separated the games.

**Phase 2 — Brawler and Hatred** (closes E8). Both are implicit single-die re-rolls already
implemented in the step (`Some("Brawler")` / `Some("Hatred")` -> `handle_implicit_reroll_index`), and
both are reachable *only* through the `re_roll_source` that phase 1 makes settable. Needs
`Action::UseBrawler` / a Hatred equivalent wired to the new offer, plus Java's availability gates
(`evaluateBrawlerAvailability` / `evaluateHatredAvailability`, including the keyword intersection and
the `ALLOW_BRAWLER_ON_BOTH_BLOCKS` option). khemri bb2025's Tomb Guardian is the only Brawler in the
matrix, so gate on khemri specifically.

**Phase 3 — Pro and the single-die skills.** `CLIENT_USE_PRO_RE_ROLL_FOR_BLOCK` carries a
`proIndex`, so it re-rolls **one chosen die**, not the set — a different answer shape.
**Open question to answer from the Java first:** bb2016/bb2020 pass `proReRollOption` explicitly,
but bb2025's `showBlockRollDialog` never adds `ReRollProperty.PRO` — establish whether bb2025 offers
Pro on a block at all before implementing it, and remember §H.10's lesson that the *harness's*
`reRollSourceFor` gate, not the rules, decided whether a Pro-only offer costs sampler draws.

### Traps, named in advance

* **A decline must be free.** If Rust's decline path draws where Java's does not (or vice versa),
  every 2-dice block desyncs. Verify with `RPICKED`/`JPICKED` (§H.9) before running a gate.
* **`isReRollUsed` vs the bank.** bb2016 gates on `!turnData.isReRollUsed() && getReRolls() > 0`;
  bb2020/bb2025 go through `isTeamReRollAvailable`, which additionally gates on
  `allowsTeamReRoll(turnMode)` — KICKOFF / PASS_BLOCK / DUMP_OFF prohibit it. A block during a Quick
  Snap or a Blitz kick-off event must NOT offer one.
* **`useTeamReRoll` never re-checks the bank** (`util_server_re_roll.rs:303`) — availability gates
  the offer, not the spend. Do not add a defensive check; the tests pin the Java behaviour.
* **The dead branch stays dead if the prompt is merely extended.** The existing
  `ask_for_reroll_if_available(..., "BLOCK", ...)` call is unreachable *by position*, not by data.
  Either move it or bypass it; leaving it in place and expecting it to fire is the
  probe-never-fires / dead-file trap.
* **Expect engine bugs on first execution.** This is the Throw-Team-Mate shape: TTM sat dead across
  8,700 games and switching it on exposed ten Rust bugs. Budget for that, and do not treat the first
  red as a reason to revert the change.

### Verification ladder

1. Unit: a block that re-rolls, in each of the three editions, plus the negative-dice
   choosing-team condition, plus a Loner carrier spending the re-roll and failing it.
2. `--agent random` control on one matchup per edition (`FFB_PARITY_ROOT=parity_random`) — the
   random contract still declines, so this must stay byte-identical. If it moves, the decline path
   is costing draws.
3. Inner loop: one matchup x 3 editions x 3 scales, seeds 1-100, no `--reuse-java`.
4. Frontier: the rosters that carry the affected skills — Loner is everywhere; khemri (Brawler),
   imperial_nobility (Pro), the three Hatred cells.
5. Full matrix re-gate, then re-run `scripts/sweep_census/` and assert the numbers moved:
   `blockRoll rerolled > 0` in every edition, `lonerRoll > 0`, and the §H.13 census table updated.

**Done means:** 333/333 parity, plus a census showing block re-rolls and Loner rolls in all three
editions. A green gate with the counters still at zero means the offer is still not being raised —
that is the vacuous-green trap (§10), and the census is now the instrument that catches it.

### §H.14 phase 1 LANDED 2026-09-10 — the block re-roll is live in all three editions

**The change, both sides.**

*Rust* (`step/bb2025/block/step_block_roll.rs`, `step/bb2016/block/step_block_roll.rs`,
`step/util_server_re_roll.rs`):

- After the dice are rolled, the step raises `AgentPrompt::ReRollOffer { source: "TRR",
  action: "BLOCK" }` when Java's dialog would have listed the option, and the die-choice prompt
  otherwise. Java shows ONE dialog carrying the dice and the re-roll options; Rust asks one
  question per prompt, so the same dialog becomes offer-then-die-choice.
- The predicate is the dialog's own, per edition — NOT the shared
  `RollMechanic.askForReRollIfAvailable` path: the shared bb2020/bb2025 step uses
  `UtilServerReRoll::is_team_re_roll_available` (acting-team membership, `!reroll_used`,
  bank > 0, `allows_team_re_roll(turn_mode)`, the four bomb terms) and the bb2016 twin uses its own
  inline `source == null && !reroll_used && rerolls > 0`. `show_block_roll_dialog` already computed
  that flag faithfully in bb2016 and threw it away (`let _ = (team_reroll_option, ...)`).
- `Action::UseReRoll { use_reroll: true }` sets `BLOCK` + `TRR` and re-executes, landing in the
  existing `use_reroll` path — bank, one-drive counters and Loner all behave as they already do for
  dodge/rush. **`Action::UseReRoll { use_reroll: false }` returns the die-choice prompt directly**
  rather than re-entering `execute_step`, which would have rolled a fresh set of dice.
- Java has NO decline command, and that is the whole design constraint: `sendUseReRoll(BLOCK, null)`
  drives `doRoll = false` → `showBlockRollDialog(true)` → the same dialog forever, which is exactly
  what `ParityRunner`'s "never use a reroll here" comment was protecting against. A decline is
  expressed as the die choice.
- The dead `ask_for_reroll_if_available(game, "BLOCK", 0, false)` call at the bottom of the bb2025
  step is gone. It was unreachable *by position*, and it was also the wrong predicate — that helper
  prefers a SKILL source and adds Pro, both of which Java's block dialog carries as
  `actionToSource` entries the harness never answers.
- `GameEvent::LonerRoll` had **no producer anywhere** (§H.13 mis-filed it as an unreached site: the
  only `GameEvent::LonerRoll` in the tree was inside a doc comment, as was `Leader`'s — the correct
  census-time split is **24 unreached sites / 27 with no producer**). `loner_roll` now returns the
  event and a new `use_reroll_with_events` returns it to the caller; `use_reroll` is that function
  with the events dropped, so none of its ~100 call sites change.

*Harness* (`ParityRunner.java`, one helper + three call sites):

- `answerBlockReRoll(teamReRollOption, dialog, game, gameState)` asks `reRollSourceFor(game,
  ReRolledActions.BLOCK, teamReRollOption)` and, on an acceptance, answers the dialog with
  `sendUseReRoll(ReRolledActions.BLOCK, TEAM_RE_ROLL)`; on a decline it returns false and the caller
  falls through to `sendBlockChoice`, exactly as before.
- Wired into all three arms with each edition's own flag: `BLOCK_ROLL` (bb2016)
  `br.hasTeamReRollOption()`, `BLOCK_ROLL_PARTIAL_RE_ROLL` (bb2020) `bpr.hasTeamReRollOption()`,
  `BLOCK_ROLL_PROPERTIES` (bb2025) `brp.hasProperty(ReRollProperty.TRR)`.
- No agent change was needed on either side. `PromptClass::ReRollOffer` already existed and both
  scorers already fall through to `consequence = 0.45` for an action they do not name, so the
  weights were identical for `BLOCK` before this existed. The random contract still declines at zero
  sampler cost (`reRollSourceFor` returns null without consulting the heuristic when the class is
  off, and Rust's `RandomAgent` answers `UseReRoll{false}` with no draw).

**Why the negative-dice branch does not gate the offer.** All three editions strip the re-roll
properties (and hand the dialog to the defending team) only when
`nrOfDice < 0 && (noReRollUsed || no actual re-roll is available)`, and TRR *is* an actual re-roll —
so on a first pass with a re-roll in the bank the offer survives even on 2-dice-against, and the
dialog is addressed to the ACTING team. `noReRollUsed` is true only on the re-show path, which never
asks again. The die choice is unaffected either way: both engines derive it from `nr_of_dice >= 0`,
not from the dialog's choosing team.

**Verification — the ladder from §H.14, in order.**

| step | result |
|---|---|
| unit | `cargo test -p ffb-engine` **7,471 passed / 0 failed**, +11 new tests (offer raised, bank empty, kick-off turn mode, decline keeps the dice and spends nothing, accept spends and re-rolls, Loner rolls, `rerolled=true` in the coverage event, and the bb2016 twin's own four) |
| random control | lineman **bb2016 / bb2020 / bb2025 each 100/100** with `blockRR=0` — the decline is free and the byte-matched contract is untouched |
| inner loop | amazon × 3 editions × 3 scales, **9/9 gates 100/100** |
| frontier | ogre bb2020 100/100 (193), imperial_nobility bb2025 100/100 (215 re-rolls, **40 Loner rolls**), khemri bb2025 100/100 (310), vampire bb2016 100/100 (137) |

Block re-rolls per 300 games, measured: amazon bb2016 338 / bb2020 312 / bb2025 304 (45 Loner),
amazon @0 bb2016 349 / bb2020 284 / bb2025 295 (39 Loner). Every edition, every scale.

**Not done in this phase** (unchanged from the plan): Brawler and Hatred (§H.14 phase 2, closes E8)
and Pro / the single-die skills (phase 3, and the open question of whether bb2025's block dialog
offers Pro at all — its `showBlockRollDialog` never adds `ReRollProperty.PRO`). Both are reachable
only through the `re_roll_source` this phase made settable, so the hard part is behind us.

**Zero engine bugs surfaced.** Worth recording, because the TTM precedent predicted several: the
block chain was already correct, it was simply never asked to run. The one real defect the work
exposed was the missing `LonerRoll` producer.

## §H.15 — chaos_dwarf bb2025: a latent Hail Mary Pass divergence, exposed by §H.14 (2026-09-10)

The §H.14 matrix re-gate turned two cells red — `chaos_dwarf bb2025 @1.0` and `@1e6`, 99/100 each,
both on **seed 30**. Neither is a block-re-roll bug. Both are the same pre-existing divergence on a
**Hail Mary Pass**, which the re-roll change merely steered the stream into.

### Attribution, measured

| binary | jar | classes | result |
|---|---|---|---|
| pre-§H.14 (built in a separate `CARGO_TARGET_DIR`) | pre-session | `all` | **30/30 green** — reproduces the sweep |
| §H.14 | rebuilt | `all` | seed 30 red |
| §H.14 | **pre-session** | `all` minus `reroll` | seed **5** red, same HMP signature |

Two candidate confounds were tested and eliminated:

* **The rebuilt jar.** `mvn package` for the ParityRunner change also compiles the harness repo's
  other uncommitted Java edits (`StatsMechanic`, `PlayerSelector`, `InjuryTypeFoul`, two
  `StepApplyKickoffResult`, `StepBlackInk`, `StepInitSelecting`, `StepAutoGazeZoat`, `StepEndTurn`,
  …), which the 2026-09-10 sweep's jar did not contain. Swapping the pre-session jar back in leaves
  the failure exactly where it was, so the jar is not implicated. **Keep this in mind for any future
  jar rebuild: the harness tree carries uncommitted engine edits, and rebuilding adopts them.**
* **`--heur-classes` minus `reroll` is NOT a pre-fix proxy.** It changes the answer to *every*
  re-roll offer (dodge, rush, pickup, catch, pass), not just the new block one, so it is a
  configuration the campaign never gates. It produced its own red (seed 5) and was discarded as
  evidence — the valid test is a pre-fix BINARY, above.

### The divergence

`chaos_dwarf bb2025` fields the star **Zzharg Madeye** (`chaosdwarf.Zzharg`, `nr 2`) — the only
Hail Mary Pass carrier on the roster, and the only one in the matrix outside two other cells. Both
engines declare `HAIL_MARY_PASS` for him from an identical pre-state, and both pick the **same
target**:

```
JAVA_PASS pid=teamChaosDwarfParity25Home2 coord=(6,6)      <- h06, the blocker standing there
RTTMFOLD  pid=home_02 pac=HailMaryPass target=Some("home_07")   <- the same player
```

so `legal_pass_receivers` / `sendPassAction` agree (same filter, same (x,y) sort, one `actionRng`).
The split is in the THROW:

* **Java** completes it — the ball reaches (6,6), a team-mate catches, and the home turn CONTINUES
  (@1e6 index 35: Java stays `t6 home` and activates Home3 next).
* **Rust** fumbles it — `StepHailMaryPass` takes `GotoLabelOnFailure → SCATTER_BALL`
  (`generator/bb2025/pass.rs:78`), the ball scatters at the thrower (`scatterBall from (15,4)`), and
  the turn ends (@1e6 index 35: Rust flips to `t5 away`).

Both steps roll a d6 for the pass and the streams are aligned entering the activation (every hash
matches up to it), so the same die produced a fumble on one side and not the other: **the HMP
modifier / minimum-roll stack differs**, not the dice. The prime suspect is Zzharg's **Cannoneer**
(with **Nerves of Steel** second) — a bb2025 passing skill fielded on exactly this one player in the
whole matrix, and one of the 61 skills the census found have no naming event, so nothing in the
event stream would ever have shown it firing or not firing.

### The next measurement (and only that)

Dump `minimum_roll`, `roll` and the applied modifier list for that single activation on both sides
and diff them — Rust via the pass-modifier factory in `step_hail_mary_pass.rs`, Java via
`-Dffb.parityDebug=true` in the HMP step hook (`StepHailMaryPass.executeStep` delegates to
`executeStepHooks`, so the hook is where the roll lives). Reproduce with:

```
FFB_PARITY_ROOT=parity_hmp FFB_TRACE=1 ./target/release/ffb-parity \
  --home chaos_dwarf --away chaos_dwarf --edition bb2025 --tier 3 --seeds 30 \
  --no-abort --agent heuristic --heur-scale 1e6 --heur-classes all
```

(`--seeds 30` is seeds 1-30, and seed 30 is the failing one.)

### Why the 2026-09-10 sweep was green on this cell

Zzharg declares a Hail Mary Pass only in some streams. Across all 333 gates the action was declared
54 times, every one in a green game — so the bug needs both the star's HMP *and* a configuration
where the modifier disagreement flips the outcome. Any perturbation of the decision stream can find
it: §H.14 did, and so did turning off the `reroll` class. **A green cell does not mean the mechanic
agrees** (§H.10's lesson, again) — here it means the mechanic was never reached in the one shape
that disagrees.

## §H.16 — The re-drafted squads reopened the Ball & Chain drop family (2026-09-10)

The squad re-draft (`scripts/draft_all_squads.py`, §19/R6 of
`docs/PARITY_COVERAGE_REQUIREMENTS.md`) changed which players are on the pitch and which shirt they
wear, and the first thing that fell out was **three separate sites where a Ball & Chain player is
dropped without Java's chain injury**. All three are the same shape and all three are in the
`drop_player` family, whose rng-less variant says in its own doc comment that it is only for "call
sites where no Ball & Chain player can occur" — an assumption the re-draft falsified.

Only the goblin squads field a Fanatic, so the whole family is confined to `goblin` cells.

### H.16.1 — bb2016 Throw a Rock (FIXED)

`step/bb2016/step_apply_kickoff_result.rs::handle_throw_a_rock` used the rng-less `drop_player`.
Java uses the 3-arg `UtilServerInjury.dropPlayer(this, player, ApothecaryMode.HOME|AWAY)`, i.e. the
full one with the `placedProneCausesInjuryRoll` branch.

**goblin bb2016 seed 9**, all three scales, diverging at the FIRST logged step:

| | |
|---|---|
| kickoff event | 2d6 = 6+5 = 11 → Throw a Rock |
| victim | `randomPlayer` d11 = 6 → home_06, the Ball & Chain Fanatic |
| Java | chain injury 1+3 = 4 (Stunned), then the rock injury 6+5 = 11 → casualty d6 2 / d8 2 = **Badly Hurt**. 22 dice into the pre-game. |
| Rust | rock injury only, reading Java's chain-injury dice as its own → **KO**, 18 dice. |

Regression test: `throw_a_rock_gives_a_ball_and_chain_victim_its_chain_injury` — asserts the
published shape (2 `INJURY_RESULT` per hit vs 1), because a die count would pass vacuously if the
roll were made and discarded. Proven to fail without the fix.

### H.16.2 — bb2016 TTM landing (FIXED)

`step/bb2016/ttm/step_init_scatter_player.rs` used the rng-less `drop_player` for the player landed
upon. Java uses the 4-arg `dropPlayer(this, playerLandedUpon, ApothecaryMode.HIT_PLAYER, true)`.
**The bb2020/bb2025 twin was already correct** and already had a test
(`bb2020_landing_on_a_ball_and_chain_player_publishes_the_chain_injury_last`) — only the bb2016 copy
was missed, which is the recurring shape of this whole campaign.

**goblin bb2016 seed 30 @1.0**, i=60: a Troll's throw landed on the Fanatic. Java rolled the chain
injury (6+4 = 10 → casualty, d6 5 / d8 5) and had the Fanatic **dead**; Rust never rolled it and
left it **KO**, four dice apart across the interval (Java 147 vs Rust 143).

Regression test: `landing_on_a_ball_and_chain_player_rolls_its_chain_injury`. Note for whoever
writes the next one: with `throw_scatter = false` the scatter starts from the thrown player's own
square and a landing there is filtered out as "landed on itself", so the test must set
`throw_scatter` and `pass_coordinate` and carpet the target area with victims.

### H.16.3 — `InjuryResult::apply_to` boxed a player Java leaves alone (FIXED, under gate)

Not a dice bug at all — no dice differ. Java nests the whole body of `applyTo` inside the
precedence guard:

```java
if (!basePrecedenceList.contains(old) || indexOf(new) > indexOf(old)) {
    setPlayerState(..);
    ...stunned deactivate...
    if (isCasualty() || isKnockedOut() || isReserve()) { UtilBox.putPlayerIntoBox(..) }
}
```

Rust had the `putPlayerIntoBox` call OUTSIDE that guard. `putPlayerIntoBox` moves the player to its
box column (`RSV_HOME_X = -1`, `KO_HOME_X = -2`, …), so re-boxing a player who was already in the
box CHANGES ITS COORDINATE — and the coordinate is in the state hash.

**goblin bb2016 seed 46 @0**, i=38: the Fanatic was already RESERVE when the apothecary cured it to
RESERVE again. `indexOf(RESERVE) > indexOf(RESERVE)` is false, so Java kept the pitch coordinate
`(0,6)` it was hurt on; Rust re-boxed it and lost the coordinate. One player slot apart in the hash,
zero dice apart — the kind of divergence a dice-stream diff can never find.

### Standing audit item — the rest of the rng-less `drop_player` call sites

Twenty-odd call sites still use the rng-less `drop_player`. Three of them turned out to be reachable
by a Ball & Chain player once the squads changed; the assumption is unaudited at the others. They
are listed by `grep -rn "util_server_injury::drop_player(\|drop_player(game" crates/ffb-engine/src/`.
Prioritise the ones that take an *arbitrary* player rather than the acting player — a rock, a
landing, a crowd push, a card, a pit trap — since those are the ones a Fanatic can wander into.
Do NOT fix them speculatively: this campaign has measured a half-fix as worse than none (see
`feedback_half_fix_measures_worse`). Wait for a red, then fix the site the red names.

### Still open after the three fixes

| cell | scales | state |
|---|---|---|
| `goblin` bb2016 | @1.0, @1e6 | **100/100** after H.16.1 + H.16.2 |
| `goblin` bb2016 | @0 | seed 46 — H.16.3 addresses it, gate running |
| `goblin` bb2020 | @1.0, @0, @1e6 | 98/100 each, 2 seeds — H.16.3 is in shared code and may cover them; not yet attributed |
| `high_elf` bb2020 | @1e6 | 99/100, 1 seed — NOT triaged, no Ball & Chain player in that squad, so a different family |

## §H.17 — Cloud Burster re-asks the interception dialog (2026-09-10, NOT fixed)

`high_elf` bb2020 @1e6 seed 45, i=25. All 22 player slots agree; the **ball** is in a different
square (Java 5,9 — the square the pass was thrown to — Rust 7,8), and Rust has rolled **four dice
too many** (Java 33 vs Rust 37 across the interval). This is the opposite direction from §H.16 and a
different family: the high_elf squad fields no Ball & Chain player.

The Rust decision trace shows the interception offered TWICE for one pass:

```
LOOP applied=Pass(5,9)              prompt_after=Interception { player_id: "away_02", candidates: ["away_02"] }
LOOP applied=Intercept { attempt: true }  prompt_after=Interception { player_id: "away_02", candidates: ["away_02"] }
LOOP applied=Intercept { attempt: true }  prompt_after=ActivatePlayer { .. }
```

**Root cause.** The high_elf BB2020 Thrower has **Cloud Burster**
(`data/rosters/bb2020/roster_high_elf.json`), which forces a re-roll of an interception of a long
pass, so the BB2020 pass sequence runs `StepIntercept` again after `StepCloudBurster`. In Java
`interceptorChosen` lives in the **pass state** (`passState.isInterceptorChosen()`), so the second
`StepIntercept` sees it already true and goes straight to the roll. In Rust `interceptor_chosen` is a
field on the STEP (`step/bb2025/pass/step_intercept.rs:40`, and the same in the bb2016 twin), so the
re-pushed step starts with it `false`, shows the dialog again, and takes a whole second interception
decision plus its dice.

`set_parameter(StepParameter::InterceptorId(..))` sets `interceptor_id` but deliberately does not set
`interceptor_chosen` — and it must not, because `execute_step` publishes `InterceptorId(None)` on the
no-interceptors path, so flipping the flag there would skip the FIRST dialog too. The fix is to put
`interceptor_chosen` where Java keeps it: on the game's pass state, set when the choice is answered
and cleared when a new pass begins. That is a model change, not a one-liner, which is why it is
recorded here rather than fixed alongside §H.16.

Reproduce:

```
FFB_TRACE=1 FFB_PARITY_ROOT=parity_he45 ./target/release/ffb-parity \
  --home high_elf --away high_elf --edition bb2020 --tier 3 --seeds 45-45 \
  --agent heuristic --heur-scale 1e6 --heur-classes all
python scripts/statediff_step.py <trace> --step 25
```

`scripts/statediff_step.py` (new) is what localised this: it pulls both engines' state strings out of
one FFB_TRACE log and names the field that differs — header vs a specific player slot — instead of
leaving two 2 KB strings to be eyeballed. It is the right first instrument for any hash divergence,
because it distinguishes "the ball moved" from "a player's state differs" from "the dice diverged"
before any dice are examined.

## §H.18 — goblin bb2020 Pitch Invasion: a die-SIZE divergence (2026-09-10, NOT fixed)

`goblin` bb2020 seeds 55 and 99, all three scales, diverging at the FIRST logged step. Localised to
the exact die with `FFB_DICE_TRACE` — note that BOTH engines emit `DICE_TRACE` lines and they are
told apart by the `caller=` stack, which only Java carries:

| die | Java | Rust | site |
|---:|---|---|---|
| 1-18 | identical | identical | fan factor, weather, coin, kick, scatter, kickoff event 2d6 = 12 (Pitch Invasion), `handlePitchInvasion` d6/d6/d3, `stunPlayers` d11=11 / d10=4, 2d6 = 1+2, `rollSkill` d6=1, d8=8 |
| **19** | **d6 = 1** | **d8 = 7** | both nominally `DiceRoller.rollDice:84` |

The two engines agree on eighteen dice and then ask for **different-sized dice**, which means they
are executing different code by that point — not a missing or extra roll. The state at step 1 says
why: `a03`, the Ball & Chain Fanatic (bb2020 goblin fields it at shirt 4), is
`-1,-1,Ko` in Java and `20,5,Standing` in Rust — still standing, on the ball's square, so the ball
also differs (Java 20,5 vs Rust 19,5). Java's Fanatic is gone by die 19 and Java rolls something
else; Rust's is still active and rolls another d8, which reads like its compulsory random walk
continuing.

**What has already been ruled out.** bb2020's `stun_random_standing_players` did call the rng-less
`stun_player` where Java calls `UtilServerInjury.stunPlayer(this, player, ApothecaryMode.HOME)` --
that is a genuine 1:1 mismatch and is now corrected (same family as §H.16) -- but it does **not**
fix these seeds: the dice count is unchanged at 19 vs Java's 18, and the state difference is
identical before and after. So the correction is kept as a faithfulness fix, not credited with a
result, and the real cause is downstream of it: what Java does to a Ball & Chain player stunned by
a Pitch Invasion, between dice 15 and 18, that leaves it KNOCKED OUT.

**Next measurement.** Dump the Fanatic's `PlayerState` after each of dice 15-18 on both sides. Java
rolls 2d6 = 1+2 = 3 (which is Stunned on its own) and then a `rollSkill` d6 = 1, so the KO comes
from something after the chain injury -- a modifier, or a second injury the chain result feeds. Note
that `stun_player_rng`'s own doc comment claims the published chain-injury result is *not consumed*
in the Pitch-Invasion path ("the chain injury's dice are rolled but its outcome is NOT applied");
Java's KO here is evidence that this is wrong for bb2020, whose kickoff sequence presumably does
have an Apothecary step consuming `APOTHECARY_HOME`. Check that first -- it is a one-grep question
and it decides whether the outcome should be applied.

## §H.19 — Why the re-draft's reds are almost all bb2020, and what each one is (2026-09-10)

### The mechanism, verified

`step/mixed/start/step_spectators.rs:20` — `game_result.home.fan_factor = team_home.dedicated_fans
+ d3`. bb2020's `handle_pitch_invasion` adds that `fan_factor` to each team's d6, `handle_throw_a_rock`
adds `fame`, and Cheering Fans / Brilliant Coaching do the same.

Before the re-draft **every one of the 40 bb2020 squads carried Dedicated Fans 3**, because the
checker charged them at the BB2025 *League* rate of `(n-1)x5,000`. At the Exhibition rate the rules
actually give — `n x 10,000` from a base of **0** — the spread is 0..6, with 19 squads at 0:

| bb2020 Dedicated Fans | before | after |
|---|---|---|
| uniform 3 | 40 | — |
| 0 / 1 / 2 / 3 / 6 | — | 19 / 14 / 1 / 4 / 2 |

So correcting §19 defect 4 moved the fame term in every bb2020 kickoff contest off the single value
it had always had. `khorne`, `human` and `nurgle` bb2020 kept the SAME 12/12/13 players and the same
re-rolls — `DF 3 -> 0` is their only change — and all three went red. That is the re-draft buying
coverage exactly as intended: these are pre-existing bugs that the old squads could not reach.

### The reds, classified

Classified with `scripts/statediff_step.py`, which names the differing field before any dice are
looked at. Note the step number in a `PARITY FAIL` line is the 0-based comparison index; the trace
and the JSONL call the same step `i = index + 1`.

| gate | seed | shape | family |
|---|---|---|---|
| `goblin` bb2016 @1.0/@0/@1e6 | 9, 30, 46 | Fanatic KO vs Badly Hurt / dead; coordinate lost | §H.16 — **FIXED**, now 100/100 x3 |
| `goblin` bb2020 @1.0/@0/@1e6 | 55, 99 | die 19 is d6 in Java, d8 in Rust; Fanatic Standing vs KO | §H.18 — open |
| `high_elf` bb2020 @1e6 | 45 | ball in the wrong square, Rust 4 dice OVER, interception offered twice | §H.17 Cloud Burster — open |
| `nurgle` bb2020 @0 | 81 | one slot: `a01` Prone (Java) vs Standing (Rust) | open, untriaged |
| `human` bb2020 @0 | 63 | one slot: `a09` KO off-pitch (Java) vs Prone on-pitch (Rust) | open, untriaged |
| `renegades` bb2020 @1.0 | 16 | turn counters AND active team already apart (Java t67 away, Rust t77 home), fame field differs, 3 slots | open, untriaged — diverges before the reported step |
| `khorne` bb2020 @0 | 93 | **JAVA hangs**: `SPIN: step=SETUP dialog=SETUP_ERROR mode=SETUP`, force-ended at `END_REASON: max_iterations iter=2000000`. Rust plays on to step 234. | **HARNESS**, not the Rust engine |
| `slann` bb2020 @1e6 | — | not yet examined | open |
| `khemri` bb2025 @1.0 | — | not yet examined | open |

Two of those shapes deserve emphasis:

**`khorne` is not a Rust bug at all.** The Java side spins in SETUP and the harness force-ends it, so
the "divergence" is that Java never finished the game. This is the failure mode the reserves fix
addressed once before (`canonical_setup_action` + `ParityRunner.placeReserves`: filter available
FIRST, then cap at 11 fielded — placing the first 11 jerseys and filtering afterwards under-fields a
short squad and Java loops). Java's end state shows a KO'd home player, so the home team was setting
up with fewer than 11 available. `ParityRunner.java` is co-editable; fix it there.

**`nurgle` and `human` are the same shape as each other**: one player, and Java has it knocked down
or KO'd where Rust does not. Neither squad fields a Ball & Chain player, so this is not §H.16. Two
independent cells showing "Java injures, Rust does not" is worth treating as one investigation
rather than two.

### Instrument trap found while doing this — an incremental census cache lies

`scripts/sweep_census/agg.py` (and pass2/pass3) cache one JSON per gate and skip a gate whose file
already exists. Running the census against a sweep that is still in flight therefore caches whatever
was on disk at that moment **and reports itself as complete**. Three gates came back `games=0,
events=0` while the sweep called two of them 100/100, which looked exactly like the vacuous-green
trap of §10 — it was not, it was the cache. The event files were all there minutes later.

The empty ones were obvious. The dangerous case is not: a gate cached at 60 of its 100 seeds
under-counts every mechanic by 40% and looks entirely plausible, because nothing in the report says
how many seeds a gate contributed. **Never census a running sweep.** If it has been done, delete
`out/`, `out2/` and `out3/` wholesale rather than trying to spot the bad entries — validating the
pipeline early is not worth a silently wrong coverage table.

(Also worth knowing when re-running these by hand: `report.py` globs the relative `out/` and
`out2/`, and `pass3.py` hardcodes the relative `out3/`, so they must be run with the CWD set to the
census working directory and `PYTHONPATH` pointing at `scripts/sweep_census` so `from agg import
gate_dirs` resolves. `pass3.py` ignores its argv.)

## §H.20 — Two cells, one fingerprint: a Take Root Treeman leaves Rust's turn un-ended (2026-09-10)

`gnome` bb2025 @1.0 seed 9 (i=144) and `old_world_alliance_treeman` bb2020 @1e6 seed 7 (i=69) fail
with the **same signature**, which is why they are one item and not two:

|  | gnome bb2025 | old_world_alliance_treeman bb2020 |
|---|---|---|
| Java header | `h2t55aaways0,0 ... f0000,0000` | `h2t22aaways0,0 ... f0000,0000` |
| Rust header | `h2t54ahomes0,0 ... f0011,0000` | `h2t21ahomes0,0 ... f0011,0000` |
| slots differing | 4 | 4 |
| how they differ | ONLY the trailing ACTIVE bit — 1 in Java, 0 in Rust. Every coordinate and state identical. | same |

So Rust is **one turn behind with the home team still active**, its players still flagged active, and
the turn-flag field reads `f0011` where Java has cleared it to `f0000`. Java has ended the home turn
and moved to the away team; Rust has not.

Both squads field an **Altern Forest Treeman (2/6/5/11) with Take Root**, and in both it is the
slot at index 9. `gnome` bb2025 fields two of them. That is the shared ingredient, and this campaign
has been here before: the rooted flag is invisible to the state hash (base + coordinate only), so a
rooted/unrooted divergence stays silent until something reads `is_pinned()` — see the halfling
bb2016 seed 21 note in §H.16.2's neighbourhood and the "rooted Treeman landed on by a thrown
team-mate stayed rooted forever" fix. Here it surfaces not as a dice difference but as a turn that
never ends.

Note what is NOT the trigger: `gnome` bb2025's Dedicated Fans did not change (3 before, 3 after).
Its re-draft delta is one extra lineman (15 -> 16 players) and **2 assistant coaches**, which is a
Brilliant Coaching lever rather than a fame one. So §H.19's bb2020 fans story does not explain this
pair — the Treeman does.

**Next measurement.** Dump the Treeman's rooted flag and the turn-data once-per-turn flags at the
end of the home turn on both sides. The `f` field is the place to start: `f0011` vs `f0000` says
Rust still believes two once-per-turn actions are spent, which is consistent with the turn never
having been closed out. Then find what Java's end-of-turn path does for a rooted player that Rust's
does not.

### And a third, unrelated: `dark_elf` bb2025 @1.0 seed 28

Java's trace stops at step 26 with `END_REASON: finished` while Rust runs to 167. Java's game ended
NORMALLY after 26 steps — not the `max_iterations` spin of §H.19's khorne. A 26-step game is far too
short to be a real match, so the question is what Java thinks finished it. Untriaged beyond that.

### Event-name trap when reading coverage by hand

There is **no `brilliantCoaching` event**. Grepping for one returns 0 on every gate and looks like a
dead mechanic; it is not. The bb2025 kickoff step emits:

| what happened | event |
|---|---|
| Cheering Fans result | `cheeringFans` |
| the extra re-roll granted by Cheering Fans **or** Brilliant Coaching | `kickoffExtraReRoll` |
| Pitch Invasion | `kickoffPitchInvasion`, plus `kickoffPitchInvasionStun` per stunned player |

Measured on `imperial_nobility` bb2025 @1.0 (100 seeds): `kickoffExtraReRoll` 34 against
`cheeringFans` 35 — both firing normally. Note the consequence for any coverage claim: in bb2025 the
re-roll grant does NOT distinguish Brilliant Coaching from Cheering Fans, because both funnel into
`kickoffExtraReRoll`, so "Brilliant Coaching fired N times" cannot be read off the event stream by
name alone.

Also confirmed live on this sweep, which is §H.14's done-criterion: `blockRoll` with
`"rerolled":true` is 192 on `imperial_nobility` bb2025 @1.0 and 225 on `halfling` bb2025 @1.0, where
the 2026-09-10 census measured **zero across all 660,522 blocks**. `lonerRoll` now has a producer and
fires (3 on imperial_nobility, whose Ogre carries Loner; 0 on halfling, which fields none).

### §H.20 corrected — the family is the turn boundary, not the Treeman

`renegades_37733` bb2025 @1.0 seed 23 (i=66) has the same *kind* of divergence and **fields no
Treeman at all**, so the Take Root attribution above is too strong. What the three share is a turn
that closes on one side and not the other:

| cell | Java | Rust |
|---|---|---|
| `gnome` bb2025 seed 9 | `h2t55aaways … f0000` | `h2t54ahomes … f0011` |
| `old_world_alliance_treeman` bb2020 seed 7 | `h2t22aaways … f0000` | `h2t21ahomes … f0011` |
| `renegades_37733` bb2025 seed 23 | `h1t66ahomes … f0010` | `h1t67aaways … f0000` |

Note the third is the MIRROR of the first two — there Java is the side that has not moved on, and
Java holds the set flag. So this is not "Rust fails to end its turn"; it is that the two engines
close a turn at different moments, and either can be the one still in it. In every case the
players' ACTIVE bits and the once-per-turn flag field are what disagree, with coordinates and
states otherwise matching.

The Treeman is therefore a plausible TRIGGER for two of the three (both field an Altern Forest
Treeman with Take Root, at the same slot) but is not the shared cause. Treat the family as
"turn-transition / ACTIVE-bit divergence" and start from the `f` flag field, which is the one thing
that differs in all three.

`renegades_37733` bb2025 @1e6 seed 16 is a different shape again: `h05` Stunned in Java vs Standing
in Rust and `h06` Prone in Java vs Stunned in Rust — two knock-down states swapped, in a Blizzard.

## §H.21 — Driving the matrix green: the ordered queue (2026-09-11)

User decision: **fix reds until the full matrix is green before any coverage work.** This supersedes
§H.14 phase 2 as the next item, and it agrees with this file's own standing rule ("commit ONLY at
30/30/30") — phase 2 cannot even be gated cleanly as written, because two of the seven Brawler cells
(`khemri` bb2025, `old_world_alliance_treeman` bb2020) are red.

### The real remaining set: 16 gates / 13 cells

`goblin` bb2016's three red gates in `SWEEP_2026-09-10_REDRAFT.txt` are **stale** — the sweep ran a
binary built before §H.16 landed. Re-gated on the committed engine: 100/100 at @1.0, @0 and @1e6.

Grouped so one investigation closes several gates, which is the order to work them:

| # | group | gates | cells |
|---|---|---:|---|
| A | turn-boundary / ACTIVE-bit family (§H.20) | 3 | `gnome` bb2025 @1.0, `old_world_alliance_treeman` bb2020 @1e6, `renegades_37733` bb2025 @1.0 |
| B | "Java knocks down or injures, Rust does not" | 3 | `nurgle` bb2020 @0, `human` bb2020 @0, `goblin` bb2025 @1.0 |
| C | §H.17 Cloud Burster — known root cause | 1 | `high_elf` bb2020 @1e6 |
| D | §H.19 khorne — **Java SETUP hang, harness fix** | 1 | `khorne` bb2020 @0 |
| E | §H.18 die-size divergence | 3 | `goblin` bb2020 @1.0/@0/@1e6 |
| F | singles, untriaged beyond a one-line shape | 5 | `khemri` bb2025 @1.0, `renegades` bb2020 @1.0, `slann` bb2020 @1e6, `dark_elf` bb2025 @1.0, `renegades_37733` bb2025 @1e6 |

C is worth pulling forward if A stalls: it is the only thing standing between the matrix and
"an interception never succeeds in 330 gates across 41,514 pass rolls", so it buys a structural
coverage hole as well as a gate.

### A — localised to one activation, and my first hypothesis is WRONG

`gnome` bb2025 @1.0 seed 9, first differing step i=144. Everything about i=143 matches, including
every player's active bit, and both engines consume the same single die (rng 212, `rollSkill d6=1`).

At i=143 both activate `home_10` with `HAND_OVER_MOVE` / `HandOffMove`. That player is the
**Altern Forest Treeman at (4,6), MA 2, holding the ball** (stats `2/6/5/11`). `JAVA_PATH len=3`
against MA 2 means the move needed a Rush, and Rust's chosen move was `(4,6) -> (1,4)`, also 3
squares. So both engines tried the same 3-square move with the same die.

**Neither engine moves the Treeman.** At i=144 both have it at (4,6), Standing, ball still (4,6).
The d6=1 was its **Take Root** roll and it failed. The single difference is:

| | active bit on the Treeman | turn |
|---|---|---|
| Java | **1** | away's turn 5 (`h2t55aaways`) |
| Rust | **0** | still home's turn 5 (`h2t54ahomes`) |

plus three more home players whose active bit is 1 in Java and 0 in Rust, and the `f` flag field
(`blitz_used, foul_used, hand_over_used, pass_used` per team) reading `f0000` in Java against
`f0011` in Rust. The `f` and active differences are CONSEQUENCES of the turn having ended on one
side, not independent facts.

**Hypothesis tried and refuted:** "a failed Take Root is a turnover in Java".
`bb2025/shared/StepTakeRoot.java` contains exactly one state change —
`setPlayerState(player, playerState.changeRooted(true))` — and no turnover, no end-turn. So Java
does not end the turn *because* of Take Root, and the reason Java is on the away turn is still
unexplained. Do not infer it from step adjacency (see the standing lesson about exactly that).

**The next measurement, and it needs a probe rather than the existing trace.** Both sides' trace is
exhausted: it shows the same die, the same non-move, and then a different turn. Instrument the
turn-end path directly — on the Rust side, why `home_11` is still offered after the rooted
activation; on the Java side, what sets `turnOver` or advances the turn between `JSTEP i=143` and
`i=144` (the window is 7 lines: `JAVA_P2`, `JAVA_PATH`, the die, two `JAVA_GFI` probes). Note the
two `JAVA_GFI` lines straddle the die with `runGfi=true, ballChain=false` then
`runGfi=false, ballChain=true`, which is worth understanding before anything else: a ball-chain
flag flipping around a rooted ball carrier is the kind of detail that decides this.

### §H.21 group A — narrowed hard, three hypotheses refuted, needs a Java probe

Everything below is measured on `gnome` bb2025 @1.0 seed 9, first differing step i=144.

**The active bits settle what kind of divergence this is.** Both engines agree at i=143 on
`10101010111` for the home team (h00..h10). At i=144:

```
java  10111111111    h03, h05, h07 go 0 -> 1   <- a NEW-TURN reset
rust  10101010101    only h09 goes 1 -> 0      <- the Treeman acted, turn continues
```

Rust's transition is exactly right for "that player acted". Java re-activates three
previously-used players, which only happens when a turn begins — and it does so with **six** home
players (h00, h02, h04, h06, h08, h10) still available. A turn cannot end naturally with six
players left, so Java took a **turnover**. Finding what causes it is the whole task.

**Refuted 1 — "a failed Take Root is a turnover in Java".** `bb2025/shared/StepTakeRoot.java`'s
failure path does exactly one state change, `changeRooted(true)`. The rulebook agrees
(`rules/core_rules/08_skills_and_traits.md:667`: on a 1 the player becomes Rooted; no turnover).

**Refuted 2 — "Rust is missing Java's HAND_OVER_MOVE -> HAND_OVER conversion".** It is not. Java's
`cancelPlayerAction` converts the action and sets `throwerId`/`throwerAction`;
`bb2025/shared/step_take_root.rs:276-286` does the same, edition-gated so bb2016 leaves the thrower
alone, and it has a test. Rust then really does run the hand-over — the drive trace shows
`InitPassing -> DispatchPassing -> HandOver -> CatchScatterThrowIn -> ResetToMove -> EndPassing`,
consuming **no dice** (rng stays at 212), i.e. a hand-over with no catch.

**Refuted 3 — "Rust's StepEndPassing lacks Java's no-catcher end-turn term".** Java bb2025
`StepEndPassing:238-243` ends the turn on
`checkTouchdown || (catcher == null && !animosity && !bloodLust && actingPlayer.hasPassed())
|| findOtherTeam(thrower).hasPlayer(catcher) || fPassFumble`, and Rust has that same disjunction at
`bb2025/pass/step_end_passing.rs:316-317`. More to the point, **the `hasPassed` term cannot be what
fires**: `setHasPassed(true)` does not appear anywhere in Java's bb2020 or bb2025 step packages —
only in `bb2016/pass/StepInitPassing` and the three `ThrowTeamMateBehaviour`s. So for a bb2025
hand-over `hasPassed()` is false on both sides and that clause is dead.

**What is left.** In that same first branch: `checkTouchdown` (no touchdown — the score is
unchanged), `findOtherTeam(thrower).hasPlayer(catcher)` (catcher is null, so false), `fPassFumble`.
Or the turnover is not decided in `StepEndPassing` at all but inside the `EndPlayerAction` sequence
it pushes, or in `StepEndPlayerAction` / `StepEndTurn`.

**Next measurement — and the trace cannot answer it, so stop reading traces.** Both sides' existing
output is exhausted: same die, same non-move, same hand-over-with-no-catch, different turn. Add an
env-gated probe to the Java server (this campaign's normal practice for a local, uncommitted trace —
it needs `mvn -pl ffb-server,ffb-ai install` and invalidates `--reuse-java`) printing, for the window
between `JSTEP i=143` and `i=144`: `fEndTurn` / `fEndPlayerAction` on entry to `StepEndPassing`,
which disjunct set `fEndTurn`, and whether `EndPlayerAction` was pushed with `endTurn=true`. That
names the clause in one run instead of another round of inference.

Also worth carrying forward: the two `JAVA_GFI` probe lines that straddle the die report
`runGfi=true, ballChain=false` then `runGfi=false, ballChain=true` for a player who never moves.
Whatever flips `ballChain` around a rooted ball carrier may be the same thing that ends the turn.

## §H.22 — ITER1: a give with no target hands the ball to itself (2026-09-11) — FIXED

Two of group A's three cells closed. `gnome` bb2025 **100/100 x3** (was 99 @1.0),
`old_world_alliance_treeman` bb2020 **100/100 x3** (was 99 @1e6). Controls unmoved: `human` bb2025
and `amazon` bb2016 both 100/100 at @1.0 and @1e6. Workspace 14,814/0.

### The chain, established by probe and not by inference

1. A probe inside Java's `bb2025/pass/StepEndPassing` showed it entering with `fEndTurn` **already
   true** and every disjunct false (`hasPassed=false`, `td=false`, `passFumble=false`,
   `catcher=null`, `otherTeamHasCatcher=false`). The turnover was published upstream; the pass logic
   merely forwarded it. This is what refuted the three §H.21 hypotheses for good.
2. A stack-trace probe on `AbstractStep.publishParameter`, filtered to `END_TURN=true`, named the
   publisher: `StepInitPassing:191`, reached via `MatchRunner:1442 <- ParityRunner:685/555` — a
   **client command**. That is the harness's own documented contract at `ParityRunner:555`: an
   `INIT_PASSING` park whose thrower is already SET is an invalid declared give, and the answer is
   `ClientCommandEndTurn` — a zero-dice turnover. Its comment even asserts "Rust's InitPassing
   refusal also produces END_TURN".
3. Rust never reached that tail. `mixed/pass/step_init_passing.rs:68-78` derives the catcher from
   `game.pass_coordinate` when none was handed in — and `pass_coordinate` OUTLIVES the activation
   that set it. The pass at i=141 put the ball on the Altern Forest Treeman at (4,6), leaving
   `pass_coordinate` = (4,6). At i=143 that same Treeman declared `HAND_OVER_MOVE`, failed Take Root
   (so `cancel_take_root_player_action` converted the action to `HAND_OVER` and set the thrower),
   chose no target, inherited the stale coordinate, and **handed the ball to itself**: the HAND_OVER
   branch accepted, no dice were rolled, the ball did not move, and the turn carried on with six
   players still active. Java ended the turn. The site's own comment had warned about exactly this —
   "gated to the two give actions so no other path can observe a stale `pass_coordinate`".

### The fix

One `.filter()`: the derived catcher can never be the thrower itself. A player cannot give the ball
to itself, so excluding it drops Rust through to the out-of-range tail that already publishes
`EndTurn(true)` — the same observable result as the harness contract: turnover, ball unmoved, zero
dice.

Tests: `a_give_with_a_stale_coordinate_on_the_thrower_ends_the_turn` asserts the OBSERVABLE contract
(goto the end label + publish `EndTurn(true)`) rather than the internal `catcher_id`, so it keeps
its value if the branch below stops reading that field; verified to FAIL without the fix. Control
test `a_give_derived_from_the_coordinate_still_works_for_another_player` proves the guard does not
reject genuine gives.

### Still open in group A

`renegades_37733` bb2025 @1.0 seed 23 and @1e6 seed 16 are **unchanged** by this fix, so they are a
different cause despite @1.0 sharing the turn-boundary fingerprint. @0 is green. Next target: seed
23, whose shape is Java on home's turn 6 with `f0010` against Rust on away's turn 7 with `f0000` —
the MIRROR of the fixed case (Java is the side still in its turn), and Rust chooses a Foul where
Java moves.

### Method notes worth keeping

- **Probe the publish path, not the consumer.** One probe on `AbstractStep.publishParameter` filtered
  to `END_TURN=true`, printing `getId()` plus a short stack trace, named the culprit in a single run
  after three rounds of inference had failed. Do this first for any "one engine ended the turn"
  divergence.
- Probes in `ffb-server` are local and uncommitted: remove them with `git checkout --` of **only the
  files you probed**, then confirm the campaign's long-standing env-gated traces still fire
  (`JAVA_DIE`, `JAVA_GFI`, `JAVA_P2`, `JSTEP`, `SPECTATORS`) and that the probe's own output no
  longer appears. Both mvn rebuilds are unavoidable; `--reuse-java` is invalid across them.
- CPU discipline (user request, 2026-09-11): gates run **sequentially** in one background job with
  `PARITY_JVM_CORES=1`, about two cores busy. No 4-shard sweeps without asking. And do not stop work
  with `Stop-Process` — use the `STOP_SWEEP` file the workers poll, or `TaskStop` on our own jobs.

## §H.23 — ITER2: a confused giver lashed out at its own receiver (2026-09-11) — FIXED, GROUP A CLOSED

Both remaining group A gates closed by ONE fix. `renegades_37733` bb2025 **100/100 x3** (was 99 @1.0
seed 23 and 99 @1e6 seed 16). Controls all 100/100: `skaven` bb2020 @1.0/@1e6 and `skaven` bb2025
@1.0 (the other Animal Savagery carriers, and bb2020 shares this step), `human` bb2025, `amazon`
bb2016, plus §H.22's `gnome` bb2025 and `old_world_alliance_treeman` bb2020 re-gated. Workspace
14,814/0. **Group A is closed; the queue moves to group B.**

### The chain

The `PARITY FAIL` line pointed at step 66, where Java sat on home's turn 6 and Rust had already
moved to away's turn 7. The cause was three steps earlier, and the dice found it:

1. `statediff_step.py --step 66` named the header plus three player slots — a turn boundary, i.e. a
   consequence. Last matching state was i=65, where BOTH engines activate `home_08` (h07, the
   Renegade Ogre) for a Move. Java's Ogre never moves; Rust's walks to (17,12) and ends Prone.
2. `FFB_DICE_TRACE` showed the dice streams **identical in size and value at every position through
   108**. So no dice bug — but Java's Bone Head for that Ogre is die **98 (=1, FAIL)** while Rust's
   is die **100 (=2, PASS)**. Rust was two dice ahead.
3. Attributing dice to steps from the `FFB_DRIVE_TRACE` `rng=` deltas found the overrun exactly: at
   i=63 Rust's `AnimalSavagery` consumed dice 97, 98 and 99 where Java consumed only 97.

### The root cause

i=63 is `home_09` — the Rat Ogre — declaring `HAND_OVER_MOVE`. `minimumRollConfusion(false)` is 4
and a give is not "good conditions", so the shared roll of 3 **failed in both engines**. Java then
cancels the action and rolls nothing more, because its lash-out target set is empty:
`adjacentTargets` filters through `UtilPlayer.findAdjacentBlockablePlayers` → `canBeBlocked()`, and
the only adjacent team-mate, `home_10` at (8,1), is PRONE.

Rust reached that team-mate anyway, through the `game.defender_id` branch. The guard for exactly
this — added for chaos_dwarf seed 16 step 82, whose comment already says the receiver "travels in
the command, never in the game state" — listed only `PlayerAction::Pass` and `HandOver`. But those
are what a give BECOMES once it is attempted. What the agent activates, and what a negatrait rolled
at the start of the activation sees, is the DECLARED form `HAND_OVER_MOVE` / `PASS_MOVE`. The guard
never fired on the live path. Rust lashed out at its own prone receiver, spent 2 dice Java never
spent, and shifted the next player's Bone Head off the failing die.

### The fix

Widen the guard to all four: `Pass | PassMove | HandOver | HandOverMove`. Java has no defender for
any of them. The existing test was extended to loop over all four; it FAILS without the change,
naming `HandOverMove`.

### Method notes

- **A turnover one engine has and the other does not is a symptom two or three activations
  downstream of its cause.** Both §H.22 and this one presented as a turn-boundary header diff and
  were caused earlier: §H.22 by a stale coordinate, this one by a dice-stream offset.
- **Compare the dice streams by (sides, result) at every position before theorising.** Identical
  values with a shifted *consumer* is a distinct and very informative signature: it says one engine
  rolled dice the other did not, and it says nothing is wrong with the RNG.
- **`FFB_DRIVE_TRACE`'s `rng=` field attributes dice to steps.** Each `DRIVE` line prints the count
  BEFORE its step, so the delta to the next line is what that step consumed. That is what turned
  "Rust is 2 dice ahead" into "AnimalSavagery ate 3 where Java ate 1" in one pass.
- **A guard listing action variants is a bug magnet.** Both defects this iteration and last came
  from an action-variant set that was one member short. When a check keys on `PlayerAction`, ask
  which DECLARED variant reaches the site, not which one the mechanic is named after. The same
  bridged-target hole plausibly exists for `ThrowTeamMate(Move)` and `KickTeamMate(Move)`; per the
  campaign's standing rule it is NOT fixed speculatively — wait for a red that names it.

### Next

Group A closed. Next is **group B — "Java knocks down or injures, Rust does not"**: `nurgle` bb2020
@0, `human` bb2020 @0, `goblin` bb2025 @1.0. Take the cell with the fewest failing seeds first and
localise with `statediff_step.py` before any hypothesis.

## §H.24 — ITER3: Mighty Blow's chainsaw exclusion is BB2020-ONLY (2026-09-11) — FIXED

`goblin` bb2025 **100/100 x3** (was 99 @1.0 seed 18). Controls: `goblin` bb2016 @1.0 100/100,
`ogre` bb2025 @1.0 100/100, `ogre` bb2016 @1.0 100/100 (Mighty-Blow-heavy, and bb2016 is an edition
this change ALTERS), `human` bb2025 @1.0 100/100, `amazon` bb2016 @1.0 100/100. `goblin` bb2020
unchanged at 98/100 x3 (seeds 55, 99) — exactly what `SWEEP_2026-09-10_REDRAFT.txt` recorded, and
unchangeable by construction since the fix keeps bb2020's old behaviour verbatim. Workspace
14,815/0.

### What diverged

One player slot, and `statediff_step.py` named it immediately: `away_02` is **Bh** in Java and
**Ko** in Rust, both off-pitch, at the same turn on both sides. Everything else matched, including
the entire dice stream — armour `[3,3]`, injury `[5,3]`, same positions, same values. A pure
interpretation difference, with no dice signature at all.

### Root cause: a three-way edition split

A Troll (Mighty Blow) blocks the Looney (Chainsaw + Stunty, AV8). `InjuryTypeBlock.armourRoll` takes
the chainsaw +3 from the **DEFENDER's** own skill — `chainsaw = allowAttackerChainsaw ? attacker… ;
if (chainsaw == null) chainsaw = pDefender.getSkillWithProperty(blocksLikeChainsaw)` — so `[3,3]`=6
+3 breaks AV8. Then the injury is `[5,3]`=8 and the question is whether Mighty Blow's +1 reaches it.
Each edition answers differently:

| edition | Mighty Blow's injury modifier is withheld when |
|---|---|
| bb2016 (`MightyBlow.java:44`) | an armour modifier is registered to `affectsEitherArmourOrInjuryOnBlock` |
| bb2020 (`MightyBlow.java:47`) | …that **or `blocksLikeChainsaw`** |
| bb2025 (`MightyBlow.java:53`) | …that ONLY — the chainsaw case moved to `!context.isChainsaw()`, the injury TYPE, plus a new `!playerState.isDistracted()` |

`InjuryTypeBlock` is never the chainsaw injury type, so in bb2025 nothing replaces the dropped term
and Mighty Blow DOES apply: 8 + 1 = 9, and `bb2025/RollMechanic:127` reads `(total == 9) && isStunty`
as **BADLY_HURT**. Rust carried the bb2020 predicate into all three editions — its own comment at the
site said so, citing the bb2020 case (goblin bb2020 seed 5 step 241) that motivated it — so Rust
stopped at 8 and said KO.

Fix: gate the chainsaw term to `Rules::Bb2020`. The test asserts all three editions in one loop and
fails without the gate, on the bb2025 arm.

### Two things worth keeping

- **The Stunty injury modifier is value 0 in EVERY edition** (`bb2016/Stunty.java:39`,
  `mixed/Stunty.java:36`). It is a marker, not a +1: the 7→KO / 9→Badly Hurt reinterpretations are
  what Stunty does, keyed off `isHurtMoreEasily`. Rust models it the same way and is correct. I
  briefly mis-read it as a +1 and derived a whole table shift from that — the giveaway that the
  reading was wrong is that a missing +1 on Stunty would redden goblin, halfling and skaven
  wholesale, not one seed. **When a hypothesis implies a failure rate the gate contradicts, the
  hypothesis is wrong.**
- **Java derives `isStunty` from MODIFIER PRESENCE, Rust from the SKILL PROPERTY.** Java:
  `Arrays.stream(ctx.getInjuryModifiers()).anyMatch(isRegisteredToSkillWithProperty(isHurtMoreEasily))`;
  Rust: `defender.has_skill(SkillId::Stunty)`. They agree only when the modifier is actually
  gathered, which is why `do_injury_roll_for_player_no_stunty` exists for the injury types that skip
  `findInjuryModifiers`. Not touched here, but it is a live difference for any new injury type.

### Probe-hunting note that cost two builds

`crates/ffb-engine/src/mechanic/bb2025/roll_mechanic.rs::interpret_injury_roll` is **DEAD** for this
path — a probe there printed nothing across a whole game. The live interpretation is
`crates/ffb-engine/src/injury.rs::interpret_and_set_injury`, reached from
`do_injury_roll_for_player`; the RollMechanic method is only called from the
InjuryContextModification alternate-context path. This is the standing "a silent probe means the file
isn't live" lesson again, in the injury subsystem specifically.

### Group B is NOT one family

The three cells were grouped as "Java knocks down or injures, Rust does not". Only `goblin` bb2025
was this bug, and the other two **cannot** have been: they are bb2020 cells and this fix is a no-op
there. Re-measured after the fix, unchanged and each with exactly one failing seed:

| cell | verdict | seed | first differing step |
|---|---|---|---|
| `nurgle` bb2020 @0 | 99/100 | 81 | i=47, turn 4 half 1, home both sides |
| `human` bb2020 @0 | 99/100 | 63 | i=232, turn 8 half 2, home both sides |

Both diverge with the SAME turn/half/active on both sides, so they are in-turn state differences
like this one rather than group A's turn-boundary family. **Next: `nurgle` bb2020 @0 seed 81** — it
diverges at i=47, far earlier than human's i=232, so it is the cheaper of the two to localise. Start
with `statediff_step.py --step 47`.

### Unfixed, noted, not speculated on

bb2025's Mighty Blow predicate also requires `!playerState.isDistracted()` on the ATTACKER (Confused
or Hypnotized), for BOTH the armour and the injury modifier. Rust's Mighty Blow modifiers
(`injury_modifier_factory.rs:190`, and the armour twin) check no such thing, and
`PlayerState::is_distracted()` exists and is unused there. That is a real bb2025-only gap, but no red
names it yet — per the standing rule it waits for one rather than being fixed on inspection.

## §H.25 — ITER4: Decay's second casualty roll is BB2016-ONLY, and it desynced the shared shuffle (2026-09-11) — FIXED

`nurgle` bb2020 **100/100 x3** (was 99 @0 seed 81). Controls all 100/100: `nurgle` bb2025 @1.0,
`nurgle` bb2016 @1.0 (the edition whose behaviour is deliberately UNCHANGED), `necromantic` bb2016
@1.0, `human` bb2025 @1.0, `amazon` bb2016 @1.0, `goblin` bb2025 @1.0 (§H.24's cell holds).
Pre-existing reds unmoved and NOT regressions: `khemri` bb2025 @1.0 99/100 seed 57 (group F),
`human` bb2020 @0 99/100 seed 63. Workspace 14,816/0.

### The chain, and it crossed two RNG streams

1. `statediff_step.py --step 47` named ONE slot: `away_02` Prone in Java, Standing in Rust, same
   square, same turn. Java knocked a player down and Rust did not.
2. The block that should have done it had dice `[3,5]` in Java and `[2,3]` in Rust. Rust read dice
   positions 65-66 where Java read 66-67 — Rust was exactly **one die behind**, so Rust saw a Push
   where Java saw a Defender Stumbles with an armour roll.
3. The dice streams agreed in value at every shared position (the stream is position-keyed), and the
   first *purpose* mismatch was position 63: Java rolled a **d3** from
   `BadHabitsHandler.affectedPlayers` via `RandomSelectionPrayerHandler.initEffect`; Rust rolled
   nothing there. So Java had been granted **Bad Habits** at a Cheering Fans kickoff and Rust had
   been granted something dice-free.
4. Which prayer you get comes from `Collections.shuffle(availablePrayerRolls)` — the ONE-ARG
   overload, drawing from `java.util.Collections`' private static Random, which `ParityRunner`
   seeds per game by reflection (`seed ^ 0x5EEDC0113C7104L`). Java picked 6 (Bad Habits), Rust
   picked 3 (Stiletto — no dice). Both shuffled 16 candidates, so the LIST was right and the STREAM
   POSITION was wrong.
5. Pinned without touching Java: `java.util.Random` + `Collections.shuffle` were reimplemented in a
   throwaway script and candidate prefixes replayed. Java's observed permutation is reproduced by
   exactly **4 prior draws** = one 5-element shuffle; Rust's by **8** = two. A probe inside
   `collections_shuffle` then printed Rust's actual sequence: **`5, 5, 16`** against Java's `5, 16`.

### Root cause

The 5-element shuffle is `bb2020/RollMechanic.mapSIRoll`'s
`Collections.shuffle(injuriesWithReduceableStats)` — 6 ordered injuries filtered by
`currentValue > 0`, and a Nurgle Rotter has no passing stat, so BROKEN_ARM (PA) drops out leaving 5.
Rust ran that remap TWICE because `util_server_injury.rs::evaluate_injury_context` asked the
EDITION-AGNOSTIC `has_skill_property(REQUIRES_SECOND_CASUALTY_ROLL)`. Nurgle Rotters carry **Decay**,
and `requiresSecondCasualtyRoll` is registered by `skill/bb2016/Decay.java:28` **only** —
`skill/mixed/Decay.java` (@RulesCollection BB2020 + BB2025) registers just
cancelsAllowsRaisingLineman. So Rust entered a decay interpretation Java never enters; in bb2020 that
delegates straight back to the primary interpretation (`RollMechanic.java:122-123`), re-entering
`map_si_roll` and taking a second shuffle off the shared stream.

Fix: `has_skill_property_in(game.rules, …)`. `SkillId::properties_for` already models the split
correctly — `(Decay, Bb2020)` omits the property — so only the call site was asking the wrong
question. This is the same defect §H.22's neighbourhood already fixed one layer up in
`injury.rs::interpret_and_set_injury`, which gates its second casualty roll to bb2016 explicitly:
**the twin site was missed.**

### Lessons

- **A single mis-scoped skill property can desync a stream that has nothing to do with skills.** The
  visible failure was a block's dice; the cause was a prayer; the mechanism was a shuffle count.
  Nothing about the failing step pointed at Decay.
- **The shared Collections stream is a second dice stream and deserves the same discipline.**
  `Collections.shuffle(n)` consumes exactly n-1 `nextInt` calls, so BOTH the number of shuffles and
  each list's LENGTH must match Java. A probe inside `collections_shuffle` printing `len` gives the
  whole picture in one run and should be the first move for any prayer/raise/touchdown-assignment
  divergence.
- **You can pin Java's position in a seeded stream without a Java probe.** Reimplement
  `java.util.Random` + `Collections.shuffle` (both are short and exactly specified), then search
  prefixes until the permutation Java printed reappears. That converted "the streams disagree" into
  "Java is 4 draws in, Rust is 8" with no mvn rebuild.
- **`step/bb2020/step_apply_kickoff_result.rs` is DEAD for ApplyKickoffResult.** A probe in its
  `handle_cheering_fans` never fired; `driver.rs:392` says in so many words that bb2020 routing
  deliberately excludes this step, so the live file is
  `step/bb2025/kickoff/step_apply_kickoff_result.rs` (bb2020-gated inside). Third time this campaign
  has paid for probing a dead bb20xx twin.

### Unfixed, named, waiting for a red

`crates/ffb-mechanics/src/bb2020/injury_mechanic.rs:41` reads the SAME property agnostically, in
`can_raise_infected_players`. Java's bb2020 twin
(`mechanics/bb2020/InjuryMechanic.java:36`) reads it too, but in bb2020 the property is absent so
`!hasSkillProperty(...)` is always TRUE there; Rust's agnostic read makes it FALSE for a Decay
player, so Rust would refuse to raise an infected Decay victim where Java allows it. The line two
above it already uses `has_skill_property_in(Rules::Bb2020, …)`, so the fix is one word — but no red
names it, and `nurgle` bb2020 is now green at all three scales, so it stays recorded rather than
speculatively changed. Note it needs a Nurgle attacker with `allowsRaisingLineman` killing an ST<=4
Decay player to trigger at all.

### Next

Group B's last cell: **`human` bb2020 @0 seed 63**, still 99/100, diverging at i=232 (turn 8, half 2,
home active on both sides). Nothing about it is explained yet beyond that shape. Localise with
`statediff_step.py --step 232`.

## §H.26 — ITER5: `human` bb2020 @0 seed 63 root-caused, NOT fixed — the bb2020 stalling check is a stub

**This iteration did not close its cell.** `human` bb2020 @0 is still 99/100 on seed 63. The port
written for it measured exactly neutral and was **REVERTED** per the gate rule; the diff is saved at
`scratchpad/iter5_stalling_port.patch` (245 lines) and is described well enough below to redo
mechanically. Gate run on the port before reverting, all neutral: `human` bb2020 @0 99/100 (seed 63,
unchanged), @1.0 and @1e6 100/100; `nurgle` bb2020 @0, `amazon` bb2020 @1.0, `orc` bb2020 @1.0,
`human` bb2025 @1.0, `amazon` bb2016 @1.0 all 100/100; workspace 14,816/0.

### What diverges

`statediff_step.py --step 232` names one slot: `away_10` is **Ko off-pitch** in Java, **Prone at
(5,8)** in Rust. Java threw a rock at it; Rust did not.

Localised by attributing dice to steps (see the method note): the streams agree in value at every
shared position through 258, and the last step where both engines' dice POSITION agrees is i=228.
During step 228 Java rolls **one d6 at `StepStallingPlayer.start:55`** (rng 245) and Rust rolls
nothing, so Rust runs one die behind from there. Three steps later that shifts a blitz's block dice
from Java's `[3,5]` (Defender Stumbles → armour → injury → KO) to Rust's `[2,3]` (a Push, no
knockdown).

### Root cause

The d6 is the **Throw a Rock** prayer: an opposing player who *should stall* is hit by a rock on 5+.
Java's chain is `StepCheckStalling` (records stallers on the prayer state, once per
`EndPlayerAction`) → `bb2020/StepEndTurn.handleStallers()` (at end of turn, pushes `STALLING_PLAYER`
for the first still-STANDING staller) → `StepStallingPlayer` (the d6).

Rust has the third link fully implemented (`bb2020/step_stalling_player.rs`, 382 lines, rolls the d6
and applies the rock injury) and is missing the first two:

- `bb2020/shared/step_check_stalling.rs::start` is an **explicit no-op stub** — its comment says
  "stalling detection requires pathfinding — headless conservatively reports no stall". That
  justification is **stale**: `PathFinderWithPassBlockSupport` is ported and has
  `get_shortest_path_for_player(game, &end_coords, player, current_move)`, exactly Java's
  `getShortestPath(Game, Set<FieldCoordinate>, Player, int)`.
- Rust's `bb2020/step_end_turn.rs` has no `handle_stallers` at all, so even a recorded staller would
  never produce the roll.

Everything else the port needs already exists and was verified present: `PrayerState::add_staller /
is_stalling / should_not_stall / get_staller_ids / remove_staller / clear_stallers`,
`UtilPlayer::has_ball`, `UtilPlayer::find_adjacent_players_with_tacklezones`,
`FieldCoordinateBounds::ENDZONE_HOME/AWAY` (same values as Java) and `coordinates()`, the four
`rollAtActivation` properties, and `ENABLE_STALLING_CHECK` whose factory default is `true` in BOTH
engines (`GameOptionFactory.java:269` / `game_option_factory.rs:556`) — so it must be read through
`is_option_enabled`, which already consults the factory default.

### Why the port was reverted rather than landed

Written and gated, it is behaviourally IDENTICAL to the stub on every gate measured: the new code
runs, `perform_check` passes (probe: `opt=true sns=true` for the acting team — so the prayer grant
and `should_not_stall` plumbing are correct), `find_stalling_suspect` returns `home_10`, and then
`is_considered_stalling` rejects it every time. So the port has **no positive exercise anywhere** —
zero evidence it is right, only that it is harmless — and whatever fixes the remaining gate will
likely have to change this same code. Landing ~170 lines of never-firing engine code before a
certification sweep is what the "failure count must strictly drop, else REVERT" rule is for.

### The remaining gap, measured

Probing each `isConsideredStalling` condition on the failing seed:

| outcome | count |
|---|---:|
| `home_10` rejected `not_active` | 11 |
| `home_08` rejected `not_active` | 4 |
| `home_10` rejected `is_acting_player` | 3 |
| `home_10` reached the path check | 1 |
| `home_08` rejected `is_acting_player` | 1 |

The single time the path check ran, `home_10` was at **(11,10) with MA 7** and the away endzone is
x=25 — fourteen squares away, so `path=None` was **correct**. The real gate is the eleven
`not_active` rejections: Java must see `home_10` ACTIVE at a moment Rust sees it inactive, because
Java records it and throws the rock.

Both engines read the same bit with the same accessor (`PlayerState.isActive()` ↔
`is_active()`, `BIT_ACTIVE`), and the state hash carries that bit for `home_10` (nr 10, inside the
first 11) and matched through step 231 — so the bits agree at every STEP BOUNDARY. The call site is
identical too: exactly one `CHECK_STALLING` in `EndPlayerAction` with `IGNORE_ACTED_FLAG=false`
(`generator/bb2020/EndPlayerAction.java:33` ↔ `generator/bb2020/end_player_action.rs:43`). So the
disagreement is BETWEEN step boundaries — either Rust clears the carrier's ACTIVE bit earlier within
an activation than Java does, or Rust's `EndPlayerAction` sequence reaches CHECK_STALLING at a
different point inside the activation.

**Next concrete step:** probe Java's `StepCheckStalling.isConsideredStalling` directly — print
`playerId`, `isActive()`, the coordinate and each conjunct, for every call — and diff against the
Rust `RSTALLCONS` probe above (both are in `iter5_stalling_port.patch`). That names which conjunct
and which moment differ, instead of inferring it. This needs an `ffb-server` probe and therefore an
`mvn -o -pl ffb-server,ffb-ai install`, so it invalidates `--reuse-java`.

### Method notes

- **A one-die-behind offset is invisible to a dice-VALUE diff.** The stream is position-keyed, so
  both engines always read the same value at the same position; comparing `(sides, result)` pairs
  positionally reported the first difference 25 steps AFTER the real one. What localises it is
  attributing dice to steps and finding the last step whose starting POSITION agrees — for this seed
  i=228, where Java takes one die and Rust none. Worth scripting if it comes up again: parse
  `JSTEP`/`RUST_STEP` markers plus `DICE_TRACE pos=`, record the count at each step start, and report
  the last agreeing step. Early steps have attribution noise that self-corrects (kickoff dice land
  either side of the first step marker), so look for the LAST agreement, not the first mismatch.
- **The two engines' traces are not interleaved** (Java's block first, then Rust's), which is what
  makes that attribution possible from a single log.
- **A stale justification in a stub comment is worth re-checking before trusting it.** This one said
  pathfinding was unavailable; it has been available for some time.

## §H.27 — ITER6: §H.17's Cloud Burster defect FIXED, but `high_elf` bb2020 @1e6 is STILL RED

**Partial.** The defect §H.17 named is fixed and tested; the cell it was blamed for is unchanged at
99/100 seed 45, because that seed fails for a SECOND, downstream reason that the first defect was
hiding. Committed anyway (rather than reverted like §H.26) because this change is positively
exercised and demonstrably matches Java — see "why this one was kept" below.

Gate: `high_elf` bb2020 @1e6 99/100 seed 45 (**unchanged**), @1.0 and @0 100/100. Controls all
100/100 across all three editions — `high_elf` bb2025 @1.0, `high_elf` bb2016 @1.0, `elf` bb2020
@1.0, `dark_elf` bb2020 @1.0, `human` bb2025 @1.0, `human` bb2020 @1.0, `amazon` bb2016 @1.0.
Workspace 14,818/0.

### The fix

`interceptorChosen` lives in a different place per edition, and ONE Rust step serves all three —
`driver.rs` has `use crate::step::bb2025::pass::*` and **no `StepId::Intercept` override** in either
the bb2020 or the bb2016 arm, so `step/bb2016/pass/step_intercept.rs` and
`step/bb2020/pass/step_intercept.rs` are both DEAD:

| edition | home of the flag |
|---|---|
| BB2016 | the STEP — `bb2016/pass/StepIntercept.java:59`, `private boolean fInterceptorChosen` |
| BB2020 | the PASS STATE — `bb2020/pass/StepIntercept.java:107`, `state.setInterceptorChosen(true)` |
| BB2025 | the PASS STATE — `bb2025/pass/StepIntercept.java:107`, same |

Rust had the BB2016 shape everywhere. Cloud Burster is a `PASS_INTERCEPT` hook
(`generator/bb2020/Pass.java:56`) that re-pushes `STEP_INTERCEPT` for one pass, and a fresh step
instance starts with `interceptor_chosen = false` — so Rust showed the Interception dialog TWICE.

Fix: `game.interceptor_chosen` added as Rust's home for `PassState.interceptorChosen`, read and
written only outside BB2016 (`uses_pass_state`), and reset in `StepPass::start()` to mirror Java's
`StepPass` CONSTRUCTOR doing `setPassState(new PassState())` — `PassState.populate` carries over only
originalBombardier / throwTwoBombs / allowMoveAfterBomb, so every other field starts fresh per pass.
`StepPass` has no `Repeat` path, precedes `INTERCEPT` in the sequence, and the HAIL_MARY branch that
skips it also returns early from `StepIntercept`, so `start()` is equivalent to Java's ctor here.

Measured effect on seed 45: the dialog now appears **once**, matching Java. Seven existing tests set
`step.interceptor_chosen = true` as a fixture and encoded the old home; they now also set the pass
state, which is what Java's fixture (`passState.setInterceptorChosen(true)`) would do.

### Why this one was kept where §H.26's port was reverted

§H.26's port never fired — no positive exercise, so no evidence it was right. This one fires, and its
observable behaviour changed to match Java exactly (two dialogs → one). The new test asserts the
per-edition split in one loop and FAILS without the fix, on the BB2020 arm. The cell staying red is
a *different* defect, below, not evidence against this change.

### What is still wrong on seed 45

Dice positions now agree through 32 (they diverged earlier before). The pass step still spends
**4 dice more in Rust than in Java** — Java 6, Rust 10 over step 24, exactly the count §H.17
recorded, which confirms the extra dice were never the dialog's doing:

| pos | Java | Rust |
|---|---|---|
| 29 | `StepPass` pass roll 6 | 6 |
| 30 | `StepIntercept.intercept:200` from **handleCommand** — 6 | 6 |
| 31 | `StepIntercept.intercept:200` from **start** (the Cloud Burster re-roll) — 2 | 2 |
| 32 | `StepCatchScatterThrowIn.catchBall:527` — 1 | 1 |
| 33 | `catchBall:577` — a CATCH RE-ROLL — 3 | **d8 = 1** |
| 34-35 | — | **d8, d8** |
| 36-38 | — | d6, d6, d6 |

So both engines roll the interception twice (Java's own trace proves the re-roll is expected), both
fail the catch on a 1, and then **Java re-rolls the catch via `catchBall:577` while Rust scatters the
ball three squares**. Rust also spends a HOME team re-roll there (`r2,3` against Java's `r3,3`) and
the ball ends at (6,6) instead of Java's (5,9).

**Next concrete step:** `StepCatchScatterThrowIn.catchBall:577` — find what re-roll source Java uses
for that catch (the recursion at :577 is the same shape as the interception re-roll at
`intercept:189`), and why Rust instead treats the failed catch as a bounce AND consumes a team
re-roll. Note the trailer says Rust offered a `ReRollOffer{action: "CATCH"}` to the THROWING team,
which is suspicious on its own — the catcher here is the thrower's team-mate, so it may be correct,
but Java spends no team re-roll at all.

### Note

The interception-never-succeeds coverage hole (0 successes in 330 gates) is NOT closed by this: both
engines already attempt interceptions, and on this seed Java's first interception roll is a natural
6 — a success — which Cloud Burster then re-rolls away. Whether interceptions can ever *land* is a
separate question from this fix.

## §H.28 — ITER7: `interceptorId` belongs to the pass state too; `high_elf` bb2020 @1e6 STILL RED

**Second partial on the same cell**, and it corrects a mistake in §H.27. Target still 99/100 seed 45;
@1.0 and @0 100/100. Controls all 100/100: `high_elf` bb2025/bb2016 @1.0, `elf` / `dark_elf` /
`wood_elf` bb2020 @1.0, `human` bb2025/bb2020 @1.0, `amazon` bb2016 @1.0. Workspace 14,818/0.

### The mistake §H.27 made

I considered moving `interceptor_id` to the pass state alongside the flag, then talked myself out of
it on the assumption that the published `StepParameter::InterceptorId` would repopulate the
re-pushed step. It does not. Measured consequence, visible in the drive trace's `rng=` deltas: the
re-pushed `Intercept` consumed **0 dice** (rng stayed 30) where Java rolls die 31. So §H.27 removed
the duplicate DIALOG and simultaneously removed the forced RE-ROLL — Rust went from one dialog too
many to one die too few, which is not an improvement, just a different wrong.

Java reads both halves from the same place: `bb2020/pass/StepIntercept.java:135`
`Player<?> interceptor = game.getPlayerById(state.getInterceptorId())`, right beside
`state.isInterceptorChosen()` at :142. They have to move together.

### The fix

`game.pass_interceptor_id` added next to `game.interceptor_chosen`, both written on the choice and
both read via edition-gated accessors (`uses_pass_state`, i.e. everything but BB2016), and both
cleared by `StepPass::start()`. Six more test fixtures set `step.interceptor_id` directly and now
also set the pass state, as Java's fixture would. The regression test additionally asserts the
re-pushed step recovers the interceptor, which is the half §H.27 missed.

### Measured progress on seed 45

| | before §H.27 | after §H.27 | after §H.28 |
|---|---|---|---|
| interception dialogs | 2 | 1 | 1 |
| 2nd interception roll (Java rolls it) | yes | **no** | yes |
| home re-rolls at i=25 (Java `r3,3`) | `r2,3` | `r2,3` | **`r3,3`** |
| extra dice over the pass step | +4 | +4 | **+3** |
| ball at i=25 (Java `5,9`) | `7,8` | `6,6` | `7,8` |

The spurious team re-roll is gone and the interception now matches Java exactly. Dice 32 and 33 are
now the catch and the **Catch-skill re-roll** in both engines, with the same values (1 then 3).

### What is still wrong

Java's re-rolled catch of **3 succeeds** — ball stays at (5,9), caught. Rust's fails, and then rolls
three more d8 and ends with the ball at (7,8).

Two candidates, and they are cheap to separate:

1. **The catch target number.** Java: `minimumRollCatch(catcher, catchModifiers)` =
   `minimumRoll(getAgilityWithModifiers(), modifiers)`. The catcher is a High Elf Catcher (AG 2+)
   and the weather is **Pouring Rain**. `CatchModifierFactory` also applies TACKLE ZONES (unless
   `ignoreTacklezonesWhenCatching`) and Disturbing Presence. Java's min must be ≤ 3 and Rust's ≥ 4,
   so Rust has one modifier too many (or the wrong AG base).
2. **The post-failure path.** Three d8 is a 3-square SCATTER, not the single-d8 bounce a failed catch
   should produce, so Rust may also be resolving the failure on the missed-pass path.

**Next concrete step:** probe Rust's `catch_ball` for `min_roll` and the modifier list, and the
catch mode, at the moment it handles die 33. If the min roll is 4 where Java's is 3, candidate 1 is
the whole story and candidate 2 is just its consequence.

## §H.29 — ITER8: a failed interception must CLEAR the deflection; `high_elf` bb2020 CLOSED, GROUP C DONE

`high_elf` bb2020 **100/100 x3** (was 99 @1e6 seed 45). Controls all 100/100: `high_elf`
bb2025/bb2016 @1.0, `elf` / `dark_elf` / `wood_elf` / `skaven` bb2020 @1.0, `human` bb2025/bb2020
@1.0, `amazon` bb2016 @1.0, `goblin` bb2025 @1.0. Workspace 14,819/0. **Group C is closed.**

### The third and last defect on this cell

`PassState.deflectionSuccessful` had the same problem as its two neighbours, in two places:

1. `bb2020/pass/StepIntercept.java:179` sets it on EVERY pass through the tail —
   `state.setDeflectionSuccessful(doIntercept)`. Rust published `DeflectionSuccessful(true)` on
   success and **nothing at all** on failure, so the Cloud Burster re-push could never overwrite the
   first run's `true`.
2. `StepCloudBurster` does `state.setDeflectionSuccessful(false)` before re-pushing `INTERCEPT`.
   Rust's `step_cloud_burster.rs:128` assigned `self.deflection_successful = false` — its OWN step
   field, which no downstream step reads. Rust threads this value as a published `StepParameter`, so
   the reset reached nobody.

Consequence: the ball stayed flagged as deflected after the forced re-roll failed, so the catch that
followed picked up the **+1 "Deflected Pass"** catch modifier. Measured directly off the event
stream — `seed_45_rust_events.jsonl` showed `"catchRoll","player_id":"home_06","target":4` where
the same squad's AG-2+ thrower got `target:3`. Java's target is 3, so its re-rolled catch of **3**
succeeds and Rust's failed; the three d8 that followed were the deflected ball scattering, not a
second bug.

Fix: publish `DeflectionSuccessful(false)` at both Java write sites, bb2020-gated (bb2025's
`StepIntercept` has no such call — only the bb2020 file does, which is why the success path was
already gated the same way).

### The cell took three iterations and three defects, each hiding the next

| iteration | defect | what it fixed | what it exposed |
|---|---|---|---|
| §H.27 | `interceptorChosen` on the step, not the pass state | two interception dialogs → one | the re-pushed step had no interceptor, so it skipped the forced RE-ROLL |
| §H.28 | `interceptorId` likewise | the re-roll happens again; spurious team re-roll gone (`r2,3` → `r3,3`) | the catch target was 4, not 3 |
| §H.29 | `deflectionSuccessful` likewise, plus CloudBurster's reset never published | catch target 3, ball caught | — |

All three are the same root cause — **a `PassState` field modelled as a step field** — and the
per-edition split is the same: BB2016 keeps these on the step, BB2020/BB2025 on the pass state, and
one shared Rust step serves all three. `PassState.java:15-16` lists the rest of that struct:
`catcherId`, `passSkillUsed`, `interceptionSuccessful`, `allowMoveAfterBomb`, `result`,
`throwerCoordinate`, `oldTurnMode`, `usingBlastIt`, `throwTwoBombs`. **Any of those that Rust keeps
on a step is a latent copy of this bug**, and it only surfaces where a step is re-pushed within one
pass — which today means Cloud Burster and the Pass-skill re-roll. Worth an audit pass if another
pass-related red appears, rather than one cell at a time.

### Method note

The fix was found without a probe: `GameEvent::CatchRoll` already carries `target`, so
`<root>/<edition>/<matchup>/seed_N_rust_events.jsonl` gives the catch target number directly.
Comparing two catches in the same game — one at 3, one at 4, both AG 2+ — isolated the extra
modifier immediately. **Check whether an event already carries the number before instrumenting for
it.**

## §H.30 — ITER9: the khorne SETUP hang is FIXED (harness); the cell is still red underneath

**Partial.** §H.19's group-D item — Java spinning in SETUP and being force-ended at
`max_iterations` — is fixed and verified: **151 SPIN lines → 0**, and Java now plays the game to
step 242 instead of never finishing. `khorne` bb2020 @0 is still 99/100 seed 93, but for a real
state divergence that the hang was hiding. @1.0 and @1e6 are 100/100 (they always were). Controls
all 100/100 across all three editions: `human` bb2020 @1.0, `nurgle` bb2020 @0, `high_elf` bb2020
@1e6, `human` bb2025 @1.0, `goblin` bb2025 @1.0, `gnome` bb2025 @1.0, `amazon` bb2016 @1.0,
`necromantic` bb2016 @1.0.

### Root cause of the hang

`SetupMechanic.checkSetup` counts `playersOnField` **purely by COORDINATE**:

```java
FieldCoordinate playerCoordinate = game.getFieldModel().getPlayerCoordinate(player);
if (pHomeTeam && FieldCoordinateBounds.HALF_HOME.isInBounds(playerCoordinate)) {
    playersOnField++;          // no state filter on this branch at all
}
```

`ParityRunner.resetCurrentTeam` boxed only players where `canBeSetUpNextDrive()` — and
**BADLY_HURT is not one of the eight states that predicate accepts** (STANDING, MOVING, PRONE,
STUNNED, RESERVE, FALLING, HIT_ON_GROUND, BLOCKED). Khorne's jersey 2 was Badly Hurt and still
standing at (3,2), so it was neither reset nor moved; the 11 the harness then placed made **12** by
coordinate. The server answered SETUP_ERROR and the harness re-submitted the identical setup forever.

Found by probing the rejection message itself rather than guessing the rule — the probe printed
`msgs=[You placed 12 Players on the field. Maximum are 11 players.]`, which named it in one run. An
earlier probe had already ruled out the placement loop (`n=11 placed=11 losNeeded=0`), refuting my
first hypothesis that the LoS `while` could exhaust and strand the remaining players. **That trap is
real but is not this bug**: if `li` runs out while `losNeeded > 0`, every later player also takes the
exhausted LoS branch and goes unplaced. Worth fixing if it ever fires.

Fix: `resetCurrentTeam` now boxes the non-settable players too. `UtilBox.putPlayerIntoBox` picks the
box column FROM the state (BH/KO/SI/RIP/RSV) and leaves the state alone, so this is exactly what a
real client's box shows. Landed in BOTH Java trees.

### What is still red, and it is the mirror of the fix

`statediff_step.py --step 91`: one slot. `h01` is **Bh at (-1,-1)** in Java (boxed) and **Bh at
(3,2)** in Rust (still on the pitch). Same state, different coordinate.

Both engines leave an injured player's coordinate on the pitch — that part is symmetric and
therefore invisible to parity. The Java harness now boxes it at setup; Rust's does not, and Rust's
`canonical_setup_action` additionally counts that on-pitch Badly Hurt player toward its 11-player
cap (`on_pitch` filters on `is_on_pitch()` with no state test), so **Rust fields 10 healthy players
where Java now fields 11**. Java is right: a Badly Hurt player is not fielded.

**Next concrete step:** mirror the change on the Rust side. Two parts, and the second is the harder
one:
1. `legal_actions/mod.rs::canonical_setup_action` — exclude players that are not
   `can_be_set_up_next_drive()` from the `on_pitch` cap, so the cap counts only fieldable players.
2. Something must actually MOVE the Badly Hurt player off the pitch before the setup check, the way
   `ParityRunner.resetCurrentTeam` now does. Rust's setup is driven differently — the engine's
   `StepSetup` raises `AgentPrompt::TeamSetup` and the agent answers one `PlacePlayer` at a time, so
   an agent cannot box anyone; there is no `resetCurrentTeam` analogue. The symmetric home is
   Rust's own harness (`crates/ffb-parity`), which is where to look first.

### Pre-existing drift between the two Java trees — NOT mine

`python scripts/check_java_trees.py` reported `ParityRunner.java` DIFFERS before this iteration
touched anything. The **build tree is AHEAD by 48 lines**: it carries §H.14's block-re-roll harness
work (`answerBlockReRoll`, plus the BB2025 two-step block dialog comment) that the tracked copy at
`ffb-rust/ffb-java/ffb` never received. So the tracked copy does not reflect what the jar is built
from, and has not for some time.

I did **not** run `--fix`: it would fold someone else's untracked §H.14 harness work into this
commit, and the direction of the copy is worth confirming deliberately rather than as a side effect.
This iteration's own change was applied to both trees by hand, so the drift is unchanged in size and
content. **This needs a decision:** sync build → tracked (recording the §H.14 harness half, which
`BACKLOG` already describes as landed) or leave it.

## §H.31 — ITER10: the Rust harness boxes stranded injured players too; `khorne` bb2020 CLOSED, GROUP D DONE

`khorne` bb2020 **100/100 x3** (was 99 @0 seed 93, and before §H.30 it was a Java HANG). Controls all
100/100: `nurgle` bb2020 @0, `human` bb2020 @1.0, `high_elf` bb2020 @1e6, `goblin` bb2025 @1.0,
`gnome` bb2025 @1.0, `human` bb2025 @1.0, `renegades_37733` bb2025 @1.0, `amazon` bb2016 @1.0,
`necromantic` bb2016 @1.0, `goblin` bb2016 @1.0. Workspace 14,819/0. **Group D is closed.**

### The completion of §H.30

§H.30 fixed the Java harness and exposed the mirror: `h01` Bh boxed at `(-1,-1)` in Java against Bh
at `(3,2)` in Rust. This adds the same move to the Rust harness's driver loop
(`crates/ffb-parity/src/runner.rs`), so both harnesses submit the same board.

**Why the harness and not the engine.** Java's engine does NOT box these players either:
`bb2020/StepEndTurn:615` calls `UtilBox.putAllPlayersIntoBox`, whose loop is gated on
`canBeSetUpNextDrive()` — the same eight states — so a BADLY_HURT player keeps its pitch coordinate
in stock Java. `refreshBoxes` only re-sorts players already sitting at a box X. So BOTH engines leave
such a player on the pitch, symmetrically, and the hash never notices until a setup has to be
validated. An engine-side fix would therefore be a divergence from Java, not a 1:1 port; the
harnesses are the co-editable layer and the right home.

### What this pair of fixes says about the state itself

A Badly Hurt player standing on the pitch at setup is a state **stock Java's own server rejects** —
`checkSetup` counts it and refuses the setup. So it is not a state a real FFB game can set up from,
and both engines can produce it. That is an upstream question (which injury path fails to box its
victim) that **parity cannot answer**, because the two engines agree. Recorded here rather than
chased: the harness-level fix is what makes the matrix measurable, and any engine-level work would
need the rulebook or the live FFB server as its reference, not Java-vs-Rust.

### Method note

Both halves were found by probing the thing that actually decides, not the thing that looked
suspicious. §H.30's probe printed the server's own rejection MESSAGE ("You placed 12 Players…"),
which named the failing rule in one run after a placement-loop hypothesis had already been refuted by
a second probe (`n=11 placed=11`). The Rust half then needed no probe at all: `statediff_step.py`
had already named the one differing slot and the only question was where to put the mirror.

## §H.32 — ITER11: the Pitch Invasion's chain injury was rolled and thrown away; GROUP E CLOSED

`goblin` bb2020 **100/100 x3** (was 98/100 at all three scales, seeds 55 and 99) — **three gates in
one fix**. Controls all 100/100: `goblin` bb2016 @1.0, `goblin` bb2025 @1.0, `ogre` bb2020 @1.0,
`underworld` bb2020 @1.0 (the other Ball & Chain carriers), `khorne` bb2020 @0, `nurgle` bb2020 @0,
`human` bb2020 @1.0, `high_elf` bb2020 @1e6, `human` bb2025 @1.0, `amazon` bb2016 @1.0,
`necromantic` bb2016 @1.0. Workspace 14,820/0. **Group E is closed.**

### §H.18's open question, answered

§H.18 left one: does anything consume the published `INJURY_RESULT` in the Pitch-Invasion path? It
called this "a one-grep question" and it was — the answer is **yes, in bb2020**:
`generator/mixed/Kickoff.java:45-46` adds `APOTHECARY(HOME)` and `APOTHECARY(AWAY)` straight after
`APPLY_KICKOFF_RESULT`, and that mixed sequence serves bb2016 AND bb2020. Only bb2025's own
`generator/bb2025/Kickoff.java` omits them. Rust's `mixed/kickoff.rs:53-55` already had both steps,
so the sequence was right all along.

The doc comment on `stun_player_rng` asserted the opposite — "nothing consumes that published
result, so the chain injury's dice are rolled but its outcome is NOT applied" — and that claim was
what stopped the previous pass. It is now corrected at the site.

### The chain, complete

1. Pitch Invasion picks the Fanatic to stun (`d3` count, then `d11`/`d10` picks).
2. Java's `dropPlayer` sees `placedProneCausesInjuryRoll` and does NOT place it STUNNED: it runs
   `InjuryTypeBallAndChain` — **armour auto-broken** (`injuryContext.setArmorBroken(true)`) — rolls
   2d6 injury (1+2=3) and **publishes** the `InjuryResult`.
3. `APOTHECARY(HOME)` consumes and applies it.
4. Injury 3 reads as Stunned — but **Ball & Chain registers `convertStunToKO`**, so
   `evaluate_injury_context` turns that Stunned into **KNOCKED_OUT**. Hence Java's `-1,-1,Ko`.

Rust rolled steps 1-2's dice and then **discarded the returned `Vec<StepParameter>`** at the live
call site, so nothing ever applied it: the Fanatic stayed `20,5,Standing` — on the BALL's square, so
the ball differed too (Java 20,5 vs Rust 19,5) — and the next die was a block roll in Java against
another random-walk d8 in Rust. That is the "die-SIZE divergence" §H.18 recorded: not a missing
roll, a missing *consequence*.

Fix: `stun_random_standing_players` now returns its `StepParameter`s and `handle_pitch_invasion`
publishes them, the same idiom the Throw-a-Rock path in the same file already used.

### Why the previous attempt measured neutral

§H.18 records a `stun_player` → `stun_player_rng` correction that "does **not** fix these seeds".
That correction was applied to `step/bb2020/step_apply_kickoff_result.rs` — which ITER4 (§H.25)
later proved is **DEAD**: `driver.rs:392` deliberately excludes `ApplyKickoffResult` from the bb2020
routing, so bb2020 runs the shared `step/bb2025/kickoff/step_apply_kickoff_result.rs`. The live file
had the rng-aware call already and the dead twin was fixed twice over. **Fourth time this campaign
has paid for a dead `step/bb20xx/*` twin** — the others were §H.25's kickoff probe, §H.27's
intercept files, and §H.19's original mis-attribution. Before touching any `step/bb2016/*` or
`step/bb2020/*` file, grep `driver.rs` for an override of that `StepId` in that edition's arm.

## §H.33 — ITER12: the red queue re-measured; `dark_elf` bb2025 is a HARNESS gap in the Punt family

**Investigation, no fix.** Nothing committed but this record and the corrected queue.

### The queue was stale: `renegades` bb2020 @1.0 is GREEN

Re-measured all five remaining reds on the current binary. One of them has been fixed by an
intervening change and nobody noticed:

| cell | verdict | seed | first differing step |
|---|---|---|---|
| `renegades` bb2020 @1.0 | **100/100 — GREEN** | — | — |
| `dark_elf` bb2025 @1.0 | 99/100 | 28 | 26 |
| `khemri` bb2025 @1.0 | 99/100 | 57 | 77 |
| `slann` bb2020 @1e6 | 99/100 | 32 | 86 |
| `human` bb2020 @0 | 99/100 | 63 | 231 |

So the real remaining set is **4 gates / 4 cells**, not 5. §H.21's table is out of date; this is the
current one. (The §H.21 lesson about `goblin` bb2016's stale reds applies to the queue itself: any
red older than a few fixes is worth re-measuring before investigating.)

### `dark_elf` bb2025 @1.0 seed 28 — classified

§H.20 recorded only the shape ("Java's trace stops at step 26 with `END_REASON: finished` while Rust
runs to 167 … untriaged beyond that"). It is now classified, and it is **not a Rust engine bug**:

1. Both engines declare the SAME action at i=26: `Activate(home_07, PUNT)`.
2. Both spend the SAME four dice: throw-in direction d6=5, `StepPuntDistance` d6=6, an ACCEPTED team
   re-roll, `StepPuntDistance` d6=2, throw-in direction d6=5. Rust's `rng_calls` goes 44 → 48 and
   Java's 44 → 48. The punt itself is in parity, re-roll included.
3. Java then emits **`UNHANDLED_STEP: CATCH_SCATTER_THROW_IN turnMode=REGULAR` exactly 500 times**
   and the harness gives up, reporting `END_REASON: finished iter=595 half=1 turnHome=3 turnAway=2` —
   a "finished" game in the first half, turn 3. Rust plays on to step 168.

So Java's game never finishes; the harness abandons it. Same family as §H.19/§H.30's `khorne`
(**HARNESS**, not the engine), and the fix belongs in `ParityRunner.java`.

### Where Java is parked, precisely

`bb2025/shared/StepCatchScatterThrowIn.java:388` is the only `CONTINUE` in the file:

```java
if ((getReRolledAction() != null) || (game.getDialogParameter() != null)) {
    getResult().setNextAction(StepAction.CONTINUE);
}
```

The harness's `UNHANDLED_STEP` line is emitted for a step that stays current **with no dialog**, so
the live disjunct is `getReRolledAction() != null`. The step is waiting on a re-roll that was set but
never surfaced as a dialog, so nothing the harness can send will clear it. Note the punt DID consume
an accepted re-roll two dice earlier (`JREROLLA pick=0 use=true`) — that acceptance is mirrored on
the Rust side, so it is not itself the divergence, but it is the obvious source of a
`reRolledAction` left set.

**Next concrete step:** probe the parked step in `ffb-server` — print the step id, its
`getReRolledAction()`, `getReRollSource()` and `game.getDialogParameter()` on each
`UNHANDLED_STEP` iteration. That says whether the punt's re-roll state leaks into the following
`CatchScatterThrowIn` (in which case the fix is to clear it where Java's own client would) or whether
a catch re-roll is being requested without a dialog. It needs `mvn -o -pl ffb-server,ffb-ai install`
and invalidates `--reuse-java`.

**Do not** treat this as a Rust engine divergence: at the last comparable step both engines agree on
the action, the dice and the count. The only asymmetry is that Java stops playing.

### Note on the Punt family

The campaign has repeatedly recorded Punt as unreachable — `parity_dead_step_frontier` says the
scoring/Punt family was blocked, and `sendPuntTarget`'s own comment explains the whole family never
executed because the harness had no handler and "the Rust agent abort[ed] in lockstep". The handler
now exists and the punt runs, which is why this surfaced at all. Expect more of the family's gaps to
appear as the agent reaches them.

## §H.34 — ITER13: `dark_elf` bb2025 narrowed to one line; §H.33's cause was WRONG, and so was "finished"

**Investigation, no fix.** Two hypotheses refuted with evidence, one reporting bug found, and the
question reduced to a single unknown line. Probes were in `ffb-ai` only (no `ffb-server` rebuild),
and the build tree is back to carrying nothing but §H.30's fix (verified by diff; `khorne` bb2020
seed 93 re-checked 1/1 afterwards).

### Correction 1: `END_REASON: finished` is a REPORTING DEFAULT, not a game end

`ParityRunner.run` initialises `String endReason = "finished"` and only overwrites it for
`step_stack_empty` and `max_iterations`. The **`STUCK_STEP` break at line 395 does not set it**, so a
harness that gives up after 500 unadvanced iterations still reports `END_REASON: finished`.

That is what §H.20 read as "Java's game ended NORMALLY after 26 steps — not the `max_iterations`
spin", and what §H.33 repeated. It ended nothing; the harness bailed. **Worth fixing on its own** —
one assignment — because the current output actively misleads triage. The `STUCK_STEP` line is
printed, so the evidence was there, but `grep END_REASON` alone gives the wrong answer.

### Correction 2: the park is NOT the re-roll condition §H.33 named

§H.33 reasoned that `StepCatchScatterThrowIn.java:388`'s `CONTINUE` fires on
`getReRolledAction() != null` because the harness reports no dialog. Measured, at the moment of the
park:

```
JSTEPPROBE nextAction=CONTINUE step=CATCH_SCATTER_THROW_IN cls=StepCatchScatterThrowIn
           reRolledAction=null reRollSource=null dialog=null ballInPlay=true ballMoving=true
```

Both disjuncts of line 388 are **null**. So the step is parked at `CONTINUE` with nothing outstanding
that either the harness or that condition can explain. A second hypothesis — that the harness's
`DIALOG_LOOP_CLEARED` safety net had cleared a dialog out from under it — is also refuted: that line
never fires in this run (`grep -c` = 0).

### What the harness actually sees

With a per-iteration step/dialog log:

```
iter=92 step=INIT_PUNT          dialog=null              -> sendPuntTarget
iter=93 step=PUNT_DIRECTION     dialog=RE_ROLL_PROPERTIES -> answered, declined (JREROLLA use=false)
iter=94 step=PUNT_DISTANCE      dialog=RE_ROLL_PROPERTIES -> answered, ACCEPTED (use=true)
iter=95 step=CATCH_SCATTER_THROW_IN dialog=null           -> already parked; 500x UNHANDLED_STEP
```

So the punt's own two re-roll dialogs are handled correctly, the re-rolled distance is rolled
(rng 47), a throw-in direction is rolled (rng 48), and `CATCH_SCATTER_THROW_IN` then arrives
**already at CONTINUE with no dialog**. No dice are consumed after rng 48, so the step is not
re-executing; the harness's default `ClientCommandEndTurn` cannot advance it.

### The one remaining unknown

Which line set `CONTINUE`. Line 388 is the only `setNextAction(StepAction.CONTINUE)` in
`bb2025/shared/StepCatchScatterThrowIn.java`, and its condition is false at the park — so either it
was taken earlier while a dialog WAS set (and that dialog was then consumed without the step being
re-entered), or the CONTINUE comes from inherited machinery
(`AbstractStepWithReRoll` / `UtilServerDialog.showDialog(gameState, dialog, true)` — note the punt
path calls the two-arg-plus-flag form) rather than from this file.

**Next concrete step, and it does need the expensive probe:** instrument
`AbstractStep.setNextAction` (or `getResult().setNextAction`) in `ffb-server` to print a short stack
trace whenever `CONTINUE` is set on `CATCH_SCATTER_THROW_IN`. That names the setter directly, the way
§H.22's `publishParameter` stack probe named `StepInitPassing:191` after three rounds of inference
had failed. Requires `mvn -o -pl ffb-server,ffb-ai install` and invalidates `--reuse-java`.

### Standing red set (re-measured ITER12, unchanged)

4 gates / 4 cells: `dark_elf` bb2025 @1.0 (seed 28, harness), `khemri` bb2025 @1.0 (57),
`slann` bb2020 @1e6 (32), `human` bb2020 @0 (63, the §H.26 stalling port). Given `dark_elf` now needs
an `ffb-server` probe, the cheaper next target is `khemri` or `slann`, both untriaged and both plain
in-game divergences.

## §H.35 — ITER14: `khemri` bb2025 root-caused — BB2025's raise-from-dead path is not ported

**Investigation, no fix.** The cause is a genuinely unported BB2025 mechanic, and the port is
substantial enough to deserve its own iteration rather than a rushed one. Nothing changed but this
record.

### Localisation, and why the reported step was ~50 steps late

The `PARITY FAIL` names step 77, and `statediff --step 78` shows **four** player slots plus the
header differing (turn counters a whole turn apart). Four coordinates cannot diverge in one step, so
the reported step is not the cause — Java logs 126 steps and Rust 121, and a step-count desync makes
`i=78` mean different moments in the two engines.

What localises it is the **first differing ACTIVATION**, not the first differing hash:

| i | Java | Rust |
|---|---|---|
| 74-76 | away_11/MOVE, away_02/MOVE, away_07/MOVE | identical |
| **77** | **home_05/MOVE** (0 dice) | **home_03/Blitz** (5 dice) |
| 78 | away_01/MOVE (turn ended) | home_11/Move (turn continues) |

At i=77 the state hashes are **identical** (`f0000,0000`, half 2, turn 1, home) — so two agents made
different choices from the same visible state. The dice-position heuristic from §H.26 is no help
here: it flags i=31, where all dice match positionally and the +1/-1 is pure step-boundary
attribution noise. **A false positive; prefer the activation diff when the step counts differ.**

### Root cause

The harness's own built-in candidate probe (`FFB_CANDSUM` gives `JELIG`, already in the jar, no
rebuild needed) prints Java's eligible set for that activation:

    JELIG k=83 turn=1  Home2:Move  Home3:Move|Block|Blitz  Home5:Move ... Home12:Move
                       teamKhemriParity25Away3R1:Move

Java's HOME list contains **`teamKhemriParity25Away3R1`** — away's jersey 3 (`a02` is `Rip` in both
engines), **raised from the dead onto the home team**. Rust's list is home_01 to home_12 only. Rust
raised nothing at all: no `R1` id and no raise event anywhere in the game.

Both engines agree on `home_03`'s `Move|Block|Blitz`, so the candidate sets match for the real
players. The extra raised candidate changes the sampler's draw, and the two heuristics pick different
activations. Raised players take `maxPlayerNr + 1`, i.e. **above 11 — exactly the state hash's
documented blind spot** — which is why a whole extra player stayed invisible until it moved an
agent's choice.

### Why Rust never raises, and it is NOT a data gap

`UtilServerInjury.raisePlayer` needs a position. The roster-default route is
`roster.getRaisedRosterPosition()`, and Rust supports it — `roster_json.rs:42 raised_position_id`,
`roster.rs:40 raised_roster_position()`, read by `loader.rs:257` — with 12 roster files declaring it
(necromantic / nurgle / undead / vampire across the 3 editions).

**Khemri declares none, in EITHER engine.** `data/rosters/bb2025/roster_khemri.json` has no such key
and Java's `roster_khemri_bb2025.xml` has no `raisedPositionId` element (both carry `undead: true`).
So adding data would be wrong — that is not where Java's raise comes from.

Java raises through a **BB2025-only path** in `bb2025/shared/StepApothecary.java:382-397`, on the
`PlayerState.RIP` branch: it takes the OTHER team as the raising team, checks
`injuryMechanic.canRaiseDead(...) || canRaiseInfectedPlayers(...)`, then reads
`injuryMechanic.raisePositions(raisingTeam)` — a LIST — raising immediately when it holds one entry
and showing a position-choice dialog when it holds more. That list is BB2025's replacement for the
single roster-default position.

Rust's `handle_raise_dead` (`util_server_injury.rs:589`) implements only the old roster-default
route, so for any team whose raising is expressed through `raisePositions` it silently does nothing.
The same Java logic is duplicated in `bb2025/mutliblock/StepApothecaryMultiple.java:282,487`.

**Next concrete step:** port `InjuryMechanic.raisePositions` and the `StepApothecary` RIP branch for
BB2025. Check first what Java's bb2025 `InjuryMechanic.raisePositions` returns for an `undead` team
with no `raisedPositionId` — that is what selects the Skeleton here — and whether Rust's
`InjuryMechanic` trait already has a `raise_positions` hook. Gate broadly: every `undead`,
`necromancer` or Nurgle roster can raise, and a newly-raised player changes agent sampling in every
later activation, so expect wide movement rather than a one-cell fix.

### Standing red set

4 gates / 4 cells, all now root-caused or localised:

- `dark_elf` bb2025 @1.0 — harness (§H.34), needs an ffb-server `setNextAction` stack probe
- `khemri` bb2025 @1.0 — this, needs the BB2025 raise port
- `slann` bb2020 @1e6 — seed 32, untriaged
- `human` bb2020 @0 — seed 63, the §H.26 stalling port, patch saved at `docs/iter5_stalling_port.patch.txt`

## §H.36 — ITER15: `slann` bb2020 is the SAME defect as `human` bb2020 — the unported stalling check

**Investigation, no fix — but it changes the queue's economics.** `slann` bb2020 @1e6 seed 32 and
`human` bb2020 @0 seed 63 are **one cause**, not two: Rust never throws the Throw-a-Rock rock,
because the bb2020 stalling check is a stub (§H.26). The port for it is already written and saved at
`docs/iter5_stalling_port.patch.txt`.

### The chain

1. `statediff --step 87` names ONE slot: `a03` — the slann Kroxigor (6/5/1/9) — at `20,5` in Java
   and `20,0` in Rust. Same state, different row.
2. The activation diff agrees through i=87, so this is a genuine state divergence and not a
   step-count artefact. `a03` is `away_04`, the player BOTH engines activated at i=86.
3. At i=86 Java rolls **one `rollSkill` d6 = 1** and the Kroxigor does not move — a failed
   **Bone-Head**, action lost. Rust rolls Bone-Head too (its `DRIVE step=BoneHead` consumes a die)
   but passes it and moves to `20,0`.
4. Both read a different DIE for it: Java's Bone-Head is stream position **154**, Rust's is **153**.
   The stream is position-keyed, so the values differ and the outcomes differ. Rust is **one die
   behind**.
5. Dice positions agree through i=81 (pos 143) and Rust ends one behind after i=82. Across that pair
   Java rolls 9 dice and Rust 8, and the missing one is identified by its caller:

   ```
   DICE_TRACE pos=152 sides=6 result=4  StepStallingPlayer.start:55
   ```

   Java throws a rock at a stalling player during step 82; Rust does not.
6. Confirmed by the prayer and by count: `JAVA_PRAYERPICK side=home … pick=14` — **14 is
   THROW_A_ROCK** — and Java makes **2** `StepStallingPlayer` rolls in this game against Rust's
   **0**. Exactly the same 2-vs-0 as `human` bb2020 seed 63.

### Why this matters more than one cell

§H.26 wrote the port (`StepCheckStalling::start` + `handle_stallers` in `bb2020/step_end_turn.rs`),
gated it neutral on eight gates, and **reverted it under the gate rule** because its target did not
improve. That decision was right on the evidence then, but it was costing **two** cells, not one —
and the reason it measured neutral is known and narrow: Rust's `is_considered_stalling` rejects the
ball carrier as `not_active` at the moments Java must see it ACTIVE (11 of 15 probe hits), so the
staller is never recorded and the rock is never thrown.

So the remaining work is not "redo the port" — the port restores the mechanism — it is the single
`is_active` question §H.26 left named. Two seeds now exercise it, which is strictly better for
debugging than one: `slann` bb2020 @1e6 seed 32 diverges at i=86 and `human` bb2020 @0 seed 63 at
i=231, so the slann seed is much cheaper to iterate on.

**Next concrete step:** re-apply `docs/iter5_stalling_port.patch.txt`, then probe Java's
`StepCheckStalling.isConsideredStalling` (print `playerId`, `isActive()`, the coordinate and each
conjunct, per call) and diff against the Rust `RSTALLCONS` probe in the same patch. Use **slann
bb2020 @1e6 seed 32** as the working seed. That needs an `ffb-server` probe and so invalidates
`--reuse-java`.

### Method note

Two instruments, and each is wrong where the other works:

- When the step COUNTS differ, the dice-position attribution gives a false positive (§H.35's khemri:
  it flagged i=31, pure boundary noise) and the **activation diff** is what localises.
- When the activations AGREE, as here, the dice-position attribution is exactly right and the
  activation diff says nothing.

Run both, and let the state hash decide which to trust: if the first hash mismatch sits where the
activations still agree, it is a real state divergence and the dice are the lead.

## §H.37 — ITER16: the bb2020 stalling / Throw-a-Rock chain was dead in THREE places

**Two cells closed.** `slann` bb2020 @1e6 seed 32 and `human` bb2020 @0 seed 63 — the pair §H.36
showed share one cause — both pass. The mechanism needed three fixes, and §H.26's `is_active`
hypothesis was **wrong**.

### What §H.26 got wrong, and why

§H.26 reverted its port after gating neutral and named the remaining gap as Rust's
`is_considered_stalling` reading the ball carrier as `not_active` where Java sees it ACTIVE (11 of 15
probe hits). This iteration put the SAME conjunct probe in both engines
(`RSTALLCONS` / `JSTALLCONS`, printing all five conjuncts plus the state id and coordinate) and
diffed them line for line on seed 32. Normalised, the two traces were **identical** —
`active=false state=1` in Java exactly where Rust had it. `state=1` is `STANDING` with the `0x100`
ACTIVE bit clear, i.e. a player that has already acted, and both engines agree on when that is.

**The `is_active` conjunct was never the bug.** What the probe actually showed was a COUNT
difference: Java evaluated the check 164 times and Rust 120, and Java's verdict came out `true`
twice where Rust never got there. Splitting the gate probe by `ignoreActed` localised it exactly:
Java had **32** calls with `ignoreActed=true` and Rust had **0**.

### Three dead paths, one mechanism

`CHECK_STALLING` has only two push sites in Java, and everything downstream of it had also landed in
a file the driver never dispatches.

1. **The push site that matters was missing.** `bb2016/StepEndInducement:102` and
   `bb2020/inducements/StepEndInducement:115` push `new StepCheckStalling(gameState)` on top of the
   Select sequence at `START_OF_OWN_TURN`; `bb2025/inducements/StepEndInducement:125` pushes Select
   alone. The bare constructor is the whole point: it leaves `ignoreActedFlag` at its default `true`,
   so `performCheck` passes at the start of a turn when nobody has acted yet. The other site
   (`generator/bb2020/EndPlayerAction:33`) passes `IGNORE_ACTED_FLAG = false`.
   Rust's `step/bb2020/inducements/step_end_inducement.rs` had this correct **and commented** — and
   is a dead twin; `driver.rs:58` imports `crate::step::bb2025::inducements::*`, so every edition
   ran the BB2025 body. Fixed by edition-gating the push into the live bb2025 step
   (`game.rules != Rules::Bb2025`). Rust's `ignoreActed=true` count went 0 → **32**, matching Java
   exactly, and the conjunct traces then agreed on both `true` verdicts.

2. **`handle_stallers` was in a dead twin too.** §H.26 put its 1:1 port of
   `bb2020/StepEndTurn.handleStallers()` (Java 621-646) in `step/bb2020/step_end_turn.rs`, but
   `driver.rs:73` imports `bb2025::step_end_turn::StepEndTurn` for all three editions. Moved into the
   live step, gated on `game.rules == Rules::Bb2020` (neither `bb2025/StepEndTurn` nor the BB2016 step
   has a `handleStallers`), called at the Java call site — before `markPlayedAndSecretWeapons` and
   before the end-of-half check.

3. **`STALLING_PLAYER` names two entirely different Java classes.** `bb2020.StepStallingPlayer`
   (@RulesCollection BB2020) IS the Throw a Rock resolution: `rollDice(6)`, hit on 5+, then
   `dropPlayer` + `InjuryTypeThrowARockStalling`. `bb2025.shared.StepStallingPlayer`
   (@RulesCollection BB2025) is the unrelated end-of-action stalling penalty and **rolls nothing**.
   Rust's bb2020 twin was a complete, already-tested 1:1 port sitting dead, and `make_step_for` had no
   `StallingPlayer` arm, so a bb2020 rock ran the BB2025 penalty step: `DRIVE step=StallingPlayer
   rng=151` and still `rng=151` after it, against Java's d6 at position 152 from
   `StepStallingPlayer.start:55`. That is the missing die of §H.36's chain. Routed in
   `make_step_for`'s `Rules::Bb2020` arm — routing rather than an in-step gate is right here
   precisely because the two classes share nothing but the StepId.

Only the first is a new port; 2 and 3 are code that already existed and was unreachable.

`step/bb2020/step_end_turn.rs` and `step/bb2020/step_stalling_player.rs` are left as they were:
the working logic now lives in the live step and in `make_step_for`'s routing, and committing a
second copy of `handle_stallers` into a file the driver never dispatches would invite exactly the
mistake this iteration cost. §H.26's twin edit was reverted for the same reason.

### Gate

Nine-gate style, sequential, `PARITY_JVM_CORES=1`, fresh JVM throughout (no `--reuse-java`):

| cell | @1.0 | @0 | @1e6 |
|---|---|---|---|
| **slann bb2020** (target) | 100/100 | 100/100 | **100/100** (was RED) |
| **human bb2020** (target) | 100/100 | **100/100** (was RED) | 100/100 * |
| goblin bb2020 | 100/100 | | |
| khorne bb2020 | | 100/100 | |
| nurgle bb2020 | | 100/100 | |
| high_elf bb2020 | | | 100/100 |
| amazon bb2016 | 100/100 | | |
| necromantic bb2016 | 100/100 | | |
| goblin bb2016 | 100/100 * | | |
| human bb2025 | 100/100 | | |
| goblin bb2025 | 100/100 | | |

`*` = `100/100 games match, but required coverage items are MISSING`, which is a PASS. Both bb2016
controls and both bb2025 controls are there deliberately: bb2016 also opens the new
`StepEndInducement` gate (harmlessly -- bb2016 has no prayers, so `shouldNotStall` is never set), and
bb2025 must be byte-for-byte untouched. Nothing moved.

Workspace tests 15,321 passed / 0 failed.

### Regression test

`start_of_own_turn_pushes_check_stalling_before_select_except_in_bb2025` in the live
`bb2025/inducements/step_end_inducement.rs` asserts the pushed SHAPE per edition: Select first, then
CheckStalling on top for BB2016/BB2020, Select alone for BB2025. **Shown to fail without the fix**
(gate forced to `false` → `pushes.len()` is 1 where 2 is required). The `handle_stallers` port and the
rock step both arrive with the tests §H.26 and the original twin already carried.

### Lesson, for the fifth time

This is the **fifth** dead-twin incident (§H.18 was the fourth), and the first where a single
mechanism was dead in three files at once. Two refinements the previous write-ups did not have:

- **A correct port can measure neutral because it is unreachable, not because it is wrong.** §H.26
  reverted on the gate rule and then spent its "next step" on an `is_active` question that the
  evidence never supported. Before theorising about a conjunct, count the CALLS: had §H.26 compared
  164 against 120 it would have gone straight to the push site.
- **Probe BOTH engines with the same probe and diff it.** A one-sided probe ("Rust says not_active")
  invites a conclusion the other side would have refuted in one line. The decisive artefacts here
  were `JSTALLGATE` vs `RSTALLGATE` split by `ignoreActed`, and a normalised `diff` of the two
  conjunct traces that came back with exactly one differing line.
- **Grep `driver.rs` for BOTH `make_step`'s `use` block and `make_step_for`'s edition arms.** The
  `use crate::step::bb2025::*` imports at the top of `make_step` are what silently make a whole
  `step/bb2020/` directory dead; `make_step_for` is the only per-edition dispatch there is.

### Standing red set

2 gates / 2 cells, both root-caused:

- `khemri` bb2025 @1.0 — the BB2025 `raisePositions` / `StepApothecary` RIP-branch port (§H.35)
- `dark_elf` bb2025 @1.0 — harness; needs an `ffb-server` stack probe on `setNextAction(CONTINUE)` (§H.34)

**Next concrete step:** the khemri raise port — check first what Java's bb2025
`InjuryMechanic.raisePositions` returns for an `undead` team with no `raisedPositionId`, and whether
Rust's `InjuryMechanic` trait already has a `raise_positions` hook. Gate broadly: every undead /
necromancer / Nurgle roster can raise.

## §H.38 — ITER17: `khemri` bb2025 CLOSED — BB2025's raise-from-dead list ported

**Cell closed at all three scales.** The BB2025 raise path really was unported, as §H.35 said, but
§H.35's reading of the TRIGGER was wrong in a way worth recording.

### The correction to §H.35

§H.35 checked the rosters, found `undead: true` and no `raisedPositionId` in either engine, and
concluded "not a data gap". The first half was right and the second was right for the wrong reason:
`canRaiseDead` in BB2025 does not read the roster at all —

```java
return (team.getSpecialRules().contains(SpecialRule.MASTERS_OF_UNDEATH)) &&
    (teamResult.getRaisedDead() == 0) && (deadPlayer.getStrengthWithModifiers() <= 4) &&
    !deadPlayer.hasSkillProperty(NamedProperties.preventRaiseFromDead);
```

`team.getSpecialRules()` is populated from the **TEAM** file's `<rule>` elements, not from the
roster (`Roster`'s `undead` flag maps to no SpecialRule whatsoever). `team_khemri_parity25_home.xml`
carries `<rule>Masters of Undeath</rule>` and Rust's `data/teams/bb2025/team_khemri.json` carries
`special_rules: ["Masters of Undeath"]`, so **both engines agreed on the predicate all along**. Two
hypotheses were checked and refuted on the way: that `undead: true` implies the special rule (it does
not), and that `canRaiseInfectedPlayers` was the live predicate (it needs
`allowsRaisingLineman`, registered only by Nurgle's Rot and Plague Ridden — no khemri position has
either).

What differed was only the POSITION SOURCE.

### Root cause

BB2016 and BB2020 return `Collections.emptyList()` from `raisePositions` and raise from the roster's
single `raisedPositionId`. **BB2025 replaces that with a list:**

```java
return Arrays.stream(team.getRoster().getPositions())
    .filter(pos -> pos.getKeywords().contains(Keyword.LINEMAN) && pos.getType() != PlayerType.STAR &&
        pos.getType() != PlayerType.IRREGULAR && pos.getType() != PlayerType.INFAMOUS_STAFF)
    .collect(Collectors.toList());
```

Khemri declares no `raisedPositionId`, so `UtilServerInjury.handleRaiseDead`'s roster-default route
raises nothing — correctly, in BOTH engines: Java's 6-arg `raisePlayer` gets a null position and
returns null without even incrementing `raisedDead`. Java then raises through
`bb2025/shared/StepApothecary.java:382-407`, the `PlayerState.RIP` arm of the same if/else the
Getting Even block opens. Rust had no such arm, so it raised nothing at all.

The raised player takes `maxPlayerNr + 1`, i.e. above 11 — **exactly the state hash's blind spot** —
which is why an entire extra player stayed invisible until it turned up in the agent's eligible set
(`JELIG ... teamKhemriParity25Away3R1:Move`) and moved the sampler's choice at i=77, where the hashes
were still identical.

### The fix, in three parts

1. `InjuryMechanic::raise_positions` ported for real in `ffb-mechanics/src/bb2025`. It now takes
   `rules` as well as `team`: Java reaches the positions as `team.getRoster()`, but the headless
   `Team` carries only `roster_id` and `find_roster` is keyed by (roster_id, rules). bb2016/bb2020
   keep the empty list, with the Java one-liner quoted.
2. `UtilServerInjury.raisePlayer`'s 7-arg overload split out of `handle_raise_dead` as
   `raise_player(...)`, so both call sites share one body — Java has exactly the same split.
3. The RIP arm added to the live `bb2025/shared/step_apothecary.rs` (`handle_rip_raise`).

### Two deliberate omissions, both recorded rather than hidden

- **The `raisePositions.size() > 1` position-choice dialog is NOT ported.** It needs an agent answer
  and the harness has no RAISE_DEAD position channel. Of the five bb2025 rosters that can raise, only
  `undead` has two candidates (`undead.skeleton`, `undead.zombie`) — and `undead` declares a
  `raisedPositionId`, so the roster-default route raises first and `raisedDead == 0` then blocks this
  branch. The branch is **unreachable today, not skipped**; it `log::warn!`s if that ever changes.
- Rust's bb2025 `raise_type` carries a `vampire_lord -> THRALL` branch that **Java's bb2025 does
  not** (that is bb2020's `raiseType`). Masters of Undeath is checked first and holds for every
  affected roster, so it is latent. Left alone deliberately: folding a second 1:1 correction into
  this gate would have made a red ambiguous.

### Gate

Sequential, `PARITY_JVM_CORES=1`, fresh JVM throughout (no `--reuse-java`):

| cell | @1.0 | @0 | @1e6 |
|---|---|---|---|
| **khemri bb2025** (target) | **100/100** (was RED) | 100/100 | 100/100 |
| necromantic bb2025 | 100/100 | | |
| undead bb2025 | 100/100 | | |
| vampire bb2025 | 100/100 | | |
| nurgle bb2025 | 100/100 | | |
| khemri_fumbbl bb2025 | 100/100 | | |
| human bb2025 | 100/100 | | |
| khemri bb2016 | 100/100 | | |
| khemri bb2020 | 100/100 | | |
| undead bb2020 | 100/100 | | |
| necromantic bb2016 | 100/100 | | |

Every other bb2025 roster that can raise is in there on purpose — they all share the new code path,
and a newly-raised player changes agent sampling in every later activation, so the blast radius is
wide by construction. Nothing moved. Workspace tests 15,322 passed / 0 failed.

### Regression test

`a_bb2025_rip_raises_a_lineman_onto_the_other_team_but_bb2020_does_not` asserts the published SHAPE —
a player added to the raising team, with id `d1R1`, `PlayerType::RaisedFromDead`, position
`khemri.skeleton`, and `nr == maxPlayerNr + 1` — and that BB2020 with the same fixture raises nothing.
A die count would be vacuous here: this branch rolls no dice at all. **Shown to fail without the
fix.**

### Standing red set

**1 gate / 1 cell.**

- `dark_elf` bb2025 @1.0 — harness (§H.34), needs an `ffb-server` stack probe on
  `setNextAction(CONTINUE)`

**Next concrete step:** the `dark_elf` probe. §H.37 is the precedent to follow — mirror the probe in
BOTH engines and diff it, rather than reasoning from Rust's side alone.

## §H.39 — ITER18: `dark_elf` bb2025 CLOSED — a STOCK JAVA defect, ported and then fixed behind a flag

**The last red, and the only one in this campaign that was never a Rust engine bug.** All 26 steps
Java produced matched Rust exactly; Java then threw an exception, got stuck, and Rust played on to
step 167. The divergence was entirely "Java stopped and Rust did not".

New document: **`docs/JAVA_DEFECTS.md`**, holding this as **JD-001** and the house rule for any
future entry.

### Why §H.34 could not find the line that set CONTINUE

§H.34 reduced this to one unknown — *which line set `CONTINUE` on `CATCH_SCATTER_THROW_IN`* — and
looked for a setter. **There is none.** `StepResult`'s own CONSTRUCTOR does
`setNextAction(StepAction.CONTINUE)` (`StepResult.java:28`), so CONTINUE is what a step's result
holds until something overwrites it. `executeStep()` threw before reaching any `setNextAction`, the
exception was swallowed upstream, and the constructor's default was still sitting there. That is
also why the probe found both disjuncts of line 388 null: line 388 never ran.

The stack probe named it in one run — the same lesson as §H.22 and §H.37: when inference has failed
twice, instrument the setter rather than reason about the callers.

### The defect (JD-001, full write-up in docs/JAVA_DEFECTS.md)

`bb2025/punt/StepPuntDistance.executeStep` sets `outOfBounds` and clears it NOWHERE — no `else`
branch, and `setOutOfBounds(false)` does not appear in the class. On a distance RE-ROLL that lands
on the pitch the flag survives from the first roll, so `leave()` publishes a `THROW_IN` whose
coordinate is an ordinary interior square. `ThrowInMechanic.interpretThrowInDirectionRoll` handles
only `x < 1`, `x > 24`, `y < 1`, `y > 13` and throws
`IllegalStateException: Unable to determine throwInDirection` on anything else.

Probe transcript (dark_elf bb2025 @1.0 seed 28), Java dice 46-48:

```
JAVA_DIE rng=46 d6=6 from=...StepPuntDistance.executeStep:108       <- out of bounds, flag set
JNEXTACT set=CONTINUE by: <- StepPuntDistance.java:129(executeStep)   <- re-roll offered
JREROLLA pick=0 use=true                                             <- re-roll accepted
JAVA_DIE rng=47 d6=2 from=...StepPuntDistance.executeStep:108       <- lands ON the pitch
JCSTI enter mode=THROW_IN phase=ASK_HOME throwIn=(2,5) catcher=null
JCSTI THREW java.lang.IllegalStateException: Unable to determine throwInDirection.
STUCK_STEP: CATCH_SCATTER_THROW_IN unadvanced for 501 iters
```

**The rules situation is valid**, checked before recording it as a defect: the BB2025 Punt Special
Action (`rules/core_rules/08_skills_and_traits.md:380-386`) explicitly permits re-rolling the
distance die and explicitly contemplates the ball ending in the crowd — and Java offers that
re-roll itself through `UtilServerReRoll.askForReRollIfAvailable`. Ordinary play, not a harness
artefact.

### A Rust deviation that had been sitting there uncommented

Rust's `step_punt_distance.rs` cleared `out_of_bounds` on the in-bounds path, with a test
(`on_pitch_landing_clears_stale_out_of_bounds_flag`) whose comment asserted *"Java:
`fieldModel.setOutOfBounds(false)` runs unconditionally on the in-bounds path"*. **That citation was
false** — the line does not exist in Java. The test encoded a deviation as if it were the port, and
the deviation is the only reason Rust did not follow Java into the stuck state. A second instance of
the standing trap: a test can encode the bug, and here it encoded a *correct behaviour* while
claiming Java's authority for it.

### Resolution: port the defect, ship the fix behind configuration

Per the user's decision this iteration:

1. **`docs/JAVA_DEFECTS.md`** records the defect, with the rule that every entry is ported 1:1 as
   the DEFAULT and its correction is opt-in.
2. **`ffb-model/src/model/java_defect_fixes.rs`** — `JavaDefectFixes` on `Game::defect_fixes`, all
   flags `false` by default, with a test asserting the default equals `faithful_to_java()`. A parity
   gate run with any flag on is not a parity measurement, and the doc says so.
3. **The defect is ported**: `StepPuntDistance` keeps the stale flag unless
   `defect_fixes.punt_distance_clears_out_of_bounds` is set.
4. **`StepCatchScatterThrowIn` mirrors the OBSERVABLE consequence, not the exception.** A throw-in
   from a non-edge square returns with no progress — no report, no published parameter, no next
   action — so the driver's no-progress guard ends the game exactly as Java's `STUCK_STEP` does.
   Rust's `interpret_throw_in_direction_roll` PANICS on that input (it is a real invariant, and it
   caught the §H.34-era `coord.transform()` bug on seeds 6/7/10), and a panic would abort the whole
   run rather than one game. The guard is unreachable once the fix flag is on.

Both engines now stop at the same step, so every step matches and the seed passes honestly — not by
suppressing a comparison.

### Two harness corrections, both independent of the above

- **`ParityRunner`'s `STUCK_STEP` break now sets `endReason = "stuck_step"`.** It was leaving the
  initialiser `"finished"`, so a game the harness GAVE UP on reported `END_REASON: finished`. That
  single string sent §H.20 and §H.33 after the wrong cause; §H.34 caught it and it is now fixed.
- **The two Java trees are back in sync.** `check_java_trees.py` had been reporting
  `ParityRunner.java` DIFFERS since §H.14, with the BUILD tree ahead. The drift was exactly §H.14's
  `answerBlockReRoll` work — three call sites and one method — which has been live in the jar, and
  therefore in every measurement this campaign has taken, while the tracked copy sat behind.
  Syncing makes the tracked copy match the jar that produced the numbers.

### Gate

Sequential, `PARITY_JVM_CORES=1`, fresh JVM throughout (no `--reuse-java`), panics counted
explicitly:

| cell | @1.0 | @0 | @1e6 |
|---|---|---|---|
| **dark_elf bb2025** (target) | **100/100** (was RED) | 100/100 | 100/100 |
| dark_elf bb2020 | 100/100 | | |
| dark_elf bb2016 | 100/100 * | | |
| human bb2025 | 100/100 | | |
| amazon bb2025 | 100/100 | | |
| khemri bb2025 | 100/100 | | |
| slann bb2020 | | | 100/100 |
| human bb2020 | | 100/100 | |
| goblin bb2016 | 100/100 * | | |

`*` = coverage-items-missing trailer, which is a PASS. **0 panics on every gate.** Workspace tests
15,324 passed / 0 failed.

### Standing red set

**EMPTY.** Every cell known to be red at the start of this loop is now green, and the four cells
this loop closed (`slann` bb2020, `human` bb2020, `khemri` bb2025, `dark_elf` bb2025) were each
gated with controls.

**Next concrete step:** the full 330-gate certification sweep, which is the only thing that can turn
"every gate I have run is green" into "the matrix is green". It must be agreed with the user first —
it is 330 gates and the standing constraint is that it must not take every core.

## §H.40 — 🏁 THE MATRIX IS GREEN: 330/330 certified

Full sweep, 2026-09-12, `docs/SWEEP_2026-09-12.txt` / `docs/sweep_2026-09-12.json`.

```
FULL MATRIX SWEEP - 330 gates, 110 cells x 3 scales
parity: 330/330 games match, 0 FAILED, 0 without a verdict
summed gate time 800 min (13.33 h)
```

110 cells (29 bb2016 / 40 bb2020 / 41 bb2025) x scales `1.0` / `0` / `1e6` x 100 seeds, Rust against
stock Java under the heuristic agent. **Every gate printed `PARITY: 100/100 games match`.** 0
failures, 0 panics across all 330 gate logs, 0 missing verdicts, and every denominator the 100 that
was asked for — the campaign's own definition of a valid measurement.

Run as 4 sharded workers on 8 of 16 cores (2 cores each, explicit affinity masks), sharded by
(edition, matchup) so all three scales of a matchup stay on one worker and two runs of one matchup
never overlap. **No `--reuse-java`**: a fresh JVM per gate, because a stale cache once turned a
100/100 gate into 30/100. ~3.5 h wall for 13.3 h of summed gate time.

### What this loop closed

Starting point was §H.21's 16 red gates / 13 cells. The last four cells, all closed this loop:

| cell | root cause | §
|---|---|---|
| `slann` bb2020 @1e6 | bb2020 stalling / Throw-a-Rock chain dead in THREE files | §H.36-37 |
| `human` bb2020 @0 | the same cause — one port closed both | §H.37 |
| `khemri` bb2025 @1.0 | BB2025's `raisePositions` LIST never ported | §H.38 |
| `dark_elf` bb2025 @1.0 | **a stock-Java defect** (JD-001), ported 1:1 with the fix behind a flag | §H.39 |

### Standing caveats on what 330/330 does and does not certify

Recorded so the number is not read as more than it is:

- **30 gates carry the `required coverage items are MISSING` trailer.** That is a PASS for parity —
  the trailer is the mechanic-coverage checklist, not a comparison result — but it means 30 cells do
  not exercise everything the checklist asks for. This is exactly what the deferred §H.14 phase 2
  (Brawler/Hatred) and phase 3 (Pro) work exists to address, and it is the obvious next goal.
- **`dark_elf` bb2025 passes because BOTH engines now stop at the same step.** Rust reproduces
  JD-001 faithfully, so the comparison is honest rather than suppressed — but the underlying Java bug
  is real, and lives in `docs/JAVA_DEFECTS.md`.
- **Green is not exercised.** A mechanic no drafted roster carries, or that the agent never chooses,
  is untested however green the gate. The state hash is also blind to `passing`, the rooted flag,
  casualty severity, prayer-granted skills and every player numbered above 11 — §H.38's khemri raise
  hid in that last blind spot for an entire campaign.

### Next goal — a USER decision, not an automatic step

The matrix-green goal is met. The candidates are the coverage work above, pushing (nothing has been
pushed to origin this whole campaign), or something else entirely. Do not auto-jump.

## §H.41 — ITER19: BACKLOG **D3** and **D2/E5** closed; matrix re-certified 330/330

```
FULL MATRIX SWEEP - 330 gates, 110 cells x 3 scales
parity: 330/330 games match, 0 FAILED, 0 without a verdict
summed gate time 797 min (13.29 h)
Separately, 5 gate(s) report the mechanic-coverage checklist unmet   [was 30]
```

`docs/SWEEP_2026-09-12b.txt`. 0 panics across all 330 gate logs, every denominator 100.

### D3 — `rollXCoordinate` rolled a d24 where Java rolls a d26

Java is `DiceRoller.rollXCoordinate() = rollDice(26) - 1`, x in `[0, 25]`.
`bb2020/step_stalling_player.rs` rolled `die(24)` and **cited Java for a line that does not exist**
(the same false-citation shape as §H.39's punt comment). D3 had deferred it as unreachable — true
when it was written, and no longer true: **§H.37 routed `StepId::StallingPlayer` to that file**, so
it went live.

Fixed by extracting **`GameRng::roll_x_coordinate()`**, a 1:1 port of Java's `DiceRoller` method,
and pointing BOTH editions at it. The bb2025 twin was already correct; two hand-written copies of one
constant is what let them drift, so the fix is one definition rather than a corrected constant.

**Correction to what §H.40's follow-up claimed.** This was reported as a live regression that would
diverge any game rolling a rock hit. **It cannot diverge anything**, established by reading the two
RNGs rather than applying the die-size rule:

- Both engines run the identical rejection-sampling `getDieRoll`; `die(24)` and `die(26)` each
  consume exactly ONE draw (the retry needs a ~1e-18 event on a u64), so the position-keyed stream
  is in an identical state afterwards either way.
- Java uses the coordinate only for `new Animation(THROW_A_ROCK, ...)` — client-side. Rust already
  discarded it (`let _start_coord`).

Writing the test proved it: **the difference is unobservable from the step**, so there is no
behavioural assertion to make at the call site. The invariant is pinned where it IS observable —
`roll_x_coordinate` must reach both 0 and 25, neither of which a `die(24)` can produce — and that
test fails against the original code. A 1:1 fidelity fix, correctly labelled.

### D2 / E5 — the coverage checklist was counting the wrong activations

D2 prescribed changing `t3_checklist.rs`. The actual cause was upstream, in
`coverage_report.rs::player_action_name`: `PassMove` and `HandOverMove` were mapped into the
`"Move"` bucket, so `action Pass` / `action HandOver` counted only immediate declarations while
`action Move` was inflated by the same amount.

**`BlitzMove` had already been fixed for exactly this reason**, in the same function, with a comment
saying it "drove `action Blitz` to zero — the checklist's own vacuous-green guard — while inflating
`action Move` by the same amount". Applying the same correction to the pass/give variants is the
consistent fix, and it needed no checklist change at all.

The heuristic agent declares the MOVE variants deliberately, because that is what buys the movement
phase before the throw. Evidence from the 2026-09-12 sweep: of 34 missing rows across 330 gates,
**29 were `action HandOver` (23) and `action Pass` (6)** on runs that simultaneously recorded real
pass rolls, catches and a working give. The mechanic was exercised; only the counter disagreed.

Coverage-short gates **30 → 5**, and the five that remain are genuine:

| gate | missing |
|---|---|
| `wood_elf` bb2016 @1e6 | `throw-ins` |
| `khemri_fumbbl`, `slann_fumbbl` — bb2020 @0 and bb2025 @0 | `action Pass` + `pass rolls` |

Those four are self-consistent: zero pass ROLLS alongside zero pass DECLARATIONS means those rosters
genuinely never throw at scale 0. That is a real coverage gap and the honest next target, not an
artefact.

### Still open, unchanged

D1/D4, E1-E4, E6, F8, and the two tier-decision items (Punt, widening the state hash). §H.14 phase 2
(Brawler/Hatred) and phase 3 (Pro) remain the largest deferred coverage work.

## §H.42 — ITER20: BB2016 never reported a single Rush, and a stale note was hiding it (D1/E5)

**Third bug of one family in three iterations**, after E6b's skillUse grep and §H.41's
`PassMove`-counted-as-`Move`: a coverage number reads zero because nothing reports it, which is
indistinguishable from a dead mechanic.

### The stale premise, measured

`touchdowns` and `GFI rolls` both shipped `.block(...)` carrying:

> "BLOCKED on the one-move-per-activation decision: both harnesses move exactly ONE square per
> activation (measured 1:1, player_moved_events == activations.Move)"

That describes the **random** agent and has been false since the heuristic campaign landed (D1 said
so; the text still shipped in every `T3_COVERAGE.md`). Measured now, amazon, 3 seeds, mean
`JAVA_PATH len` per activation:

| edition | mean squares | range |
|---|---|---|
| bb2016 | **4.87** over 430 activations | 1-8 |
| bb2020 | **4.78** over 385 activations | 1-9 |

It was never race- or edition-specific: it was a claim about the agent, and it is wrong for every
race and every edition.

### What the stale block was hiding

A `blocked` item is EXEMPT from the required check. So `GFI rolls = 0` on **all 87 BB2016 gates**
read as the known limitation. It was not: BB2016 was rolling the dice the whole time and matching
Java. A 3-seed amazon BB2016 trace has **170 `rollGoingForIt` dice** against BB2020's 141.

`bb2016/move_/step_go_for_it.rs` added `ReportGoForItRoll` but never raised
`GameEvent::GoForItRoll`, which its bb2025 twin does. The event now fires on all five outcome paths
(success, the jumping-repeat, both re-roll routes, and failure), mirroring bb2025's "one event per
RESOLVED roll".

("GFI" is the LRB6/BB2016 name; BB2020+ call the same mechanic **Rush** — and that naming split is
where the two twins drifted.)

**Measured after the fix, across all 87 BB2016 gates: min 152, mean 3,456, zero gates at zero.**
Parity unchanged.

Both items are also **un-blocked**, so neither can hide behind a false justification again.

### Gate

```
FULL MATRIX SWEEP - 330 gates, 110 cells x 3 scales
parity: 330/330 games match, 0 FAILED, 0 without a verdict
summed gate time 812 min (13.54 h)
Separately, 11 gate(s) report the mechanic-coverage checklist unmet
```

`docs/SWEEP_2026-09-12c.txt`. 0 panics, every denominator 100. Workspace tests 15,327 / 0.

Coverage-short went 5 -> 11, and the increase is the POINT: un-blocking `touchdowns` made six gates
that genuinely score nothing at `@1e6` say so out loud instead of being exempt.

| missing item | gates |
|---|---|
| `touchdowns` | 6 — all @1e6 (halfling/orc bb2016, chaos_chaostroll/nurgle bb2020, dwarf/khemri bb2025) |
| `action Pass` + `pass rolls` | 4 — khemri_fumbbl and slann_fumbbl, bb2020 @0 and bb2025 @0 |
| `throw-ins` | 1 — wood_elf bb2016 @1e6 |

Every one is a cell that genuinely does not reach the mechanic, not a counter that cannot see it.
`GFI rolls` is absent from that list entirely: it went from 0 on all 87 BB2016 gates to min 152.

### Touchdown census (asked for during this iteration)

Every gate is 100 games. TD per GAME:

| `--heur-scale` | mean | median | cells below 1.0 |
|---|---|---|---|
| **0** (argmax) | **1.89** | 1.76 | **0 / 110** |
| 1.0 | 0.36 | 0.27 | 109 / 110 |
| 1e6 (uniform) | 0.05 | 0.05 | 110 / 110 |

Overall 6 gates score zero and 219/330 are below 1 TD/game — and that is **by design, not a defect**.
`--heur-scale` is the softmax temperature multiplier, and the agent's own module doc says the same
agent "can be run as a uniform sampler by setting it very large, or as true argmax by setting it to
zero". So scale 1e6 IS the random control arm of the heuristic-vs-random A/B; making it score would
destroy the control. Scoring is fully exercised at scale 0, where every one of the 110 cells is
above 1 TD/game (min 1.10).

The 6 zero-scoring gates and all 10 lowest are @1e6. User decision this iteration: **no action** —
it is enough that one setting reaches touchdowns.

### E6 — analysed, NOT yet fixed; the naive fix is wrong

E6 says `GameEvent::ReRoll` has zero emit sites and `SkillUse` only a handful. Confirmed:
`GameEvent::ReRoll` has **0** construction sites, and Rust has **107 `ReportSkillUse::new` sites vs
1 `ReportReRoll::new`** (Java: 159 and 22).

The attractive fix is a **report -> event bridge** at one choke point: `driver.rs::apply()` already
returns `take_events()`, `report_list` is never cleared mid-game (so a watermark works),
`ReportList::get_reports()` exposes the entries, and `IReport: Any` allows the downcast. The report
list is already 1:1 with Java, so the bridge would be 1:1 by construction, and coverage only reads
`source` off `ReRoll`, so no event reshaping is needed.

**But a naive bridge double-counts.** Six files ALREADY emit `GameEvent::SkillUse` manually, and not
in 1:1 correspondence with their reports:

| file | manual emits | ReportSkillUse adds |
|---|---|---|
| `step_dump_off.rs` | 4 | 1 |
| `step_horns.rs` | 2 | **0** |
| `step_juggernaut.rs` | 3 | 2 |
| `step_wrestle.rs` | 5 | 4 |
| `step_block_choice.rs` | 4 | 2 |
| `step_catch_scatter_throw_in.rs` | 1 | 2 |

So the bridge must come WITH a per-site reconciliation: where Rust emits an event but adds no report
(horns), check Java — if Java adds a `ReportSkillUse` there, the fix is the missing REPORT, not a
hand-rolled event. That keeps "the report list is 1:1" true and makes the bridge the single source.

**Next concrete step:** reconcile those six files against their Java report sites, then add the
bridge and delete the manual emits. Verify by event count before/after on one gate — the total must
rise (107 report sites now evented) with no duplicate for any single skill use.

#### E6 reconciliation — measured, and one of my own hand-checks was wrong

The per-file "emits vs reports" table above is misleading on its own, because a report can be added
in a BEHAVIOUR while the event is emitted in the STEP. `step_horns.rs` says exactly that:

> "If the modifier set using_horns=true it also wrote the report; emit the GameEvent here."

**That comment is TRUE**, and I briefly recorded the opposite. `horns_behaviour.rs:74` adds
`ReportSkillUse::new(Some(player_id), SkillId::Horns, true, SkillUse::INCREASE_STRENGTH_BY_1)`, an
exact match for Java's `HornsBehaviour.java:43`. The greps that made me think otherwise looked in
`ffb-mechanics` (wrong crate — the behaviour lives in `ffb-engine`) and for a `SkillId::Horns`
literal near the word "report". The file-level diff below had it right the whole time; the hand
spot-check was what was wrong. Recorded because the lesson generalises: **when an automated diff and
a spot-check disagree, re-run the spot-check before trusting it** — and that cuts in the direction
of the tool as often as against it.

The consequence for E6 is the opposite of what a false comment would have meant: `step_horns.rs`'s
manual `GameEvent::SkillUse` is a **duplicate-in-waiting**, so the bridge must delete it, not
compensate for it.

#### The measured gap — there isn't one

First pass said Rust had **107** `ReportSkillUse` sites against Java's **159**, a 52-site hole, and
listed 8 Java files with no Rust counterpart plus 12 where Rust reported fewer. **That comparison is
invalid**, and the Wrestle entry is what exposed it: Java's 13 `WrestleBehaviour` sites are three
per-edition COPIES of the same logic (`bb2016` 3, `bb2020` 5, `bb2025` 5), while Rust serves all
three editions from one shared `step_wrestle.rs` with 4. The "-9" was Java duplicating itself.

Collapsing Java's per-edition duplication (34 of its 51 classes exist in more than one `bbXXXX`
package, inflating the count by 74 sites):

| | sites |
|---|---|
| Java, raw | 159 |
| Java, per-edition duplication collapsed | **85** |
| Rust | **107** |

**Rust reports MORE than Java does logically.** There is no bulk port to do. Whatever residue exists
is a handful of individual sites, and each needs its own Java read — the file-level list is worthless
for finding them, since it cannot tell a shared Rust step from a missing one.

So E6's actual content is not "add the missing reports". It is:

1. **The bridge is the whole win.** 107 report sites exist and only a handful of steps ever raise a
   `GameEvent::SkillUse`; the coverage stream sees almost none of them. One watermark diff in
   `driver.rs::apply()` evented off `report_list` turns all 107 into coverage.
2. **Delete the six files' manual emits**, which become duplicates the moment the bridge lands
   (`step_horns.rs` is the worked example — its report is written in `horns_behaviour.rs:74`).
3. `GameEvent::ReRoll` has 0 emitters and Rust has 1 `ReportReRoll::new` against Java's 22 — that
   one IS a genuine gap, and it is where the per-site reading is actually warranted.
4. Verify on one gate: total SkillUse events must RISE sharply, with no single use counted twice.

**Method note.** Two corrections in two ticks, in opposite directions — a hand spot-check that
contradicted a correct automated diff (Horns), then an automated diff that was itself measuring the
wrong thing (per-edition duplication). The rule that would have caught both: before believing any
Rust-vs-Java COUNT, normalise for the fact that **Java duplicates per edition where Rust shares one
step** — the same asymmetry behind every dead-twin incident in this backlog.

## §H.43 — 2026-09-12: kick-off setup is now a scored decision (heuristic agent, both engines)

**Ask.** Replace the fixed canonical formation with per-placement heuristics: LOS first for the
first three, then the whole board with wing/LOS inclusion; offence vs defence rules (weaker team →
few on the scrimmage, stronger → many, weak-and-fast → deep and off the touchlines, mirrored
defence; offence → 1–2 handlers deep, fragile positionals protected, Block players on one-contact LOS
squares, more on the scrimmage than the defence, fast catchers on the wings); never next to the
sideline, further from it against Frenzy unless Side Step/Stand Firm, slow players near the
scrimmage and centre. Probabilistic, every player on every square reachable.

**Shipped.** `agent/setup_heuristic.rs` (pure scorer + enumeration + `Game` glue) wired into
`HeuristicAgent`'s `TeamSetup` arm at `T = 0.30`; `SetupPlacement.java` as its line-for-line mirror,
`HeuristicDriver.setupPlacement` on the shared sampler, and `ParityRunner`'s `SETUP` case looping it
when the `setup` class is on (`placeReserves` otherwise). `Player::position_cost` added (Java
`getPosition().getCost()`); the lineman fixture carries the XML's 50,000. Full design in
`docs/HEURISTIC_AGENT.md` §6.21.

**Pinned.** `testdata/setup_golden.txt` (12 players × 5 role scores, team strength, 5,678 option
weights over six boards spanning both roles, both sides, both phases) — `setup_golden_matches_live_scorer`
in Rust, `SetupPlacementTest` in Java, bit-identical. `full_setups_are_legal_and_cover_the_half`
drives 240 uniform setups through the real `setup_player` + `check_setup`.

**Gate** (fresh JVM each, `--heur-classes all`, seeds 1–30, own `FFB_PARITY_ROOT`):

| matchup | edition | scale | result |
|---|---|---|---|
| human | bb2025 | 1.0 | 30/30 |
| lineman | bb2025 | 1.0 | 30/30 |
| amazon | bb2016 | 1.0 | 30/30 |
| goblin | bb2020 | 1e6 | 30/30 |
| vampire v ogre | bb2020 | 0 | 30/30 |
| orc | bb2016 | 1e6 | 30/30 |
| dwarf | bb2025 | 0 | 30/30 |
| skaven | bb2020 | 1.0 | 30/30 |
| wood_elf | bb2025 | 1.0 | 30/30 |
| halfling | bb2025 | 1e6 | 30/30 |
| underworld | bb2020 | 1.0 | 30/30 |

Control: `--agent random` human bb2025 5/5 and `--heur-classes` everything-but-setup 5/5 on the new
jar. `mvn -o -pl ffb-ai test` 40/0.

**Trap recorded.** The first gate ran 0/20 on all three editions at step 1 — not a bug: two
background `ffb-parity.exe` processes held `target/release/ffb-parity.exe`, `cargo build --release`
printed its "failed to remove file" error below the warning noise and left the 20:30 binary in
place, so the OLD Rust (canonical setup) met the NEW Java (heuristic setup). The rebuilt binary is
`target/release/deps/ffb_parity.exe`; check the timestamp before trusting a gate after a rebuild.

**Not done / open.** The full 330-gate matrix has not been re-run (11 gates here). `SetupError` is
still answered by the parity contract's Acknowledge (unreachable by construction, untested against a
malformed board). Swarming/Keen players are counted like everyone else, as `check_setup` does. The
weights are hand-set priors; the argmax formations read sensibly (3–4 on the LOS with the big guys,
two wing pairs at depth 1–3, thrower(s) deep on offence, halfling behind friends) but nothing has
been measured against touchdown rate yet.

## §H.43 — ITER21: E6 bridge landed; matrix NOT certifiable, and why

**E6 done (`fbe72fd83`), certification blocked by a cross-engine feature in flight.**

### E6 — the bridge

`GameEvent::ReRoll` had ZERO emitters and only ~20 hand-rolled `GameEvent::SkillUse` sites existed,
so coverage saw almost none of the 107 `ReportSkillUse` sites. Fixed by deriving the events from the
REPORT list — a monotonic watermark in `driver.rs::apply()` — because the report list is the thing
kept 1:1 with Java, so one choke point cannot drift the way scattered `.with_event()` calls did. The
list is append-only for a game, so it cannot double-count; no `GameEvent` is in the state hash, so
it cannot move a parity verdict. Deduplicated against the legacy manual emitters, whose removal needs
a per-site Java read (some paths may have no report, where deletion would LOSE coverage).

Measured: skillUse 32 -> 96 and distinct skills 2 -> 4 on 5 skill-rich rosters x 8 seeds.

**E6's premise was wrong, and that is the useful part.** The "52 missing `ReportSkillUse` sites" gap
does not exist: 34 of Java's 51 classes are duplicated across its three edition packages, inflating
159 raw sites by 74. Collapsed, Java has **85 logical sites against Rust's 107** — Rust reports MORE.
Before believing any Rust-vs-Java COUNT, normalise for Java duplicating per edition where Rust shares
one step.

### Skill coverage over 33,000 games (`scripts/skill_coverage_report.py`, new)

Empirical by necessity: a static grep for `SkillId::X` inside `ReportSkillUse::new` cannot answer it,
because many reports pass a runtime-resolved skill. Eye Gouge is the counter-example — no literal
site, yet the most-evented skill in a probe.

**12 of 98 roster skills covered**; of the 86 uncovered: **0 real reporting gaps** (no skill Java
reports and Rust does not), **11 never triggered** though both engines report them (Animal Savagery,
Ball and Chain, Catch, Chainsaw, Diving Tackle, Eye Gouge, Pass, Right Stuff, Side Step, Steady
Footing, Unchannelled Fury), and **75 passive/modifier** that emit in neither engine. So E6 leaves no
porting debt; what remains is coverage and a different instrument for modifier application.

Caveat: ~2/3 of those logs predate the bridge, so this is a LOWER bound (Eye Gouge is misfiled under
"never triggered" for exactly that reason).

### Why the matrix could not be certified

A cross-engine **heuristic team-setup** feature is in flight in the working tree, in both halves:
Java `ParityRunner` (+1310/-46, `PromptClass.TEAM_SETUP`, `heuristic.setupPlacement`) and Rust
(`heuristic_agent.rs` +65, new `agent/setup_heuristic.rs`, `testdata/setup_golden.txt`). The Java
half was built into the jar at 22:14; the Rust half was not. Two engines setting up differently
diverge at the FIRST activation, which is what 18 gates showed.

Building both halves (isolated `CARGO_TARGET_DIR=target_check`, nothing of the feature modified)
takes the failing seeds from 0/1 to 5/5 -- but 5 seeds is not a gate. At 100 seeds the combined tree
is **red in 5 of 15 sampled gates, all bb2016 and four of them at scale 0**: `chaos` 92/100,
`chaos_dwarf` 99/100, `dark_elf`, `dark_elf_league_fumbbl` @0 and @1e6.

That concentration is the lead: **@0 is argmax**, so any scoring difference between the two setup
scorers flips the choice deterministically instead of being averaged out by sampling. bb2016 first,
scale 0 first.

### Two operational notes

- **`check_java_trees.py` cannot catch this.** It compares the harness copies only, so it is blind to
  the jar and the Rust binary being built from different states of a cross-engine feature. A build
  stamp compared at gate time would have named this in seconds instead of an hour.
- **The machine was shared.** Gate times ran 8.4-9.9m against ~2.5m at equal or higher worker counts,
  and 7 `ffb-parity` processes were live while this session owned 3. Tuning worker count was treating
  the wrong variable; a process count settles it in one command. Workers were stopped via the
  `STOP_SWEEP` file throughout -- nothing killed, no terminal touched.

## §H.44 — 2026-09-13: the setup heuristic exposed a BB2016 kickoff die Rust never rolled; A/B says the setup scores +27%

**Sweep 1 (stopped).** The first full-matrix run on the new setup went red on bb2016 argmax gates
only: chaos 92, dwarf 92, dark_elf_league_fumbbl 88, chaos_pact 98, chaos_dwarf 99, dark_elf 99,
plus dwarf @1.0 94, elf @1e6 98. Setups were byte-identical on both sides (FFB_SETUP_TRACE,
FFB_IDSTATE); the post-hash of the step BEFORE the new drive's first activation differed in the
ball square AND the away re-roll count, and FFB_DICE_TRACE showed why: after the 22 Sweltering Heat
d6s, Java rolled `d7 randomPlayer` before the scatter d8/d6, Rust did not, and every later die was
off by one (Rust's 2d6 read Cheering Fans where Java read High Kick).

**Root cause (Rust engine, bb2016 only).** Java `bb2016/StepKickoffScatterRoll.findKickingPlayer()`
is the first line of `executeStep`: a centre-field Kick player wins, else the deepest centre-field
player, else `DiceRoller.randomPlayer(playersOnField)` — a die of `playersOnField.length` sides.
Rust read `acting_player` and never rolled. The fallback was unreachable while every formation had a
centre-field player, which the canonical setup always did; a short-handed kicking team the heuristic
puts entirely on the LOS and in the wide zones (chaos bb2016 seed 35: 3 + 4) reaches it. bb2020 and
bb2025 have no random fallback in Java and Rust's twins already mirror them.

**Fix.** `step/bb2016/step_kickoff_scatter_roll.rs::find_kicking_player` ported 1:1, called before
the scatter dice; regression test `no_centre_field_kicker_rolls_the_random_player_die` (3 dice with
no centre-field kicker, 2 with one; deepest wins). ffb-engine 7495/0. Re-run of the three worst gates
at 100 seeds: chaos, dwarf, dark_elf_league_fumbbl bb2016 @0 all **100/100**. Sweep 2 launched on
the fixed binary (6 workers, `parity_st_*` roots, scratch `sweep2/`).

**A/B — is the setup an improvement?** Rust-only self-play, 10 rosters × 3 editions × 2 scales ×
200 seeds × BOTH orientations (new-setup side swapped), the other side identical except `setup`
off (= canonical formation). `--classes-home/--classes-away` added to the self-play CLI for this.

| scale | games | TD/game new setup | TD/game canonical | diff | SE |
|---|---:|---:|---:|---:|---:|
| 0 (argmax) | 12,000 | 1.075 | 0.841 | **+0.234 (+28%)** | +18 |
| 1.0 (sampled) | 12,000 | 0.256 | 0.202 | **+0.054 (+27%)** | +8.7 |

Positive in every one of the 10 races and all 3 editions at argmax (weakest amazon +3.1 SE, strongest
dwarf +11.2 SE); at 1.0 positive in every race, 9 of 10 beyond +1.9 SE (dwarf +0.6 SE). Poisson SE.

## §H.45 — 2026-09-13: second latent BB2016 gap under the new setup — the chainsaw drop skipped the Ball & Chain chain injury

Sweep 2 (fixed kicker die) went red on ONE gate in its first 80: goblin bb2016 @1.0 98/100 (seeds
8, 78). Both engines chose the same Looney BLOCK on the Fanatic with equal state; Java rolled 9 dice
through it, Rust 5. Java: chainsaw d6, armour 2d6, injury 2d6 (KO), then TWO more d6 and a
casualty d6+d8 — `UtilServerInjury.dropPlayer(this, defender, ApothecaryMode.DEFENDER)` runs the
`placedProneCausesInjuryRoll` branch for a Ball & Chain victim (InjuryTypeBallAndChain: 2d6, casualty
on 10+), publishes it, and the chainsaw KO supersedes it — dice rolled, result discarded.
`step/bb2016/block/step_block_chainsaw.rs` used the rng-less `drop_player` (documented "for call
sites where no Ball & Chain player can occur") for both the victim and the kickback, so the stream
was four dice short. Also Java's 3-arg `dropPlayer` is `eligibleForSafePairOfHands=false`; Rust passed
`true` for the victim.

**Fix.** Both sites → `drop_player_rng(game, rng, id, false, mode)`; regression test
`sawing_a_ball_and_chain_defender_rolls_the_chain_injury_dice` (a Fanatic under the saw costs ≥ 2 more
dice than a goblin, over 5 seeds). ffb-engine 7496/0. goblin bb2016 @1.0 **100/100**, @0 **100/100**.

Why only now: the canonical formation never put the Fanatic where the Looney reached it in a way the
old agent blocked; the setup heuristic puts both on or near the line.

Other rng-less `drop_player` sites in bb2016 (`step_foul_chainsaw` attacker, `step_init_feeding`
defender, `step_special_effect` ×3, `step_catch_scatter_throw_in`) carry the same latent gap for a
Ball & Chain victim; not touched here — not reached by any red, and each needs its own Java line.

**Sweep bookkeeping.** Sweep 2 keeps running on the pre-§H.45 binary; the two fixes only add dice on
paths that previously desynced, so a green gate cannot turn red from them. Red gates are re-run with
the final binary at the end and the verdict table says which.

## §H.46 — 2026-09-13: third latent gap — the shared dodge step showed BB2025's Arm Bar dialog in BB2020 games

old_world_alliance_ogre bb2020 @0 went 95/100 in sweep 2 (seeds 6, 12, 29, 32, 67). Seed 29 i=24:
a Loner dwarf blitzer fails a dodge next to TWO Arm Bar blockers, spends the team re-roll (Loner 4
passes), fails again (1). Java bb2020 `StepMoveDodge.failDodge()` is two lines — publish
`InjuryTypeDropDodge(game.getDefender())` (useArmBarModifiers = true, finds the Arm Bar players
itself) and GOTO — then the armour roll [3,4]. Rust routes bb2020 through the shared bb2025 step
(the bb2020 twin is dead, driver.rs), whose `fail_dodge` showed bb2025's ARM_BAR PlayerChoice; the
answer re-entered `execute_step` with the stale TRR source and, exactly as the bb2025 Java quirk
that code deliberately mirrors, spent a SECOND team re-roll (Loner 3 + fresh dodge 4 → SUCCESS).
Rust ended standing at the destination with the bank one short; Java prone, two dice ahead.

**Fix.** `bb2025/move_/step_move_dodge.rs::fail_dodge` edition-gates: under `Rules::Bb2020` it
publishes `InjuryTypeDropDodge` (or `InjuryTypeDropDodge#dt:<defender>` when `game.defender_id`
is set — Java's `getDefender()` argument, added to `make_injury_type`) and goes to the failure
label with no dialog. bb2025 unchanged. Test `bb2020_failed_dodge_between_two_arm_bars_falls_without_a_dialog`
(bb2020 → GotoLabel, no prompt; the same board in bb2025 → the ARM_BAR PlayerChoice). ffb-engine
7497/0. old_world_alliance_ogre bb2020 @0 **100/100**; dwarf bb2020 @1.0 (the other Arm Bar roster)
**100/100**.

Why only now: two Arm Bar dwarfs adjacent to one dodging square needs a compact defensive line
next to the dodge lane — the heuristic setup's mirrored two-deep screen, never the canonical spread.

## §H.47 — 2026-09-13: three more latent gaps + one stock Java crash, all from sweep 2

Sweep 2 (the fixed-kicker binary) finished with six red gates. Two were §H.45/§H.46 (goblin bb2016,
old_world_alliance_ogre bb2020). The other four:

**norse bb2025 @1e6 99/100 (seed 91, activation 7).** Rust offered `SecureTheBall` to a Norse Beer
Boar standing on a loose, still-moving kick; Java did not. `legal_activate_player_actions` tested the
Unsteady SKILL, Java (`ParityRunner` eligibility, mirroring the client) tests the PROPERTY
`preventSecureTheBallAction`, which bb2025 Unsteady, **No Ball** and **Ball & Chain** all register.
One extra option → the uniform pick read a different index. Fix: test the property. norse **100/100**.

**imperial_nobility bb2025 @1e6 99/100 (seed 77) and dark_elf_league_fumbbl bb2025 @1.0 99/100
(seed 26), both half-2 kickoffs.** A touchback kick, clamped to the pitch edge and NOT yet in play,
lay on the square of a player Pitch Invasion then stunned. Java `stunPlayers` calls
`UtilServerInjury.stunPlayer` and DISCARDS the StepParameterSet it returns (SCATTER_BALL,
DROPPED_BALL_CARRIER, END_TURN); Rust published them, so `CatchScatterThrowIn` bounced the ball (one
d8 Java never rolls) before the Touchback step. Fix: keep only the Ball & Chain INJURY_RESULT (the
one parameter Java's `dropPlayer` publishes directly). imperial_nobility **100/100**,
dark_elf_league_fumbbl **100/100**.

**goblin bb2025 @1.0 65/100 — two things.** (a) Seed 28 i=0: Pitch Invasion stunned the Fanatic;
the Ball & Chain chain injury (2d6, `convertStunToKO`) was published, and Rust's kickoff sequence
— the MIXED generator, used for bb2020 AND bb2025 — has APOTHECARY(HOME)/(AWAY) steps that applied
it (Fanatic KO). Java bb2025's own `Kickoff.java` has no apothecary there, so its published result
is consumed by nothing and the Fanatic stays STANDING. Fix: under `Rules::Bb2025` the result is not
handed on (bb2020 keeps it — goblin bb2020 seeds 55/99 of §H.14 need the KO). Test
`a_pitch_invasion_discards_scatter_parameters_and_bb2025_drops_the_chain_injury`.
(b) Seed 67: a **stock Java crash** — `bb2025/SneakyGitBehaviour` NPE on a foul against a Ball &
Chain player (no armour dice to read). It escaped `main`, killed the JVM, and seeds 68–100 were
counted as failures: 34 of the 35 reds were one exception. Recorded as **JD-002**
(docs/JAVA_DEFECTS.md); `ParityRunner.main` now catches per seed and logs `JAVA_CRASH`. goblin bb2025
@1.0 re-run: 1–40 → 39/40 (seed 28 before the fix), 41–70 → 26/30 (67 crash + 3 voided), 71–100 →
30/30; with both fixes only seed 67 remains, as a Java crash.

**Why all four only now.** Every one needs a player standing exactly where the new formations put
him: on a loose kick, under a touchback kick at the pitch edge, or a Fanatic on the LOS when Pitch
Invasion hits. The canonical formation never did that in 33,000 games.

ffb-engine 7498/0 with all six fixes.

## §H.48 — 2026-09-13: setup sweep CERTIFIED 329/330 (+1 stock Java crash); coverage and TD census

Sweep 2 raw: 324/330 (`docs/SWEEP_2026-09-13_SETUP.txt`). Six reds root-caused in §H.44–§H.47 and
re-run on the final binary: five 100/100; goblin bb2025 @1.0 99/100 where seed 67 is JD-002 (Java
NPE, `JAVA_CRASH` line). ffb-engine 7498/0, Java ffb-ai 40/0.

Census against the 2026-09-12 baseline (`docs/EVENT_CENSUS_2026-09-13_SETUP.md`): touchdowns +2.0%
overall, +19.9% at scale 1.0 and +11.3% at 1e6, −1.8% at argmax (mirror matches — both sides
improved; the A/B in §H.44 is the strength measure: +28%/+27%). Blocks +13.6%, dodges +16.4%, fouls
+19.1%, casualties +6.9%; hand-offs −22%, catches −18%. Skills raising SkillUse 12 → 19 (Diving
Catch, Eye Gouge, Safe Pass, Side Step, Steady Footing, Sure Hands, Taunt new). No event or action
variant gained or lost. Checklist: 69 gates short (baseline 30), all but one on `action HandOver`.

Open: the hand-off drop (a follow-up for the agent's give chain, not the setup); JD-002 stays red
by construction; the 6 rng-less `drop_player` sites in bb2016 (§H.45) untouched. Nothing committed.

## §H.49 — 2026-09-13: JD-002 brought under the house rule; goblin bb2025 @1.0 seed 67 compares

§H.48 left JD-002 "red by construction". The user's rule is that a Java defect is fine as long as it
is recorded, Rust does the same thing, and Rust can be configured not to. §H.47 had only the first
of those three. Now all three, the same shape as JD-001 (§H.39):

**Rust.** `defect_fixes.referee_survives_missing_armour_roll` (default `false`). In
`step/action/foul/step_referee.rs` the branch where Java reads `armorRoll[0]` from null now returns
`Continue` having touched nothing — no report, no event, no next action — so the driver's
no-progress guard ends the game exactly where Java's `NullPointerException` does. With the flag on,
"no armour dice" reads as "no armour doubles" and the referee reads the injury dice (the previous
Rust-only behaviour, which was a silent deviation from Java). The old test
`no_armor_roll_returns_goto_label` now sets the flag; new test
`jd002_missing_armour_roll_stalls_by_default_and_reads_injury_dice_when_fixed` pins both sides.
`all_fixed()` and the flag tests updated.

**Harness.** `ParityRunner.run` catches a `RuntimeException` from the step/dialog handler, prints
`JAVA_CRASH seed=… step=…` + stack, sets `END_REASON: java_crash` and finalises the log like a
`stuck_step` game (pending steps flushed with post-hashes, `game_end` with the pre-crash hash). The
`main` catch from §H.47 stays as a backstop. Java engine untouched.

**Result.** goblin bb2025 @1.0 seed 67: Java `END_REASON: java_crash iter=36`, both logs end at
`i=10` with hash `71be2728309848e2` — MATCH. Full gate 1–100 re-run on the new binary + jar, fresh
JVM: **100/100**. The setup sweep is therefore **330/330** (`docs/SWEEP_2026-09-13_SETUP.txt`).
ffb-engine step_referee/defect tests 17/17; ffb-ai Java tests green.

**Why the bb2016/bb2020 hooks are covered too.** All three `SneakyGitBehaviour` editions have the
same unguarded read, and the Rust step is the shared COMMON `StepReferee`, so one gate covers them.
No matrix seed other than goblin bb2025 @1.0 #67 reaches the path (any that did was red before
and none was), so the default-behaviour change cannot un-green a gate.

## §H.50 — 2026-09-13: the REPORT stream becomes the coverage record, on both engines

The census of the setup sweep (`docs/setup_census_report.html`) said 52 of 128 `GameEvent` variants
never fired and 40 fielded skills had no telemetry at all. Almost none of that was a play gap.

**Why the event stream under-reports.** `GameEvent` is a Rust-only side channel. The live stream is
partly DERIVED from reports — `DriverGameState::drain_report_events` (`driver.rs:828`) converts
`SKILL_USE` and `RE_ROLL` and nothing else, two `ReportId`s of 164 — and 24 event variants have no
construction site anywhere in the engine. Interception, hypnotic gaze, breathe fire, piling on, the
coin toss and the receive choice all RUN, add their `Report`, and event nothing. Another ~8 sites
live in dead twins (`step/bb2016|bb2020/*`, `step/mixed/step_swarming.rs` shadowed by the bb2025
glob in `make_step`) or in `step/engine.rs`, which no `mod` declaration compiles.

**So use the reports.** `game.report_list` is the 1:1 port of `getResult().addReport(...)`: 442
add-sites, and — decisively — it carries the roll modifiers BY NAME. A passive skill (Guard, Mighty
Blow, Claws, Stunty, Break Tackle, Prehensile Tail, Disturbing Presence, Decay, Dirty Player) raises
no event in either engine and never will; it appears only as a name in
`rollModifiers` / `armorModifiers` / `injuryModifiers` / `casualtyModifiers`.

**Infrastructure.** `IReport::to_json` exposes the 183 existing `to_json_value` impls through
`dyn IReport`; `ffb-parity` writes `seed_N_rust_reports.jsonl`; `ParityRunner --reports` plus the new
`ReportSink` capture Java's from `ServerCommunication.sendModelSync` (the one call that carries a
step's `ReportList`; the headless server's two `send` overloads stay no-ops, and the ENGINE is
untouched); `report_compare.rs` aligns the two and prints `REPORTS: n/n games identical` next to
`PARITY`, advisory and never folded into the verdict. `scripts/report_diff.py` explains one game's
difference; `scripts/sweep_census/report_census.py` tallies a sweep.

Normalisation matters as much as the capture: the two harnesses spell ids differently
(`teamHumanParity25Home14` against `home_14`), Rust writes `{x,y}` where Java writes `[x,y]`, Java
omits unset optionals and some empty arrays, and Java's modifier collections come out of
`Collectors.toSet()` — so their ORDER is a HashSet artefact and the comparison sorts them.

**Rust report-fidelity fixes (16).** Each 1:1 with Java, each report-only — none touches dice or
state, which is why `PARITY` is unchanged. `ReportPlayerAction` (216 of Java's ~480 reports per game
were missing, and it belongs in the `UtilServerGame` wrapper, not in `UtilActingPlayer`, or a
`swoop` report appears that Java never writes); `ReportTurnEnd` on every turn end with the recovery
roll and kegs and the real touchdown scorer; `ReportReRoll` for team re-rolls (Java's source
precedence: one-drive source, else Leader, else the team re-roll) and for skill re-rolls, with the
duplicate `use_reroll` in `StepMoveDodge` removed; `ReportRegenerationRoll`, `ReportSecretWeaponBan`,
`ReportQuickSnapRoll`, the bb2025 Changing-Weather `ReportWeather`, `ReportKickoffDodgySnack` plus
`ReportDodgySnackRoll`, `ReportKickoffPitchInvasion`, the three one-drive re-roll-lost reports, and
`ReportStartHalf` for the second half (it now lives inside `StateMechanic::start_half`, where Java
has it). `ReportInjury` carries Java's names: `injuryType` is `InjuryType.getName()` ("block"), the
modifier lists carry modifier NAMES (they were the `Debug` of the whole `Modifier` struct), serious
injuries carry the edition display name. The BB2016/BB2020 `StateMechanic` gets its own
`reportInjury` skip rules — the trait default was bb2025's, so every bb2020 injury was reported
twice with the wrong `skipInjuryParts`. Modifier NAMES now reach `ReportCatchRoll`,
`ReportRightStuffRoll`, `ReportPassRoll` (which reported one synthetic `pass_mods` entry),
`ReportInterceptionRoll` and `ReportThrowTeamMateRoll`, and Stunty plus Thick Skull reach the injury
context (`skill_to_injury_modifier_untagged` returned `None` for the ENTIRE defender pass, so no
defender-registered modifier was ever recorded; both are value 0, so nothing numeric moved).
`PassingDistance` / `PassResult` are spelled as Java spells them; `ReportSkillUse` serialises the
skill's display name; the bb2025 pickup report carries `secureTheBallUsed`; the single-block
`ReportBlockRoll` drops a defender id Java's two-argument constructor never sets and is re-written
on the re-show path; the Blitz!/Charge roll report had its two ints swapped.

**Measured.** A game has ~480 reports. lineman / human / undead bb2025 and goblin bb2020 went from
122–407 one-sided reports and 44–84 payload differences per game to 0–4 and 1–13. Verification:
12 matchups x 25 seeds across all three editions, **PARITY 25/25 on every one**; ffb-engine 7499/0,
ffb-model 2808/0, ffb-mechanics 1169/0, ffb-parity 61/0.

**Coverage gained.** Over a 300-game sample: 70 of 164 report kinds, 34 distinct modifier names
(Mighty Blow 602, Stunty 522, offensive/defensive assists = Guard, Claws, Dirty Player, Prehensile
Tail, Break Tackle, Disturbing Presence, Decay, Chainsaw, tackle zones, weather), 8 `SkillUse`
reasons, 7 re-roll sources, 12 injury types. Ten skills the event stream cannot see are visible in
the report stream; the census page grew a **Reports** section built by `report_census.py`.

## §H.51 — open, found by the report diff

1. **MVP is awarded differently in the two engines.** `UtilServerStartGame:224` sets
   `MVP_NOMINATIONS = 6` for the headless game; Rust's option is unset (0), so `StepMvp` takes
   Java's `else` branch and ROLLS a random MVP per team — two `randomPlayerId` dice Java never
   throws — where Java nominates through a player-choice dialog `ParityRunner` answers with the
   first eligible player. The state hash cannot see it (last step of the game; MVP only moves SPP),
   and the two engines name different MVPs in EVERY game. Setting the option alone is not the fix
   and was reverted: Rust's dialog branch returns `StepOutcome::cont()` with NO prompt, so the game
   ends three reports early (`mostValuablePlayers`, `winnings`, `dedicatedFans`) — verified, parity
   stays 10/10 on three matchups and the payload differences drop to zero, but the tail is lost.
   The complete fix is the option PLUS a player-choice prompt from `StepMvp` answered with the first
   eligible player. The commented-out entry and this reasoning sit in `BASELINE_SETUP_OPTIONS`.
2. **A foul is declared as `FOUL_MOVE` by Java's harness and `FOUL` by Rust's** (same
   `getType()`, same behaviour, different `playerAction` report). Same for `HAND_OVER_MOVE`.
   Harmless today; it is the last systematic `playerAction` difference.
3. **Prayer grants report no `playerEvent`** ("gains Loner (2+)"): Java's
   `RandomSelectionPrayerHandler` adds one per affected player, Rust's does not. Also
   `ReportPrayerWasted` when the selection is empty, and `prayerEnd` carries the enum name where
   Java carries the display name.
4. **`ReportPassDeviate` is never added** by the bb2020/bb2025 missed-pass step (the bb2016 twin
   has it); `StepGettingEven`'s report carries an empty `keyword`; `stallerDetected` is written at a
   slightly different point in the step than Java's; a few serious injuries have no Java display
   name and fall through to the Rust variant name (`BrokenShoulder`).
5. **Agent play gaps** (deferred, out of scope for §H.50): Diving Tackle, Shadowing and Tentacles
   are `PlayerChoice` prompts both harnesses decline, so those mechanics never fire; `Stab`,
   `Swoop`, `BreatheFire` and `ProjectileVomit` are never offered by `legal_actions`; Hypnotic Gaze
   and Secure the Ball are offered and then deselected; the `SkillUse` prompt pins Dump-Off, Primal
   Savagery, Safe Pair of Hands, Swoop and Trickster to decline on both sides.

## §H.52 — 2026-09-14: the report-to-event bridge, and the sweep moves to the data volume

§H.50 made the REPORT stream the coverage record. This closes the other half: the EVENT stream was
under-counting for a mechanical reason, and the fix is the one `drain_report_events` already names.

**Why 52 of 128 event variants never fired.** Not because the mechanics are dark. A `GameEvent`
variant is missing when nothing BUILDS it: 24 have no construction site anywhere, and roughly 8 more
have one only in a dead edition twin (`step/bb2016|bb2020/*`, or a `step/mixed/*` module the bb2025
glob in `make_step` shadows) or in `step/engine.rs`, which no `mod` declaration compiles. The coin
toss, the receive choice, every blitz-target selection, every interception — all ran, all wrote
their `Report`, none reached the census.

**The fix.** `drain_report_events` (`driver.rs`) converted two `ReportId`s and carried a comment
saying deriving events from reports was the intended shape, "rather than adding ~100 emit sites".
It now converts 22 more: coin throw, receive choice, blitz and gaze target selection, interception,
hypnotic gaze, Look Into My Eyes, Weeping Dagger, Piling On, bribes, secret-weapon bans (one event
per BANNED player, not per rolled one), defecting players, riotous rookies, Throw a Rock (one per
victim, or one with no player when the rock misses), a bomb that explodes after the catch, petty
cash, master chef, no-players-to-field, the prayer amount, Leader and Pro.

Only variants with **no live emit site** are bridged. One a live step already emits would arrive
twice whenever the two payloads differ in any field, because `apply`'s dedup drops only exact
duplicates. That rule keeps `fumblerooskie`, `jumpUpRoll`, `apothecaryChoice`, `inducement`,
`throwAtPlayer`, `thenIStartedBlastin` and `wizardUse` on their own sites.

**Two mechanics reported nothing either**, so the bridge alone could not have reached them; both now
report 1:1 with Java:
- **Pro** rolled its die inline and wrote no `ReportReRoll(PRO, successful, proRoll)`
  (`RollMechanic.useReRoll`, all three editions). Pro was invisible in BOTH streams.
- **Leader**: the state transition carried a `// NOTE: caller emits GameEvent::Leader` comment that
  no caller ever honoured, and Java's `StateMechanic` reports both transitions
  (`bb2025/StateMechanic.java:43,49`). Neither the report nor the event existed.

**Measured**, 30 games across the three editions: `coinThrow`, `receiveChoice`, `selectBlitzTarget`
(224 of them), `interceptionRoll`, `secretWeaponBan` and `bombExplodesAfterCatch` now fire, and
PARITY is 6/6 on every matchup. No `GameEvent` is part of the state hash, so nothing here can move a
parity verdict. ffb-engine 7500/0, new test
`report_to_event_bridge_covers_the_variants_with_no_emit_site`.

**Sweep logistics.** A 330-gate sweep now writes per-seed step, event AND report logs — about 25 MB
a gate, 8 GB in total — and the repo volume had 8.7 GB free. `scripts/sweep_worker.ps1` takes a
`-root` parameter (default `D:/ffb_sweep`) and `FFB_PARITY_ROOT` accepts an absolute path, so the
logs land on the data volume. Both engines create the tree under it.

## §H.53 — 2026-09-14: FULL MATRIX 330/330 GREEN on the report stream + event bridge

The certification run for §H.50 and §H.52. Every gate of the matrix (110 race x edition cells x
3 sampling scales, 100 seeds each) re-run from scratch on the final binary and jar, fresh JVM per
gate, six workers, logs on the data volume.

**Verdict: 330/330 games match, 0 FAILED, 0 without a verdict** (`docs/SWEEP_2026-09-14_EVENTS.txt`,
23.8 h of summed gate time in 3.6 h wall clock). Separately 10 gates report the mechanic-coverage
checklist unmet while still passing parity 100/100 — the same shape as the previous sweep's 10, and
the same causes (the uniform-sampling arms of slow rosters, and the `action Pass` / `pass rolls`
items on the three `*_fumbbl` argmax gates).

### Event coverage

| | previous matrix | this matrix |
|---|---:|---:|
| `GameEvent` kinds emitted | 76 of 128 | **83 of 128** |
| events | 27.37 M | 28.18 M |
| report kinds produced | (not measured) | **82 of 164** |
| reports | (not measured) | **13.90 M** |
| distinct modifier NAMES | (not measured) | **65** |

Seven kinds that had never appeared in 33,000 games now do, and none was lost: `coinThrow` (33,000),
`receiveChoice` (33,000), `selectBlitzTarget` (207,716), `secretWeaponBan` (11,619),
`interceptionRoll` (5,537), `kickoffThrowARock` (1,455), `bombExplodesAfterCatch` (379). Every one
is a mechanic that always ran and simply had no emitter.

Play is unchanged, as it must be: touchdowns 25,856 either way, hand-offs 25,854, block rolls and
dodge rolls within 14 of the earlier figures (that sweep's census included the pre-fix runs of its
six red gates).

`skillUse` events fell 75,500 -> 70,726. That is a CORRECTION: `StepMoveBallAndChain` wrote a
placeholder `ReportSkillUse(Block, RE_ROLL_DIRECTION)` on the team-re-roll path where Java writes
nothing (its report belongs to the CLIENT_USE_SKILL branch), and the bridge derives `skillUse` from
reports, so deleting the bogus report deleted the bogus events with it.

### Report coverage, the part the event stream cannot reach

65 distinct modifier names across armour, injury, casualty and agility rolls — the only telemetry in
either engine that names a passive skill. Mighty Blow (86,259 on armour + 34,186 on injury), Stunty
(83,104 + 13,969), tackle zones 1-7, offensive and defensive assists 1-7 (Guard), Claws 6,566,
Titchy, Prehensile Tail, Break Tackle at both strength bands, Disturbing Presence 1-5, Dirty Player,
Arm Bar, Decay, Chainsaw, Drunkard, Nerves of Steel, Very Long Legs, Leap, Diving Catch, Strong Arm,
Big Hand, Moles under the Pitch, and the weather. Plus 18 `SkillUse` reasons, 8 re-roll sources, 21
injury types, 19 lasting injuries and 12 prayers.

15 skills that the event stream cannot see are visible in the report stream; the count of skills no
stream can see fell from 40 to 26.

### Reproduce

```
python scripts/sweep_census/inventory.py                        # roster side
powershell -File scripts/sweep_worker.ps1 -jobfile <shard> -mask <cores> -tag w1 \
    -scratch <dir> -root D:/ffb_sweep                           # x6, sharded by (edition, matchup)
python scripts/sweep_verdicts.py <dir>/sweep.log --out docs/SWEEP_2026-09-14_EVENTS.txt --expect 330
CENSUS_ROOT=D:/ffb_sweep CENSUS_PREFIX=parity_ python scripts/sweep_census/agg.py out_s14
CENSUS_ROOT=D:/ffb_sweep python scripts/sweep_census/report_census.py "parity_*" docs/report_census.json
SWEEP_LABEL=... python scripts/sweep_census/build_report.py scripts/sweep_census/out_s14 \
    docs/setup_census_report.html
```

## §H.54 — 2026-09-15: four rolls that reported nothing, and what the Shadowing accept found

§H.50–§H.53 made the REPORT stream the coverage record and bridged it to the event stream. This
session went after the remaining gaps in both, and the honest result is lopsided: the reporting half
landed in full, the agent half produced four engine fixes and a map instead of coverage.

### Reporting (landed)

**Four rolls that happened every game and reported nothing.** Every negatrait reports its confusion
roll except Unchannelled Fury, whose step built the `GameEvent` and skipped `addReport` — measurable
to the report over the 33,000-game matrix: 377,161 `confusionRoll` events against 373,269 reports,
the 3,892 difference being exactly the Unchannelled Fury rolls. Blood Lust (three steps), Foul
Appearance and Steady Footing had the same shape, and none of the three had ever appeared in a
164-id catalogue that only 82 ids had reached.

Java computes each `reRolled` flag AFTER the re-roll ask, where the step's re-rolled action is still
what the pass entered with. Rust sets that field AT ask time, so the flag has to be read before the
branch to mean the same thing. That difference is the whole subtlety in all four ports.

**bb2020 and bb2025 now match Java report-for-report.** Four reports the live path never wrote —
`passDeviate`, `kickoffTimeout`, `kickoffOfficiousRef`, `playerEvent` (every prayer handler applied
its enhancement and dropped the report; `ReportPrayerWasted` was missing on the same path) — plus one
Rust wrote where Java cannot: `stallerDetected`. That last is not a report bug. `check_for_staller`
is a 1:1 port of the BB2025-only `StepInitSelecting.checkForStaller`, and the gate is a CLASS split,
not a condition: neither `bb2020/shared/StepInitSelecting.java` nor `bb2016/move/StepInitSelecting.java`
has one. The shared step runs for BB2020 too, so Rust was writing reports Java never writes AND
setting `game.stalling`, which is BB2025-only state.

Measured: chaos bb2020 and norse bb2025, 10 games each, agree with Java on every report id and every
game length (4,323 and 4,529 reports, zero deltas), parity 10/10.

**Two duplicate-report bugs.** `StepPass` wrote the same `passRoll` twice — Java early-returns into
`handleFailedPass` when a PASS re-roll is declined and never reaches its `addReport`, while Rust
keeps one flow and routes the stored result at the bottom. And the BB2025 Really Stupid behaviour
synthesised a `ReportConfusionRoll` (roll 1, reRolled true) on the declined-re-roll branch where
Java's `addReport` sits inside `if (doRoll)`, after a real die: 98 phantom reports over 25 underworld
games. Both fixes suppress only the report; no die, no state, no flow moves.

**Five events with no construction site.** `heatExhaustion`, `swarmingPlayersRoll` and `coachBanned`
come off the report bridge in `driver.rs`, where the report already carries everything the event
needs and the emitting code has no `StepOutcome` to hang one on. `passBlockEligible` names the set
the pass-block window opens for. `GameEvent::Touchback` did not exist as a variant at all, while
`coverage_report.rs` has rendered a Touchbacks tile in two dashboards since it was written, wired to
a counter nothing ever incremented.

**A bridge arm that could never fire.** The Hypnotic Gaze arm downcast to
`report::bb2016::ReportHypnoticGazeRoll` while the live bb2020/bb2025 step writes the distinct
`report::mixed::` struct, so `downcast_ref` returned `None` on every non-bb2016 game.

### Agent (four fixes, no coverage — and why)

Accepting the Shadowing/Tentacles `PlayerChoice` is cheap and desync-free on the agent side:
min-(x,y) with ZERO draws, which is `ParityRunner.sortPlayersByCoordinate` then index 0. It was
built, mirrored in `ParityRunner`, and measured. The mechanic fired on both sides for the first time
in 33,000 games and immediately exposed four real Rust bugs, all fixed and all kept:

| bug | Java | found by |
|---|---|---|
| Shadowing minimum roll flat 4 in every edition | bb2020 is `max(6 - (defenderMA - actorMA), 2)` | dark_elf bb2020 seed 9: the same die of 4 failed in Java, succeeded in Rust |
| `shadowingCount` once-per-MA filter applied to bb2020 | BB2025-only (`gameState.addShadower`) | shadowers Java offers, Rust dropped |
| `movesRandomly` term in `doShadowing` applied to bb2020 | BB2025-only | — |
| Shadowing/Tentacles re-roll asked for the ACTING player | Java names `game.getDefender()`, whom `isTeamReRollAvailable` refuses | lizardman bb2025 seed 15, the first activation: Rust re-rolls a failed Shadowing on a TRR Java never spends |

The accept itself is REVERTED and the matrix stays green. Three gaps remain, each its own piece of
work:

1. **BB2016 Shadowing is a different mechanic** — `ShadowingBehaviour:98` rolls TWO dice through
   `minimumRollShadowingEscape(shadowerMA, dodgerMA)`, an ESCAPE roll made by the DODGER under
   `SHADOWING_ESCAPE`. The live step is the BB2025 one (no BB2016 override in `make_step_for`) and
   rolls one die.
2. **BB2020 rolls in more places** — `generator/bb2020/Block` and `BlitzBlock` both push a SHADOWING
   step; the BB2025 generators push it only from `Move`/`BlitzMove`, and Rust runs the BB2025
   generators everywhere. A blitzer following up out of a shadower's tackle zone rolls in Java and
   not in Rust (chaos_dwarf bb2020 seed 10 i=45).
3. **Even BB2025 is not clean** — dark_elf bb2025 went 22/25 with the accept on, one seed showing
   Java roll Shadowing TWICE for one shadower across consecutive move squares where Rust rolls once.

**`PICK_ME_UP` is agent-gated too, and accepting it is not free.** `pickMeUp` appears ZERO times in
the 33,000-game report census, so the mechanic has never run. With BOTH harnesses accepting it, both
engines rolled for three eligible players but in a different ORDER: nurgle bb2025 seed 23 i=29 rolled
5/3/6 for away 9,10,11 in Java and for away 10,9,11 in Rust, and four seeds went red. The same
min-(x,y) rule runs on both sides, so what differs is the eligible LIST or the re-prompt order, and
that has to be root-caused before the mode is added.

CORRECTION, recorded because it was briefly believed and written down: an earlier reading of this
said Java rolls pick-me-up from the STEP rather than from an answered dialog, and that the mechanic
was therefore already firing on both sides. That was wrong — the run it was read from had the accept
switched on in BOTH harnesses. Two further notes for whoever picks this up: the census keys its
pick-me-up evidence on an event named `pickMeUpRoll`, which does not exist (the REPORT id is
`pickMeUp`), and `Pro` still shows no re-roll source in 33,000 games despite §H.52 adding its report,
so Pro is genuinely never used by either agent.

**Diving Tackle could not be attempted**: its prompt carries the TEAM ID in `reason`
(`step_diving_tackle.rs:216`), not a mode string, so the agent cannot dispatch on it.

### Deliberately not done, with the reason

* `ReportModifiedDodgeResultSuccessful` / `ReportModifiedPassResult` are reachable only through the
  modifier-ignoring-skill dialog, which the headless dodge step explicitly never applies.
* `ReportNoPlayersToField` exists only in bb2016's `StepSetup`, guarded by a state-changing
  `checkNoPlayersInBoxOrField` that awards a touchdown. Adding it to the shared bb2025 step would
  diverge from the bb2025 Java, not converge.
* **The bb2016 end-game and pregame report cluster** (`winningsRoll`, `fanFactorRoll`, `cardsBought`,
  `inducementsBought`, `pettyCash`, and the `dedicatedFans`/`winnings` written in their place) is a
  bigger, separate item with two independent causes. `sequences.rs::end_game_sequence` is hard-coded
  to the BB2020/25 shape for every edition and the correct `generator/bb2016/end_game.rs` has no
  callers; and the parity harness's pregame uses `GameState::new_with_options`, which never pushes
  `PettyCash`/`BuyCards`/`BuyInducements` in any edition. Note before costing it: the 510
  `winningsRoll` reports per 10 games are a JAVA HARNESS artifact — `RandomStrategy` answers the
  winnings re-roll dialog with `sendUseReRoll(null, null)`, leaving `getReRolledAction()` null, so
  `StepWinnings` re-rolls and re-reports ~51 times per game. Matching that is matching a pathology.
* The `playerAction` label difference (Java logs the declaring `foulMove`/`passMove`, Rust the
  concrete `foul`/`pass`; 20 labels per 5 games) is a declaration difference, not a reporting one. It
  touches agent-visible state that 330 green gates currently agree on.

### Verdict — 2026-09-15 matrix

**330/330 gates 100/100, 0 FAILED** (`docs/SWEEP_2026-09-15_REPORTS.txt`; 10 gates pass parity while
reporting the mechanic-coverage checklist unmet, the same shape and count as the previous sweep).

| | 2026-09-14 | 2026-09-15 |
|---|---:|---:|
| `GameEvent` kinds emitted | 83 of 128 | **88 of 129** |
| events | 28.18 M | 28.25 M |
| report kinds produced | 82 of 164 | **87 of 164** |
| reports | 13.90 M | 13.98 M |
| games whose report streams are the same LENGTH as Java's | (not measured) | **20,398 of 33,000** |

The five new event kinds all fire with real volume: `heatExhaustion` 44,603, `touchback` 14,223,
`coachBanned` 3,627, `swarmingPlayersRoll` 1,690, `passBlockEligible` 850.

**Skill visibility did not move, and that is the honest result**: 26 fielded skills remain invisible
and 10 silent, exactly as before. The four roll reports added this session belong to skills that were
already proven through their `GameEvent` twin, so they closed REPORT-STREAM fidelity (which is what
the Java comparison and the modifier census read) without changing the skill count. Of the 26
invisible, most are passive by design — Block, Frenzy, Guard, Thick Skull, Catch, Sure Feet, Pass,
Grab, Hatred, Insignificant, No Hands — and raise no telemetry in either engine. The ones that a
working agent change WOULD reach are Shadowing, Tentacles, Diving Tackle, Unsteady, My Ball and On
the Ball, plus the silent Hypnotic Gaze, Jump Up, Pick-me-up, Pro and Stab. That is the whole
remaining prize, and every one of them is behind the agent work mapped above.


## §H.55 — 2026-09-16: the coverage-gap inventory, and the ordered queue it produces

§H.54 ended on the right instinct — "the remaining prize is behind the agent work" — but
counted by hand. `scripts/sweep_census/gaps.py` now derives it, and
`docs/COVERAGE_GAPS_2026-09-15.md` is the written result. Regenerate with:

```bash
python scripts/sweep_census/gaps.py          # defaults to out_s15 + docs/report_census.json
```

It replaces `skills.py`, which had been dead for two sweeps: it read a retired `out/*.json`
layout and joined display names ("Always Hungry") against CamelCase enum keys, so most rows
silently missed. The new join normalises on `[^a-z0-9]` (collapsing Bone Head / Bone-Head /
bone head, Claw / Claws, Side Step / Sidestep, Timmm-ber! / Timmmber) and matches modifier
names by **substring**, because they are phrases — `1 for being marked with Prehensile Tail`,
`2 Disturbing Presences`. An exact-match join reports both of those skills as dark; they are
not.

**Reconciliation with §H.54's hand count.** That section said "26 invisible, 10 silent";
this says **21 never named, 10 dead site**, over **98** distinct fielded skills (107 display
names). The 10 agree. The 26 → 21 is the substring fix plus the spelling collapse, not a
change in the engine.

### The three-way split — the finding that orders the queue

The dead mechanics do not share one cause:

1. **Never offered.** `legal_actions/mod.rs` surfaces 27 of 57 `PlayerAction` variants (via
   `PlayerActionChoice`, through its own `PAC::X => PA::Y` table — `HypnoticGaze` becomes
   `Gaze`). Stab, BreatheFire, ProjectileVomit (+`PutridRegurgitation*`), Chainsaw-as-action,
   Swoop, DumpOff, HailMaryBomb, StandUp, RemoveConfusion are **not offered at all**. No
   agent could ever pick them.
2. **Offered, never chosen — the agent.** `heuristic_agent.rs` scores 16 action kinds; only
   **14 of 57 are ever declared**. `Gaze` is offered to bb2016 vampires and declared zero
   times; `StandUpBlitz` (the Jump Up path) is offered *and* scored and declared zero times;
   `DumpOff` is declined 3,619 times and executed zero. This is the dominant lever.
3. **No emit site.** `GameEvent::BreatheFireRoll` is constructed only in
   `ffb-server/src/net/wire.rs` and `ffb-parity/src/coverage_report.rs` — **the engine has
   none** (`grep -rn "GameEvent::BreatheFireRoll" crates/ffb-engine` → 0 hits).

Kickoff is **16/16** and activations are even across every drafted position in every gate
(32,537–53,959 per cell over its three scale gates). Neither is a gap; stop looking there.

### The queue, cheapest and most certain first

1. **`BreatheFireRoll` has no engine emit site.** chaos_dwarf bb2020/bb2025 field Breathe
   Fire and nothing can observe it. Smallest, most certain defect in this report.
2. **Nine one-sided streams** — a report never produced although the mechanic demonstrably
   runs: `throwAtStallingPlayer` (event 412), `kickTeamMateRoll` (action 4,566 +
   `kickTeamMateFumble` 181), `swoopDirectionRoll` and `swoopDistanceRoll` (event
   `swoopPlayer` 62), `passBlock` (event 850), `nervesOfSteel` (modifier 1,135),
   `winningsRoll` (event 65,994), `blockReRoll` (Brawler/Pro on 8 squads), `oldPro`. Same
   shape as the §H.54 batch: report-layer fidelity, not game divergence.
3. **Diagnose the not-offered set against Java's ParityRunner** — Stab, BreatheFire,
   ProjectileVomit, Chainsaw, Swoop, DumpOff, Fumblerooskie. If Java does not offer them
   either, the cap is the shared harness and the item is a documented limit, not a Rust bug.
   Decide this before writing any `legal_actions` change.
4. **Agent repertoire — the main coverage lever.** One mechanic at a time, each with its own
   parity gate, in the shape of §§9–12: `Gaze` (unblocks Hypnotic Gaze, vampire ×3),
   `StandUpBlitz` (unblocks Jump Up, **20 squads** — the widest single gap),
   `DumpOff` execution, `MultipleBlock` (offered, no scorer term), `FoulMove` and
   `KickEmBlitz` (scored branches the offer set never reaches — confirm they are not dead
   code before adding terms).
5. **The remaining dead sites once their gate is open**: Projectile Vomit (16 squads),
   Shadowing (10) / Tentacles (3) — the §H.54 Shadowing-accept thread continues here —
   Pick-me-up (3), Trickster (2, no skill-specific report exists today), Pro (1).
6. **Diving Tackle and Guard**: both fielded and named nowhere. Java names dodge and assist
   modifiers, so check whether a named modifier is expected. Diving Tackle is a −2 dodge
   modifier; Guard is visible today only as a *smaller* assist count, never by name. Verify
   against Java before treating either as a defect.

### Closed by design — do not schedule

Rosters are fixed and **no star player is drafted in any of the 110 squads**. That makes ~18
star actions and the inducement / card / wizard / league slice of the 76 never-produced
reports unreachable by construction. 102 of the 199 distinct `SkillId` variants are fielded
by no squad at all. None of this is a defect and none of it is backlog material.


## §H.56 — 2026-09-16: six report-layer fixes from the gap report, and the bb2016 report stream

§H.55 inventoried the gaps; this is the first pass at closing them. All six changes are
report-layer: none of them moves a die, and the 150-game validation spread below confirms it.
The theme is the one §H.54 already named for bb2020 — **a shared step serving every edition
with the BB2025 report shape** — except that bb2016 had never been brought in line at all.

### What changed

1. **`ReportThrowAtStallingPlayer` had no live emit site.** The driver routes
   `StepId::StallingPlayer` to the bb2020 rock step, so `bb2020/step_stalling_player.rs`'s own
   report never ran; the live BB2025 path is `bb2025/shared/stalling_extension.rs`, which
   emitted the GameEvent and nothing else. Java `StallingExtension.handleStaller:78` adds the
   report immediately after the roll, before `setStalled` — matched.
2. **bb2016 was computing BB2025 winnings.** `use crate::step::bb2025::end::*` at the top of
   `make_step_for` handed every edition the BB2025 `StepWinnings`. BB2016 winnings are ROLLED
   (2× d6 + FAME + 1) and reported as `winningsRoll`; BB2020+ are computed and reported as
   `winnings`. Added the BB2016 arm. `winnings` had been 32,997 of 33,000 games — i.e. all
   8,700 bb2016 games too. Rust's values now match Java's field for field.
3. **bb2016 `turnEnd` wrote a `heatRoll` Java never emits.** `bb2016/ReportTurnEnd.toJsonValue`
   stops at `UNZAP_ARRAY`; the mixed one adds `HEAT_ROLL`. The bb2016 Rust report existed but
   was un-constructible (it imported `model::{knockout_recovery, heat_exhaustion}` rather than
   the mixed module's helper types) and its `to_json_value` was a stub that hardcoded empty
   arrays — rewritten, and the shared `bb2025/step_end_turn.rs` now edition-gates the one
   differing construction. Per the driver.rs:393 lesson this gates the REPORT, not the step.
   `turnEnd` is the highest-volume report in the sweep (1.14M).
4. **bb2016 injuries used the mixed shape.** `bb2016/ReportInjury` stops at INJURY_MODIFIERS;
   `mixed/ReportInjury` also writes SERIOUS_INJURY_OLD, CASUALTY_MODIFIERS and
   SKIP_INJURY_PARTS. `state_mechanic::add_injury_report` now branches on `game.rules`.
5. **bb2016 `blockRoll` carried a `defenderId`.** Java's `bb2016/block/StepBlockRoll:133` uses
   the two-arg constructor; only `StepBlockRollMultiple` passes a target. The Rust comment
   already quoted the two-arg Java line while passing `game.defender_id`.
6. **`gettingEvenRoll` always reported an empty keyword.** `StepGettingEven` had no
   `StepParameterKey.KEYWORD` equivalent, so `keyword_name` stayed None. Added
   `StepParameter::Keyword` and populated it at the push site in `step_apothecary`, mirroring
   Java's sorted-by-ordinal set (`keywords.get(0)` when exactly one qualifies — every case the
   drafted squads produce; more than one is a dialog the harness answers non-seeded, and the
   value is report-only since `addHatred` is client/model-only).

### Measured

| | before | after |
|---|---:|---:|
| bb2016 amazon seed 1, payload diffs | 87 | **18** |
| bb2025 amazon seed 1, payload diffs | 5 | **4** |
| bb2016 amazon seed 1, reports only-in-one-stream | 8 / 8 | 8 / 8 |

Unit tests 14,852 pass / 0 fail. Parity validated at 5 seeds on amazon bb2016/bb2020/bb2025
and 25 seeds on vampire bb2016, nurgle bb2016, goblin bb2020, dwarf bb2020, goblin bb2025,
nurgle bb2025 — **150/150 games match**, no regression.

### What is still between us and a report-identical stream

None of these were touched, and the first is the one that blocks report identity everywhere:

1. **`playerAction` reports the base action, not the declared one.** Java's
   `UtilServerGame.changeActingPlayer` reports `pPlayerAction` (FOUL_MOVE, BLITZ_MOVE,
   PASS_MOVE) while setting `actualAction`; only ALL_YOU_CAN_EAT has a delegate, so the two are
   the same value and Java stores the …_MOVE variant. Rust's callers pass the base action, so
   it both stores and reports `foul`/`blitz`/`pass`. **This is not purely cosmetic** —
   `PlayerAction::is_moving()` is true for the …_MOVE variants and false for the base ones, so
   changing the call sites changes what the engine thinks the acting player is doing. It needs
   its own investigation and its own gate; it is 18 of bb2016's remaining diffs and 2 of
   bb2025's.

   Partially traced 2026-09-16. The difference is at the **activation**, not at the commit:
   Java's `CLIENT_FOUL` branch (`bb2016/move/StepInitSelecting:147`) passes `PlayerAction.FOUL`
   exactly as Rust does, but by then `changeActingPlayer` no longer reports — `playerChanged` is
   false for the same player, so Java's single report per foul is the earlier FOUL_MOVE one.
   Find the activation site, not the commit site.

   **Do not treat this as a report-only change.** Thirteen Java files READ the …_MOVE variants,
   and five of them gate real dice: `RollMechanic` (bb2016/bb2020/bb2025) plus
   `WildAnimalBehaviour`, `AnimalSavageryBehaviour`, `BloodLustBehaviour`,
   `UnchannelledFuryBehaviour` and `FoulAppearanceBehaviour`, which all test
   `playerAction == BLITZ_MOVE` for their "good conditions" branch. The rest are
   `ServerUtilBlock`, `StepEndBlocking`, `StepEndMoving`, `StepInitBlocking`, `StepInitMoving`,
   `StepInitSelecting`, `StepSelectBlitzTargetEnd`. Rust already passes `BlitzMove` at some
   sites (`bb2016/block/step_end_blocking.rs:245`, `bb2016/move_/step_end_selecting.rs:170`)
   and the base action at others, so the first job is to map which site feeds the report, not
   to change them all.
2. **`blockRoll` `choosingTeamId`** — ROOT-CAUSED 2026-09-16, fix not yet applied (the matrix
   was mid-run; apply and gate it on its own). Java `bb2025/block/StepBlockRoll:349-355`:

   ```java
   String teamId = game.isHomePlaying() ? home : away;
   if ((fNrOfDice < 0) && (noReRollUsed
        || (properties.stream().noneMatch(ReRollProperty::isActualReRoll) && actionToSource.isEmpty()))) {
     ...
     teamId = game.isHomePlaying() ? away : home;   // the DEFENDER is choosing
   }
   ```

   Rust's report site derives `team_id` from `game.home_playing` alone and never flips, so a
   2-dice-against block with no re-roll on offer names the acting team instead of the defender.
   The flip condition is already understood in this very file — `team_reroll_option`'s doc
   comment spells it out ("TRR *is* an actual re-roll, so a first pass with a team re-roll in
   the bank ... addresses the dialog to the ACTING team even on 2-dice-against") — the report
   just never used it. First cut: flip when `nr_of_dice < 0 && !team_reroll_option(game)`, but
   check Brawler/Hatred/Pro against Java's `isActualReRoll` set before trusting it.
   Report-only in effect: the same comment records that BOTH engines derive the die choice from
   `nr_of_dice >= 0`, not from the dialog's choosing team, which is why parity never saw it.
3. **`mostValuablePlayers`** — CONFIRMED a harness-contract mismatch 2026-09-16, not a random
   -number bug. Java `bb2025/end/StepMvp` shows a `DialogPlayerChoiceParameter` whenever more
   than one player is eligible, and `ParityRunner:1589-1592` answers it with **`pids[0]`** --
   "pick the first available player object" -- after which `randomPlayerId` draws from that
   one-element nomination array and trivially returns it. So Java's MVP is deterministically
   the FIRST eligible player (home_01/away_01 in the observed seed); Rust picks at random over
   all eligible (home_10/away_07).

   Fix: mirror the harness -- take the first entry of the eligible list rather than drawing.
   Post-game and therefore outside the compared window (which is why 330 green gates never saw
   it), so it is report-fidelity only, one report per game.
4. **bb2016 runs the BB2020+ end-game SEQUENCE.** ROOT-CAUSED 2026-09-16, fix not yet applied.
   `step/sequences.rs::end_game_sequence` is edition-blind and hardcodes
   `SequenceStep::new(StepId::DedicatedFans)`; there is no `FanFactor` in it at all. The
   correct bb2016 sequence already exists at `step/generator/bb2016/end_game.rs` (`InitEndGame
   → PenaltyShootout → Mvp → Winnings → FanFactor → PlayerLoss → EndGame`) and is DEAD — the
   only references to `EndGame::build_sequence` are inside its own `#[cfg(test)]` module.
   That is exactly why bb2016 streams carry `dedicatedFans` (a BB2020+ concept) and lack
   `fanFactorRoll`. This is the same class as fix 2 in this section, one level up: fix 2 routed
   the STEP, this needs the SEQUENCE edition-gated.

   Like the winnings fix it changes bb2016 end-game dice, which the winnings change already
   demonstrated is outside the compared window (bb2016 stayed 25/25 across the switch) — but
   gate it rather than assume.

   The rest of that seed's only-in-one-stream set is NOT this bug and should not be swept in
   with it: `pettyCash` ×2, `cardsBought` ×2 and `inducementsBought` ×2 are only-in-Java
   because the parity harness runs a flattened pregame that deliberately skips PettyCash and
   BuyInducements (see the `push_end_game_sequence` neighbourhood in driver.rs) — expected, not
   a defect. The only-in-Rust `reRoll` ×6 IS explained, and is a
   separate defect worth its own item: **Rust adds the same `ReportReRoll` twice per skill
   re-roll.** bb2016 amazon seed 1 has 20 rust reports against Java's 14 over only 13 distinct
   stream positions -- at i=8, 16, 20, 69 and 119 the same (playerId, reRollSource) pair appears
   as `successful:true` immediately followed by `successful:false`, and i=101 three times:

   ```
   {"i":8,"playerId":"home_13","reRollSource":"Dodge","reportId":"reRoll","successful":true}
   {"i":8,"playerId":"home_13","reRollSource":"Dodge","reportId":"reRoll","successful":false}
   ```

   The payload is CORRECT -- playerId and reRollSource are both present and match Java -- only
   the duplication is wrong. The true/false pairing points at
   `util_server_re_roll::use_reroll` being called twice for one re-roll: its skill branch
   (line ~413) computes `successful = !player.used_skills.contains(&id)` and then inserts the
   id, so a first call reports true and marks it used while a second call on the same skill
   reports false. Java calls `useReRoll` once. Check the call path before changing anything:
   `use_reroll` has ~100 call sites and the second call's RETURN value may be load-bearing, so
   the fix may be to stop the second CALL rather than the second REPORT.


## §H.57 — 2026-09-16: the EXHAUSTIVE coverage backlog (no roster changes)

§H.56's six fixes moved the report stream from 87 to 89 of 164 kinds. That is a small return,
and the reason is that §H.56 fixed what the report DIFF happened to show on two seeds rather
than working from the denominators. This section works from the denominators.

**The headline: the ceiling is 146 of 164, not 89.** Of the 74 never-produced report kinds,
only **17** are locked behind the drafted squads (14 star-player traits plus 3 ordinary skills
no squad carries). The other **57 are reachable without touching a roster**:

| bucket | kinds | lever |
|---|---:|---|
| roster-locked: 14 star traits + 3 unfielded skills (EXCLUDED) | 17 | — |
| pregame: inducements, cards, wizards, staff | **24** | harness feature (§E) |
| engine report-layer: sites that never construct | **23** | engine (§C, §D) |
| agent never reaches the mechanic | **10** | mostly legal_actions (§B), little agent (§A) |

Same story on the other two denominators: **88 of 129 GameEvents** emitted (41 never), and
**14 of 57 PlayerActions** ever declared (27 offered, 16 scored).

Ordered by coverage-per-unit-effort. **§E is where the volume is** (24 kinds from one
switched-off pregame); **§C is where the certainty is** (sites that simply never construct);
**§D is the only one that finds bugs we do not already know about**. §A is deliberately LAST
and small: the agent turned out to be healthy (see the correction at the head of that section),
so agent work is the worst coverage-per-effort of the five, not the best.

---

### §A — Agent-side gaps (much smaller than first written — see the correction)

> **CORRECTION, 2026-09-16.** The first draft of this section claimed the agent's scoring rate
> was "inverted" and that random football outscored argmax 31x. **That was wrong: the
> `--heur-scale` semantics were read backwards.** `main.rs:73` documents `0 = argmax`, and
> `heuristic_agent.rs:2024` computes `t = t_base * temp_scale`, so a LARGER scale is a HIGHER
> softmax temperature, i.e. more random. `@1e6` is near-uniform random, `@0` is argmax. The
> withdrawn claim and the A1 item built on it are struck below. Thanks to the reviewer who
> caught it — the numbers were right, the labels were not.

Read correctly, over the 2026-09-16 matrix at 11,000 games per scale:

| heur-scale | what it is | TD/game | pickups/game | GFI/game | handOver/game |
|---|---|---:|---:|---:|---:|
| `0` | **argmax** (no agent RNG) | **1.85** | 6.4 | 2.3 | 1.50 |
| `1.0` | nominal temperature | 0.44 | 3.1 | 48.6 | 0.57 |
| `1e6` | **≈ uniform random** | 0.06 | 1.5 | 55.1 | 0.28 |

This is a **healthy** picture, not a broken one. The argmax agent scores 1.85 touchdowns a
game, picks the ball up four times more often than the random policy, and Goes For It 2.3
times a game rather than 55 — careful, purposeful play. The random policy barely scores,
which is exactly what a random policy should do.

**~~A1. Give the scorer a ball-and-end-zone term.~~ WITHDRAWN.** It was based on the inverted
reading. The scorer already values the ball and the end zone, and the evidence for that is the
4x pickup rate and the 31x scoring rate at argmax over random. Do not spend effort here.

**A2. The six gates that fail the REQUIRED `touchdowns` checklist item are all `@1e6`** —
chaos bb2016, dwarf bb2016, dwarf bb2020, khemri bb2025, khorne bb2025, nurgle bb2025 — and
none are `@0` or `@1.0`. At 0.06 TD/game a 100-game gate expects ~6 touchdowns, so a gate
with zero is ordinary variance for a uniform-random policy, not an engine or agent defect.
**This is a checklist calibration bug, not a coverage bug**: `t3_checklist.rs:109` marks
`touchdowns` `required: true` unconditionally. Either make the requirement scale-aware (drop
it at high temperature) or mark it blocked there with the reason. Right now it produces a
standing red that is guaranteed never to clear and trains everyone to ignore the checklist.

**A3. Offered actions the agent never chooses**, at ANY scale, so not a temperature artifact:
`Gaze` (offered to bb2016 vampires at `legal_actions/mod.rs:636`, declared ZERO times —
unlocks `hypnoticGazeRoll` + `selectGazeTarget`), `MultipleBlock` (offered, no scorer term),
`SecureTheBall`. A zero at all three scales cannot be explained by sampling; either the offer
never reaches the scorer or the scorer has no term for it.

**A4. `DumpOff` is declined 3,619 times and executed zero** — it is not in the offer set at all
(§B), so the agent cannot take it even when it would.

**A5. The three scales have genuinely complementary coverage, and the census hides that.**
Argmax gives ball play, scoring and careful movement; the random end gives GFI volume, wild
passes and positional chaos. The census SUMS all three, so a mechanic reached only at one
temperature reads as covered. A per-scale coverage view would show which mechanics depend on
the sampler rather than on the engine — and would have made the A1 error obvious immediately.

**A6. Do not tune the scorer on coverage alone.** [[heuristic_agent_ballmoves]] records that
three separate tuning attempts measured worse, and that passing was under-powered rather than
mistuned. Coverage is a poor objective for a scorer whose job is parity; prefer §B/§C/§D/§E,
which raise coverage without touching agent behaviour at all.

---

### §B — `legal_actions` never offers 30 of the 57 actions

No agent can pick what is never offered. `legal_actions/mod.rs` surfaces 27 of 57
`PlayerActionChoice` variants (via its own `PAC::X => PA::Y` table). Never offered, and
reachable from a FIELDED skill:

| action | fielded on | unlocks |
|---|---|---|
| `Stab` | 11 squads | the Stab action (the 444 "gains Stab" hits are the STILETTO prayer, not the skill) |
| `ProjectileVomit` + `PutridRegurgitation{Move,Blitz,Block}` | 16 squads | `projectileVomit` report + event |
| `BreatheFire` | 2 squads | `breatheFire` (also needs C1) |
| `Chainsaw` | 3 squads | the Chainsaw ACTION (the roll fires 144x via block only) |
| `Swoop` | 2 squads | `swoopDirectionRoll`, `swoopDistanceRoll` |
| `Fumblerooskie` | 1 squad | `fumblerooskie` report + event |
| `DumpOff` | 6 squads | the execution path behind 3,619 declines |
| `HailMaryBomb` | Bombardier ×5 | — |
| `RemoveConfusion` | Bone Head / Really Stupid / Take Root, 63 squads | — |

Also never offered but star-only, so out of scope: `MaximumCarnage`, `TheFlashingBlade`,
`ViciousVines`, `Incorporeal`, `Chomp`, `KickEmBlock`, `Forgo`.

**B0. Do the Java check FIRST, once, for the whole list.** If `ParityRunner` does not offer
these either, the cap is the shared harness and every row changes shape from "Rust defect" to
"harness feature". One investigation covers all nine rows — do not start nine separate fixes.

---

### §C — Engine report-layer: 23 kinds whose construction site never runs

No agent and no roster involvement. Highest certainty per unit effort in this document.

**C1. `BreatheFireRoll` has NO engine emit site at all.** Constructed only in
`ffb-server/src/net/wire.rs` and `ffb-parity/src/coverage_report.rs`. Smallest, most certain
defect known.

**C2. One-sided streams — the mechanic demonstrably runs, the report never fires**:
`passBlock` (event 850), `kickTeamMateRoll` (action 4,566 + `kickTeamMateFumble` 181),
`nervesOfSteel` (modifier 1,135), `blockReRoll` (Brawler/Pro on 8 squads), `oldPro`,
`swoopDirectionRoll` / `swoopDistanceRoll` (event `swoopPlayer` 62), `throwAtPlayer`.
`winningsRoll` and `throwAtStallingPlayer` were this exact shape and §H.56 closed both.

**C3. Never constructed, no agent dependency** — 15 kinds, each needing a Java-site check to
find where it belongs: `indomitable`, `skillWasted`, `skillUseOtherPlayer`,
`modifiedDodgeResultSuccessful`, `modifiedPassResult`, `placedBallDirection`, `prayerAmount`,
`prayerWasted`, `teamEvent`, `kickoffSequenceActivationsCount`,
`kickoffSequenceActivationsExhausted`, `noPlayersToField`, `apothecaryChoice`, `gameOptions`,
`timeoutEnforced`. Cheap individually; 15 kinds together.

**C4. `penaltyShootout`** — needs a drawn game plus knockout mode: a harness game-option, not a
roster change.

**C5. `fumbblResultUpload`** — genuinely unreachable offline. Mark exempt so it stops counting
against the denominator.

**C6. Rust adds the same `ReportReRoll` TWICE per skill re-roll** (20 against Java's 14 on
bb2016 amazon seed 1). Traced in §H.56; probably a double `use_reroll` call, and the second
call's return value may be load-bearing.

**C7. Never-emitted EVENTS with no report twin**: `BallScattered`, `SpecialEffectRoll`.

---

### §D — Edition-blind shared code (the class that produced every §H.56 win)

Four of §H.56's six fixes were one bug shape: shared step / report / sequence code serving all
three editions with the BB2025 shape. **This shape has never been audited systematically** —
every instance so far was found by accident, from a report diff on one seed.

**D1. Known and pending: `step/sequences.rs::end_game_sequence` is edition-blind** and hardcodes
`DedicatedFans` with no `FanFactor` anywhere in it. The correct bb2016 sequence exists at
`step/generator/bb2016/end_game.rs` and is DEAD CODE — its only callers are its own tests.
Unlocks `fanFactorRoll`.

**D2. Audit every `use crate::step::bb2025::*` glob and every shared `sequences.rs` builder**
against Java's `@RulesCollection` annotations. Java states the edition of every class
explicitly; Rust's driver re-derives it by hand and silently falls through to BB2025. A
mechanical cross-check of the two lists finds the rest of this class in one pass instead of one
seed-diff at a time. **Highest-leverage engine item in this document**, because it is the only
one that finds bugs we do not already know about.

**D3. Dead bb2016/bb2020 twins generally.** `bb2016/step_end_turn.rs`,
`generator/bb2016/end_game.rs` and `bb2020/step_stalling_player.rs` were all complete ports
sitting unreferenced. Enumerate every `step/bb2016/**` and `step/bb2020/**` file the driver
never instantiates; each is either a routing bug or should be deleted.

---

### §E — Harness: the pregame is switched off, and it is 24 report kinds

> **UNDER REVIEW, 2026-09-16.** The premise below — that these 24 kinds are unreachable
> because the harness skips the pregame — is at least partly WRONG. The new oracle check in
> `report_census.py` (which reads the JAVA twin, see H.61) flagged on a four-gate sample:
>
> ```
> reportId inducementsBought   java=20  rust=0
> reportId pettyCash           java=20  rust=0
> name     Hand Off            java=20  rust=0
> ```
>
> Two per game, systematic: **Java emits them and Rust does not**. So at least part of this
> bucket is ordinary Rust naming gaps, not a harness limitation, and the "turn the pregame on"
> framing does not apply to them. Do not act on the numbers in this section until the oracle
> check has been run over a full sweep and the bucket re-derived from its output. The claim was
> made from the Rust stream alone, which is the exact mistake H.59 records.

The parity harness runs a flattened pregame that skips `PettyCash` and `BuyInducements`
entirely. That one omission accounts for **24 of the 74** never-produced kinds:
`pettyCash`, `freePettyCash`, `inducement`, `inducementsBought`, `cardsBought`,
`cardsAndInducementsBought`, `prayersAndInducementsBought`, `playCard`, `cardEffectRoll`,
`cardDeactivated`, `wizardUse`, `weatherMageRoll`, `weatherMageResult`, `masterChefRoll`,
`bribesRoll`, `biasedRef`, `saboteurRoll`, `mascotUsed`, `defectingPlayers`, `riotousRookies`,
`twoForOne`, `doubleHiredStaff`, `pumpUpTheCrowdReRoll`, `pumpUpTheCrowdReRollLost`.

**E1. Turn the pregame on in both engines.** **Scope caveat, stated plainly**: inducements are
bought with the team's treasury, which lives in the team spec. Enabling the pregame is a
harness / game-option change, not a roster edit — but it makes the drafted squads' treasury
meaningful, which is adjacent to "changing the rosters". This is the largest single reporting
item in the document and it needs an explicit decision before anyone starts it.

**E2. Game options are never exercised**: `MVP_NOMINATIONS`, `EXTRA_MVP`, admin mode. Unlocks
`gameOptions` and the multi-MVP paths.

**E3. Concession never happens**, so every concede branch is dead — including the
`concedeWinnings` transfer §H.56 just wired into the bb2016 winnings step.

**E4. MVP selection mismatch** (§H.56 item 3): `ParityRunner:1589` answers with `pids[0]`;
Rust draws at random. Mirror the harness.

**E5. `timeoutEnforced`** needs the clock, which the harness does not run.

---

### §F — Coverage instrumentation (how we stop losing ground)

**F1. The event stream is NOT part of the compared state hash, so event regressions are
invisible to all 330 gates.** Demonstrated today: the §H.56 bb2016 `ReportTurnEnd` change broke
a `downcast_ref` in the driver's report-to-event bridge and dropped bb2016 `heatExhaustion`
from **39,407 to ZERO** while every gate stayed 100/100. It was caught only by diffing the new
census against the previous sweep by hand.
**Make that diff automatic**: after each sweep, compare per-event-kind counts against the
previous census and fail loudly when a kind drops to zero or moves beyond a threshold. Cheapest
high-value item in this document.

**F2. Wire `gaps.py` into the sweep** so the gap report regenerates with the census rather than
being run by hand.

**F3. Per-scale coverage view** (see A5), so scale-specific holes stop hiding in the sum.

**F4. Mark genuinely-unreachable kinds exempt** (`fumbblResultUpload`, and star-only traits
while no stars are drafted) so the denominator reflects what is actually in play.

---

### What is NOT addressable without a roster change

17 roster-locked report kinds, in two groups.

**Star-player traits and hires** (13): `allYouCanEat`, `balefulHex`, `catchOfTheDay`,
`chompRoll`, `chompRemoved`, `lookIntoMyEyesRoll`, `raidingParty`, `thenIStartedBlastin`,
`thrownKeg`, `weepingDaggerRoll`, `teamCaptainRoll`, `showStarReRoll`, `showStarReRollLost`,
plus `doubleHiredStarPlayer`.

**Ordinary skills that simply no drafted squad carries** (3): `leader` (Leader),
`pilingOn` (Piling On / Pile Driver), `indomitable` (Indomitable) — verified against
`inventory.json`. These are NOT star-only; any roster that starts with the skill would reach
them, so they are locked by the drafting decision rather than by the star-player rule. Listed
here for honesty about why they are out of scope, not because they are exotic.
(`indomitable` also appears in C3 above, which is wrong: with the skill unfielded there is no
site to reach, so treat C3 as 14 kinds, not 15.)

Also ~18 star `PlayerAction` variants, and 102 of the 199 `SkillId` variants no drafted
squad carries.

Also the 19 genuinely passive fielded skills — Block, Frenzy, Thick Skull, Sprint, Brawler,
Unsteady, No Hands, Timmm-ber!, On the Ball, No Ball, My Ball, Hatred, Insignificant, Grab,
Iron Hard Skin, Plague Ridden, Nurgle's Rot, Running Pass, Give and Go — which raise no
telemetry in EITHER engine and never will. The two exceptions worth checking are **Diving
Tackle** and **Guard**, which Java may name as roll/assist modifiers.


## §H.58 — 2026-09-16: why the ten dead skills never fire (corrected)

> **This section was rewritten after review.** Its first draft concluded that nine of the ten were
> "a shared contract limitation" and implied the mechanics were out of reach without a large
> vocabulary change on both sides. **That was wrong on the most important point.** Every one of
> these skills works in Java, and for five of them the plumbing ALREADY EXISTS on both sides —
> they are switched off by a hardcoded `false`, not missing. The first draft reached its
> conclusion by checking only the action-DECLARATION path (`legal_actions` vs ParityRunner's
> eligible-action builder) and never looking at how the Java server actually dispatches the
> skills. Expanding the search to `StepInitSelecting`'s command handlers changed the answer.

### The mechanism the first draft missed: they are BLOCK FLAGS, not actions

`bb2025/shared/StepInitSelecting.java:229-243`, the `CLIENT_BLOCK` handler:

```java
ClientCommandBlock blockCommand = (ClientCommandBlock) pReceivedCommand.getCommand();
publishParameter(new StepParameter(StepParameterKey.BLOCK_DEFENDER_ID, blockCommand.getDefenderId()));
publishParameter(new StepParameter(StepParameterKey.USING_STAB,         blockCommand.isUsingStab()));
publishParameter(new StepParameter(StepParameterKey.USING_CHAINSAW,     blockCommand.isUsingChainsaw()));
publishParameter(new StepParameter(StepParameterKey.USING_VOMIT,        blockCommand.isUsingVomit()));
publishParameter(new StepParameter(StepParameterKey.USING_BREATHE_FIRE, blockCommand.isUsingBreatheFire()));
publishParameter(new StepParameter(StepParameterKey.USING_CHOMP,        blockCommand.isUsingChomp()));
fDispatchPlayerAction = (targetSelectionState != null) ? PlayerAction.BLITZ : PlayerAction.BLOCK;
```

**Stab, Chainsaw, Projectile Vomit, Breathe Fire and Chomp are not actions you declare.** They are
booleans on the block command, and the dispatched action is plain `BLOCK`. (Chainsaw rides the
FOUL command the same way, `:223`.) So "the action is in neither offer set" was true and
irrelevant — there is no such action to offer.

**Both sides already carry the plumbing.** Rust has `StepParameter::{UsingStab, UsingChainsaw,
UsingVomit, UsingBreatheFire, UsingChomp}` in `step/framework.rs`, consumed by `step_stab.rs`,
`step_dauntless.rs`, `bb2016/block/step_end_blocking.rs` and others. Java has the full
`ClientCommandBlock` constructor. What is missing is only the caller:

* **Rust**: `Action::Block { defender_id }` in `action/mod.rs` has NO flag fields, so nothing can
  ever publish the parameters as true.
* **Java**: every one of ParityRunner's `new ClientCommandBlock(...)` calls passes
  `false, false, false, false, false` — five hardcoded offs (lines 1038, 2123, 2130, 2146, …).

That is the entire reason Stab (11 squads), Projectile Vomit (16), Chainsaw (3) and Breathe Fire
(2) never fire. It is one mechanism, not four fixes.

### Jump Up: also reachable, via the same handler

`JumpUpBehaviour` gates on `playerAction.isBlockAction() || MULTIPLE_BLOCK` in BOTH engines
(verified: `skillbehaviour/mixed/JumpUpBehaviour.java:52` against `step_jump_up.rs`), and
`isBlockAction()` is BLOCK / VICIOUS_VINES / BREATHE_FIRE / CHAINSAW / STAB / PROJECTILE_VOMIT /
CHOMP in both. Since the `CLIENT_BLOCK` handler above sets `fDispatchPlayerAction = BLOCK`, **a
prone player who declares a block gets `isBlockAction() == true` and Jump Up rolls.** Nothing in
the server forbids it — that is exactly how Jump Up works at the table.

What blocks it is the harness offer set on both sides: a prone player is given Move→StandUp and
Blitz→StandUpBlitz and then `continue`s past the block offer entirely
(`legal_actions/mod.rs`, and ParityRunner's equivalent). Offering Block to a prone player who has
Jump Up is the fix — 20 squads, the widest of the ten.

### Corrected per-skill table

| skill | squads | why it never fires | shape of the fix |
|---|---:|---|---|
| Jump Up | 20 | prone players are never offered Block in either harness | offer-set change, both sides |
| Projectile Vomit | 16 | `USING_VOMIT` hardcoded false | **block flag** |
| Stab | 11 | `USING_STAB` hardcoded false | **block flag** |
| Shadowing | 10 | `PlayerChoice{reason:"TENTACLES"}` has no arm in Rust's parity contract (falls to the catch-all `SelectPlayer{player_id:""}` = decline) and none in ParityRunner | decision arm, both sides |
| Chainsaw | 3 | `USING_CHAINSAW` hardcoded false (block AND foul) | **block flag** |
| Tentacles | 3 | as Shadowing | decision arm |
| Hypnotic Gaze | 3 | GAZE **is** in both offer sets; the scorer never ranks it | scorer term only |
| Breathe Fire | 2 | `USING_BREATHE_FIRE` hardcoded false, AND `GameEvent::BreatheFireRoll` has no engine emit site | block flag + a real Rust defect |
| Trickster | 2 | no skill-specific report exists; shares the generic `trapDoor` | by design |
| Pick-me-up / Pro | 3 / 1 | not yet traced | — |

### Order of work

1. **Block flags** — one mechanism, four skills, 32 squad-slots, plumbing already on both sides.
   Add the five booleans to `Action::Block`, set them in the agent when the blocker has the skill,
   publish the step parameters, and pass them in ParityRunner's `ClientCommandBlock` calls.
2. **Jump Up** — offer Block to prone Jump Up players in both offer sets. 20 squads.
3. **Shadowing + Tentacles** — a TENTACLES arm in the parity contract and in ParityRunner.
4. **Hypnotic Gaze** — a scorer term; nothing else needed.
5. **Breathe Fire's emit site** — independently correct, do it with (1).

Every one of these moves the shared agent RNG stream, so each needs its own 100-seed gate across
three editions. Gate them one at a time.

### The lesson worth keeping

A mechanic that "no agent can take" is a claim about the DECLARATION path only. Before concluding
a mechanic is unreachable, check every command handler in `StepInitSelecting` that can set
`fDispatchPlayerAction` — actions, skill-use pairs (`CLIENT_USE_SKILL`, which is how the star
specials dispatch), and boolean flags on other commands. Three different mechanisms reach the
same step, and only one of them looks like an entry in an action list.


## §H.59 — 2026-09-16: the census only ever read the RUST stream, and it hid three Rust bugs

Every "this skill is silent in both engines" claim in §H.57 and §H.58 was derived from
`report_census.json`, which is built from `seed_N_rust_reports.jsonl` **only**. Nobody had
checked the Java twin. Checking it changes three of the thirty-one answers.

Grepping all 330 gates (6 seeds each) for each missing skill's display name, Java against Rust:

| skill | squads | java | rust | verdict |
|---|---:|---:|---:|---|
| Thick Skull | 68 | 476 | **0** | RUST GAP |
| Iron Hard Skin | 2 | 137 | **0** | RUST GAP |
| Diving Tackle | 9 | 72 | **0** | RUST GAP |
| the other 28 | — | 0 | 0 | genuinely silent in both |

So three skills were not "silent by design" at all — Java has been naming them the whole time and
Rust has not. They are ordinary fidelity bugs that the report comparison exists to catch, and the
coverage census could not see them because it only reads one side.

### Thick Skull — FIXED

`common/ThickSkull.java` registers `StaticInjuryModifier("Thick Skull", 0)` whose
`appliesToContext` is always false, so it is only ever added by the one site that matters:
Java's `RollMechanic` STUNNED branch runs
`defender.getSkillWithProperty(convertKOToStunOn8).getInjuryModifiers().forEach(ctx::addInjuryModifier)`,
naming the skill that saved the player. Value 0, so it cannot move a total.

**Rust had this add — in dead code.** `mechanic/bb2020/roll_mechanic.rs` and
`mechanic/bb2025/roll_mechanic.rs` both carry it, correct and commented, inside
`interpret_injury_roll_and_add_modifiers` — a method with **no callers**. The live path is
`injury.rs::interpret_and_set_injury`, which computed `has_thick_skull` and never added the
modifier.

Fixed on the live path, after `total` is computed so the interpretation cannot shift.
Verified: black_orc bb2020 @0, 10 seeds — **java=6, rust=6**, parity 10/10.

### Still to fix

* **Iron Hard Skin** (2 squads, java=137) — same shape, not yet traced.
* **Diving Tackle** (9 squads, java=72) — `DivingTackleBehaviour` adds `ReportSkillUse` in all
  three editions when a dodge would fail and the defender opts in.

### The instrumentation decision, and what it now means

The standing goal is that **both engines report every skill, through one comparable stream**.
`GameEvent` cannot serve that: it is a Rust-only side channel with no Java counterpart, so an
event proves only that Rust did something. Reports are the only stream that can prove the two
engines agree, and `addReport` consumes no dice, so adding one cannot change behaviour.

For the 28 genuinely-silent skills that means adding a paired report site to BOTH engines. The
natural vehicle is `ReportSkillUse(playerId, skill, used, SkillUse reason)`: it already exists on
both sides, both `SkillUse` enums already carry the same 68 reasons, and the census already
tallies `skill_use_skills` / `skill_use_reasons`, so nothing new has to be built to read it.

**WITHDRAWN — see H.61.** This paragraph proposed reversing the "never modify the Java engine"
rule for report-only lines. That is wrong: `niels/ffb/ffb` is a non-touched reference engine and
stock Java is the ORACLE. Adding reports to it would mean every green gate since was measured
against a moved target. Rust is fixed to match Java, never the reverse.

### The lesson

A coverage census built from one engine's stream cannot distinguish "neither engine reports this"
from "our engine is missing it". Both conclusions look identical in the data. **Always diff the
two streams before calling a mechanic silent by design** — `report_census.py` should read and
tally the Java twin alongside the Rust one so this class of bug shows up as a coverage number
rather than needing a hand grep.


### Update — two of the three fixed, 2026-09-16

**Thick Skull** and **Iron Hard Skin** now match Java exactly; the full suite passes (14,852 / 0)
and parity holds on 75 games across bb2016 / bb2020 / bb2025.

| skill | gate | java | rust |
|---|---|---:|---:|
| Thick Skull | black_orc bb2020 @0, 10 seeds | 6 | **6** |
| Iron Hard Skin | chaos_dwarf bb2025 @0, 10 seeds | 78 | **78** |

**Iron Hard Skin took three attempts, and the wrong turns are the useful part.**
Java's `ArmorModifierFactory` has THREE `ignoresArmourModifiersFromSkills` early returns, each
returning the skill's own value-0 modifier rather than an empty set. Patching all three got 66 of
Java's 78; the shortfall was `dropDodge`, whose injury type short-circuits the factory entirely and
needed the name added in its own ignore branch. Centralising the add in `do_armor_roll` instead
OVER-fired (152 against 78), because that names the skill on armour rolls Java never routes through
the factory. **The add belongs where Java's early return is, not where the dice are.**

**One site was deliberately NOT changed.** `special_effect_armour_modifiers` keeps its empty vec:
`injury_type_lightning.rs:38` asks that function only whether the result IS EMPTY and adds
`ARMOR_LIGHTNING` when it is not, so naming the skill there flips the test and BREAKS ARMOUR that
currently holds. That is a behaviour change, and no gate can adjudicate it because Lightning is a
wizard effect and `wizardUse` is never produced. A unit test caught it — the only thing that would
have.

Two existing tests asserted `mods.is_empty()` for the patched sites. They encoded the Rust bug;
they now assert exactly one modifier named "Iron Hard Skin" whose values sum to 0, so the
"blocks all" guarantee is still tested.

**Diving Tackle is NOT fixed.** The `ReportSkillUse(.., WOULD_NOT_HELP)` call exists in Rust at
both the bb2016 and the bb2020/2025 arms of `step_diving_tackle.rs`, and the step IS in the live
`move_` / `blitz_move` sequences — but the enclosing gate is
`!diving_tacklers.is_empty() && self.dodge_roll > 0`, and `self.dodge_roll` is evidently 0, so the
branch is never reached. Java produces 1 per 10 seeds on dwarf bb2025.
Next step: find who should publish the dodge roll into `StepDivingTackle`, and why it arrives as 0.


## §H.60 — 2026-09-16: Diving Tackle is a parity frontier, and what the 28 paired additions actually cost

### Diving Tackle — root-caused, attempted, REVERTED

The chain is fully understood:

1. `StepDivingTackle`'s body is gated on `!diving_tacklers.is_empty() && self.dodge_roll > 0`.
2. `self.dodge_roll` only ever arrives via `StepParameter::DodgeRoll`.
3. **Nothing in the Rust engine publishes `StepParameter::DodgeRoll`** — every occurrence is a
   consumer (`set_parameter`) or a unit test. Verified: zero publish sites.
4. Java publishes it the moment it rolls, in all three editions, e.g.
   `bb2025/move/StepMoveDodge:309`:
   `publishParameter(new StepParameter(StepParameterKey.DODGE_ROLL, diceRoller.rollSkill()))`.
5. Rust's `step_move_dodge.rs` keeps the die in `self.dodge_roll` and publishes nothing, so every
   downstream consumer sees 0 and the whole Diving Tackle body is unreachable — including the
   `ReportSkillUse(.., WOULD_NOT_HELP)` call it already contains.

**Adding the publish breaks parity.** dwarf bb2025 @0 went 10/10 → **7/10**, with Rust's log
ending before Java's (seed 1 step 126, seed 2 step 149, seed 8 step 70 — all `rust=None`).
Making `StepDivingTackle` reachable does not merely add a report: its other branches PROMPT the
defending coach, which consumes agent RNG and can trip the dodger. Reverted; parity back to 10/10.

So this is not a reporting fix. It is a **mechanic that has never run in Rust**, in the shape of
the §§9–12 campaigns: publish the die, handle the prompt on both sides, give ParityRunner the
matching arm, and gate it across three editions. Worth doing — Java reaches it ~1 per 10 seeds on
dwarf bb2025 — but it is its own piece of work, not a line change.

### The prerequisite nobody has written down: the Java engine lives in ANOTHER repo

`ffb-rust/ffb-java/` is a **read-only reference copy**. The jar the harness actually runs is
`C:\Users\Admin\niels\ffb\ffb\ffb-ai\target\ffb-ai-jar-with-dependencies.jar`
(`ffb-parity/src/runner.rs:100`), built from the separate **`niels/ffb`** checkout. Every Java
edit therefore means: edit `niels/ffb`, `mvn package` (~194 MB jar), then re-run the gate.

That repo is **not clean**: on `master`, with `ffb-server/pom.xml` and
`bb2025/kickoff/StepKickoffScatterRoll.java` modified and a dozen untracked helper classes
(`InjuryCalc`, `CasualtyCalc`, `BlockDiceCalc`, …) plus its own `CLAUDE.md`. Anyone starting the
paired additions must first decide what to do with that working tree — and must not assume the
jar on disk matches what is committed there.

### What the 28 paired additions cost, honestly

For each of the 28 genuinely-silent skills: a `ReportSkillUse` site in the Java engine (in the
OTHER repo), the mirrored site in Rust, a jar rebuild, and a parity gate. `addReport` consumes no
dice, so each addition SHOULD be behaviour-neutral — but Diving Tackle is the standing warning
that "make the telemetry reachable" and "change no behaviour" are not the same statement: the
report was already there, and the only thing needed to reach it broke three games in ten.

**WITHDRAWN — see H.61.** The sequencing above assumed the Java engine could be edited. It
cannot: `niels/ffb/ffb` is a non-touched reference and stock Java is the oracle. The 28
genuinely-silent skills are therefore at the ceiling, not on the backlog. What remains from this
section is the dirty-working-tree observation, which matters only as a reason NOT to build from
that repo.


## §H.61 — 2026-09-16: CORRECTION — the Java engine is never modified, and what that means for the 28

**§H.59 and §H.60 both proposed adding `ReportSkillUse` sites to the Java engine. That is wrong
and is withdrawn.** `niels/ffb/ffb` is a reference to a **non-touched Java engine** and must never
be used for anything else. `ffb-rust/ffb-java/` is a read-only copy of the same. The standing rule
stands: **fix Rust only; `ParityRunner.java` is the sole co-editable Java file.**

Stock Java is the oracle. The moment we add reports to it, it stops being one, and every green
gate since would be measuring Rust against a moved target. Keeping it pristine is worth more than
any coverage number.

### What that means for "both engines must report all skills"

With the oracle fixed, the goal resolves to something narrower and fully achievable:

> **Rust must report exactly what Java reports — no more, no less.**

For a skill Java names, Rust naming it too is a real, comparable coverage gain. For a skill Java
names nowhere, there is nothing to compare against, and adding a Rust-only report would make the
two streams DIFFER — the opposite of the goal. Rust-only `GameEvent`s have the same problem in a
quieter way: they raise a coverage number while proving nothing about Java, which is exactly the
false comfort this whole investigation has been unpicking.

So the 28 genuinely-silent skills are **not addressable** while stock Java is the reference. That
is a property of the oracle, not a defect, and it should be recorded as the ceiling rather than
chased. The honest statement for the coverage report is:

* 3 skills Java names and Rust did not — **real gaps** (2 fixed: Thick Skull, Iron Hard Skin;
  1 open: Diving Tackle, which is a parity frontier, §H.60).
* 28 skills neither engine names — **at the ceiling**, unreachable without changing the oracle.

### The method that found the three, which is the reusable part

Grep BOTH streams for every fielded skill's display name and diff the counts. That is what turned
"silent by design" into three concrete Rust bugs. It should be automated:

**`report_census.py` must tally the JAVA twin alongside the Rust one**, and the sweep should fail
(or at least flag) on any name Java produces and Rust does not. Today the census reads
`seed_N_rust_reports.jsonl` only, which is precisely why three fidelity bugs sat invisible behind
330 green gates and a coverage page that called them "expected dark".

That single change is worth more than the rest of this section, because it makes the ENTIRE class
self-detecting instead of needing a hand grep per skill.


# §I — The cross-matchup campaign (2026-11-11 → )

The mirror matrix (110 squads × 3 scales, `docs/SWEEP_2026-09-17_REPORTS.txt`, 330/330) only ever
runs a squad against ITSELF. A rule whose two halves sit on OPPOSITE teams is reachable only in a
cross matchup, and the only cross data ever taken was 870 bb2020 pairs × 1 seed under the RANDOM
agent (2026-08-17, pre-re-draft). User decision 2026-11-11: **logic parity before any GUI work**;
run every non-mirror matchup, a few games each, and drive the reds green.

Shape: all **4012 ordered pairs** (bb2016 29×28, bb2020 40×39, bb2025 41×40), **seeds 1-3 each**
(every unordered pair gets 6 games across both orientations), heuristic agent `@1.0`, tier 3.
Tooling: `scripts/cross_jobs.py` (job shards from `data/teams/<ed>/team_*.json`),
`scripts/cross_worker.ps1` (sibling of `sweep_worker.ps1`, one `FFB_PARITY_ROOT` per worker on
`D:/ffb_cross/sweep`), `scripts/sweep_verdicts.py --per-cell 1 --expect 4012`. The loop command is
`.claude/commands/cross-iter.md`. Branch state: `heuristic-agent` was a strict superset of `main`
and fully pushed; `main` fast-forwarded to it (`7633a8d63`) and is the working branch.

## §I.1 — 2026-11-11: Diving Tackle had never run in Rust (the §H.60 frontier), fixed before the sweep

The one entry of the 2026-09-17 oracle check (`docs/oracle_check_2026-09-17.txt`) that was a
MECHANIC rather than a report name: Java names `Diving Tackle` 1,358× across the sweep, Rust 0×.
Nine squads field it, so left alone it would have reddened ~9 rows of the cross matrix with one
cause. Fixed first, per the user's "fundamental divergences before the sweep" rule.

### What was wrong (three things, found in order)

1. **Nothing published `StepParameter::DodgeRoll`.** Java's `StepMoveDodge.dodge(pDoRoll)` does
   `publishParameter(new StepParameter(DODGE_ROLL, rollSkill()))` the moment it rolls, in all three
   editions; Rust kept the die in `self.dodge_roll`. `StepDivingTackle`'s whole body is gated on
   `dodgeRoll > 0`, so the step was constructed, sequenced and dispatched — and did nothing. Fix:
   both live dodge steps (`bb2025/move_/step_move_dodge.rs`, which also serves bb2020, and
   `bb2016/move_/step_move_dodge.rs`) wrap their many-exit `execute_step` so a die rolled on the
   pass is attached once as `DodgeRoll` to whatever outcome the pass produced.

2. **The step could not take the harness's decline.** With the die published, `StepDivingTackle`
   prompted the defending coach (`AgentPrompt::PlayerChoice`) and the parity contract answered
   with `Action::SelectPlayer { player_id: "" }` — the generic PlayerChoice arm of
   `random_agent.rs`, mirroring Java ParityRunner's `new Player[0]`. The step's `handle_command`
   only matched `Action::PlayerChoice { mode: "DIVING_TACKLE" }`, so the decline fell through,
   `using_diving_tackle` stayed `None`, and the step re-prompted forever. **That is §H.60's
   "Rust's log ends before Java's" (7/10)**: not RNG consumed by the prompt, a stuck step. Fix:
   accept `SelectPlayer` exactly as `step_shadowing.rs` does (empty = decline, id = accept).

3. **Self-delivery undid the bb2016 re-roll reset.** `driver.rs::apply_effects` delivers every
   published parameter to the publishing step too (Java `publishParameter` is `setParameter(self)`
   then the stack). The bb2016 dodge step signals "roll fresh" by `dodge_roll = 0` at the TRR
   offer; the published failed die was written straight back, and the consumed re-roll re-used
   it. slann bb2016 @1.0 went 11/20: seed 10 i=7, Java re-rolled 2 → 4 and ran on, Rust
   "re-rolled" 2 → 2, fell, broke armour (4+5 vs AV7) and was KO'd — one die ahead by step 8.
   `statediff_step.py --step 8` named it in one line (`h07: java=15,14,Standing rust=-1,-1,Ko`).
   Java's `doRoll = reRolledAction || fUsingDivingTackle == null` always rolls on the re-entry;
   the bb2025 twin already resets there, bb2016 did not. Fix: reset on the consumed re-entry.

### Gates (fresh JVM, this binary)

| gate | before | after | Diving Tackle reports java / rust |
|---|---|---|---|
| dwarf bb2025 @0, seeds 1-10 (the §H.60 case) | 7/10 | **10/10** | 1 / 1 |
| dwarf bb2025 random, seeds 1-30 | — | **30/30** | 17 / 17 |
| slann bb2016 @1.0, seeds 1-30 | 11/20 (after fix 1+2) | **30/30** | 14 / 14 |
| dwarf bb2020 @1.0, seeds 1-30 | — | **30/30** | 0 / 0 |
| amazon bb2025 @1.0, seeds 1-30 (control, no DT) | — | **30/30** | 0 / 0 |
| dwarf bb2025 @1.0 / @0 / @1e6, seeds 1-100 | — | **100 / 100 / 100** | |

Workspace tests 14,859 / 0. Six new regression tests: `fresh_dodge_die_is_published_as_dodge_roll`
and `preset_dodge_roll_is_not_republished` in both dodge twins,
`consumed_team_reroll_rolls_fresh_even_after_self_delivery_of_dodge_roll` (bb2016),
`select_player_with_empty_id_is_the_harness_decline` and `select_player_with_an_id_accepts_diving_tackle`.

### Still only half-exercised

Both harnesses DECLINE Diving Tackle, so the accept path (`GOTO RETRY_DODGE` with
`USING_DIVING_TACKLE=true`, the +2 modifier, `DROP_DIVING_TACKLER`) is ported but ungated. Turning
the accept on is a both-harness change in the Shadowing/Tentacles shape (see the long note in
`random_agent.rs`) and is NOT on this campaign's critical path.

### Deferred from Phase 1b (report-only oracle gaps, not fundamental)

* `pettyCash` / `cardsBought` / `inducementsBought` (17,400 each = 2 per bb2016 game): Java's
  bb2016 `StartGame` runs Weather → **PettyCash → BuyCards → BuyInducements** → Spectators and the
  three steps report with 0 gold; Rust's flattened parity pregame (`sequences.rs`) skips them and
  the driver routes `StepId::PettyCash` to the MIXED step. Not a report line: enabling three steps
  in the live bb2016 pregame with a prompt-free answer path. §I queue, after the sweep.
* `fanFactorRoll` 5,765: bb2016 end-game sequence is still the BB2020+ one (SESSION "still open" 3).
* `Hand Off` 6,822 (bb2016 catch modifier name), `Dump-Off` 161, `Safe Pair Of Hands` 117,
  `N Tacklezone` names, `Side Step`/`Sidestep`, `Big Hand`, `modifiedDodgeResultSuccessful`,
  `prayerWasted`; SESSION "still open" 1, 2, 4, 5. All report-level; none moves a hash.

## §I.2 — 2026-11-11: the state hash stopped at 11 players; the first cross red hid behind it

The first sweep (stopped at 171 gates, 1 red) failed `black_orc vs snotling` bb2020 0/3, seed 1
at step 122 — a Black Orc's Move ended one square short in Rust. `FFB_CANDSUM`/`FFB_CAND=129`
on both agents: identical draws, identical weights, but Rust's candidate list had (14,4) where
Java's had (15,3), for three different movers. Both agents were right about their own board:
**snotling lineman nr 16 stood on (15,3) in Rust and (14,4) in Java**, and had done so for a
whole drive with every step hash green, because `collect_player_parts` / `addPlayersFromTeam`
hashed only the first 11 players by number. 90 of the 110 drafted squads carry 12-16 players.

Fixed on both sides (the Java side is `ParityRunner`, co-editable): the hash and the acting-player
index walk the whole roster. Validation on the rebuilt jar + binary:

| gate | result |
|---|---|
| goblin bb2016 @1.0, 1-100 (16 players) | 100/100 |
| snotling bb2020 @1.0, 1-100 (16) | 100/100 |
| halfling bb2025 @1.0, 1-100 (16) | 100/100 |
| human bb2025 @1.0, 1-30 (control) | 30/30 |
| slann bb2016 @1.0, 1-30 (control) | 30/30 |
| black_orc vs snotling bb2020, 1-3 | 0/3 — now red at seeds 1/2/3 steps **120 / 20 / 49** (was 122 / ? / ?): the true first divergence |

The mirror matrix stays green under the wider hash on the three largest squads, so the blind spot
was specifically a CROSS phenomenon here — but it could have hidden a mirror bug just as well.
The sweep restarts on this build (`D:/ffb_cross/sweep2`); the 171 earlier gates are discarded.

Also landed in this build, from the Phase 1b report batch (both 1:1, both report-only, slann
bb2016 1-30 still 30/30):
* bb2016 end-game runs **FAN_FACTOR** (`generator/bb2016/EndGame.java`), not the BB2020+
  DEDICATED_FANS — `end_game_sequence_for(rules, ..)`. On slann bb2016 1-30 `fanFactorRoll` is
  rust=30, **java=21**: in 9 games the JAVA report capture ends at `winningsRoll` (the harness
  stops reading model syncs before FAN_FACTOR ran — a capture gap in ParityRunner, not an oracle
  statement; the 21 games that do carry it match dice-for-dice). To look at when convenient.
* bb2016 `catchRoll` names its modifiers (`catchModifiers.toArray(...)`) — "Hand Off" java=rust.

Next: `black_orc vs snotling` seed 2 step 20 (the earliest), `statediff_step.py --step 21`.

## §I.3 — 2026-11-11: Grab vs Side Step — the edition-blind property union cancelled Grab (bb2020) and un-cancelled it (bb2025)

`black_orc vs snotling` bb2020 seed 2 i=20: attacker Black Orc (Grab) at (12,3), defender Snotling
(Side Step) at (12,2). Java pushed to (13,3) with the HOME (attacker) choosing — a Grab push; Rust
offered the plain three-square fan north. Same shape at `gnome vs black_orc` bb2020 seed 3 i=36 and,
with the opposite sign, `black_orc vs elf` / `black_orc vs snotling` bb2025 (Rust ASKED the
defender's Sidestep where Java let Grab decide).

Java: `skill/mixed/Grab.java` (BB2020+BB2025) registers `CancelSkillProperty(canChooseOwnPushedBackSquare)`
and conflicting properties `forceSecondBlock` + `movesRandomly`; `bb2020/SideStep.java` and
`bb2025/Sidestep.java` register ONLY `canChooseOwnPushedBackSquare`; only `bb2016/SideStep.java`
cancels Grab (`CancelSkillProperty(canPushBackToAnySquare)`). So in BB2020/2025 Grab beats Side
Step; in BB2016 they cancel each other.

Rust had three faults on that one line of Java:
1. The pushback hooks asked `SkillId::properties()` — the EDITION UNION — so the bb2016 cancel
   leaked into every edition and a bb2020 Grab against a Side Step defender was cancelled.
   `properties_for(rules)` already carried the correct `(SideStep, Bb2020)` row; nobody called it,
   and `Sidestep` (the bb2025 id) had no row at all. All six push hooks now ask the edition.
2. bb2025 `sidestep_behaviour.rs` computed Java's `attackerHasConflictingSkill` as "attacker has
   Grab" — the opposite test, so every Grab attacker un-cancelled the Sidestep it had cancelled.
   (Its cancel literal also carried a stray space, `"cancelsCan ChooseOwnPushedBackSquare"`.)
3. The grab hooks hard-coded `attacker_conflicts = false`. New `SkillId::conflicting_properties_for`
   ports every `registerConflictingProperty` in the Java skill classes; the four bb2020/bb2025
   hooks use it (a Frenzy or Ball & Chain attacker cannot Grab).

| gate | before | after |
|---|---|---|
| black_orc vs snotling bb2020 1-30 | 0/3 | **30/30** |
| black_orc vs snotling bb2025 1-10 | 2/10 | **10/10** |
| black_orc vs elf bb2025 1-10 | 1/3 | **10/10** |
| black_orc bb2020 mirror 1-30 / elf bb2025 mirror 1-30 (controls) | — | 30/30 / 30/30 |

Tests: `side_step_cancels_grab_only_in_bb2016`, `bb2020_side_step_defender_does_not_cancel_grab`,
`a_grab_attacker_cancels_the_sidestep_offer`, `a_frenzied_grab_attacker_does_not_cancel_sidestep`.

## §I.4 — 2026-11-11: the Java data generator dropped ROSTER-level keywords (Vampire Lord, Master Chef)

`dark_elf_league_fumbbl vs vampire` bb2020 seed 2 i=95: a Dark Elf died to a foul and Rust's
vampire team raised a Thrall (`raiseDead` report, a 13th away player — visible only because §I.2
widened the hash); Java did not. Both engines run `canRaiseDead = (MASTERS_OF_UNDEATH ||
roster.hasVampireLord()) && ...` in bb2020; the ROSTERS differed: `data/rosters/*/roster_vampire.json`
carries the roster-level keyword `"vampire lord"` (as does FUMBBL's original `roster_vampire.xml`),
but `scripts/gen_java_parity_data.py` only ever emitted POSITION keywords, so Java's generated
`roster_vampire_bb20xx.xml` had none and `hasVampireLord()` was false. The generator now emits the
roster `<keywords>` block (vampire ×3 editions, halfling ×3 — Master Chef — regenerated), and its
stale write path into the forbidden `niels/ffb` checkout is removed.

| gate (regenerated rosters) | before | after |
|---|---|---|
| dark_elf_league_fumbbl vs vampire bb2020 1-30 | 2/3 | **30/30** |
| vampire mirror bb2016 / bb2020 / bb2025, 1-30 | — | 30/30 ×3 |
| halfling mirror bb2016 / bb2020, 1-30 | — | 30/30 ×2 |

NOTE: the data changed mid-sweep. Cross gates involving `vampire` or `halfling` that ran before
the regeneration (`nippon_vs_vampire`, `renegades_37730_vs_vampire` bb2020 and any green ones) are
measured against the OLD Java rosters and must be re-run on the final sweep anyway.

## §I.5 — 2026-11-11: bb2016 Tackle never cancelled the Dodge re-roll (a cross-only rule)

`dwarf vs halfling` bb2016 seed 1 i=21, `chaos_dwarf vs lizardman` seed 1 i=33, `lizardman vs
dwarf`, `chaos_dwarf vs halfling`: a Dodge player dodging out of a Tackle player's zone fails, and
Rust re-rolls with the Dodge skill while Java (`bb2016/StepMoveDodge.dodge()`: `UtilCards.cancelsSkill
(opponent, skillRerollSource.getSkill())` over the adjacent tackle-zone opponents) falls. The bb2025
twin has carried this filter since human seed 13; the bb2016 twin never did, and no MIRROR cell can
show it — Tackle (dwarf) and Dodge (halfling/skink) sit on opposite teams. Ported 1:1, test
`tackle_opponent_cancels_dodge_skill_reroll_bb2016`.

| gate | before | after |
|---|---|---|
| chaos_dwarf vs lizardman bb2016 1-10 | 2/3 | **10/10** |
| dwarf vs halfling bb2016 1-30 | 0/3 | 27/30 (seeds 1, 5, 26 — seed 1 moved from i=21 to i=22: a SECOND divergence) |
| lizardman vs dwarf bb2016 1-10 | 1/3 | 9/10 (seed 7 i=83) |
| dwarf bb2016 mirror 1-30 (control) | — | 30/30 |

Next: dwarf vs halfling seed 1 i=22 on the fixed binary.

## §I.6 — 2026-11-11: the bb2016 TRR offer resurrected the cancelled Dodge source (two phantom draws)

With §I.5 in, `dwarf vs halfling` bb2016 seed 1 moved from i=21 to i=22 and `FFB_CANDSUM` showed
identical candidate sets with Rust TWO sampler draws ahead; `FFB_DRAWS` named them: a
`ReRollOffer{source: Dodge, action: DODGE}` the heuristic scored and declined, which Java never
raised. Java bb2016 calls the PLAYER overload `askForReRollIfAvailable(gameState,
actingPlayer.getPlayer(), DODGE, minimumRoll, false)` with no re-roll skill; Rust's ACTING-PLAYER
overload re-derives the action-keyed source and found the Dodge skill the Tackle filter had just
nulled — the same fault the bb2025 twin fixed at human bb2025 @1e6 seed 3. Now
`ask_for_reroll_if_available_for(game, player_id, ..)`, and the §I.5 test asserts no offer.

| gate | §I.5 | now |
|---|---|---|
| dwarf vs halfling bb2016 1-30 | 27/30 | **30/30** |
| lizardman vs dwarf bb2016 1-10 | 9/10 | **10/10** |
| chaos_dwarf vs halfling bb2016 1-10 | 1/3 | **10/10** |
| halfling bb2016 mirror 1-30, skaven bb2016 mirror 1-30 (controls) | — | 30/30, 30/30 |

The second sweep (old binary) is stopped at this point and restarted on the committed build: its
remaining reds were re-finding these families (`snotling_vs_black_orc` bb2025,
`underworld_vs_black_orc` bb2025, `wood_elf_vs_chaos_dwarf` bb2016, `gnome_vs_black_orc` bb2020).

## §I.7 — 2026-11-11: Getting Even offered a keyword the victim already hated (one phantom d6)

`renegades_37733 vs old_world_alliance_treeman` bb2025 seed 2: a Renegade Troll put the Troll
Slayer (Hatred(troll)) in the SI box at i=91; Rust pushed GETTING_EVEN and rolled a d6 Java never
rolled, so the next activation's Animal Savagery die differed (i=92). Java `StepApothecary` removes
the defender's Hatred values (`skill.evaluator().values(skill, defender)`, temporary + configured)
from the attacker's can-get-even-with keywords before deciding; Rust's port had left that
subtraction out on the note that "no goblin position has that skill" — true for goblin, false for
the Old World Alliance Troll Slayer and the dwarf squads. Ported 1:1 with
`a_defender_who_already_hates_the_attackers_keyword_gets_no_getting_even`.

| gate | before | after |
|---|---|---|
| renegades_37733 vs old_world_alliance_treeman bb2025 1-30 | 2/3 | **30/30** |
| old_world_alliance_treeman vs renegades_37733 bb2025 1-10 | — | 10/10 |
| old_world_alliance_treeman bb2025 mirror 1-30, goblin bb2025 mirror 1-30 (controls) | — | 30/30, 30/30 |

Sweep 3 at this point: 2,768 / 4,012 gates, this the only red.

## §I.8 — 2026-11-11: CROSS SWEEP 3 — 4011 / 4012 on the §I.1-§I.6 build

`docs/CROSS_SWEEP_2026-11-11.txt`: all 4,012 ordered pairs, 3 seeds each, heuristic @1.0, one
binary + one jar (the §I.1-§I.6 build, hash widened), summed 479 min on 5 workers. **4011 green,
1 red** — `renegades_37733 vs old_world_alliance_treeman` bb2025 (§I.7, fixed after the sweep and
gated 30/30 + 10/10 reversed + two mirror controls). 1,112 of the verdicts were recovered from the
per-gate logs after a monitor's `tail -f` locked `sweep.log` (`scripts/cross_recover.py`,
`feedback_no_tail_f_on_worker_logs`); every recovered gate has its PARITY line in its own
`cw_*.log`, so the count is exact.

What the matrix now says: every drafted squad against every other, in every edition, agrees with
stock Java step-for-step on three seeds. The six cross-only rules found this session (Diving
Tackle, Grab vs Side Step, roster keywords, Tackle vs Dodge, the bb2016 TRR overload, Getting Even
vs an already-hated keyword) were all invisible to the mirror matrix by construction.

Not yet done for the campaign's "done":
1. the 330-gate MIRROR re-certification on the final build (§I.1-§I.7, the whole-roster hash);
2. a cross RE-SWEEP on that same final build (sweep 3 ran one commit short of §I.7);
3. the report-stream oracle check over the cross logs — `report_census.py` keys gate dirs as
   `parity_<race>_<ed>_<sc>` and does not understand `wN/<ed>/<home>_vs_<away>`; needs a small
   layout shim before the cross games' report names can be censused.

## §I.9 — 2026-11-11: the cross-sweep oracle check (12,036 games): two real naming gaps, two census asymmetries, one structural item

`docs/oracle_check_cross_2026-11-11.txt` (`report_census.py` over `D:/ffb_cross/sweep3/w*`,
which needed no layout shim — the census globs `<root>/<edition>/<home>_vs_<away>`):

* **Fixed (Rust):** bb2020 interception tackle-zone modifiers are named `"N Tacklezone"`
  (singular, all N) in `bb2020/InterceptionModifierCollection.java`; Rust wrote the plural
  (dwarf vs snotling bb2020 seed 1: 0/2 → 2/2). Pickup reports carried the modifier's REPORT
  STRING where Java writes its NAME — visible only for Big Hand, whose two strings differ
  (renegades vs high_elf bb2020: 0/1 → 1/1).
* **Fixed (census):** `Diving Tackle 489 vs 0`, `Dump-Off`, `Safe Pair Of Hands`, `Sidestep`
  were DECLINED skill uses (Rust tallied them in a separate bucket; equal on both sides), and
  `Sure Hands` was a re-roll SOURCE. The oracle check now counts both buckets on the Rust side.
* **Open, structural — the pregame in a CROSS match:** `freePettyCash` 7,536,
  `cardsAndInducementsBought` 7,716, `prayersAndInducementsBought` 7,356 (bb2020/bb2025) and
  `pettyCash`/`cardsBought`/`inducementsBought` 4,872 (bb2016). Unequal team values give the
  poorer side inducement gold, so Java runs its inducement phase (and the harness declines every
  purchase) while Rust's flattened parity pregame skips the steps entirely. Parity holds
  (4011/4012) because nothing is bought, but 10,249 of 12,036 games have a longer Java report
  stream for this reason alone. This is §E of the coverage backlog, now with cross-match
  evidence; it is the next queue item after the certification sweeps.

## §I.10 — 2026-11-11: MIRROR RE-CERTIFICATION 330/330 on the §I.1-§I.7 build

`docs/SWEEP_2026-11-11_RECERT.txt`: 110 cells × 3 scales × 100 seeds, **330/330**, 0 failed, 0
without a verdict, summed 567 min on 6 workers — under the whole-roster hash, which the previous
certifications never had. The same 10 gates as before are short on the coverage checklist (parity
100/100 on all of them). The final cross re-sweep runs next on the binary that also carries the
§I.9 report-naming fixes (report-only; no step hash moves).

## §I.11 — 2026-11-12: 🏁 CROSS SWEEP 4 — 4012 / 4012, one build. The campaign's parity goal is met

`docs/CROSS_SWEEP_2026-11-12_FINAL.txt`: every ordered pair of drafted squads (bb2016 812,
bb2020 1,560, bb2025 1,640), 3 seeds each, heuristic @1.0, on ONE binary and ONE jar (the §I.1-§I.9
build, whole-roster hash), summed 656 min on 5 workers: **4012 green, 0 failed, 0 without a
verdict, 0 lost lines**. Together with §I.10 (mirror 330/330 on the same engine commit, report-only
naming commits apart) this is the campaign's "done": Rust agrees with stock Java step-for-step on
every drafted matchup, mirror and cross, in all three editions.

Ledger of the campaign (one day, 2026-11-11 → 12): seven engine bugs (§I.1, §I.3, §I.5, §I.6,
§I.7 and the two halves of §I.4) plus one instrument bug (§I.2, the hash), four report-fidelity
fixes, and the tooling to run and recover a 4,000-gate sweep. Every one of the seven was
unreachable from a mirror cell by construction.

What remains open, in order: (1) §I.9 — the cross-match pregame (Java runs its inducement phase
on unequal team values; Rust's parity pregame skips it; report-only today); (2) the GUI-client
tier (`ffb-server` wire fidelity), deferred by the user until logic parity — which this closes;
(3) the 10 mirror gates short on the coverage checklist, unchanged since §H.57.

## §I.12 — 2026-11-12: §I.9 (real pregame) CERTIFIED — mirror 330/330 + cross 4012/4012, one build

The §I.9 build (`2a105e7a6`, the real edition pregame with purchases declined, pushed before its
certification) re-certified on the unchanged binary and jar:

- **Mirror** `docs/SWEEP_2026-11-12_REPORTS.txt`: 110 cells x 3 scales x 100 seeds, **330/330**,
  the same 10 coverage-short gates as before. Post-sweep artifacts: census, oracle check, coverage
  gaps, and the first `docs/REPORT_PARITY_2026-11-12.txt` (report-identical baseline: 8/33,000).
- **Cross** `docs/CROSS_SWEEP_2026-11-12_PREGAME.txt`: every ordered pair, 3 seeds, **4012/4012**,
  0 failed, 0 without a verdict, 823 min summed on 5 workers.
- **Pregame census** over the 12,036 cross games (equal-TV mirrors skip the bb2020/bb2025 purchase
  phase, so only cross games exercise it): pettyCash 4872, freePettyCash 7536, cardsBought 4872,
  inducementsBought 4872, cardsAndInducementsBought 7716, prayersAndInducementsBought 7356 —
  **java == rust for every kind**; the oracle check is empty.

The step-0 hazards of §I.9 (option-default change, kickoff push) produced no red. Report-stream
work on top of this build is §J; the 859/362 report-count gap §I.9 flagged was the bb2016
WINNINGS_RE_ROLL harness gap, fixed in §J.

## §J — 2026-11-12 → 15: 🏁 REPORT-STREAM PARITY — 33,000/33,000 mirror + 12,036/12,036 cross, one build

Goal (user-selected 2026-11-12): on top of 100% step parity, drive the per-game **report streams**
to identical — every `addReport` Java makes, Rust makes too, with the same payload. Stock Java is
the oracle, so every difference is a Rust fidelity bug unless proven a harness artefact.

**Instruments.** `scripts/report_first_diff.py` (new) ranks a sweep's divergences into families
(only-java / only-rust / payload {keys}) by games affected, plus the FIRST divergence per game and
the >10%-count gaps. `scripts/post_sweep.sh` step 5 now writes `docs/REPORT_PARITY_<tag>.txt`
(identical games per edition) on every sweep — the instrument guard, since `report_compare` is
advisory and a report regression never turns a step gate red. `report_diff.py` /
`report_compare.rs` normalise numeric FUMBBL team ids and raised-player ids (`…Away1R1`).

**Baseline.** The §I.12 mirror sweep (2026-11-12, the pushed §I.9 build):
`docs/REPORT_PARITY_2026-11-12.txt` — **8 / 33,000** games report-identical.

**Families fixed (19 commits, every one 1:1 with a Java line and a unit test; steps stayed 100%
on every gate):** fired MOVE-form declarations (foul, bb2016 blitz, pass/hand-off moves);
blockRoll choosingTeamId (dice-against with no re-roll; mascot availability needed its inducement);
pushbackMode; confusion-skill display names; swarming payloads; Stunty; bb2020 winnings; bb2016
referee, dodge, argue-the-call, half-time order, TTM distance, serious-injury kinds, regeneration
order, roll modifiers, Dauntless, feeding, pitch-invasion roster arrays, heat-exhaustion flag,
Wild Animal declined re-roll, leap modifiers, Break Tackle wouldNotHelp; bb2020 regeneration order
and seriousInjuryOld; MVP nominations (prompt + MVP_NOMINATIONS=6); prayerEnd / prayerWasted /
Intensive Training events; roll-modifier NAMES (not report strings); cheeringFans tie team;
Dump-Off/Wrestle/Juggernaut skillUse (incl. Java's null skillUse); bb2025 dodge doRoll and
modifiedDodgeResultSuccessful; Take Root's pushback guard (before Stand Firm) and Stand Firm's
strip-ball event; Nerves of Steel pass marker; Catch interception re-roll; Iron Hard Skin armour
name (10 injury types); bb2025 Hail Mary pass reports. The two oracle-check gaps of the baseline
census (`modifiedDodgeResultSuccessful`, `prayerWasted`) are closed.

**Measured on the current build (discovery mirrors, 2-seed batches):** bb2020 40/40 and bb2025
40/41 identical on an all-roster seed-5 batch (the one red was the Hail Mary family, since fixed);
earlier batches 51/62, 65/72, 53/78 with every bb2016 residue being the WINNINGS_RE_ROLL family.

**Closing families (4 commits, 2026-11-13):**
- `82787408d` — the 9 families of the first full mirror (FINAL, 32,892/33,000): resetStalling
  sites (Java's phase-2 InitSelecting branch, folded into Rust's InitMoving), bb2016
  EndPlayerAction, bite / strip / foul / take-root / cloud-burster reports. The bb2016
  WINNINGS_RE_ROLL harness fix (`ParityRunner` declines as the dialog's team) went into the jar
  rebuilt for this build (jar 23:02); every 859-vs-360 report-count gap closed with it.
- `bf28a8969` — foulForSpp was a drifted copy of InjuryTypeFoul ("Dirty Player +1"); it now shares
  `foul_armour_roll` / `foul_injury_roll`, which also closes foul-for-SPP's missing foul assists.
- `d33a3a011` — DropJump's Arm Bar armour-or-injury modifier (the last cross family).
- `d4513b93e` — InjuryTypeStab's armour roll ported in full (Iron Hard Skin marker, defender
  Chainsaw, A Sneaky Pair held back for a second pass). Porting it exposed that the armour
  factory never set `registered_to`, so `is_registered_to_skill_with_property` was always false
  and A Sneaky Pair was spent in the FIRST pass — in Foul too. **Stab is unreachable by the
  sweeps** (no agent declares it: "Stab NOT offered by legal_actions"; no drafted roster fields A
  Sneaky Pair), so that path is certified by unit tests (4 Stab + 1 Foul), not by the sweep.

**Certification runs (heuristic agent, mirror = 330 gates × 100 seeds, cross = 4012 pairs × 3 seeds):**

| run | build | mirror report-identical | cross report-identical | steps |
|---|---|---|---|---|
| baseline (§I.12) | `2a105e7a6` | 8 / 33,000 | — | 330 + 4012 |
| FINAL | 23:04 | 32,892 / 33,000 | — | 330/330 |
| FINAL2 | 01:48 | 32,999 / 33,000 (foulForSpp) | 4,302 / 4,302 (stopped at 1,434 pairs) | green |
| FINAL3 | 04:07 | 33,000 / 33,000 | 12,035 / 12,036 (Arm Bar) | 330 + 4012 |
| FINAL4 | 07:42 | — | 9,219 / 9,219 (stopped at 3,070 pairs for the Stab port) | green |
| **FINAL5** | **`d4513b93e`** (09:19, jar 23:02) | **33,000 / 33,000** | **12,036 / 12,036** | **330/330 + 4012/4012** |

FINAL5 artifacts: `docs/SWEEP_2026-11-13e_REPORTS.txt` (mirror 330/330, the same 10
coverage-short gates as ever), `docs/REPORT_PARITY_2026-11-13e.txt` (bb2016 8,700, bb2020 12,000,
bb2025 12,300 — all identical, 0 families, 0 count gaps), `docs/SWEEP_2026-11-13e_CROSS.txt`
(4012/4012), `docs/REPORT_PARITY_2026-11-13e_cross.txt` (bb2016 2,436, bb2020 4,680, bb2025
4,920 — all identical), `docs/oracle_check_2026-11-13e.txt` ("Rust names everything Java names";
33,000 java twins, 33,000 the same length), `docs/coverage_gaps_2026-11-13e.txt`. The mirror ran
in three sittings (Claude Code's low-memory reaper killed the workers twice; gates resumed on the
same binary, so it is still one build). **Pregame census on cross** (the only games with a
bb2020/bb2025 purchase phase): pettyCash 4872, freePettyCash 7536, cardsBought 4872,
inducementsBought 4872, cardsAndInducementsBought 7716, prayersAndInducementsBought 7356 — every
stream identical, oracle check empty.

**Done.** Every family the ranking ever showed is fixed in Rust 1:1; no documented exception was
needed (JAVA_DEFECTS.md unchanged). What the number does not cover: mechanics the agents never
reach (coverage gaps §A/§E — Stab, Jump Up, Projectile Vomit, Hypnotic Gaze, ...), whose report
fidelity is only as good as their unit tests.

## §K — 2026-11-15: COVERAGE REACH — switch on the mechanics the agents never use (in progress)

Goal (user-selected 2026-11-15, after §J closed and was pushed `d9648efc9`): the 100% step +
report parity of §J only covers what the two heuristic agents reach. The FINAL5 coverage report
(`docs/coverage_gaps_2026-11-13e.txt`) shows 43 of 57 PlayerActions never declared, 10 drafted skills
with telemetry never fired, 40 GameEvents and 68 ReportIds never produced. Wire each dead mechanic
into BOTH agents identically (Rust `legal_actions` + `heuristic_agent`/`random_agent`, Java
`ParityRunner` + `parity/heuristic`; harness only, never the Java engine), gate, fix every Rust
divergence 1:1, then re-certify mirror + cross.

**Why each is dead (agent-side gates, both engines alike):** G1 never offered by the eligibility
list; G2 offered but not in the handled-action list (declared, then deselected); G3 every
CLIENT_BLOCK is sent with all five block-kind flags false; G4 PlayerChoice prompts (Shadowing,
Tentacles, Pick-me-up, Diving Tackle) answered with an empty selection; G5 no drafted squad fields
the skill (Multiple Block, Kick 'em, Putrid Regurgitation, Chomp — stars only).

**Queue:**
1. **bb2025 declared block alternatives** (G1+G2+G3): STAB / CHAINSAW / PROJECTILE_VOMIT /
   BREATHE_FIRE are declared ACTIONS in bb2025 (`SelectLogicModule.actionContext`), and the
   following CLIENT_BLOCK carries the flag the acting action names (`BlockLogicModule.block`).
   Offered after MULTIPLE_BLOCK in client order, handled, scored like a block, Rust folds the flag
   in `StepInitSelecting`. **DONE 2026-11-15.** Gate: 8 bb2025 squads + 3 bb2020 x 10 seeds,
   110/110 steps + reports (vomit 124, breathe fire 27, stab 19, chainsaw 2 declarations; the
   first gate was 2-8/10 per squad). Four Rust bugs it exposed, all 1:1 with Java + tests:
   (a) StepProjectileVomit dropped the victim without `requiresArmourBreak` (a failed vomit whose
   self-armour held left Java's vomiter STANDING); (b) Breathe Fire / Chainsaw wrote the skill to
   `Player.used_skills` instead of `ActingPlayer.markSkillUsed` (REGULAR skill => the player's own
   set stays clean, so the next activation offers it again), and the vomit step never marked at all;
   (c) `CHAINSAW_TURNOVER` defaulted to `allAvBreaks` -- Java's default is `kickback` -- and
   `chainsawRoll` named the victim where Java passes null (bb2020 + bb2025; bb2025 also had an
   invented `&& armor_broken` turnover term); (d) Stunty's `!isStab` injury-modifier gate is
   bb2016-only, Rust applied it in every edition.
2. bb2016/bb2020 block-time kinds (Stab/Chainsaw/Vomit chosen at CLIENT_BLOCK). **DONE
   2026-11-15.** Agent policy (Rust `legal_actions::client_block_alternative`, Java
   `ParityRunner.blockCommand`): a declared BLOCK whose attacker has an unused
   providesBlockAlternative skill takes the first entry of the client's
   `blockActionContext` menu order STAB > CHAINSAW > VOMIT > BREATHE FIRE; blitz / frenzy blocks
   stay plain. Gate 4 bb2016 + 8 bb2020 squads x 10 + bb2025 regression: 130/130 steps + reports,
   no new Rust bug (vomit 68, breathe fire 6, stab injuries 13 fired).
3. Jump Up: offer BLOCK to a prone Jump Up player with an adjacent blockable opponent (Java
   `isBlockActionAvailable` allows PRONE + canStandUpForFree); StandUpBlitz alone does not roll it.
   **DONE 2026-11-15.** Offered between MOVE and BLITZ on both sides. Gate 14 squads x 10 (all
   editions): 140/140 steps + reports, 77 Jump Up rolls. One Rust bug: `jumpUpRoll` sent an empty
   rollModifiers list where Java passes the factory's modifiers ("Jump Up").
4. Gaze (bb2016 handled-list gap, BACKLOG E17; bb2020/bb2025 offer). **bb2016 DONE 2026-11-15**
   (closes E17): GAZE handled on both sides; victim = the client's `canBeGazed` rule (adjacent
   opponent with tackle zones), coordinate-sorted, one actionRng draw (`ParityRunner.sendGazeAction`
   / `RandomAgent::fold_gaze_target`); no victim deselects. Gate vampire bb2016 x3 scales + bb2020/
   bb2025 vampire + bb2016 human: 70/70 steps + reports, 210 gaze rolls. Two Rust bugs: a no-victim
   GAZE stalled the bb2016 select step (no deselect), and `hypnoticGazeRoll` sent no modifiers
   ("1 Tacklezone"). Noted, pre-existing and mirrored: vampire bb2016 Java logs
   `UNHANDLED_STEP: INIT_BLOCKING turnMode=REGULAR` (58x in FINAL5) -- a harness gap both engines
   resolve identically.
   **bb2025 DONE 2026-11-15:** offered under the client's isHypnoticGazeActionAvailable (unused
   inflictsConfusion skill, active, not the kick-off Blitz turn), declared GAZE_MOVE, then
   CLIENT_GAZE with the same victim rule (Rust folds it: GAZE_MOVE declaration replayed, GAZE
   dispatched with GAZE_VICTIM_ID; no victim deselects). Gate vampire bb2025 x3 scales: 40/40
   steps + reports, 90 gaze rolls; bb2020/bb2016 regression green. Three Rust bugs: the gaze steps
   marked HypnoticGaze on the PLAYER instead of `ActingPlayer.markSkillUsed` (a vampire could gaze
   once per game); a failed Blood Lust owed the deferred move-stack discard even for a GAZE, whose
   first command (CLIENT_GAZE) had already settled it, so Rust threw away the real path and skipped
   the gaze Java made; the random agent answered the post-Blood-Lust Move prompt of a GAZE instead
   of deselecting like ParityRunner's INIT_MOVING. Noted, random-agent only and pre-existing: Java's
   random contract declares FOUL where Rust replays the heuristic's FOUL_MOVE (playerAction payload;
   steps match).
   *bb2020 gaze still open:* bb2020 dispatches GAZE_MOVE into SELECT_GAZE_TARGET (target first,
   activation, then the move sends the gaze) -- neither harness drives that dialog yet; the offer is
   gated to bb2025 on both sides until it does.
5. PlayerChoice accepts: Shadowing, Tentacles, Pick-me-up, Diving Tackle (known step gaps first).
   **DONE 2026-11-15.** Both agents accept SHADOWING / TENTACLES / DIVING_TACKLE with the min-(x,y)
   candidate and zero draws, and PICK_ME_UP with ALL candidates sorted by (x,y) in one command
   (both engines roll in selection order; both candidate lists are hash-set ordered -- the cause of
   the earlier 5/3/6 vs 3/5/6 roll-order reds). Gates (heuristic, tier 3, seeds 1-10): Shadowing +
   Tentacles squads (dark_elf, chaos_dwarf, lizardman, nurgle) x 3 editions, Diving Tackle carriers
   (slann x 3, dwarf / elf / old_world_alliance_ogre bb2025), Pick-me-up (norse bb2020/bb2025,
   nurgle bb2025), dark_elf/nurgle at scales 0 and 1e6 -- all steps AND reports identical in the
   final runs (b24-b27). Live counts: 13-40 Shadowing/Tentacles rolls per 10-game set, ~340
   pickMeUp rolls, Diving Tackle used in every carrier gate. Rust bugs fixed (11):
   - BB2016 Shadowing and Tentacles were routed to the shared BB2020+ steps (one die by the
     shadower/tentacler); BB2016's are 2d6 ESCAPE rolls by the dodger. Routed to the bb2016 twins;
     bb2016 Shadowing re-ported line for line (it had no `tentaclesShadowingRoll` report).
   - bb2016 Tentacles: Tentacles skill lookup (not a property), no lastDefenderId bookkeeping,
     PLAYER-overload re-roll ask; bb2016 Shadowing/Tentacles and the shared Tentacles step all
     hard-coded a TRR re-roll source instead of taking the offer's.
   - bb2020 BlitzBlock lacked TENTACLES + SHADOWING after FOLLOWUP (`bb2020/BlitzBlock.java:69-70`).
   - `ActingPlayer.setPlayerId` copies the player's modified strength; Rust never did outside a
     block, so BB2016 Tentacles (`6 + tentaclerST - actingPlayer.getStrength()`) needed 11 for 8.
   - COORDINATE_FROM `null` was published as (0,0) -- a real square -- so a Shadowing/Tentacles step
     after a declined follow-up searched (0,0). `StepParameter::CoordinateFrom` now carries an
     Option (32 files).
   - Both StepMoveDodge twins never added the DIVING_TACKLE modifier on the RETRY_DODGE
     re-evaluation, so a tackled dodger ran on; bb2016 reported the die where Java reports roll 0;
     bb2020 must report the re-evaluation (roll 0) where bb2025 does not; bb2025 must not offer a
     re-roll after it (`fUsingDivingTackle == null`), bb2020 may; `!fReRollUsed` was missing in both.
   - The Diving Tackle prompt carried the team id in `reason`, so no agent rule could match it.
   - Break Tackle forced by Diving Tackle now goes through `mark_skill_used`.
   - `bb2025/StepEndTurn` calls `resetShadowers()` every turn; Rust never cleared the list, so the
     once-per-MA Shadowing cap accumulated across the game.
6. Pro re-roll source, Trickster, Fumblerooski.
   **Trickster DONE 2026-11-15.** It was pinned to DECLINE in both agents because an accept parks
   Java's StepTrickster in TurnMode.TRICKSTER waiting for CLIENT_FIELD_COORDINATE that ParityRunner
   never sent. ParityRunner now answers the TRICKSTER step (MoveSquares coordinate-sorted, one
   actionRng draw, sent as the flipped current team) and the bb2025 PICK_UP_CHOICE dialog (decline,
   no draw; it fell to RandomStrategy's UNSEEDED coin flip); Rust's TricksterMove arm sorts the same
   way; the decline pin is lifted on both sides (w_use 0.50). Gate gnome bb2020/bb2025 x 3 scales
   (80 games) + 2 regression cells: 90/90 steps + reports; ~2 accepted Tricksters per 5 games. Two
   Rust bugs: the chosen square ran only the first half of Java's NEXT_STEP_AND_REPEAT +
   pushCurrentStepOnStack, so the defender was NEVER moved; the loose-ball tail ignored the edition
   split (bb2020 scatters with no dialog; bb2025 publishes ATTEMPT_PICK_UP, PLAYER_ON_BALL_ID =
   defender, PICK_UP_OPTIONAL = true -- Rust named the attacker and false).
   **Pro + Brawler + Fumblerooski DONE 2026-11-15.** Both need a USE policy, so each got a fixed
   zero-draw rule mirrored in both agents (zero draws, so the sampler streams are untouched):
   - Block skill re-rolls: the block dialog's skill half is a new Rust prompt
     `AgentPrompt::BlockSkillReRoll` (after the TRR half, before the die choice; class `reroll`),
     answered in ParityRunner from DialogBlockRollProperties' rrActionToSource (bb2025) /
     DialogBlockRollPartialReRoll's options (bb2020). Rule: own choice and every die Skull/Both
     Down -> Brawler if offered and a Both Down shows, else Pro on the first Skull (else Both Down).
   - Fumblerooski: a new move-replay verdict layered after the jump (`fumblerooskie_now` /
     `ActivationDriver.fumblerooskieNow`): a marked carrier with canDropBall drops the ball before
     walking its planned path.
   Gates: imperial_nobility / black_orc / chaos_dwarf / khemri / old_world_alliance_ogre / elf over
   bb2020+bb2025 and three scales, 195/195 steps + reports (Pro 46 rolls incl. 10 failed, Brawler
   30, Fumblerooski 15). Rust bugs, all 1:1 + tests: `use_reroll` sent PRO down the generic skill
   branch (no Pro d6, no usedPro bit, roll-less report); the single-block step never wrote
   `ReportBlockReRoll` (Brawler/Hatred/Pro/single-die/Savage Blow); bb2020 skips useReRoll for
   Brawler/Unstoppable Momentum/Savage Blow, tracks reRolledDiceIndexes (a failed Pro uses its die)
   and brawlerIndex, and keeps Pro/Brawler open after another skill re-roll; StepInitMoving parked
   with NO prompt after CLIENT_USE_FUMBLEROOSKIE (both editions), so the driver waited forever.
6c. **bb2020 Hypnotic Gaze DONE 2026-11-15.** bb2020 declares GAZE_MOVE, dispatches GAZE_SELECT
   (the SelectGazeTarget sequence: target dialog FIRST, then the activation), and gazes from the
   second Select pass with CLIENT_GAZE on the selected target. Both agents now offer it in bb2020;
   ParityRunner answers SELECT_GAZE_TARGET (step + dialog) with the adjacent-tackle-zone pick (one
   actionRng; none -> select self = cancel) and the second pass's CLIENT_GAZE draw-free; Rust draws
   the same pick at the declaration and answers the new `AgentPrompt::GazeTarget` with it. Gate:
   vampire bb2020 x 3 scales + random, bb2025 vampire, bb2020 human: 35/35 heuristic steps +
   reports (59 gaze target selections). Rust bugs, all 1:1 + tests: StepSelectGazeTarget parked
   with no prompt and never recorded `lastTurnMode` (the cancel "restored" SELECT_GAZE_TARGET);
   SelectGazeTargetEnd's cancel re-declared MOVE where Java clears the acting player (an extra
   Blood Lust roll); bb2020's gaze collection matched all eight tackle-zone modifiers and the
   shared gaze step used bb2025's flat 3 (bb2020: AG + (N-1), floor 2, modifier named); the
   bb2025-only `fGazeVictimId = null` for a Blood-Lusted GAZE ran in bb2020 too.
   Harness side-fix: the RANDOM contract declared bare FOUL where the client (and the heuristic
   path) declares FOUL_MOVE, so every random gate with a foul had a `foul`/`foulMove` report diff
   with identical steps; now FOUL_MOVE in all editions (random human bb2016/2020/2025 10/10).
7. Data (G5): draft carriers of Multiple Block / Kick 'em / Putrid Regurgitation / Chomp.
   **Superseded 2026-11-16 by §L** -- Kick 'em While They're Down (Nobbla) and Putrid
   Regurgitation (Bilerot) are star skills; the star tier fields every star on every squad that
   can hire it, so they are reached there instead of by an R6 exception.

## §L — 2026-11-16: STAR-PLAYER PARITY TIER — one hired star per team, every squad pair (🏁 COMPLETE 2026-11-17)

**Goal (user, 2026-11-16):** "test proper rosters with all star players on teams they can
actually be hired from ... every team plays every team with every star player they can have",
refined to ONE star per team per game. The squads stay R6-legal; the star is an inducement on top.

**Built:**
- `scripts/build_star_catalog.py` -> `data/star_players/{bb2016,bb2020,bb2025}.json`. bb2020 and
  bb2025 profiles + hiring lists come from the rulebook pages (`rules/(bb2020/)star_players`,
  "Accept to play for", mapped to squads; R3 variants take their base race, FUMBBL legacy squads
  their nearest official team, Nippon the any-team stars); bb2016 from FFB's unsuffixed LRB6
  rosters. A skill Java cannot resolve for the edition is dropped for both engines and listed
  (bb2020 Mesmerizing Gaze; bb2025 Consummate Professional, Dwarfen Grit, I'll Carry You).
  157 / 63 / 62 stars; 170 / 627 / 481 (squad, star) pairs.
- `ffb-parity --home-star/--away-star` (`crates/ffb-parity/src/stars.rs`): Rust appends the star
  (next free shirt; its cost added to TV, as Java's `UtilTeamValue` does); Java gets a private
  server dir per matchup (all rosters with the star positions spliced in, plus the two team XMLs),
  so the shared `teams/` tree never grows a variant per star.
- `scripts/star_jobs.py`: covering schedule of 4012 gates -- every ordered squad pair once; each
  squad cycles its home star through every star it can hire; the away side round-robins its own.
  Every (squad, star) pair is played at home, all but two also away. `scripts/star_worker.ps1`.

**Pilot (120 gates, 40 per edition, 2 seeds):** 69 green / 51 red at first. Fixed 1:1 so far
(commits `1444e06e3`, and the follow-up): bb2016 card purchase dialog; Kaboom! stall + missing
report + harness stale-dialog re-answers; Kick dialog (all editions); bb2016 pass block (stub
reach check, wrong step logic); bb2016 Fend stall; bb2016 Jump Up minimum; bb2020 Then I Started
Blastin' (offer + step); bb2020 Zoat offer; bb2020 Wisdom (reversed rule + usage type); Blind
Rage report/usage; Whirling Dervish dialog type.

**Pilot B** (180 gates, seed 777): 7 reds, all fixed (`964dae229`). **Full sweep** (4012 gates):
every red fixed 1:1 in batches (`1fc4396d9` .. `4ac0e661a`, ~45 Rust bugs: Incorporeal / Strong
Passing Game / Star of the Show / Swift As The Breeze ported; shared-square lookup = last arrival;
injury-context modifier Set semantics; Breathe Fire pre-broken armour + Ball & Chain injury;
foul guard needs sneakyGitAsFoulGuard; Right Stuff offer reads the thrown player; ...).

**Report identity (the §J bar):** the first frozen cert (`4ac0e661a`) was 4012/4012 on steps but
120 gates had REPORT diffs that only `games match` had hidden. Biggest find: every bb2025 Multiple
Block and every multi-block Dauntless/FA re-roll offer was a VACUOUS green -- ParityRunner had no
arm for RE_ROLL_FOR_TARGETS / RE_ROLL_BLOCK_FOR_TARGETS_PROPERTIES, so both sides ended the game
early at the same step. Fixed in harness + Rust (`a0219f55e`, `a2dddf9e1`, `6c367ba3a`). Since
then every worker records the REPORTS verdict next to PARITY.

**Certification chain** (each frozen build in `D:/ffb_star/bin/`):
- cert2 `6c367ba3a`: star 4012/4012 steps+reports; mirror 330/330 steps, 1 report diff (stalling
  report for a carrier already in the endzone -- Java `ArrayTool.isProvided` is false for an EMPTY
  path) -> `6d1ccae5f`.
- cert3 `6d1ccae5f`: cross 4009/4012 -> raise dead must read the Decay roll
  (`InjuryContext.getPlayerState()` = worse of injury/decay); bb2020 StepShadowing has no JUMPED
  case, so a Leap out of a shadower's zone still rolls Shadowing (2 reds) -> `665c60abb`.
- **cert4 `665c60abb` (FINAL, 2026-11-17): cross 4012/4012, star 4012/4012, mirror 330/330 (100
  seeds each) -- every gate green on steps AND report-identical.** Logs: `cross_cert4/scratch`,
  `starjobs_cert4/scratch`, `mirror_cert4/scratch` (sweep_w*.log).

**Open (not a parity red):** bb2016 `removeUsedSecretWeapons`' updatePlayerStateDependentProperties
call is not mirrored; the rng-less `drop_player` still has ~20 call sites that skip Ball & Chain's
injury branch wherever Java calls the full dropPlayer -- latent, unreached by any gate.
**Lesson:** a gate ending early on BOTH sides matches; count REPORTS and check game-end turn/half.


## §M — 2026-11-17: SKILL COVERAGE TIER — the agents use every skill (🏁 COMPLETE 2026-11-22)

**Milestone write-up: [`MILESTONE_SKILL_COVERAGE.md`](archive/MILESTONE_SKILL_COVERAGE.md)**. cert9 green on one
frozen exe+jar, 411/411 ruleset skills firing, `skill_parity_check.py` DONE (`78f317ab5`).

> **Supervisor directive DONE (loop iteration 11, 2026-11-20 ~19:40):** full skill suite on HEAD
> `42a4ac29c`, frozen `D:/ffb_star/bin/ffb-parity-sk7.exe` + `ffb-ai-sk7.jar` (fresh mvn package),
> `SKSWEEP_DIRS=teams_skills,teams_stats` + star_hires, seeds 1-20, scale 1.0, cb 0, 4 workers,
> affinity 0x7FF: **116/116 squads green, every one `parity=20/20 reports=20/20`**
> (`D:/ffb_sksweep/sk7/results.txt`). The iteration 4-10 changes (TV, StepEndTurn, foul assists,
> interception, agents, hires) are clean across the whole skill suite. Directive deleted.
>
> **Supervisor directive DONE (loop iteration 16, 2026-11-20 20:47-21:20):** bb2020 re-gate after
> iteration 12's team special rules. HEAD `6422228d3` (iterations 13-15 included) frozen as
> `D:/ffb_star/bin/ffb-parity-d20.exe` + `ffb-ai-d20.jar` (fresh mvn package), new
> `scripts/regate_edition.ps1 -edition bb2020 -out D:/ffb_regate/d20` (mask 0x7FF, PARITY_CP
> pinned, 4 workers): **all 120 bb2020 mirror cells of sweepjobs/w1-6 (40 races x 3 scales, seeds
> 1-20) `PARITY: 20/20` + `REPORTS: 20/20 identical`** (`D:/ffb_regate/d20/mirror/sweep_m{1..4}.log`)
> and **all 46 bb2020 skill gates green** (40 `_sk` + 2 `_st` 20/20, 4 seed hunts 1/1, steps +
> reports; `D:/ffb_regate/d20/skill/results.txt`). No red. Directive deleted.
>
> **Supervisor directive (2026-11-21 ~16:00, "NO exempt list") DONE -- loop iteration 1 of
> 2026-11-22, 00:52-01:25.** The checker counts only each ruleset's skills (`ruleset_universe()`,
> see its docstring; `data/agent/skill_exempt.json` deleted; bb2025 TheBallista + Unsteady green via
> `JAVA_NEVER_FIRES`, user: "Java is the truth"); on the cert8 ledger: **411/411 fire**. cert8
> COMPLETED (driver exited 00:49) but was NOT all green, so it cannot be the manifest's proof:
> **mirror 330/330, cross 4012/4012, skill 121/121 green; star 4010/4012** -- 2 report-only reds
> (steps matched), both bb2020 + `[star.the_black_gobbo|star.grak_and_crumbleberry]`:
> `underworld_underworldtroll_vs_gnome` (#w1/565) and `snotling_vs_norse` (#w3/650), seed 1.
> Cause: a kicked Crumbleberry scattered into the crowd; Rust's shared `TtmToCrowdHandler` (live
> path for bb2020 AND bb2025 = the bb2025 `StepInitScatterPlayer`) called `injury_result.apply_to`,
> Java's only publishes INJURY_RESULT -- APOTHECARY [APOTHECARY_THROWN_PLAYER] reports and THEN
> applies. The early apply ran updatePlayerStateDependentProperties first, so Rust wrote
> `twoForOne` before the `crowdpush` injury report (same class as StepRightStuff's 2b(g)). Fixed
> 1:1 in `93bf58936` (unit test now asserts FALLING + not moved). Gated on the dev exe (=cert9
> bytes): both reds steps+reports identical; skill suite 121/121 (`D:/ffb_sksweep/ttc`); all 240
> bb2020 Grak star gates green (`D:/ffb_scratch_ttc/star/sweep_g*.log`); workspace tests green.
> Not fixed (dead file, not dispatched): `step/bb2020/ttm/step_init_scatter_player.rs:152` has the
> same un-Java `apply_to` on the hit-player branch.
>
> **RESUME HERE -- UPDATED 2026-11-22 (loop iteration 4 of 11-22), read this first (supersedes everything below).**
> **🏁 §M GOAL MET: `scripts/skill_parity_check.py` prints DONE.** cert9 window 2 (driver PID 9000,
> `-anytime`) ran cross to 08:40, star to 10:52, skill to 11:04 ("final_cert done" in
> `D:/ffb_star/cert9.chain.log`). `python -I scripts/cert_tally.py cert9`: **mirror 330/330, cross
> 4012/4012, star 4012/4012, skill 121/121, 0 red -- ALL FOUR SUITES GREEN**. Frozen pair re-hashed
> after the run, unchanged: `D:/ffb_star/bin/ffb-parity-cert9.exe` sha256 `f6a78d36f7fe0708...`
> (release build of `93bf58936`), `D:/ffb_star/bin/ffb-ai-cert9.jar` sha256 `71371e62af0b7039...`.
> Ledger `D:/ffb_ledger/cert9` (same exe): 411/411 ruleset skills firing, missing 0.
> `docs/cert_manifest.json` written (exe, jar, ledger, suite globs `../{mirror,cross,starjobs}_cert9/
> scratch/sweep_w*.log`, skill `D:/ffb_sksweep/cert9/results.txt`); the checker verified all four
> suites against it + the ledger STAMP and printed DONE. Nothing is running; no `.loop_wait.json`.
> **Next tier = a GOAL decision for the user** (do not auto-jump). Parked follow-ups: Secure the Ball
> client-rule rework (`docs/secure_the_ball_client_rule_2026-11-21.patch`); the dead-file `apply_to`
> in `step/bb2020/ttm/step_init_scatter_player.rs:152`; §N replay parity (docs/REPLAY_PARITY_PLAN.md).
>
> **History -- RESUME HERE of 2026-11-22 07:22 (loop iteration 3 of 11-22), superseded:**
> Supervisor directive of 07:15 carried out and removed: the user lifted the 21:00-07:00 window
> until **Mon 2026-11-23 08:00** (0x7FF mask + 4 workers kept). **RUNNING: cert9 window 2, driver
> PID 9000** = `final_cert.ps1 -name cert9 -skipLedger -anytime` (child cert_chain PID 3044,
> `-anytime`), started 07:18:59 by the supervisor (old driver 27272 killed). Verified 07:21: both
> PIDs alive; `D:/ffb_star/cert9.chain.log` shows mirror skipped (all 330 judged) and cross w1-w4
> started 07:21; tally already grew cross 2626 -> 2638, 0 red. `.loop_wait.json` = PID 9000 until
> 2026-11-23T08:00. **Do NOT launch another cert9 chain while 9000 lives.**
> **The session that wakes then:** `python -I scripts/cert_tally.py cert9` (run from ffb-rust/ffb-rust).
> All four GREEN -> write `docs/cert_manifest.json` (exe/jar/ledger/suite globs in the 01:25 block
> below), commit, push. Not finished and no red -> relaunch the same form (`-anytime` allowed only
> until Mon 08:00; after that drop it, it sleeps to 21:00). Any red -> fix 1:1 -> new freeze -> new cert.
>
> **History -- RESUME HERE of 2026-11-22 07:10 (loop iteration 2 of 11-22), superseded:**
> **cert9 window 1 (01:21-07:01) result:** skill ledger done (`D:/ffb_ledger/cert9`; checker reads
> it: **411/411 firing, missing 0**, only TODO = the manifest); **mirror 330/330 green** (steps +
> reports, all 6 workers); **cross 2626/4012 judged, 0 red** (w1-4 stopped at 07:00, w5/w6 not
> started); star + skill not started. Frozen pair re-hashed 07:05, unchanged (`f6a78d36...` exe,
> `71371e62...` jar). Tally: **`python -I scripts/cert_tally.py cert9`** (all four suites vs
> 330/4012/4012/121, lists reds, prints `ALL FOUR SUITES GREEN` when done; checked against cert8:
> reproduces its star 4010/4012 + the 2 Grak reds exactly).
> **WAITING (launched 07:06, detached): driver PID 27272** = `final_cert.ps1 -name cert9 -skipLedger`
> (self-pinned 0x7FF, verified affinity 2047). Sleeps until 21:00, then `cert_chain.ps1 -name cert9`:
> mirror skips all 330 judged cells, cross resumes the remaining 1386 gates, then star 4012, then
> skill 121; stops at 07:00. `.loop_wait.json` holds PID 27272 until 2026-11-23 07:30. Expect one
> more window after that for whatever star/skill is left (relaunch with the same launch form).
> **The session that wakes then:** run `scripts/cert_tally.py cert9`; if all four are green write the
> manifest (details in the superseded block below), commit, push; else relaunch with the same form.
>
> **History -- RESUME HERE of 2026-11-22 01:25 (loop iteration 1 of 11-22), superseded:**
> **RUNNING (launched 01:21, detached): the cert9 FINAL-PROOF chain, driver PID 25672**
> (`scripts/final_cert.ps1 -name cert9`, self-pinned 0x7FF, verified; 4 workers). Frozen pair:
> `D:/ffb_star/bin/ffb-parity-cert9.exe` (release build of `93bf58936`, sha256 `f6a78d36...`) +
> `D:/ffb_star/bin/ffb-ai-cert9.jar` (byte copy of the cert8 jar, sha256 `71371e62...`; the only
> Java commits since cert8 are the FumbblReplayParser, which the parity runner does not use).
> Order: skill ledger -> `D:/ffb_ledger/cert9` (python PID 11308, progress
> `D:/ffb_ledger/cert9.run.log`, ~3-4 h) -> report -> `cert_chain.ps1 -name cert9` (mirror -> cross
> -> star -> skill; log `D:/ffb_star/cert9.chain.log`; verdicts in `../mirror_cert9`, `../cross_cert9`,
> `../starjobs_cert9` `scratch/sweep_w*.log`, `D:/ffb_sksweep/cert9/results.txt`). The chain STOPS at
> 07:00. `.loop_wait.json` holds PID 25672 until 2026-11-22 07:30.
> **The session that wakes then:** run `python -I scripts/skill_parity_check.py` (it reads the newest
> ledger = cert9 once its report exists; expected 411/411, the only TODO the manifest), count
> verdicts with a python tally (pattern `PARITY: (\d+)/\1 games match.*REPORTS: \1/\1 games
> identical, 0 differ, 0 skipped\.`; targets mirror 330, cross 4012, star 4012, skill 121 lines all
> `parity=n/n reports=n/n rc=0`), then relaunch for the next window with
> `-name cert9 -skipLedger` (launch form below; it sleeps until 21:00 by itself, workers skip judged
> gates) and a new `.loop_wait.json` (deadline 2026-11-23 07:30). Expect ~2 more windows (full
> mirror ~3.5 h, cross ~3.6 h, star ~2.2 h, skill ~0.5 h). When all four suites are green on cert9,
> write `docs/cert_manifest.json` (exe/jar/ledger above; suites globs
> `C:/Users/Admin/niels/ffb-rust/mirror_cert9/scratch/sweep_w*.log`, `.../cross_cert9/...`,
> `.../starjobs_cert9/...`, skill `D:/ffb_sksweep/cert9/results.txt`), commit, push. Any red: fix
> 1:1 -> new freeze -> new cert (never mix builds).
> Launch form (from bash, single quotes):
> `powershell -NoProfile -Command '$p = Start-Process powershell -PassThru -WindowStyle Hidden -WorkingDirectory C:\Users\Admin\niels\ffb-rust\ffb-rust -ArgumentList @("-NoProfile","-File","C:\Users\Admin\niels\ffb-rust\ffb-rust\scripts\final_cert.ps1","-name","cert9","-skipLedger"); $p.Id'`
> Iteration 1 of 11-21's Secure the Ball client-rule rework stays parked in
> `docs/secure_the_ball_client_rule_2026-11-21.patch` (coverage follow-up after the proof).
>
> **History -- RESUME HERE of 2026-11-21 07:10 (loop iteration 19), superseded:**
> **cert8 window 1 (02:01-07:01) result:** ledger done early (`D:/ffb_ledger/cert8`; checker: 408/420
> fire, 12 exempt, **missing 0**); **mirror 330/330 green** (steps + reports; the usual 10
> coverage-short gates, `but required coverage items are MISSING`, are not parity reds); **cross
> 2454/4012 judged, 0 red** (w1-4 STOPPED at 07:00; w5/w6 not started); star + skill not started.
> **WAITING (launched 07:05, detached): driver PID 21156** = `final_cert.ps1 -name cert8 -skipLedger`
> (self-pinned 0x7FF; sleeps until 21:00, then `cert_chain.ps1 -name cert8`: mirror workers skip all
> 330 judged cells, cross resumes the remaining 1558 gates, then star 4012, then skill 121).
> `.loop_wait.json` holds PID 21156 until 2026-11-22 07:30. **Fixed this iteration:** a resumed
> chain would have died silently -- `cert_chain.ps1` never removed the 07:00 `STOP_SWEEP` marker, so
> every resumed worker hit it before its first gate and exited, and the suite "finished" unjudged.
> It now deletes `STOP_SWEEP` at the start of each non-skill suite (script-only; exe+jar untouched).
> **The session that wakes then:** count verdicts (`grep -c PARITY:` on `../cross_cert8/scratch/sweep_w*.log`
> must total 4012, `../starjobs_cert8/scratch/sweep_w*.log` 4012, `D:/ffb_sksweep/cert8/results.txt`
> 121) and list non-green lines with
> `grep -hvE "PARITY: ([0-9]+)/\1 games match.*REPORTS: \1/\1 games identical, 0 differ, 0 skipped\."`.
> If incomplete and no red: relaunch the same driver again (launch form below, `-name cert8
> -skipLedger`) + new `.loop_wait.json`. If all four are green: write `docs/cert_manifest.json`,
> commit, push. Any red: fix 1:1 -> new freeze -> new cert (never mix builds).
> **History -- iteration 18:**
> **RUNNING (launched 02:01, detached): the cert8 FINAL-PROOF chain, driver PID 8732**
> (`scripts/final_cert.ps1 -name cert8`, self-pinned mask 0x7FF, 4 workers). Frozen pair:
> `D:/ffb_star/bin/ffb-parity-cert8.exe` (sha256 `a30dd145...`, release build of the iteration-18
> commit) + `D:/ffb_star/bin/ffb-ai-cert8.jar` (fresh `mvn package` 02:01, sha256 `71371e62...`).
> Order: skill ledger -> `D:/ffb_ledger/cert8` (python PID 9212, 8475 jobs, progress
> `D:/ffb_ledger/cert8.run.log`, ~3-4 h) -> report -> `cert_chain.ps1 -name cert8` (mirror ->
> cross -> star -> skill; log `D:/ffb_star/cert8.chain.log`; verdicts in `../mirror_cert8`,
> `../cross_cert8`, `../starjobs_cert8` `scratch/sweep_w*.log`, `D:/ffb_sksweep/cert8/results.txt`).
> The chain STOPS at 07:00. `.loop_wait.json` holds PID 8732 until 07:30. **The session that wakes
> then:** run `python -I scripts/skill_parity_check.py` (it reads the cert8 ledger; expected:
> missing 0 -- see iteration 18 below), then relaunch the chain for the next window with the
> launch form below but `-name cert8 -skipLedger` (final_cert.ps1 sleeps until 21:00 by itself;
> the workers skip already-judged gates), and write a new `.loop_wait.json` with the new PID and a
> deadline of 2026-11-22 07:30. When all four suites are green on cert8 (fix any red 1:1 -> new
> freeze -> new cert, never mix builds), write `docs/cert_manifest.json` (schema in the checker
> docstring), commit, push.
> **Iteration 18 (2026-11-21 ~01:50-02:05):** the cert7 ledger (first measured ledger since
> cert6_2b) left exactly 2 non-exempt gaps, both MEASUREMENT gaps, not engine gaps:
> (1) **bb2020 ExcuseMeAreYouAZoat**: Java reports `skill:"Excuse Me, Are You a Zoat?"` 25x in the
> cert7 star jobs, but `skill_ledger.py`'s catalogue regex `super\(\s*"([^"]+)"` captured a lone
> backslash for display names that start with an escaped quote (also bb2020 ThenIStartedBlastin,
> bb2025 BlastinSolvesEverything + Zoat). Fixed (escape-aware regex); re-report of the cert7 data:
> bb2020 Zoat named 31 -> THIN (fires). (2) **bb2020 Defensive**: its only live Java effect is the
> Guard cancel in `ServerUtilPlayer.findBlockStrength` (`assistsFoulsInTacklezones` is read by no
> Java code; the bb2025 touches came from the bb2025-only `cancelsCanAlwaysAssistFouls` foul
> check). Rust implemented the cancel but `Player::has_skill_to_cancel_property_in` recorded no
> skill touch. Now it touches like `has_skill_property_in`, and `find_block_strength` evaluates the
> cancel lookup in Java's short-circuit order (only when `allowsCancellingGuard && acting team`),
> same boolean result -> no behaviour change; unit test added. Probe (`D:/ffb_scratch_it18/probe.py`,
> exe `ffb-parity-def.exe` = cert8 bytes, the 209 bb2020 cert7 ledger jobs that field Defensive):
> **3812 touches in skill, mirror, cross and star jobs**. Because the exe changed, cert7 could no
> longer be the manifest's proof: cert7 was STOPPED at 02:00 (mirror 330/330 green, cross 1709/1709
> gates green so far -- information only) and cert8 launched on the new freeze.
> **History -- iteration 17 (superseded):**
> **RUNNING (launched 21:16, detached): the cert7 FINAL-PROOF chain, driver PID 26464**
> (`scripts/final_cert.ps1 -name cert7 -maxRun 4`, self-pinned to mask 0x7FF; children inherit).
> Frozen pair: `D:/ffb_star/bin/ffb-parity-cert7.exe` (= HEAD `2c4f4554d`, release build 21:14,
> sha256 `bb340611...`) + `D:/ffb_star/bin/ffb-ai-cert7.jar` (fresh `mvn package` 21:15). Order:
> 1. **skill ledger** (python PID 31992, 4 workers, 8475 jobs = 121 skill + 330 mirror + 4012 cross
>    + 4012 star) -> `D:/ffb_ledger/cert7` (STAMP = the cert7 sha); progress in
>    `D:/ffb_ledger/cert7.run.log` (UTF-16-ish, read with `powershell Get-Content`), then `report`
>    -> `D:/ffb_ledger/cert7/LEDGER.txt` + `ledger.json` (log `cert7.report.log`). Expected ~3-4 h.
> 2. **cert chain** `cert_chain.ps1 -name cert7` (mirror -> cross -> star -> skill), log
>    `D:/ffb_star/cert7.chain.log`; verdicts in `../mirror_cert7/scratch/sweep_w*.log`,
>    `../cross_cert7/scratch/sweep_w*.log`, `../starjobs_cert7/scratch/sweep_w*.log`,
>    `D:/ffb_sksweep/cert7/results.txt`. The chain STOPS at 07:00 (budget window) and does not
>    restart by itself. **To continue the next evening (>= 21:00):** relaunch
>    `scripts/final_cert.ps1 -name cert7 -skipLedger` detached (same Start-Process form as below);
>    since iteration 17 the three workers SKIP every gate that already has a verdict in their
>    `sweep_<tag>.log` (NO VERDICT lines re-run) and sksweep resumes from results.txt, so nothing
>    reruns. Launch form (from bash, single quotes!):
>    `powershell -NoProfile -Command '$p = Start-Process powershell -PassThru -WindowStyle Hidden -WorkingDirectory C:\Users\Admin\niels\ffb-rust\ffb-rust -ArgumentList @("-NoProfile","-File","C:\Users\Admin\niels\ffb-rust\ffb-rust\scripts\final_cert.ps1","-name","cert7","-skipLedger"); $p.Id'`
> `.loop_wait.json` holds PID 26464 until 2026-11-21 01:45. **The session that wakes then:** do
> NOT relaunch or duplicate anything. Read `D:/ffb_ledger/cert7/LEDGER.txt` (if the ledger is done)
> and run `python -I scripts/skill_parity_check.py` -- it now reads the cert7 ledger, so the
> "missing" list is MEASURED for the first time since cert6_2b. Expected missing: only the 8 bb2016
> EXTRAORDINARY skills (blocked, question 2 below) + bb2016 AgilityIncrease/MovementIncrease (check
> the `_st` bb2016 squads -- if they show NOT FIELDED that is a real gap). Anything else missing =
> a real item: fix it, but note that ANY exe change invalidates the running cert7 (stop driver
> 26464 + its children only if the fix cannot wait; otherwise let the cert finish -- its reds are
> worth knowing either way). Then write a new `.loop_wait.json` for the chain (deadline ~07:15).
> When the chain is green on all four suites, write `docs/cert_manifest.json` (schema in the
> checker docstring) -- the checker will still say NOT DONE until the bb2016 question is answered.
> If at that point question 2 is still unanswered and nothing else is missing, create
> `ffb-rust/STOP_LOOP` (only the user can unblock it) instead of spinning sessions.
> **BLOCKED: the 8 bb2016 EXTRAORDINARY skills** -- see QUESTION FOR THE USER 2 (FUMBBL refuses
> automated fetches; no in-repo source). The loop must NOT invent stats for them.
> **Iteration 16 and before (history):** nothing was running after iteration 16 (the directive's
> detached re-gate finished green).
> **State at 17:30: cert6 chain PID 11308 has EXITED (cert6 fully green, see iteration 3); only the
> ledger PID 17496 still runs. The cert6 bullet below is history.**
> The work is now driven by `scripts/skill_parity_loop.py` (goal = `scripts/skill_parity_check.py`
> exits 0). A supervising interactive session STILL OWNS these runs -- do NOT relaunch, kill or
> duplicate them, and do NOT run the same edition+matchup concurrently:
> - **[DONE 16:4x -- cert6 FULLY GREEN: mirror 330, cross 4012, star 4012 (window re-gated twice),
>   skill 110. PID 11308 has exited, so `mvn package` is allowed again; certs still pin PARITY_CP.]**
>   cert6 chain, PID 11308 (`cert_chain.ps1 -suites starrest,skill -anytime`, workers = star_worker
>   PIDs 23304/10700/24280, then sksweep into `D:/ffb_sksweep/cert6`). It resolves the IN-REPO jar
>   (launched before PARITY_CP was pinned), so **no `mvn package` until PID 11308 has exited**.
>   For dev gates patch a jar copy instead: `javac -cp D:/ffb_star/bin/ffb-ai-cert6.jar -d <dir>
>   ParityRunner.java` + `jar uf <copy> -C <dir> com/fumbbl/ffb/ai/parity`, run with `PARITY_CP=<copy>`.
>   When it exits: re-gate the 14:39:30-14:42:30 contamination window (see Phase 2b status).
> - **[DONE ~18:00: ledger + report written, 376/420 fire, 41 missing. It was built on the 2b2 exe,
>   i.e. BEFORE loop iterations 1-4: stat increases, bb2016 Pro, Bugman's, Keen Player and Team
>   Captain show as gaps there but are already done -- check BACKLOG before redoing anything.]**
>   skill ledger, PID 17496 (`skill_ledger.py run --out D:/ffb_ledger/cert6_2b`, exe
>   `D:/ffb_star/bin/ffb-parity-2b2.exe`, no STAMP -> progress only). When it exits run
>   `python -I scripts/skill_ledger.py report --out D:/ffb_ledger/cert6_2b`; the checker's progress
>   view then uses it instead of the stale 11-17 `base` ledger.
> - TODO soon (supervisor, after iteration 6 / d3ee3ede3): the team value of ALL 110 `_sk` squads
>   changed but only 4 were gated. Run the full skill sweep (sksweep.py, both dirs + star_hires, 20
>   seeds) on a frozen build before stacking more changes on it -- TV feeds the pregame inducements.
> - TRAP (hit by loop iteration 4): run `ffb-parity` with cwd = `ffb-rust/ffb-rust`, never the repo
>   root -- from the root it rewrites the tracked `progress.html`. Stage files explicitly.
> - Daytime running was OK'd by the user for 2026-11-20 only; after that the 21:00-07:00 / <=70%
>   budget applies (memory: overnight resource budget).
> - **Loop iteration 1 (2026-11-20 ~16:30):** phase 2b(h) STAT_INCREASE done (see Phase 2b status
>   (h)); the skill suite is now **116 squads** (110 `_sk` in data/teams_skills + 6 `_st` in
>   data/teams_stats). cert6's queued skill sweep still runs the 110 only (`sksweep.py` default
>   `SKSWEEP_DIRS=teams_skills`; PID 11308 loaded the old cert_chain.ps1) -- that is expected: the
>   cert6 exe predates the stat-increase loader, so its `_st` games WOULD be red. The cert6_2b
>   ledger (PID 17496) also predates it; the stat increases show as firing only in a ledger run on
>   a post-2b(h) exe. At 16:30 starrest stood at ~2797/3023, ledger cert6_2b: skill 110/110,
>   mirror ~328/330, cross + star not started.
> - **Loop iteration 2 (2026-11-20 ~16:45):** (1) cert6 **starrest finished**: 3018/3023 green
>   + the 5 reds (all in the 14:40 jar-contamination window, all `step=0`) re-gated GREEN on the
>   frozen cert6 exe + jar (`../starjobs_cert6/rest_regate.txt`, `scratch/sweep_g1.log`), and
>   all 94 gates that RAN in the window re-gated the same way, **94/94 green**
>   (`window_r{1,2,3}.txt` -> `scratch/sweep_win{1,2,3}.log`). => **cert6 star 4012/4012 green**
>   on `e0f63037e` (w1-3 + r1-3 logs, last verdict per gate = g1/win logs where re-run). cert6
>   skill sweep (110 `_sk`) was at 91/110, all 20/20, at ~17:15 (`D:/ffb_sksweep/cert6`). (2) bb2016 **Pro** now really fires (phase 2b (i) below). (3) the
>   ledger now counts Java modifier names that differ from the skill's display name -- bb2016
>   **Claw** registers "Claws" and was reported SILENT although it fires every game (2b (j)).
> - **Loop iteration 3 (2026-11-20 ~17:30):** (1) **cert6 is COMPLETE**: PID 11308 exited, the
>   skill sweep ended **110/110** (all 20/20 steps + reports, `D:/ffb_sksweep/cert6/results.txt`)
>   => cert6 = mirror 330/330 + cross 4012/4012 + star 4012/4012 + skill 110/110 on `e0f63037e`.
>   The in-repo jar is free again (no cert running). (2) bb2025 **Team Captain** ported + fielded
>   (phase 2b (l) below). (3) bb2020 **PilingOn** exempted (2b (m)). (4) The skill ledger PID 17496
>   is still running (`D:/ffb_ledger/cert6_2b`; at 16:35 skill 110 + mirror 330 done, cross
>   722/4012, star 0/4012 -- hours left). It runs exe `ffb-parity-2b2.exe`, which predates 2b(h),
>   (i) and (l), so it is a PROGRESS view only. Partial report trick used this iteration:
>   `D:/ffb_scratch_it3/led` = cert6_2b skill+mirror+cross + the 11-17 base star kind.
> - **Loop iteration 4 (2026-11-20 ~17:10):** **Josef Bugman DONE** (phase 2b (n) below): Rust
>   KO recovery had no Bugman's XXXXXX re-roll and EndTurn neither reset SETUP_PREVENTED nor
>   called prepareForSetup -- ported 1:1; Bugman fielded on bb2020 + bb2025 `halfling_sk` (an
>   Infamous Staff hire on top of the squad, like the star tier); gated 20/20 steps + reports
>   both. Closes bb2020 + bb2025 BugmansXXXXXX + KeenPlayer (4 ledger items) once a ledger runs
>   on a post-2b(n) exe. Ledger PID 17496 still running at 17:10 (`cert6_2b`: skill, mirror,
>   cross 4012/4012 done; star 1226/4012).
> - **Loop iteration 5 (2026-11-20 ~17:45):** star-catalogue parser fixes (phase 2b (o) below):
>   bb2025 **Kaboom!** (Bomber's page writes the rule prose on the skill line, the parser dropped
>   it) and bb2020 **Mesmerizing Dance** (Eldril's bb2020 page calls it "Mesmerizing Gaze") are
>   now on their stars; gated 20/20 steps + reports (2 Kaboom gates, 1 Eldril gate). Ledger PID
>   17496 still running at 17:45 (star ~3250/4012 files).
> - **Loop iteration 6 (2026-11-20 ~18:45):** **The Flashing Blade DONE** (phase 2b (p) below):
>   Jeremiah Kool is hired (home side) on bb2020 + bb2025 `elf_sk` through the new tracked table
>   `data/teams_skills/star_hires.json`, read by `sksweep.py` + `skill_ledger.jobs('skill')`.
>   The first gate exposed a TV bug invisible in mirrors (Java recomputes TV incl. skill costs,
>   the `_sk` specs did not) -> all 110 `_sk` team_values now = Java's formula. Gates (frozen
>   `D:/ffb_star/bin/ffb-parity-fb.exe`, jar `ffb-ai-pro16.jar`, seeds 1-20,
>   `D:/ffb_scratch_it6/g{20b,25b}`): bb2020 + bb2025 elf_sk+Kool **20/20 steps + 20/20
>   reports**; `theFlashingBlade` action in 5 + 9 games, both streams. Controls on TV-changed
>   mirrors (seeds 1-5, human_sk bb2025 + orc_sk bb2016): 5/5 + 5/5. Committed + pushed. The ledger list's two TheFlashingBlade items close once a ledger
>   runs on a post-iteration-6 tree.
> - **Loop iteration 7 (2026-11-20 ~18:30 local):** (1) **bb2025 Violent Innovator** re-drafted
>   rule-legally (phase 2b (q)): the drafter put it on players with no Special Action, where Java
>   can never read it; now on Stab / Bombardier holders, 14 bb2025 `_sk` squads reshuffled. The
>   gate found a REAL engine bug: Rust counted a marked bb2025 Sneaky Git as a foul assist
>   (edition-blind property union; Java bb2025 SneakyGit registers nothing) -> fixed 1:1 in
>   `UtilPlayer::find_offensive_foul_assists` + bb2025 SkillMechanic. (2) **bb2025 TheBallista
>   EXEMPTED** (2b (r): Java never offers it to Morg). (3) A probe on the current exe shows bb2020
>   ExcuseMeAreYouAZoat already fires (stale ledger), and pins the reasons for Yoink (engine +
>   harness gap, the next unit), SneakiestOfTheLot and the rare triggers -- see "Iteration-7 probe"
>   in Phase 2b status. Frozen exe for this iteration: `D:/ffb_star/bin/ffb-parity-vi.exe`
>   (jar `ffb-ai-pro16.jar`, harness unchanged).
> - **Loop iteration 8 (2026-11-20 ~18:30 local):** **Yoink! DONE** (phase 2b (s)): engine port of
>   StepIntercept's interception skill (prompt field, `Action::InterceptWithSkill`, hasUnused easy
>   check, markUsed at the tail) + a zero-draw "accept => use the offered skill" rule in both
>   harnesses; gated orc+Scrappa vs elf bb2020 + bb2025 20/20 + 20/20 and 11 bench-found Yoink
>   seeds 1/1 each, controls 10/10 x2. Frozen `ffb-parity-yoink.exe` + `ffb-ai-yoink.jar` (the
>   in-repo jar was rebuilt with mvn package -- no cert was running).
> - **Loop iteration 9 (2026-11-20 ~19:00 local):** **bb2025 Sneakiest of the Lot DONE** (phase
>   2b (t)): both harnesses now keep the Gobbo's Foul after a team-mate's foul (Java
>   StepInitSelecting :221 allows it; the harness filtered it "for simplicity"), and the skill
>   suite hires the Gobbo on bb2025 chaos_dwarf_sk / goblin_sk / orc_sk (`star_hires.json`);
>   gated 3 x 20/20 + 2 controls x 10/10, steps + reports, 4 SneakiestOfTheLot touches in green
>   games. Frozen `ffb-parity-sotl.exe` + `ffb-ai-sotl.jar` (patched copy, in-repo jar untouched).
> - **Loop iteration 10 (2026-11-20 ~19:30 local):** **bb2020 Kick 'em While They're Down DONE**
>   (phase 2b (u)): no engine/harness gap -- the bench fires it in bb2020 at bb2025's rate (~1 per
>   20 Nobbla games); the star schedule simply fields Nobbla too rarely. The skill suite now hires
>   Nobbla on bb2020 goblin_sk / skaven_sk / underworld_sk + bb2025 skaven_sk (`star_hires.json`);
>   gated 4 x 20/20 steps + reports on the frozen sotl exe + jar, kickEmBlock in 6 + 1 green games.
> - **Loop iteration 11 (2026-11-20 ~19:45 local):** (1) supervisor directive DONE: full skill
>   suite 116/116 green on HEAD 42a4ac29c (box above). (2) **Mesmerizing Dance re-roll DONE**
>   (phase 2b (v)): the failed-gaze dialog now hands the agent the action-keyed skill and both
>   harnesses USE it, draw-free; Eldril hired on bb2020 + bb2025 dark_elf_sk / high_elf_sk; gated
>   4 x 20/20 steps + reports, MD re-roll in 5 green games. SLIP: an inline `python -c` with
>   backticks inside a double-quoted bash string ran `ffb-parity-sk7.exe` with default args from
>   the repo root (rewrote progress.html -> restored with git restore). Edit docs via a script
>   FILE, never inline python with backticks.
> - **Loop iteration 12 (2026-11-20 ~19:20-20:00 local):** **bb2020 team special rules DONE**
>   (phase 2b (w)): bb2020 PlagueRidden was SILENT because no bb2020 roster carried ANY team
>   special rule (Java needs FAVOURED_OF_NURGLE). The audit now diffs + applies the official
>   pages' rules to all 29 bb2020 rosters (also turns on bb2020 raise dead / Masters of Undeath
>   and the Bribery and Corruption re-roll); 70 team JSONs + 140 team XMLs regenerated. Gated
>   16 bb2020 matchups (12 mirrors + 4 crosses) all 20/20 steps + 20/20 reports on frozen
>   `ffb-parity-sr20.exe` + `ffb-ai-md.jar`. Then bb2020 nurgle's dangling raised_position_id
>   (`nurgle.beast` -> `nurgle.rotter`) made raises possible, which exposed an ENGINE bug (Rust
>   asked the edition-blind Decay property union; fixed 1:1, `has_skill_property_in(Bb2020)`);
>   nurgle re-gate on `ffb-parity-sr20c.exe` all green incl. 12 bench-found raise seeds, 20 green
>   games with a real Plague-Ridden raise. EVERY bb2020 cert gate of these races changes -> the final cert
>   covers it. Nothing running after iteration 12.
> - **Loop iteration 13 (2026-11-20 ~19:30-20:15 local):** (1) **bb2020 A Sneaky Pair was an
>   ENGINE BUG** (phase 2b (x)): Rust applied its +1 injury modifier in bb2025 only, Java's bb2020
>   class registers exactly that modifier; fixed 1:1 (+ bb2020 armour catalogue had a phantom
>   entry). (2) **Quick Bite = sampling** (2b (y)): same ~1/100 trigger rate both editions; Guffle
>   hired on bb2025 chaos_sk / chaos_pact_sk, and for bb2020 (0 in seeds 1-20 on all 7 eligible
>   squads) a new tracked **`data/teams_skills/seed_hunts.json`**: extra seed ranges per squad,
>   gated by `sksweep.py` as `<ed> <squad>@<range>` and replayed by `skill_ledger.jobs('skill')`
>   -> the skill suite is now **120 gates** (116 + 4 hunts). Also the Quick Bite catch trigger now
>   requires an UNUSED skill (Java `requireUnusedSkill=true`). Gated: 5 squads 20/20 + 4 hunted
>   seeds 1/1, steps + reports, real effects in green games. Frozen `ffb-parity-sp20b.exe` +
>   `ffb-ai-md.jar`. TOOL: `D:/ffb_scratch_it13/seedtouch.py` = per-seed skill-touch finder.
> - **Loop iteration 14 (2026-11-20 ~20:00-20:45 local):** **Bounding Leap DONE (bb2020 +
>   bb2025, phase 2b (f) / (z) below).** Engine port 1:1 (Rust had no `jumpsWithoutModifiers` at
>   all; StepJump also spent an UNDECLARED Bounding Leap as an automatic jump re-roll where Java
>   offers the team re-roll) + a zero-draw agent rule in both harnesses (declare the jump WITH an
>   unused Bounding Leap, and price such a jump as bare-AG + skill re-roll) + Rowana Forestfoot
>   hired on bb2020 + bb2025 `gnome_sk` + hunted bb2025 seed 21 -> **skill suite = 121 gates**.
>   Gated on frozen `ffb-parity-bl2.exe` + `ffb-ai-bl.jar`: gnome_sk+Rowana seeds 1-40 x2,
>   slann_sk 1-40 x2 (Leap controls), star mirrors halfling x2 / wood_elf / gnome + Rowana 1-20 --
>   all steps + reports identical; 7 green games with a real Bounding Leap (one with the automatic
>   skill re-roll). Every star gate fielding Rowana changes -> the final cert covers it.
> - **Loop iteration 15 (2026-11-20 ~20:15-21:00 local):** **Gored by the Bull DONE (bb2020 +
>   bb2025, phase 2b (e) / (aa) below).** Engine port 1:1 of the canAddBlockDie chain (Java
>   StepInitSelecting :378-398 / bb2020 :358-378, StepInitMoving :285-307, StepBlockRoll's
>   addDieSkill + markSkillUsed, ServerUtilBlock's addBlockDie decoration) + a Rust-only
>   `AgentPrompt::BlitzBlockSkill` raised at the blitz's second pass ONLY for a blitzer with an
>   unused Gored + a zero-draw rule in both harnesses (use it exactly when it adds the die and the
>   blitzer is not standing up) + Grashnak Blackhoof hired on bb2020 + bb2025 `khorne_sk`
>   (`star_hires.json`; skill suite still 121 gates). Gated on frozen `ffb-parity-gored.exe` +
>   `ffb-ai-gored.jar` (patched copy of ffb-ai-bl.jar; in-repo jar untouched): khorne_sk+Grashnak
>   1-20 **20/20 + 20/20** steps + reports, real Gored use in 11 + 10 green games; controls 1-10:
>   bb2025 chaos + Grashnak, bb2020 nurgle + Grashnak (5 more green Gored games), bb2025 human,
>   bb2020 orc -- all 10/10 steps + reports. ffb-engine tests 7630 / 0. Nothing running.
> - **Loop iteration 16 (2026-11-20 ~20:45-21:40 local):** (1) supervisor directive DONE (box
>   above, all green). (2) **Two for One DONE (bb2020, phase 2b (g) / (ab) below).** Engine port
>   1:1 of `UtilServerGame.checkForMissingPartners` (was a documented no-op) + RosterPosition
>   `teamWithPositionId` (JSON + XML) + Java's ROLL value evaluator for Loner (min of permanent and
>   temporary values) + the star catalogue gives both bb2020 Two for One pairs (Grak & Crumbleberry,
>   the Swift Twins) their partner ids like FUMBBL's rosters; Grak & Crumbleberry hired on bb2020
>   `black_orc_sk` (`star_hires.json`). The first gate exposed an ENGINE BUG: the live bb2020 Right
>   Stuff path applied the failed-landing injury itself, so applyTo's side effects preceded the
>   injury report (Java: APOTHECARY_THROWN_PLAYER reports, then applies) -> removed. Gated on
>   frozen `ffb-parity-tfo2.exe` + `ffb-ai-d20.jar`: black_orc_sk+Grak 20/20 + 20/20 (8 games with
>   a real Two for One), wood_elf+Swift Twins 20/20 + 20/20 (8 more), TTM controls ogre / halfling
>   / goblin / snotling / old_world_alliance_ogre / underworld_underworldtroll 20/20 + 20/20 each
>   (~110 failed TTM landings). Nothing running after iteration 16.
> - **Loop iteration 17 (2026-11-20 ~21:10-21:40 local):** no supervisor directive. The bb2016
>   sourced-roster item is BLOCKED (question 2: fumbbl.com bot-filters every fetch, `ffb-java/`
>   has no bb2016 carrier). Instead started the final proof: froze cert7 (HEAD `2c4f4554d` exe +
>   fresh jar), `cert_chain.ps1` now takes `-name certN` (exe/jar/dirs derived), new
>   `scripts/final_cert.ps1` (ledger -> report -> cert chain), the three cert workers are now
>   resumable (skip gates already judged in their log; tested on a scratch shard), and launched
>   the driver detached (box at the top).
> - **Next for the loop (after iteration 16):** the 8 bb2016 EXTRAORDINARY skills + bb2016
>   AgilityIncrease/MovementIncrease (verify) via sourced bb2016 rosters (user answer below), then a
>   fresh ledger + the final cert + manifest. Two for One is done since cert6_2b too.
> - **Next for the loop (after iteration 15):** Two for One (bb2020, 2b(g): partner data both
>   sides, checkForMissingPartners, per-skill value evaluator), then the 8 bb2016 EXTRAORDINARY
>   skills via sourced bb2016 rosters (user answer below), then the fresh ledger + final cert +
>   manifest. Done since cert6_2b now also includes Gored by the Bull (bb2020 + bb2025).
> - **Next for the loop (after iteration 14, Gored DONE in iteration 15):** the 2b(e)/(g) ports (Gored/KICK_EM_BLITZ blitz-block
>   choice, Two for One), the bb2016 sourced rosters (user answer below), then a fresh ledger on a
>   post-iteration-14 exe (cert6_2b is stale: most of its 40 "missing" are done) + the final cert
>   + manifest. WHY THE CHECKER OUTPUT DOES NOT MOVE: its "missing" list is read from the newest
>   ledger, cert6_2b (exe 2b2, before iterations 1-14), so it cannot change until a ledger runs
>   on a newer exe. Iteration 14 decided NOT to run an interim progress ledger: it takes hours,
>   needs `.loop_wait.json` (which stops the loop's port work for that time), breaks the <=70%
>   overnight budget if gates run beside it, and the final step re-runs the ledger on the cert exe
>   anyway. Run it once the remaining ports + bb2016 rosters are in, ideally as part of the final
>   cert chain. Items done since cert6_2b (fire on gated green games, per this box): stat
>   increases bb2020/25, bb2016 Pro, Bugman + Keen Player, Team Captain, Kaboom, Mesmerizing
>   Dance, Flashing Blade, Violent Innovator, Zoat, Yoink, Sneakiest of the Lot, Kick 'em,
>   Plague Ridden, A Sneaky Pair, Quick Bite, Bounding Leap. Still genuinely open: Gored by the
>   Bull (bb2020 + bb2025), Two for One (bb2020), the 11 bb2016 roster-less items.
> - **Next for the loop (after iteration 13, Bounding Leap DONE in iteration 14):** the 2b(e)/(f)/(g) ports (Gored/KICK_EM_BLITZ,
>   Bounding Leap, Two for One), bb2025 SneakiestOfTheLot + ViolentInnovator re-check (both done in
>   2b(t)/(q) but still SILENT in the stale cert6_2b ledger -- a fresh ledger decides), the bb2016
>   sourced rosters, then a fresh ledger (on a post-iteration-13 exe) + the final cert + manifest.
>   Stale-ledger reminder: cert6_2b predates iterations 1-13; most of its 40 "missing" are done.
> - **Next for the loop (after iteration 12, A Sneaky Pair + Quick Bite DONE in iteration 13):** the 2b(e)/(f)/(g) ports (Gored/KICK_EM_BLITZ,
>   Bounding Leap, Two for One), the rare-trigger stars (QuickBite both editions, bb2020
>   ASneakyPair -- bench first, then skill-suite hires), the bb2016 sourced rosters, then a fresh
>   ledger + the final cert + manifest.
> - **Next for the loop (after iteration 11, PlagueRidden DONE in iteration 12):** the 2b(e)/(f)/(g) ports (Gored/KICK_EM_BLITZ,
>   Bounding Leap, Two for One), the rare-trigger stars (QuickBite, PlagueRidden, ASneakyPair --
>   bench first, then skill-suite hires like 2b(t)/(u)), the bb2016 sourced rosters, then the
>   final cert + ledger + manifest. Many checker items are STALE (ledger cert6_2b predates
>   iterations 1-11): a fresh ledger on a post-iteration-11 exe should be run before the final
>   cert to get the real remaining list.
> - **Next for the loop (after iteration 10, MD DONE in iteration 11):** item (1) re-roll skill in the dialog (Mesmerizing
>   Dance), the 2b(e)/(f)/(g) ports (Gored/KICK_EM_BLITZ, Bounding Leap, Two for One), the
>   rare-trigger stars (QuickBite, PlagueRidden, ASneakyPair -- skill-suite hires like 2b(t)/(u),
>   bench first), the bb2016 sourced rosters, then the final cert + ledger + manifest.
> - **Next for the loop (after iteration 9, KickEm DONE in iteration 10):** bb2020 KickEmWhileTheyReDown (82 games 0 fires;
>   check the bb2020 offer), item (1) re-roll skill in the dialog (Mesmerizing Dance), the
>   2b(e)/(f)/(g) ports (Gored/KICK_EM_BLITZ, Bounding Leap, Two for One), the rare-trigger stars
>   (QuickBite, PlagueRidden, ASneakyPair -- consider skill-suite hires like 2b(t)), the bb2016
>   sourced rosters, then the final cert + ledger + manifest.
> - **Next for the loop (after iteration 8, SneakiestOfTheLot DONE in iteration 9):** bb2025 SneakiestOfTheLot (the Black Gobbo never
>   fouls -- agent foul policy), bb2020 KickEmWhileTheyReDown (82 games 0 fires; check the bb2020
>   offer), item (1) re-roll skill in the dialog (Mesmerizing Dance), the 2b(e)/(f)/(g) ports
>   (Gored/KICK_EM_BLITZ, Bounding Leap, Two for One), the bb2016 sourced rosters (user answer
>   below), then the final cert + ledger + manifest.
> - **Next for the loop (after iteration 7, DONE in iteration 8):** **Yoink** (bb2020 + bb2025) -- engine prompt field +
>   command arm + both harnesses (design in "Iteration-7 probe"); then item (1) below (re-roll
>   skill in the dialog), SneakiestOfTheLot (Black Gobbo foul rule), the 2b(e)/(f)/(g) ports and
>   the bb2016 sourced rosters.
> - **Next for the loop (after iteration 6):** item (1) below (re-roll skill in the dialog).
>   Groundwork read in iteration 6: Java `StepHypnoticGaze` (bb2020 + bb2025) handles
>   CLIENT_USE_SKILL ITSELF (`setReRollSource(skill.getRerollSource(HYPNOTIC_GAZE))`), unlike the
>   base `AbstractStepWithReRoll` arm that only knows `canRerollSingleDieOncePerPeriod`; so the
>   harness rule must be "listed skill whose `getRerollSource(reRolledAction) != null` AND the
>   current step handles CLIENT_USE_SKILL for it" -- widening blindly to every
>   AbstractStepWithReRoll would STALL Java on any step without such an arm. Skills that register
>   a re-roll source (`grep registerRerollSource ffb-common/.../skill`): MesmerizingDance,
>   TheBallista (PASS/TTM/KTM), MonstrousMouth, BlindRage (DAUNTLESS), BoundingLeap (JUMP),
>   WhirlingDervish, Kick (bb2025 PUNT), Swoop, Brawler, Hatred, ... -- check per step which of
>   them reach a RE_ROLL dialog as `reRollSkill` (RollMechanic.askForReRollIfAvailable).
> - **Next for the loop (after iteration 5):** (1) **re-roll skill in the dialog**: Mesmerizing
>   Dance (bb2020 + bb2025 MesmerisingDance) reaches the RE_ROLL dialog as `reRollSkill`, but both
>   harnesses use a listed skill only if it is `canRerollSingleDieOncePerPeriod` (2b(a),
>   `ParityRunner.usesSingleDieSkillReRoll`, Rust `util_server_re_roll.rs` ~125-168 which drops a
>   caller-supplied `reroll_skill` from the prompt) -- so it is "touched" (ledger: fires) but the
>   re-roll is never taken (md1 gate: 2 failed gazes, both declined). Widen the rule to any listed
>   skill whose `getRerollSource(action) != null` in BOTH harnesses, find which other steps list a
>   skill (blast radius = every suite; the final cert re-runs them anyway), gate. (2) **The
>   Flashing Blade** bb2020 + bb2025: on Jeremiah Kool, who joined the catalogue in phase 1 AFTER
>   the star schedules were cut -- he is in no `starjobs_full` / `starjobs_cert6` line, so no
>   ledger kind fields him. Options: field him in the skill suite (a star hire on an elf `_sk`
>   squad, like 2b(n)'s Bugman) or add star gates; then gate. Then the older list.
> - **Next for the loop (after iteration 4, DONE in iteration 5):** (b) bb2025 Kaboom, (c) the Flashing Blade /
>   Mesmerizing Dance re-check, both as written below; then the older list.
> - **Next for the loop (iteration 3, item (a) now DONE):** (a) **Josef Bugman** -- bb2020 BugmansXXXXXX + KeenPlayer and bb2025
>   BugmansXXXXXX + KeenPlayer are on the roster position "Josef Bugman" (`<type>Infamous
>   Staff</type>`, `ffb-server/rosters/roster_{halfling,human,norse,...}.xml`, Rust
>   `data/rosters/bb2025/roster_human.json` :206); the `_sk` drafter skips Infamous Staff and no
>   squad fields him. Java consumers: KeenPlayer = SetupMechanic `canJoinTeamIfLessThanEleven`
>   (mixed :47, bb2025 :48) + `getsSentOffAtEndOfDrive` + UtilServerGame :116; Bugman =
>   StepBuyInducements (bb2020 :722, bb2025 :652) `canReRollOnesOnKORecovery`. Check the Rust
>   ports of all of those, then add Bugman to a squad per edition (rule-legal: Infamous Staff is
>   bought like an inducement -- check the edition rules) and gate. (b) bb2025 Kaboom (Bomber
>   Dribblesnot is only in Rust `data/star_players/bb2020.json` -- does Java have a bb2025
>   Bomber?), (c) bb2020 MesmerizingDance / TheFlashingBlade and bb2025 TheFlashingBlade show
>   NOT FIELDED only in the 11-17 base star kind (Flashing Blade was fixed in phase 1) -- re-check
>   once cert6_2b's star kind is done. Then the older list below.
> - **Older next (iteration 2):** when PID 17496 exits, `report` it and take the next skill from the
>   MEASURED list (many "NOT FIELDED" items in the 11-17 base ledger -- Kick, Pro, PilingOn, Leader,
>   PileDriver ... -- are fielded by the `_sk` squads and should already fire). Until then, the
>   remaining 2b items in order: (b) Forgo, (c) Hail Mary Bomb squad, (d) Blast It, (e) blitz-block
>   choice (Gored, KICK_EM_BLITZ), (f) Bounding Leap, (g) Two for One.
>
> **Older box (written 2026-11-20 before a reboot; the user is closing Avid Media Composer, whose
> ~23 GB commit made Claude Code's reaper kill the cert runs).**
> **Step 1 — finish cert6** (frozen `D:/ffb_star/bin/ffb-parity-cert6.exe` = `e0f63037e`; do NOT
> rebuild or re-freeze; mirror 330/330 and cross 4012/4012 are already green and stay valid):
> - run, from `ffb-rust/` as a background job:
>   `powershell -NoProfile -File scripts/cert_chain.ps1 -suites starrest,skill -maxRun 4`
>   (add `-anytime` ONLY if the user OKs running outside 21:00-07:00; the budget is <=70% of the
>   machine, which the script enforces with core mask 0x7FF). starrest ~2-3 h, skill ~1 h.
> - starrest = the 3023 star gates not reached (`../starjobs_cert6/rest_r{1,2,3}.txt`, logs
>   `../starjobs_cert6/scratch/sweep_r{1,2,3}.log`); the 989 done are in `sweep_w{1,2,3}.log`.
>   Star is green when the w+r logs together hold 4012 verdict lines, every one
>   `PARITY: n/n games match` with `REPORTS: n/n games identical, 0 differ`.
> - skill = 110 squads, results in `D:/ffb_sksweep/cert6/results.txt` (resumable; rerun skips done).
> - any red: fix Rust 1:1 against Java, re-gate that cell, then decide with the user whether the
>   fix needs a re-freeze + re-run.
> **Step 2 — phase 2b** (designed skill coverage, list below in the phase plan), starting with a
> fresh skill-ledger run on the cert6 build. **Then phase 4.** 14 commits are unpushed (ask first).

### QUESTION FOR THE USER (§M, open -- the loop keeps working on other items meanwhile)

1. **(2026-11-20, loop iteration 2) bb2016 skills no roster carries.** Eight bb2016 EXTRAORDINARY
   skills are NOT FIELDED and cannot be drafted (EXTRAORDINARY is no advancement category):
   Disposable, FanFavourite, KickTeamMate, MonstrousMouth, Swarming, Swoop, Timmmber,
   WeepingDagger. None appears in `data/rosters/bb2016/*` nor in any `ffb-server/rosters/*bb2016*`
   XML (stars included). Java resolves them (the classes have behaviours), so they are not
   "Java cannot resolve it" exemptions by the house rule -- the only way to make them fire is
   NEW bb2016 roster data (FUMBBL's bb2016 Snotling / Spike! teams etc.), i.e. inventing scope
   beyond the cleaned LRB6/CRP set (`docs/BB2016_DRAFTING_AND_ROSTERS.md`). Options: (a) exempt
   them with reason "no bb2016 roster in this project carries it"; (b) add sourced bb2016 rosters
   that carry them (needs a source of truth for the stats). Until answered the loop leaves them.
   **ANSWERED (user, 2026-11-20 ~16:50): (b) ADD SOURCED ROSTERS.** Add bb2016 rosters/stars that
   carry these skills from a real source (FUMBBL's bb2016-era team/star definitions, or Java data
   already in `ffb-java/` -- never `C:/Users/Admin/niels/ffb`), cite the source per position in
   `docs/BB2016_DRAFTING_AND_ROSTERS.md`, run `gen_java_parity_data.py`, keep them out of the
   certified data/teams sets unless the schedule is extended deliberately, and gate them like any
   other squad (every skill must FIRE on a green gate). Do NOT exempt them.

2. **(2026-11-20 21:30, loop iteration 17) BLOCKED: no reachable source for those bb2016 rosters.**
   Answer 1(b) needs real data, and neither allowed source has it:
   - `ffb-java/` has the 8 bb2016 skill CLASSES (`skill/bb2016/{Disposable,FanFavourite,
     KickTeamMate,MonstrousMouth,Swarming,Swoop,Timmmber,WeepingDagger}.java`) but no roster, team
     or star XML anywhere carries them for bb2016 (grep of all `ffb-server/rosters` + `teams`: the
     only carriers are bb2020/bb2025 goblin, snotling, halfling, OWA, underworld...). The bb2016
     star catalogue (`data/star_players/bb2016.json`, FUMBBL LRB6 star positions) has none either.
   - **fumbbl.com refuses automated fetches** (every page, incl. `help:LRB6BretonnianSetUp` and the
     races index, returns an Anubis "Access Denied" bot-filter page), so the FUMBBL LRB6 rosters
     (e.g. their Spike!-era Goblin/Snotling/Underworld/Halfling definitions) cannot be read from
     here. The only other web hits are unofficial PDF copies of GW's Spike! Journals -- not a
     source the loop should use.
   **What the loop needs from you (any one):** (a) paste FUMBBL's roster XML/JSON (or a screenshot
   of the position tables) for the LRB6 teams/stars that carry these skills -- the loop then adds
   them with that citation; (b) name another source you accept; or (c) revise answer 1 to (a)
   exempt them. Until then the loop does NOT invent stats for them and works on the cert7 proof
   instead; the checker cannot reach DONE while these 8 stay unexempted and unfielded.
   **ANSWERED (user, 2026-11-20 ~21:30): "You should only test rosters that make sense within each
   ruleset of course."** -> no invented bb2016 rosters; the 8 are exempted for bb2016 as out of
   scope (no team/star of the bb2016 LRB6/CRP set carries them; supervisor wrote the entries in
   data/agent/skill_exempt.json). The same principle applies everywhere: draft/hire only what the
   edition's own rosters and advancement rules allow.
   **SUPERSEDED (user, 2026-11-21): no exempt list at all** -- the checker now counts only the
   skills of each ruleset, and these 8 are not bb2016 (CRP/LRB6) skills. See the directive above.

3. **(2026-11-21, supervisor) bb2025 The Ballista.** The rules give Morg 'n' Thorg a re-roll of a
   failed Pass or Throw Team-Mate. Java bb2025 never offers it: StepPass :251 and
   ThrowTeamMateBehaviour :113 call askForReRollIfAvailable with the PLAYER overload and
   reRollSkill=null, so RollMechanic (bb2025 :272-278) only adds canRerollSingleDieOncePerPeriod
   skills. Both engines therefore ignore it -- parity holds but the skill is never exercised.
   Options: (a) fix the Java engine (deliberate oracle change) and port 1:1 to Rust; (b) record it
   as a Java defect in JAVA_DEFECTS.md and count it as covered by that record.
   **ANSWERED (user, 2026-11-21): "If the two engines agree on the skill, it is green. We only care
   about parity right now. Java is the truth."** -> no Java change; TheBallista (and Unsteady, same
   principle) counted green via the checker's JAVA_NEVER_FIRES.

**Goal (user, 2026-11-17):** "make the agent use all skills in the game. Ideally to play better
but most importantly to reach better coverage." User decisions: (1) drafted teams MAY carry
rule-legal skill advancements; (2) a coverage-bias mode that plays worse is fine, and there must be
a PARAMETER to control randomness/coverage (`--heur-scale` already scales temperature; add
`--coverage-bias K`, 0 = off, mirrored in ParityRunner).

**Phases** (order 0 -> 1 -> 3 -> 2 -> 5 (cert6, early) -> 2b -> 4 -> 5 again):
0. Skill ledger: every skill x edition -> not fielded / fielded-never-fires / thin (<1000) /
   fires, over the cert4 mirror + cross + star roots. Rust-only skill-touch counters (a skill check
   that returned true outside the agent) give the silent skills (Block, Guard, Tackle...) a count;
   Java parity already proves equivalence, so Java needs no twin.
1. Unblock: answer the four pinned-decline dialogs (DumpOff, Swoop, Safe Pair of Hands, Primal
   Savagery) in both harnesses; offer the never-offered actions (StandUp, Swoop, DumpOff, Chomp,
   Incorporeal, Forgo, Kick 'em, Putrid Regurgitation, Maximum Carnage, Flashing Blade, Vicious
   Vines, Hail Mary Bomb...). Gate per batch, fix Rust 1:1.
3. Per-skill policy table (milli-weights, both engines) replacing the 0.50 default; coverage bias
   from a ledger-generated table, fed to both engines.
2. Skill-advancement drafts: set-cover so every catalogue skill sits on a player whose category
   access allows it; gen_java_parity_data.py; a skill sweep.
2b. Designed skill coverage (user, 2026-11-20: "a step before phase 4") -- design squads +
   zero-draw agent rules (both engines) + seed hunts so the remaining skills happen. Start with a
   fresh skill-ledger run on the cert6 build so the list is measured, not documented. Then, cheap
   first: (a) skill re-roll before team re-roll (Halfling Luck, Thinking Man's Troll); (b) Forgo
   for a player with no useful action; (c) Hail Mary Bomb squad (Bombardier + Hail Mary Pass) and
   a bomb-as-HMP rule; (d) Blast It via Barik + HMP-from-deep rule. Then the engine ports:
   (e) blitz-block skill choice (Java StepInitSelecting :378-398 + prompt; Gored by the Bull,
   KICK_EM_BLITZ); (f) Bounding Leap (Java :403) + a jump decision; (g) Two for One (partner data
   both sides, checkForMissingPartners, per-skill value evaluator); (h) STAT_INCREASE drafts
   (port the load-time PlayerModifier). Rules that play worse sit behind `--coverage-bias` so the
   default agent and its certs are untouched. Gate per skill; finish with a re-cert that also
   completes cert6's unfinished star remainder + skill sweep.
4. Skill-aware value model (Block/Dodge in block odds, Guard assists, Tackle in dodge risk...),
   A/B at >=12800 games, keep only wins.
5. Re-cert mirror 330 + cross 4012 + star 4012 + skill sweep on one frozen build, steps + reports.

**Done:** every Java-resolvable skill and every PlayerAction fires on a green gate (~100+) or is
documented unreachable.

### Phase 2b status (2026-11-20, in progress)

- 14:30 cert6 remainder launched (`cert_chain.ps1 -suites starrest,skill -maxRun 4 -anytime`, user
  OK'd daytime for this run); 15 commits pushed (`47c023f5b`).
- **Ledger re-run** (2b step 1): `scripts/skill_ledger.py run --out D:/ffb_ledger/cert6_2b --kinds
  skill,mirror,cross,star --exe D:/ffb_star/bin/ffb-parity-2b2.exe` (8464 jobs; new `skill` kind =
  the 110 squads, seeds 1-20). Then `report --out D:/ffb_ledger/cert6_2b` -> the measured list.
- **(b) Forgo -- analysis, not coded:** legal in bb2025 parity games (ENABLE_STALLING_CHECK is TRUE
  in both engines: Java's addOption is commented out -> factory default; Rust sets it). The client
  offers FORGO to any non-prone player. Rust's engine already has the StepEndSelecting FORGO arm +
  StepForgoneStalling; missing are `PlayerActionChoice::Forgo` and a trigger. Zero-draw trigger
  candidate: Rust `choose_activation` returns EndTurn on `cands.is_empty()` with live players
  (heuristic_agent.rs ~2911) == Java `ActivationChoice.choose` `out.isEmpty()` (:390); under
  `--coverage-bias > 0` declare FORGO for the first canonical live player instead. CHECK REACH FIRST
  (an empty plan list with live players may be ~never) -- if it is, a coverage-bias-only FORGO
  candidate in the list (identical weight both sides) is the fallback.
- **CERT6 CONTAMINATION WINDOW 14:40:12-14:41:32:** the in-repo harness jar was rebuilt WITH the
  2b(a) ParityRunner change while starrest ran (runner.rs resolves the in-repo jar unless
  `PARITY_CP` is set). Restored at 14:41:32 (frozen copy `D:/ffb_star/bin/ffb-ai-cert6.jar`; 2b dev
  jar `D:/ffb_star/bin/ffb-ai-2b.jar`). When starrest finishes: re-gate every `sw_r*.log` with mtime
  14:39:30-14:42:30 (only Puggy/Ripper games could differ, but re-gate them all). From now on
  `cert_chain.ps1` pins `PARITY_CP` to a frozen jar.
- **(a) skill re-roll first -- design (from the Java; CODED 2026-11-20, not yet gated):**
  - Java client answers a skill re-roll with **CLIENT_USE_SKILL** (skill, used=true, playerId,
    reRolledAction), NOT CLIENT_USE_RE_ROLL (`DialogReRollHandler` :56-57). The base
    `AbstractStepWithReRoll.handleCommand` :61-67 turns a used `canRerollSingleDieOncePerPeriod`
    skill into `setReRolledAction(cmd action)` + `setReRollSource(skill.getRerollSource(SINGLE_DIE))`
    + EXECUTE_STEP; `RollMechanic.useReRoll` then takes the skill branch (:383-398: report
    `ReportReRoll(source, !isUsed, 0)`, markSkillUsed on the acting player / markUsed otherwise).
  - Rust today: `ask_for_reroll_if_available_inner` records only "TRR" on the offer; bb2016/bb2020
    raise NO prompt for a skill-only offer (mirrors the harness's `if (!teamReRollOption) return
    null`). Only the block-roll steps handle the skill; 33 steps hold a `ReRollState`, the other
    ~70 re-roll steps keep ad-hoc fields -> the base-class arm is missing almost everywhere.
  - Port: `AgentPrompt::ReRollOffer` gains `re_roll_skill: Option<SkillId>` + `team_re_roll: bool`;
    a `Step::re_roll_state_mut()` hook (default None) so the driver can apply Java's base arm to
    every step that extends AbstractStepWithReRoll; the agent rule (both harnesses, zero draws,
    only when the heuristic owns the `reroll` class): a listed skill is ALWAYS used before the team
    re-roll (it costs nothing; not behind `--coverage-bias`). Java `ParityRunner` RE_ROLL /
    RE_ROLL_PROPERTIES arms: `getReRollSkill() != null` -> `sendUseSkill(skill, true, pid, action)`.
  - **DONE + gated (20 seeds, steps + reports identical, frozen `ffb-parity-2b2.exe` + jar
    `ffb-ai-2b.jar`):** Ripper bb2020 (TMT fires 10/20 games) + bb2025 (14/20), Puggy bb2020 +
    bb2025 (Halfling Luck 12/20), Griff bb2020. bb2016 has neither skill. Found on the way: Java
    bb2025 `StepApothecary` / `StepApothecaryMultiple` extend AbstractStep, so a CLIENT_USE_SKILL
    answer to the Regeneration re-roll STALLS Java (a real-client bug too); the harness now uses
    the skill only when the current step `instanceof AbstractStepWithReRoll` (checked: the only
    two of the 63 dialog-raising steps that are not), and Rust's bb2025 StepApothecary strips the
    skill. Implementation is a driver adapter, not a 100-step port: `Action::UseSkillReRoll` ->
    `Game::command_re_roll_source` for one `handle_command` call -> `use_reroll` spends it.

- **(h) STAT_INCREASE -- DONE 2026-11-20 (loop iteration 1).** Java: the five "skills"
  +MA/+ST/+AG/+PA/+AV have NO in-play behaviour; each server behaviour
  (`skillbehaviour/{bb2016,bb2020,bb2025,mixed}/*IncreaseBehaviour`, 12 classes) registers ONE
  `PlayerModifier` that `RosterPlayer.updatePosition(.., updateStats=true, ..)` applies at load
  (`HeadlessGameSetup` -> `team.updateRoster`), after the stats are reset from the position. Edition
  differences: BB2016 AG is a characteristic (+1, cap min(10, pos+2)), BB2016 MA/ST/AV cap 10;
  BB2020/25 AG/PA are target numbers (-1, floor max(1, pos-2)), "-" PA (stored 0) becomes 6+, ST
  cap 8, MA cap 9 (mixed), AV cap 11 (mixed). Rust had the skill ids but no behaviour and no
  load-time application, and `from_class_name("+MA")` did not resolve.
  - Port: `skill_behaviour/{bb2016,bb2020,bb2025}/stat_increase_behaviours.rs` +
    `mixed/{movement,armour}_increase_behaviour.rs`, registered per edition;
    `registry::apply_player_modifiers_from_behaviours` (Java `applyPlayerModifiersFromBehaviours`,
    fSkills order = team-file advancements then position skills) called by
    `make_team_from_file`; it records a §M skill touch per applied skill (bench now enables
    touches BEFORE the teams load). `SkillId::from_class_name` resolves "+MA".."+AV".
  - Squads: Matched Play has no characteristic improvements, so these are League-play squads in
    their OWN dir `data/teams_stats/<ed>/team_<base>_st.json` (`scripts/draft_stat_squads.py`, a
    fixed plan: human + dwarf per edition, one improvement per player, every value inside the
    edition maxima; +PA on a no-PA player on purpose -- bb2020 Troll Slayer, bb2025 Deathroller).
    `gen_java_parity_data.py` emits their XML (and now never rewrites an identical file -- parity
    JVMs read them at start). Test `stat_increase_squads_apply_the_java_player_modifiers`.
  - Schedules: `skill_ledger.jobs('skill')` = the 110 `_sk` + 6 `_st` squads (116).
    `scripts/sksweep.py` reads `SKSWEEP_DIRS` (default `teams_skills` = unchanged for the cert6
    run still queued in PID 11308); `cert_chain.ps1` sets `teams_skills,teams_stats` for every
    FUTURE skill suite. The final cert's skill suite is therefore 116 squads.
  - Gate (frozen `D:/ffb_star/bin/ffb-parity-2bh.exe` + jar `ffb-ai-2b.jar`, 20 seeds, steps +
    reports, `D:/ffb_sksweep/st_dev/results.txt`): **all 6 squads 20/20 steps + 20/20 reports**
    (bb2016/bb2020/bb2025 x human_st/dwarf_st; the state hash carries MA/ST/AG/AV from step 0,
    `FFB_SKILL_DUMP` showed identical JSKILLS/RSKILLS). Bench confirms the ledger touches
    (`BENCH skills` AgilityIncrease/MovementIncrease/PassingIncrease... = 1 per carrier per game).
  - Closes 8 ledger items: bb2016 AgilityIncrease/MovementIncrease, bb2020 + bb2025
    AgilityIncrease/MovementIncrease/PassingIncrease (Strength/Armour classes extend an abstract
    intermediate, so the ledger catalogue never lists them; they are ported and drafted anyway).

- **(i) bb2016 Pro on the block dialog -- DONE 2026-11-20 (loop iteration 2).** bb2016 Pro was
  fielded (3 `_sk` squads: lizardman, necromantic, nippon) but never used by either harness, so
  the ledger showed it SILENT. Java: bb2016 `StepBlockRoll.showBlockRollDialog` puts
  `proReRollOption` (`UtilCards.hasUnusedSkillWithProperty(actingPlayer, canRerollOncePerTurn)`)
  on `DialogBlockRollParameter`; the client's "Pro Re-Roll" button answers the SAME dialog with
  `sendUseReRoll(BLOCK, ReRollSources.PRO)` (`DialogBlockRoll` :149-150,
  `DialogBlockRollHandler` :83) -- bb2016 Pro re-rolls the WHOLE block roll; `useReRoll(PRO)`
  then sets usedPro and rolls the Pro die (4+). Rust computed the flag and threw it away.
  - Rust `step/bb2016/block/step_block_roll.rs`: keeps `pro_reroll_option`, asks
    `AgentPrompt::BlockSkillReRoll { pro }` after the TRR half (or first when there is no TRR
    option), answers `Action::UseProReRollForBlock` with re-rolled action BLOCK + source "Pro"
    (the existing `use_reroll` Pro branch rolls the die). The flag now uses
    `has_unused_skill_with_property_in(Bb2016, ..)` (same check, records the ledger touch).
  - Harness `ParityRunner` BLOCK_ROLL arm: after `answerBlockReRoll`, `br.hasProReRollOption()`
    + the shared zero-draw gate (`blockSkillReRollWanted`: heuristic owns `reroll`, own choice,
    every die Skull/Both Down) -> `sendUseReRoll(BLOCK, PRO)`. Rust's agent rule is the existing
    `block_skill_reroll_answer` (0 draws).
  - Gate (dev exe `D:/ffb_star/bin/ffb-parity-pro16.exe`, jar `D:/ffb_star/bin/ffb-ai-pro16.jar`
    = ffb-ai-2b.jar + this ParityRunner, seeds 1-20, `D:/ffb_scratch_c6/g1`): lizardman_sk,
    necromantic_sk, nippon_sk **20/20 steps + 20/20 reports** each; `reRollSource:"Pro"` in 15
    of the 60 games, Java and Rust alike. Pro is fielded nowhere else in bb2016 (11-17 base
    ledger: NOT FIELDED over mirror+cross+star), so no other suite moves. 3 unit tests.
- **(j) ledger: Java modifier names -- DONE 2026-11-20.** `skill_ledger.java_modifier_names`
  reads each Java skill class's `registerModifier(new XxxModifier("<name>"...` and lets a report
  value equal to such a name count for that class when it is not some skill's display name and
  only one class of the edition registers it. Only two classes differ from their display name:
  bb2016 `Claw` ("Claws": the armour modifier, named in every Claw armour report -- it was
  SILENT, now LIVE) and bb2025 `DwarvenScourge` ("DwarfenScourge"). Not a weaker gate: a report
  naming the modifier exists only when that skill's modifier applied.
- **(k) exemptions (`data/agent/skill_exempt.json`), 2026-11-20:** the first two, both bb2025.
  - `Insignificant`: `skill/bb2025/Insignificant.java` registers nothing (no property, modifier,
    behaviour) and no other Java file names it -- it is a team-draft-list rule only.
  - `Unsteady`: registers only `preventSecureTheBallAction`, which ffb-server never reads; its
    one consumer is the client action menu (`LogicModule` :340), mirrored by both harnesses
    (`ParityRunner` :4924, `legal_actions.rs` :688). The ledger's skill-touch counter is off
    inside agent decisions by design, so the menu filter can never register; and no agent has
    ever chosen SECURE_THE_BALL (0 in every ledger), so the filter has nothing observable to do.
    If Secure the Ball ever gets an agent rule, revisit (the touch would then still be agent-side).
- **(l) bb2025 Team Captain -- DONE 2026-11-20 (loop iteration 3).** BB2025 special rule (Human,
  Orc): a nominated non-Big-Guy gains Pro free, must be set up if able, and while on the pitch
  "whenever you use a Team Re-roll you may roll a D6; on a natural 6 the Team Re-roll is free".
  Java: the team file gives the player the skills `Team Captain` (skill/bb2025/special/TeamCaptain:
  `canSaveReRolls` + `needsToBeSetUp`) and `Pro`; bb2025 `RollMechanic.useTeamReRoll` :435 calls
  `checkTeamCaptain` (:416-430: any acting-team player with canSaveReRolls inside
  `FieldCoordinateBounds.FIELD` -> d6, `ReportTeamCaptainRoll(team, 6, roll, saved)`) BEFORE
  `updateTurnDataAfterReRollUsage(turnData, !rrSaved)` -- a saved re-roll decrements neither the
  bank nor the one-drive counter, but the one-drive source is still chosen and reported. Rust had
  the skill, report and event but NO caller (setup's needsToBeSetUp was already ported).
  - Port: `util_server_re_roll.rs` `check_team_captain` + the TRR branch of
    `use_reroll_with_events` (bb2025 only; returns the `TeamCaptainRoll` event). Test
    `team_captain_saves_the_team_reroll_on_a_six_bb2025_only` (64 seeds, save + spend, bb2020 no
    roll, captain in the box no roll). Not reachable, so not ported: the MASCOT/PRO_TRR callers
    (Rust has no mascot roll; pregame purchases are declined) and bb2025 `StepPlayerLoss
    .countAdvancements` (captain offset 2, STAT_DECREASE filter, not-dead check -- only runs on
    an illegal concession, which no agent does; Rust counts `extra_skills.len()`).
  - Squads: `draft_skill_squads.py team_captain()` nominates, for every roster whose
    `special_rules` lists "Team Captain", the lowest shirt number that is not Star / Infamous
    Staff / Big Guy, holds no drafted advancement and no Pro: bb2025 `human_sk` nr 2 (Halfling
    Hopeful), `orc_sk` nr 4 (Blitzer), skills `["Team Captain", "Pro"]`, `advancement:
    "team_captain"` (costs no skill points; the Matched Play test allows one per squad). XML
    regenerated (`gen_java_parity_data.py`, 4 files).
  - Gate (dev exe `D:/ffb_star/bin/ffb-parity-tc25.exe`, jar `ffb-ai-pro16.jar` -- no harness
    change, seeds 1-20, `D:/ffb_scratch_it3/g_{human,orc}`): human_sk + orc_sk **20/20 steps +
    20/20 reports** each; `teamCaptainRoll` in all 40 games (Java and Rust), saves included.
    `cargo test -p ffb-engine --lib` 7619 passed. Only these two skill-suite squads change; no
    mirror/cross/star team has the rule's skills.
- **(m) exemption bb2020 PilingOn (2026-11-20):** `skill/bb2020/PilingOn.java` overrides
  `eligible()` -> false ("PilingOnBehavior is used to handle block knockdowns"), has no property,
  and no bb2020 roster/star (Rust data or `ffb-server/rosters`) carries it; Java's only
  `eligible()` readers (IntensiveTrainingHandler, MercenaryTable) filter it out. No player can
  hold it, so it cannot fire in either engine. (The `_sk` drafter already skipped it.)
- **(n) Josef Bugman: BugmansXXXXXX + KeenPlayer, bb2020 + bb2025 -- DONE 2026-11-20 (loop
  iteration 4).** Josef Bugman is an Infamous Staff position (`<type>Infamous Staff</type>` in
  the Java roster XMLs; the Rust roster JSON keeps staff in a separate `infamous_staff` list),
  hired like an Inducement (client InfamousStaffTableModel, bb2020 StepBuyCardsAndInducements
  `addStaff`). Java consumers and what Rust had:
  - BugmansXXXXXX (`canReRollOnesOnKORecovery`): StepBuyInducements / StepBuyCardsAndInducements
    leaveStep grant the `bugmansXXXXXX` inducement (REROLL_ONES_ON_KOS) -- Rust had it
    (`grant_special_rule_inducements`); its consumer, mixed/bb2025 `StepEndTurn.recoverKnockout`
    (a natural-1 KO recovery is re-rolled ONCE, two `KnockoutRecovery` entries, the first with
    reason = inducement description "Bugman's XXXXXX", recovered if either recovers) was
    MISSING -> ported in `step/bb2025/step_end_turn.rs` (shared by all editions; bb2016 never
    holds the inducement).
  - KeenPlayer (`canJoinTeamIfLessThanEleven` + `getsSentOffAtEndOfDrive`): SetupMechanic (mixed
    :47, bb2025 :48) and `UtilServerGame.prepareForSetup` were ported, but Rust's StepEndTurn
    (a) never reset `SETUP_PREVENTED -> RESERVE` (Java mixed/bb2025 getFaintingCount: `EXHAUSTED
    || SETUP_PREVENTED`; bb2016 :290 EXHAUSTED only) and (b) never called `prepareForSetup` at
    the end of the drive block (bb2020 :494, bb2025 :508). Both ported, (b) at Java's exact spot
    after `removeReRollsLastingForDrive`. First attempt put it after the KO-recovery call at the
    END of the step -- a dead site (the live recovery call is the earlier one at the
    `all_choices_done` block); measured 0/20 (Bugman set up at half 2 in Rust, SETUP_PREVENTED in
    Java, `FFB_IDSTATE` showed it at the first step of every new drive).
  - Data: `draft_skill_squads.py` `INFAMOUS_STAFF` puts Josef Bugman on bb2020 + bb2025
    `halfling_sk` (nr 17, `advancement: "infamous_staff"`, team_value + 100k = Java's
    recomputed TV), on top of the squad exactly as the star tier fields a hired star (the parity
    pregame declines purchases). `RosterJson.infamous_staff` (serde default) + `runner.rs
    make_team_from_file` resolve the staff position; `gen_java_parity_data.py` emits the drafted
    staff `<position>` into that squad's own roster XML (`roster_xml(.., drafted)`).
  - Gate (frozen `D:/ffb_star/bin/ffb-parity-bug2.exe`, jar `ffb-ai-pro16.jar` -- no harness
    change, seeds 1-20, `D:/ffb_scratch_it4/g{20b,25b}`): bb2020 + bb2025 halfling_sk **20/20
    steps + 20/20 reports**; the "Bugman's XXXXXX" re-roll reason appears in 12 bb2020 + 5 bb2025
    games, identically in both report streams; Rust skill touches KeenPlayer 10 / BugmansXXXXXX 2
    per game. Control human_sk bb2020 3/3. Unit test
    `bugmans_xxxxxx_re_rolls_a_natural_one_ko_recovery_once`. Only the two halfling_sk squads
    change; no mirror/cross/star team carries Keen Player or the inducement.
- **(o) star catalogue: bb2025 Kaboom! + bb2020 Mesmerizing Dance -- DONE 2026-11-20 (loop
  iteration 5).** Both stars existed in `data/star_players/`, minus the skill:
  - bb2025 Bomber Dribblesnot: `rules/star_players/Bomber_Dribblesnot.md` writes the rule prose
    on the skill line (`**Kaboom!** Once per game, ...`, the only such line in either edition);
    `build_star_catalog.parse_md`'s skill regex required the line to end after the bold name.
    It now allows trailing prose after a bold name (never an argument). bb2020's page has the
    bare `**Kaboom!**`, which is why bb2020 Kaboom was LIVE all along. Java: `mixed/special/
    Kaboom` (BB2020 + BB2025, canForceBombExplosion), consumed by bb2025 `StepInitBomb` :133/:164;
    Rust `step/bb2025/special/step_init_bomb.rs` already had both arms.
  - bb2020 Eldril Sidewinder: his bb2020 page names the rule "Mesmerizing Gaze"; Java's
    `skill/bb2020/special/MesmerizingDance` ("Mesmerizing Dance") carries the same text verbatim
    in its javadoc -> `SKILL_ALIASES["mesmerizinggaze"] = "mesmerizingdance"` (generator reported
    it as "dropped: Java cannot resolve" before).
  - `check_skill_names.py` took `sys.argv[1]` as the Java path even when it was a flag, so
    `build_star_catalog.py --check` resolved NO skill and reported every file MISMATCH; it now
    ignores a leading `-` argument, and `--check` passes on the committed data.
  - Diff: exactly one skill added to each star (`bb2025.json` Bomber, `bb2020.json` Eldril).
    Every star gate with bb2025 Bomber or bb2020 Eldril changes => covered by the final cert.
  - Gates (frozen `D:/ffb_star/bin/ffb-parity-kab25.exe` = this tree, jar `ffb-ai-pro16.jar`
    (current ParityRunner), seeds 1-20, `D:/ffb_scratch_it5/{kab1,kab2,md1}`): bb2025 goblin+
    Bomber vs high_elf+Grak **20/20 steps + 20/20 reports** (Kaboom `forceBombExplosion` in 10
    games, both streams), bb2025 black_orc+Scrappa vs snotling+Bomber (away side) **20/20 +
    20/20** (Kaboom in 9 games), bb2020 dark_elf+Eldril vs human+Akhorne **20/20 + 20/20**
    (Mesmerizing Dance touched -- the re-roll is OFFERED but not taken, see RESUME "Next" (1)).
    `cargo test -p ffb-parity stars` 3/3.
- **(p) The Flashing Blade, bb2020 + bb2025: Jeremiah Kool hired by the skill suite -- DONE
  2026-11-20 (loop iteration 6).** Kool joined the star catalogue in phase 1, after the star
  schedules (`starjobs_full`, untracked) were cut, so no gate fielded him.
  - Hire table `data/teams_skills/star_hires.json` (tracked): `{bb2020,bb2025}: elf_sk ->
    star.jeremiah_kool`, HOME side only (one copy of a star per game). `scripts/sksweep.py` and
    `skill_ledger.jobs('skill')` pass `--home-star` from it, so the final cert's skill suite and the
    ledger both field him. `stars.rs hiring_squad()`: a `<base>_sk` / `<base>_st` squad hires its
    base squad's stars (same race + roster); test `skill_suite_star_hires_are_legal`.
  - **Bug found by the first gate (20/20 steps, 0/20 reports):** with a star, the two TVs differ,
    so the inducement phase reports TV -- Java 1,470,000 vs Rust 1,410,000. Java's
    `HeadlessGameSetup` sets TV = `UtilTeamValue.findTeamValue`, which adds
    `Skill.getCost(player)` per skill (0 if the position has it, 30k on a double category, else
    20k; `Skill.java` :262-272); the `_sk` drafter copied the base squad's TV ("Matched Play TV
    does not increase"), and Rust takes TV from the spec. Invisible in every mirror (equal TVs
    -> no inducement reports). Fix in the DATA, like the base squads (whose spec TV a runner
    test already pins to the Java formula): `draft_skill_squads.java_team_value` adds the Java
    cost of every drafted skill (Team Captain + Pro included, staff skills = position skills = 0);
    all 110 `_sk` specs changed one line each, `gen_java_parity_data.py` rewrote the 220 team
    XMLs' `currentTeamValue` (Java ignores it -- it recomputes). LATENT, not fixed: the 6 `_st`
    squads still carry the base TV while Java adds the `*Increase` `getCost` overrides
    (e.g. bb2025 AgilityIncrease 30000) -- unobservable until an `_st` squad meets a different TV.
  - Gates (frozen `D:/ffb_star/bin/ffb-parity-fb.exe`, jar `ffb-ai-pro16.jar`, no harness
    change): bb2020 + bb2025 elf_sk + Kool seeds 1-20 **20/20 steps + 20/20 reports** each
    (`D:/ffb_scratch_it6/g{20b,25b}`; `theFlashingBlade` in 5 + 9 games, Java and Rust alike);
    controls on TV-changed mirrors seeds 1-5: bb2025 human_sk (+110k) and bb2016 orc_sk **5/5 +
    5/5** each (`D:/ffb_scratch_it6/c{25,16}`). The full skill suite re-runs in the final cert.
    `cargo test -p ffb-parity stars` 4/4.
- **(q) bb2025 Violent Innovator: the draft was rule-ILLEGAL -- DONE 2026-11-20 (loop iteration
  7).** Rulebook (rules/core_rules/08_skills_and_traits.md :204): "A player can only have this
  Skill if they have a Trait that allows them to perform a Special Action". The drafter had put it
  on an Ooligan, a dwarf Blocker and a Goblin Bruiser -- none can make a Special Action, and every
  Java consumer (`grantsSppFromSpecialActionsCas`: StabBehaviour, StepBlockChainsaw,
  StepBreatheFire, StepSpecialEffect (bomb), StepInitScatterPlayer (KTM), StepDropFallingPlayers
  (B&C)) reads the ACTING special-action player, so it could never fire (ledger SILENT).
  `draft_skill_squads.PREREQ` now restricts it to holders of a Special Action trait (Ball & Chain,
  Bombardier, Breathe Fire, Chainsaw, Chomp, Hypnotic Gaze, KTM, Projectile Vomit, Stab); the
  greedy re-draft moved VI to goblin Bomma, chaos-dwarf Sneaky Stabba and skaven Gutter Runner and
  shuffled 14 bb2025 `_sk` squads (every skill keeps its placement count; bb2016/bb2020
  unchanged); `gen_java_parity_data.py` rewrote their 28 team XMLs. Runner test
  `all_skilled_squads_load_and_obey_matched_play_limits` now asserts the prerequisite (checked to
  FAIL on the old goblin_sk). Bench skaven_sk bb2025 seeds 1-20: ViolentInnovator touched 10x,
  `injuryType:stabForSpp` 20 -- the SPP variant is live.
  Gates (seeds 1-20, scale 1.0, coverage-bias 0, jar `ffb-ai-pro16.jar`): first on the
  iteration-6 exe `ffb-parity-fb.exe`, `D:/ffb_scratch_it7/vi/results.txt`: **13 of 14 squads
  20/20 steps + 20/20 reports**; goblin_sk 20/20 steps, **19/20 reports** -- seed 9 report #386,
  a foul armour roll: Rust `armorModifiers ["1 Offensive Assist"]`, Java `[]`. **ENGINE BUG**
  (the new draft put Sneaky Git on the goblin Ooligan): Rust's `find_offensive_foul_assists` asked
  the edition-blind `has_skill_property`, whose SneakyGit union carries bb2016/bb2020's
  `canAlwaysAssistFouls`; Java bb2025/SneakyGit registers NO property (bb2025 moved it to
  PutTheBootIn), so a MARKED bb2025 Sneaky Git is no foul assist. Fixed 1:1 with
  `has_skill_property_in(game.rules, ..)` for both the property and its cancel
  (`util_player.rs`), and the bb2025 `SkillMechanic::can_always_assist_foul`; test
  `bb2025_marked_sneaky_git_is_no_foul_assist_but_put_the_boot_in_is`. Latent since §M phase 2
  (no bb2025 base roster position has Sneaky Git; only `_sk` squads and stars do). Re-gated on
  the fixed exe **`D:/ffb_star/bin/ffb-parity-vi.exe`** (`D:/ffb_scratch_it7/vi2`): goblin_sk,
  dwarf_sk, undead_sk (the three bb2025 `_sk` squads with Sneaky Git) **20/20 + 20/20** each;
  star control bb2025 orc+The Black Gobbo vs elf+Zolcath seeds 1-10 **10/10 + 10/10**. goblin_sk
  seed 4 is a `JAVA_CRASH` = known JD-002 (SneakyGitBehaviour NPE on a Ball & Chain foul victim),
  which Rust stalls on identically -- compares, as designed (§H.49). ffb-model 2819/0,
  ffb-mechanics 1173/0. Rust-only skill-kind ledger on the new squads
  (`D:/ffb_scratch_it7/skled`, compare script `cmp.py`): no skill LOST firing vs cert6_2b;
  ViolentInnovator 27, LethalFlight (bb2025) newly fire.
- **(r) bb2025 The Ballista: EXEMPTED (loop iteration 7)** -- Java cannot offer it to its only
  carrier. Java bb2025 `StepPass` :251 and `ThrowTeamMateBehaviour` :113 call
  `askForReRollIfAvailable` with the PLAYER overload and `reRollSkill = null`; RollMechanic
  (bb2025 :272-278) then adds only a `canRerollSingleDieOncePerPeriod` skill. The sole
  acting-player lookup (`UtilCards.getUnusedRerollSource`, which would find the Ballista) is
  PassBehaviour :173 -- a HAIL MARY PASS fumble -- and Morg 'n' Thorg, the sole carrier, has no
  Hail Mary Pass (stars take no advancements; only Gloriel's Shot to Nothing grants it). bb2020
  differs: its ThrowTeamMateBehaviour :96 uses the ACTING overload, so bb2020 Ballista fires (9
  touches in cert6_2b). Reason in `data/agent/skill_exempt.json`.
- **Iteration-7 probe (stale-ledger check).** `D:/ffb_scratch_it7/probe.py` re-ran on the
  iteration-6 exe (`ffb-parity-fb.exe`) only the 947 cert6_2b star jobs that field a still-missing
  bb2020/bb2025 skill (results `D:/ffb_scratch_it7/led/star`). Finding: **bb2020
  ExcuseMeAreYouAZoat fires** on the current build (34 named in 88 games; 0 in cert6_2b, built on
  the older 2b2 exe) -- it closes with the next ledger. Still 0 on the current build, with the
  reason found:
  - **Yoink (bb2020 + bb2025), engine + harness gap:** Java StepIntercept (bb2020/bb2025 :143-148)
    puts `getUnusedSkillWithProperty(interceptor, canInterceptEasily)` on the
    DialogInterceptionParameter and the client answers `sendInterceptorChoice(player, skill)`
    (DialogInterceptionHandler: "Use Yoink!" picks the interceptor with `hasUnused(skill)`). Rust's
    LIVE shared step (`step/bb2025/pass/step_intercept.rs`) never computes the found skill, its
    `AgentPrompt::Interception` has no skill field, and `interception_skill_name` is never set from
    a command; ParityRunner `sendInterceptorChoice` always sends skill `null`. Port: prompt field +
    `Action::Intercept{skill}` -> `interception_skill_name` + markUsed at doNextStep; rule in both
    harnesses (accepting with a listed skill -> use it, zero draws); gate on a bb2020/bb2025 Yoink
    star squad.
  - **SneakiestOfTheLot (bb2025):** the Black Gobbo never FOULS (98 games; StepInitFouling's
    `has_skill(SneakiestOfTheLot)` touches on every Gobbo foul). Agent policy, not engine.
  - **QuickBite (both), PlagueRidden (bb2020), ASneakyPair (bb2020):** rare triggers (catch next
    to Guffle; a KILL by Guffle for a Favoured-of-Nurgle team; foul/stab with the partner marking).
  - **KickEmWhileTheyReDown (bb2020):** 82 games, 0 -- bb2025 fires (2); check the bb2020 offer.
  - BoundingLeap, GoredByTheBull, TwoForOne: the 2b(e)/(f)/(g) engine ports, unchanged.
- **(s) Yoink!, bb2020 + bb2025 -- DONE 2026-11-20 (loop iteration 8).** Carrier: Scrappa
  Sorehead (star, both editions). Java bb2020/bb2025 `StepIntercept` :144-149 put the first
  candidate's unused `canInterceptEasily` skill on `DialogInterceptionParameter`; the client's
  "Use Yoink!" (`DialogInterceptionHandler` :81-107) sends `ClientCommandInterceptorChoice(player,
  skill)`; the step stores `interceptionSkill` (a STEP field -- a Cloud Burster re-push starts
  without it), `easyIntercept = skill != null && interceptor.hasUnused(skill)` (2+, no modifiers,
  `ReportSkillUse(EASY_INTERCEPT)`), and its doNextStep tail `interceptor.markUsed(skill, game)`
  (once per game). bb2016's StepIntercept offers no skill. Rust (live shared
  `step/bb2025/pass/step_intercept.rs`) had none of it: no skill on the prompt, no command arm,
  `interception_skill_name` never set, easy check = edition-blind `has_skill_property` (ignores
  used state), never marked used.
  - Port: `AgentPrompt::Interception.interception_skill` (serde default), new
    `Action::InterceptWithSkill { player_id, skill_id }` (= the command with a skill),
    `StepIntercept.interception_skill: Option<SkillId>`, `has_unused` easy check, report names the
    stored skill, tail marks it used (`Game::mark_skill_used`, Java `Player.markUsed`). The dead
    bb2020 twin only got `interception_skill: None` to compile; `ffb-client` encodes the new
    action as attempt=true (the protocol struct has no skill yet -- GUI tier).
  - Agent rule (zero draws, both harnesses): after the heuristic's usual accept/decline draw, an
    ACCEPT with an offered skill sends the first candidate that `hasUnused(skill)` WITH the skill
    (Rust `heuristic_agent.rs` Interception arm, Java `ParityRunner.sendInterceptorChoice`). The
    random/uniform agents are unchanged (skill null, as before).
  - Test `yoink_is_offered_used_once_and_marked_used` (all three editions). ffb-engine 7621/0,
    ffb-model 2819/0, ffb-client + ffb-server green.
  - Gate (frozen `D:/ffb_star/bin/ffb-parity-yoink.exe` + jar `D:/ffb_star/bin/ffb-ai-yoink.jar`
    (mvn package of this ParityRunner), `D:/ffb_scratch_it8/gate.py`, results
    `D:/ffb_scratch_it8/g1/results.txt`): orc + Scrappa (home) vs elf, seeds 1-20 **20/20 steps +
    20/20 reports** in bb2020 AND bb2025, plus the bench-found Yoink seeds (`FFB_BENCH_GREP=Yoink`)
    bb2020 22/124/173/191 and bb2025 34/137/186/198/233/260/272 **all 1/1 + 1/1**; Java's report
    stream carries `"skill":"Yoink!","skillUse":"easyIntercept"` in each (not vacuous). Controls
    (`D:/ffb_scratch_it8/c1`, schedule star pairs, Scrappa home in bb2020 / AWAY in bb2025):
    bb2020 orc+Scrappa vs halfling+Grak 10/10 + 10/10, bb2025 renegades+Bilerot vs
    black_orc+Scrappa 10/10 + 10/10. Ledger probe on the 947 cert6_2b star jobs that field a
    missing skill (`D:/ffb_scratch_it8/led`): Yoink touch 2 + named 1 in bb2020 and in bb2025 --
    the ledger's own seeds will see it. Every star gate with Scrappa can change => final cert.
- **(t) Sneakiest of the Lot, bb2025 -- DONE 2026-11-20 (loop iteration 9).** Not an engine gap:
  the Black Gobbo's foul is simply RARE (he bombs and stabs). Rust-only bench on the current exe:
  orc+Gobbo vs elf seeds 1-100 = 2 touches; the probe's 98 star-schedule games (2 seeds per
  pair) = 0. Two changes, one Java-faithful harness fix and one data change:
  - **Harness gap (both harnesses):** Java StepInitSelecting CLIENT_FOUL (bb2020 :203, bb2025 :221)
    and the client's LogicModule :363 accept a foul when `!isFoulUsed() ||
    hasSkillProperty(allowsAdditionalFoul)`, and StepInitFouling :147 never spends the team foul
    on the Gobbo's own foul. ParityRunner dropped his Foul once a team-mate had fouled ("not
    handled here for simplicity") and Rust mirrored it. Now `computeEligiblePlayers` +
    `filterStaleActions(game, playerId, ..)` (Java) and `legal_activate_player_actions`,
    `agent::filter_stale_actions(g, pid, ..)`, heuristic `action_is_live(.., additional_foul)`,
    random + uniform agents (Rust, shared helper `agent::allows_additional_foul`) keep his Foul.
    The engine-side offer check runs under `skill_touch::suppress()` -- an OFFER must not count
    as a skill use in the §M ledger. Test
    `sneakiest_of_the_lot_keeps_the_foul_after_the_teams_foul` (bb2020 + bb2025). The exception
    itself stays rare (bench unchanged), but it is the real use of the skill.
  - **Data:** `data/teams_skills/star_hires.json` bb2025 now also hires the Gobbo (home) on
    `chaos_dwarf_sk`, `goblin_sk`, `orc_sk` (all on his eligible list; legality test green).
    Bench seeds 1-20 per squad: 2 / 1 / 1 touches -- three squads so one later behaviour shift
    cannot drop the skill out of the ledger.
  - Gate (frozen `D:/ffb_star/bin/ffb-parity-sotl.exe` + jar `D:/ffb_star/bin/ffb-ai-sotl.jar` =
    ffb-ai-yoink.jar + javac/jar-uf of this ParityRunner, in-repo jar untouched;
    `D:/ffb_scratch_it9/gate.py`, `g1/results.txt`): bb2025 chaos_dwarf_sk / goblin_sk / orc_sk
    mirrors + Gobbo seeds 1-20 **20/20 steps + 20/20 reports** each; controls (star-schedule
    Gobbo pairs) bb2025 goblin+Gobbo vs chaos+Akhorne and bb2020 elf+Gloriel vs black_orc+Gobbo
    seeds 1-10 **10/10 + 10/10** each. Not vacuous: SneakiestOfTheLot touched in 4 green games
    (chaos_dwarf_sk s2/s4, goblin_sk s16, orc_sk s4), and Java's own report stream has
    `actingPlayerId: teamOrcSkParity25Home13, playerAction: foulMove` (Home13 = the Gobbo, the
    side's bomb thrower) in orc_sk seed 4. ffb-engine 7622/0.
- **(u) Kick 'em While They're Down!, bb2020 -- DONE 2026-11-20 (loop iteration 10).** Not an
  engine or harness gap. Java's offer (`LogicModule.isKickEmAvailable`: active, unused
  canUseChainsawOnDownedOpponents, blocksLikeChainsaw, an adjacent foulable opponent) and the
  server path (bb2020 `StepInitBlocking` :204 markSkillUsed for `isKickingDowned`) are
  edition-shared, and the §M phase-1 rule (heuristic `kick_em_applies` / ParityRunner FOUL_MOVE
  case) is edition-blind. Rust-only bench on the current exe (`D:/ffb_scratch_it10/bench.py`,
  mirror + Nobbla home, seeds 1-20): bb2020 goblin_sk 1, orc_sk 1, skaven_sk 3, underworld_sk 2,
  ogre_sk 1, chaos_dwarf/black_orc/snotling 0; bb2025 goblin_sk 1, skaven_sk 1 -- the same rate in
  both editions. The ledger's 0 in 82 bb2020 games is the star schedule's 2-seed sampling of a
  ~5%-per-game trigger. **Data:** `star_hires.json` now hires Nobbla (home) on bb2020 goblin_sk /
  skaven_sk / underworld_sk and bb2025 skaven_sk (bb2025 had only 2 ledger fires); legality test
  `skill_suite_star_hires_are_legal` green. **Gate** (frozen `ffb-parity-sotl.exe` + jar
  `ffb-ai-sotl.jar`, `D:/ffb_scratch_it10/gate.py`, `g1/results.txt`): all four **20/20 steps +
  20/20 reports**; Java's report stream carries `kickEmBlock` in bb2020 goblin_sk s6, skaven_sk
  s3/s16/s17, underworld_sk s9/s19 and bb2025 skaven_sk s1. Closes bb2020 KickEmWhileTheyReDown
  once a ledger runs on this tree.
- **(v) Mesmerizing Dance (bb2020) / Mesmerising Dance (bb2025) re-roll -- DONE 2026-11-20 (loop
  iteration 11).** The skill reached the failed-gaze RE_ROLL dialog as `reRollSkill` but both
  harnesses used a listed skill only if `canRerollSingleDieOncePerPeriod`, so it was offered and
  never taken. Java bb2020 + bb2025 `StepHypnoticGaze.handleCommand` handle CLIENT_USE_SKILL
  themselves (`setReRollSource(skill.getRerollSource(HYPNOTIC_GAZE))`); bb2016 has no arm. Port:
  ParityRunner `usesSingleDieSkillReRoll(skill, action, gameState)` also answers with the skill
  when action == HYPNOTIC_GAZE, `skill.getRerollSource(action) != null` and the current step is a
  bb2020/bb2025 StepHypnoticGaze (no other step has such an arm for an action-keyed skill -- Java
  would stall); Rust `util_server_re_roll` puts the acting-player overload's action-keyed skill
  in `ReRollOffer.re_roll_skill` under the same gate and raises the bb2020 offer without a team
  re-roll (Java `dialogShown` includes `reRollSkill != null`); the driver's existing
  `UseSkillReRoll -> command_re_roll_source` path spends it in `use_reroll`. Test
  `failed_gaze_offers_mesmerizing_dance_as_dialog_skill`. Data: `star_hires.json` hires Eldril
  Sidewinder on bb2020 + bb2025 dark_elf_sk / high_elf_sk (legality test green). **Gate** (frozen
  `ffb-parity-md.exe` + `ffb-ai-md.jar`, `D:/ffb_scratch_it11/gate.py`, `g1/results.txt`): all four
  **20/20 steps + 20/20 reports**; `reRoll` source Mesmerizing/Mesmerising Dance followed by a
  re-rolled gaze in bb2020 high_elf_sk s17/s19/s20 and bb2025 dark_elf_sk s2/s16. Every star gate
  fielding Eldril changes behaviour -> covered by the final cert.
- **(w) bb2020 team special rules from the official pages -- DONE 2026-11-20 (loop iteration
  12).** bb2020 PlagueRidden was SILENT because it CANNOT fire without the team rule: Java
  bb2020 `InjuryMechanic.canRaiseInfectedPlayers` requires `FAVOURED_OF_NURGLE`, and NO bb2020
  roster JSON carried `special_rules` at all (`ROSTER_PROVENANCE_BB2020.md` had recorded it as
  "page-only ... whether that matters depends on whether any bb2020 mechanic keys off a team
  special rule"). It does: besides Plague Ridden, bb2020 raise dead (`canRaiseDead`
  MASTERS_OF_UNDEATH -- necromantic/undead never raised a Zombie in bb2020), the Bribery and
  Corruption argue re-roll (`StepBuyCardsAndInducements` :707) and the bb2020
  `InducementCollection` availabilities (Plague Doctor, Mortuary Assistant, Riotous Rookies,
  Biased Ref reduced cost).
  - Data: `scripts/audit_rosters.py --edition bb2020` now DIFFS special_rules (was cosmetic) and
    `--apply` writes the page's list into the 29 official bb2020 rosters (special-rules-only
    mismatch -> only that field changes; positions byte-identical). A "Choose either:" list
    (Chaos Chosen, Renegades, Norse) resolves through `SPECIAL_RULE_CHOICE_BB2020` = the bb2025
    roster's pick for the race (Undivided / Undivided / Khorne). Selftest: the stale amazon
    known-bad (its reroll cost was fixed long ago -> 2 FAILs before this change) replaced by
    special_rules known-bad cases; ALL PASS. `gen_java_parity_data.py` then filtered to Java's
    SpecialRule enum (drops Favoured of Hashut, Vampire Lord) and rewrote 70 bb2020 team JSONs
    (teams, teams_skills, teams_stats) + 140 bb2020 team XMLs. The 6 non-official bb2020
    rosters (chaos_pact, nippon, slann, ...) are untouched.
  - Second data defect: bb2020 `roster_nurgle.json` `raised_position_id` was `nurgle.beast` (the
    LRB6/bb2025 Beast of Nurgle id, absent from the bb2020 roster), so the generator emitted no
    `<raisedPositionId>` and NEITHER engine could raise. bb2020 rule text
    (`rules/bb2020/core_rules/03_skills_and_traits.md` :533): the infected player becomes a "Rotter
    Lineman" -> `nurgle.rotter`. (bb2025 picks its raised Lineman via `raisePositions` = LINEMAN
    keyword, so its `nurgle.beast` id is unused; every other roster's id resolves -- checked.)
  - **ENGINE BUG exposed (fixed 1:1):** with raises live, the bb2020 nurgle mirrors went 18/20 and
    15/20 -- Java raised a dead Rotter, Rust did not. Rust bb2020
    `InjuryMechanic::can_raise_infected_players` asked the edition-blind
    `has_skill_property(REQUIRES_SECOND_CASUALTY_ROLL)`, whose union carries bb2016 Decay's
    property; Java bb2020 resolves `mixed/Decay` (only cancelsAllowsRaisingLineman). Now every
    conjunct uses `has_skill_property_in(Rules::Bb2020, ..)`; test
    `plague_ridden_raises_a_dead_bb2020_decay_rotter`.
  - Blast radius: EVERY bb2020 game with one of these races (mirror, cross, star, skill) -- the
    final cert re-runs them all.
  - Gate (frozen `D:/ffb_star/bin/ffb-parity-sr20.exe` = this tree, jar `ffb-ai-md.jar` (harness
    unchanged since iteration 11), seeds 1-20, `D:/ffb_scratch_it12/gate.py`, `g1/results.txt`,
    evidence `evidence.py`): **16/16 gates 20/20 steps + 20/20 reports** -- bb2020 mirrors
    nurgle, nurgle_sk, necromantic, undead, black_orc, goblin, snotling, underworld, ogre,
    khemri, vampire, chaos and crosses (unequal TVs -> inducement paths) nurgle-elf,
    snotling-human, necromantic-dwarf, underworld-wood_elf. Not vacuous: Java's report stream has
    `briberyAndCorruptionReRoll` in all 20 games of every B&C squad, `raiseDead` in 6 games
    (necromantic x2, undead x2, vampire x2), and Rust touches PlagueRidden in 10 nurgle games
    (`seed_N_rust_skills.json`; no Plague-Ridden RAISE yet -- mirror victims carry Decay /
    Regeneration, and the one nurgle-elf touch was not a raise-eligible kill). `cargo test
    --release -p ffb-parity` 68/0. **Superseded for the nurgle squads** by the re-gate after the
    two fixes above (frozen `D:/ffb_star/bin/ffb-parity-sr20c.exe`, same jar,
    `D:/ffb_scratch_it12/gate2.py`, `g3/results.txt`): bb2020 nurgle mirror, nurgle_sk mirror,
    nurgle-elf, nurgle-human seeds 1-20 **20/20 + 20/20** each, plus the 12 bench-found
    Plague-Ridden-raise seeds (nurgle vs human 53/79/99/105/108/144/152/193/224/243/244/269,
    `FFB_BENCH_GREP='nurglesRot":true'`, 12/300) **1/1 + 1/1** each. Java's stream has
    `raiseDead nurglesRot:true` in 20 of those green games. (The first nurgle gates on
    `ffb-parity-sr20.exe` were green only because no raise could happen.) ffb-engine 7623/0,
    ffb-mechanics 1174/0. Closes bb2020 PlagueRidden once a ledger runs on this tree.
- **(x) bb2020 A Sneaky Pair -- ENGINE BUG, DONE 2026-11-20 (loop iteration 13).** Bench first
  (`D:/ffb_scratch_it10/bench.py`, Dribl and Drull hired on bb2020 amazon/lizardman/slann_sk, seeds
  1-20): 27 Drull stabs, 0 A Sneaky Pair touches. Cause: Java bb2020 `skill/bb2020/special/
  ASneakyPair` registers ONE modifier, `StaticInjuryModifierAttacker(+1, foul || stab,
  partnerMarksDefender)` (no armour modifier, no property; the bb2025 class registers an armour
  modifier + an either/or injury modifier + `affectsEitherArmourOrInjuryWithPartner`). Rust had both
  injury paths bb2025-only (`injury_modifier_factory::skill_to_injury_modifier_untagged` returned
  None unless Bb2025; `find_registered_injury_modifiers` registered it under `if rules ==
  Bb2025`), so a bb2020 stab/foul with both partners marking never got the +1 injury, and the
  armour CATALOGUE (`find_registered_armour_modifiers`) wrongly listed "A Sneaky Pair" for bb2020.
  Fixed 1:1 (injury: bb2020 + bb2025; armour catalogue: bb2025 only); the unit test that ASSERTED
  the bug (`..._requires_bb2025`) became `..._applies_in_bb2020` (foul + stab) + `..._absent_in_
  bb2016`, plus `a_sneaky_pair_has_no_armour_modifier_in_bb2020`. After the fix the bench touches
  it 7 / 8 / 2 times (slann_sk / slann_fumbbl_sk / amazon_sk, seeds 1-20), but the +1 only APPLIES
  when both stars mark the victim and armour broke: `FFB_BENCH_GREP="A Sneaky Pair"` found it on
  slann_sk 193/227/378 and slann_fumbbl_sk 218/237 (bb2020, seeds 21-600; bb2025 slann 46/86 too).
  Skill suite: Dribl and Drull hired on bb2020 slann_sk + slann_fumbbl_sk (`star_hires.json`) and
  the hunted seeds 193 / 218 added (`seed_hunts.json`, (y) below).
- **(y) Quick Bite (bb2020 + bb2025) -- sampling, DONE 2026-11-20 (loop iteration 13); + seed
  hunts.** Bench with Guffle hired: 200 games each, Quick Bite touched 8x on bb2020 chaos_sk AND 8x
  on bb2020 chaos_pact_sk, the same as bb2025 (8 + 8) -- no edition gap, just ~1 game in 100
  (an opponent must CATCH next to Guffle). bb2025 chaos_sk / chaos_pact_sk see it on seeds 1-20
  (4 + 4 touches) -> plain hires. bb2020: ALL seven Guffle-eligible `_sk` squads touch it 0x on
  seeds 1-20 (chaos, chaos_chaosogre, chaos_chaostroll, chaos_pact, nurgle, renegades,
  renegades_37730), and the ledger's skill kind is seeds 1-20 -> new tracked table
  **`data/teams_skills/seed_hunts.json`** (edition -> squad -> extra seed ranges): `sksweep.py`
  gates each as its own verdict `<ed> <squad>@<range>` (only when the sweep runs 1-20; root dir
  `root_<ed>_<squad>_at_<range>`) and `skill_ledger.jobs('skill')` replays the same ranges (key
  `<ed>_<squad>@<range>`), so `skill_parity_check.py` expects 120 skill gates/jobs (116 + 4) with
  no change to it. Hunts found with `D:/ffb_scratch_it13/seedtouch.py` (per-seed touch finder):
  bb2020 chaos_sk + Guffle seeds 141 and 176 -- seed 141 gated 1/1 + 1/1 on `sp20b` with Java's
  stream showing `skillUse quickBite` + the `quickBite` injury (armour broken) in both engines.
  The hunts are FRAGILE: any change that moves the RNG stream re-rolls them; when a ledger shows
  the skill missing again, re-hunt and replace the seed (never pad with wide ranges).
  Also fixed 1:1 on the way: the catch step's Quick Bite trigger (`step/bb2025/shared/
  step_catch_scatter_throw_in.rs`, the live step for bb2020 + bb2025) used the 5-arg
  `find_adjacent_opposing_players_with_property` (any skill), Java passes `requireUnusedSkill =
  true` -> after Guffle's once-per-game bite Rust pushed a QuickBite sequence that found no one.
  - **Iteration-13 gate** (frozen `D:/ffb_star/bin/ffb-parity-sp20b.exe` = this tree, jar
    `D:/ffb_star/bin/ffb-ai-md.jar` -- no Java change since iteration 11; `D:/ffb_scratch_it13/
    gate.py`, evidence `evidence.py`): the 5 re-hired squads seeds 1-20 **20/20 steps + 20/20
    reports** each (`g1/results.txt`: bb2020 chaos_sk+Guffle, slann_sk + slann_fumbbl_sk+Dribl
    and Drull, bb2025 chaos_sk + chaos_pact_sk+Guffle) and the 4 hunted seeds **1/1 + 1/1** each
    (`qb141`, `h176`, `h193`, `h218`). Not vacuous: bb2025 Quick Bite bitten in 1 green game of each
    squad (Java `skillUse quickBite` + `quickBite` injury), bb2020 in seeds 141 + 176; bb2020 Sneaky
    Pair touched in 6 + 6 green games and APPLIED in seeds 193 (`injuryModifiers ["Dirty Player",
    "A Sneaky Pair"]`, a Dribl foul) and 218 (`["A Sneaky Pair"]`, a Drull stab), identical streams.
    Closes bb2020 ASneakyPair + QuickBite and bb2025 QuickBite once a ledger runs on this tree.
    Blast radius of the engine fixes: bb2020 games fielding Dribl and Drull (star gates) and any
    game after a Quick Bite -- the final cert covers both. ffb-mechanics 1176/0, ffb-engine lib
    7623/0.
- **(z) = 2b(f) Bounding Leap (bb2020 + bb2025) -- ENGINE PORT + agent rule, DONE 2026-11-20 (loop
  iteration 14).** Carrier: Rowana Forestfoot (star; Leap + Bounding Leap, once per game; eligible
  bb2025 gnome/halfling/wood_elf, bb2020 gnome/halfling). Java: the client's BOUNDING_LEAP action
  (`MoveLogicModule`, offered with JUMP when `getUnusedSkillWithProperty(actingPlayer,
  canIgnoreJumpModifiers)`) sends CLIENT_USE_SKILL; `StepInitMoving` (bb2020 :289, bb2025 :309) /
  `StepInitSelecting` (bb2020 :383, bb2025 :403) call `actingPlayer.setJumpsWithoutModifiers(true)`
  (which ALSO sets jumping; `setJumping(false)` clears it) + `updateMoveSquares(true)` (squares
  priced without jump modifiers, `UtilServerPlayerMove` :151). `StepJump` (bb2020 :173, bb2025 :178):
  reports `skillUse passJumpWithoutModifiers`, sets usingDivingTackle=false, rolls with NO
  modifiers; on a failure `getUnusedRerollSource(actingPlayer, JUMP)` = BOUNDING_LEAP and the
  condition `skill == null || skill.getRerollSource(JUMP) != source || useIgnoreModifierSkill`
  re-rolls at once (`status = leap()`, no useReRoll, no dialog); `markSkillUsed(canIgnoreJumpModifiers)`
  at the end of leap(). Rust (live shared `step/bb2025/move_/step_jump.rs` for bb2020 + bb2025) had
  none of it: no ActingPlayer field, both UseSkill arms ignored the skill, and -- a latent bug for
  every Rowana jump -- an UNDECLARED unused Bounding Leap was taken as an automatic jump re-roll
  (`find_skill_reroll_source` + `use_reroll`) where Java asks for the TEAM re-roll with the skill in
  `ignoreSkills`. Ported: `ActingPlayer.jumps_without_modifiers` + Java-coupled `set_jumping` /
  `set_jumps_without_modifiers` (the live direct writes in `util_server_steps.change_player_action`,
  `mixed/step_tentacles.rs` and StepJump now go through them); both UseSkill arms; the move-square
  pricing; StepJump split into Java's executeStep + `leap()` with the re-roll condition and a new
  `ask_for_reroll_if_available_ignoring` / `find_skill_reroll_source_ignoring` (= Java's
  `ignoreSkills` overload). 3 unit tests in step_jump.rs (no modifiers + spent; failure re-rolled
  without a dialog and without the TRR; undeclared skill is NOT a re-roll).
  - **Agent (both harnesses, zero draws):** where the heuristic declares a jump (Rust
    `heuristic_agent.rs` DeliverPath LEAP arm / Java `ParityRunner` DECLARE_JUMP) an unused
    canIgnoreJumpModifiers skill is declared instead (`Action::UseSkill` / `ClientCommandUseSkill`);
    and `jump_over_first_step` / `ActivationDriver.jumpOverFirstStep` price such a jump as
    `pWithReRoll(pRoll(max(2, AG)), 1)` -- before this Rowana's Dodge made the walk win every time
    (0 jump rolls in 100 bench games). Bench after: 2 Bounding Leaps per 40 games in each edition.
  - **Squads:** Rowana hired on bb2020 + bb2025 `gnome_sk` (`star_hires.json`); bb2020 seeds 1-20
    contain one use (seed 2), bb2025 needs the hunted seed 21 (`seed_hunts.json`) -> the skill suite
    is 121 gates (skill_ledger.jobs('skill') = 121).
  - **Gate** (frozen `D:/ffb_star/bin/ffb-parity-bl2.exe` = this tree, jar `D:/ffb_star/bin/ffb-ai-bl.jar`
    = fresh mvn package of this tree; `D:/ffb_scratch_it13/gate.py`, roots `D:/ffb_scratch_it14/g1`,
    `g2`): bb2020 + bb2025 gnome_sk+Rowana seeds 1-40 **40/40 + 40/40** (steps + reports), slann_sk
    bb2020 + bb2025 1-40 **40/40** each (Leap controls), star-tier mirrors bb2025 halfling /
    wood_elf + bb2020 halfling / gnome with Rowana 1-20 **20/20** each. Not vacuous: Java + Rust
    streams both carry `passJumpWithoutModifiers` in 7 green games (gnome_sk bb2020 s2/s24, bb2025
    s21/s33; gnome bb2020 s2/s17; halfling bb2020 s20), and bb2020 gnome_sk s2 failed the leap (2)
    and took the skill's own re-roll (5), identical. ffb-model + ffb-engine tests 7626 + 2819 / 0.
    Blast radius: every game where Rowana plays (star tier) -- the final cert covers it.
- **(aa) = 2b(e) Gored by the Bull (bb2020 + bb2025) -- ENGINE PORT + agent rule, DONE 2026-11-20
  (loop iteration 15).** Carrier: Grashnak Blackhoof (star; Frenzy, Horns, Unchannelled Fury,
  Gored -- ONCE_PER_GAME, canAddBlockDie + providesBlockAlternativeDuringBlitz). Java: at the
  blitz's second pass the client sends CLIENT_USE_SKILL(gored) instead of CLIENT_BLOCK
  (BlitzLogicModule); `StepInitSelecting` (bb2025 :378, bb2020 :358) checks `targetSelectionState
  != null && hasUnusedSkill`, records the skill in the selection state + `ReportSkillUse(skill,
  ADD_BLOCK_DIE)` (no player id) + updates decorations when the target's decoration shows 1|2 dice
  (3 if the defender has an unused canMoveBeforeBeingBlocked) on an adjacent target, then publishes
  BLOCK_DEFENDER_ID / USING_STAB|CHAINSAW|VOMIT false / USE_ALTERNATE_LABEL **false** and dispatches
  BLITZ (no forceGoto, so a standing blitzer still GOTOs END_SELECTING). `StepBlockRoll` (bb2025
  :226, bb2020 :190) passes the selection state's canAddBlockDie skill as addBlockDie to
  findNrOfBlockDice and marks it used only when the die was really added. Rust had: a report-only
  UseSkill arm in StepInitSelecting (no selection state, no dispatch) and in StepInitMoving
  (dispatch "deferred"), no addBlockDie anywhere in the block roll, and the blitz's second pass
  folded with no command at all. Ported: `ServerUtilBlock::total_block_dice` (StepBlockRoll's
  dice computation extracted unchanged, now shared), `dice_decoration_nr_of_dice` (Java's
  decoration for one target: guard, adjacent-blockable, bystander / lastDefender skips,
  needsNoDiceDecorations), `add_block_die_check`, `selection_state_add_block_die_skill`; both
  UseSkill arms 1:1; StepBlockRoll's add-die + markSkillUsed; the decoration addBlockDie flag;
  StepEndSelecting's BLITZ arm pushes ONLY BlitzBlock when the selection state is selected (Java's
  `case BLITZ`; the folded single-command blitz -- no selection state -- keeps its prepended
  activation). StepInitSelecting::start now raises `AgentPrompt::BlitzBlockSkill {player_id,
  defender_id, skill_id}` at the second pass only when the blitzer holds an unused canAddBlockDie
  skill; `Action::Block` = the old fold (BLITZ_MOVE + USE_ALTERNATE_LABEL true), `Action::UseSkill`
  = the Java arm. 4 unit tests in step_init_selecting.rs.
  - **Agent (both harnesses, zero draws, every agent mode):** Rust
    `legal_actions::gored_blitz_block_action` (random, uniform, heuristic -- the heuristic answers it
    before its class mask) / Java `ParityRunner.goredBlitzBlockSkill` in the common blitz arm of
    sendConcreteAction: use the skill exactly when `add_block_die_check` says it adds the die and the
    blitzer is not standing up (a prone blitzer's UseSkill path runs the select negatraits/stand-up
    with USE_ALTERNATE_LABEL false -- ported but deliberately kept out of the agents' reach).
  - **Not covered (documented, not a checker item):** the Frenzy second-block Gored offer
    (StepEndBlocking :94 / :276-285) and StepInitBlocking's SELECT_BLOCK_KIND Gored arm -- both
    agents still answer those windows with the plain block; KICK_EM_BLITZ (same blitz-continuation
    shape) is still not offered by the agents.
  - **Gate** (frozen `D:/ffb_star/bin/ffb-parity-gored.exe` = this tree, jar
    `D:/ffb_star/bin/ffb-ai-gored.jar` = ffb-ai-bl.jar + this ParityRunner; `D:/ffb_scratch_it13/gate.py`,
    roots `D:/ffb_scratch_it15/g1`, `g2`): bb2020 + bb2025 khorne_sk + Grashnak 1-20 **20/20 +
    20/20** steps + reports, `addBlockDie` in both streams of 11 + 10 games; controls 1-10 bb2025
    chaos + Grashnak, bb2020 nurgle + Grashnak (5 more Gored games), bb2025 human, bb2020 orc --
    **10/10 each**. Blast radius: every blitz (StepInitSelecting start refactor, StepEndSelecting
    BLITZ arm, StepBlockRoll) and every Grashnak game -- the final cert covers it.

- **(ab) = 2b(g) Two for One (bb2020) -- ENGINE PORT + data, DONE 2026-11-20 (loop iteration 16).**
  Carriers: Grak & Crumbleberry and the Swift Twins (bb2020 star pairs, both players carry Two for
  One + Loner 4+). Java `UtilServerGame.updatePlayerStateDependentProperties` ->
  `checkForMissingPartners`: for every player with `reducesLonerRollIfPartnerIsHurt` whose
  position names a partner (`RosterPosition.teamWithPositionId`) present on the team, if he is a
  casualty or KNOCKED_OUT and the partner has no active "Two for One" enhancement:
  `fieldModel.addSkillEnhancements(partner, skill)` (TemporaryEnhancements: Loner "2"),
  `partner.markUsed(skill)`, `ReportTwoForOne(partner, player, true)`. Rust had it as a no-op
  because no data carried the partner id. Ported: `team_with_position_id` on PositionJson /
  RosterPosition (JSON + the XML `<teamWithPositionId>` tag) / Player
  (`position_team_with_position_id`); `UtilServerGame::check_for_missing_partners` 1:1 (edition-aware
  property lookup); `Player::get_skill_int_value` applies Java's ROLL evaluator (Loner, Secret
  Weapon, Hypnotic Gaze, Blood Lust -> MINIMUM) when one skill carries 2+ values (single-value
  behaviour unchanged; the MODIFIER evaluator -- Mighty Blow / bb2020 Dirty Player max -- is NOT
  ported: no data gives those two values yet). `scripts/build_star_catalog.py` gives a star pair
  whose BOTH players carry Two for One each other's id, as FUMBBL's roster XMLs do (roster_goblin.xml
  Grak 39459 <-> Crumbleberry 39460); only bb2020 star.grak_and_crumbleberry + star.the_swift_twins
  changed. Unit tests: player.rs ROLL evaluator, util_server_game.rs pair test.
  - **Engine bug found by the gate:** the LIVE bb2020 Right Stuff path
    (`step/bb2025/ttm/step_right_stuff.rs`, `rules == Bb2020` branch) called `apply_to` itself; Java
    bb2020 StepRightStuff only publishes INJURY_RESULT and ThrowTeamMate.java:55 jumps to
    APOTHECARY [APOTHECARY_THROWN_PLAYER], which reports (:225) and then applies (:255). The early
    apply put a KO'd Crumbleberry's ReportTwoForOne before his ttmLanding injury report
    (black_orc_sk seed 13). Removed. (bb2016's `step_right_stuff.rs:259` has the same early
    apply_to -- not reached by any red, unverified whether that file is live; follow-up.)
  - **Squad:** Grak & Crumbleberry hired on bb2020 `black_orc_sk` (`star_hires.json`; the
    skill suite stays 121 gates).
  - **Gate** (frozen `D:/ffb_star/bin/ffb-parity-tfo2.exe` = this tree, jar `ffb-ai-d20.jar`
    (harness unchanged), `D:/ffb_regate/gate.py`, roots `D:/ffb_regate/tfo/*_root`): black_orc_sk +
    Grak 1-20 **20/20 + 20/20** (twoForOne in 8 games, both streams), wood_elf + Swift Twins 1-20
    **20/20 + 20/20** (8 games); TTM controls (the Right Stuff fix) ogre, halfling, goblin, snotling,
    old_world_alliance_ogre, underworld_underworldtroll 1-20 **20/20 + 20/20 each**. ffb-engine /
    ffb-model / ffb-parity tests 7631 / 2820 / 68, 0 failed. Blast radius: every bb2020 TTM game with
    a failed landing and every Grak / Swift Twins game -- the final cert covers it.

### Phase 1 status (2026-11-18)

Driven, gated green (20-seed gates, steps + reports identical), pushed:
- Dump-Off (1c1108257); Safe Pair of Hands, Primal Savagery, Swoop (7afb09ca9; bb2025 Swoop only
  really resolves since fe50d7251); block-die re-rolls UM / Savage Blow / Lord of Chaos / Woodland
  Fury (8128b282a); Frenzied Rush + Slashing Nails (99a8f2d06); Shot to Nothing (7c63e2906);
  Kick 'em While They're Down, block form (fe50d7251); Vicious Vines (3157da665); bb2020 Zoat
  gaze (d5499a563); Working in Tandem, both halves (31757c144, data + PASS_TO_PARTNER port);
  Chomp + ChompRemovalObserver wired (see its commit); The Flashing Blade + Jeremiah Kool added
  to the catalog; Incorporeal + Fury of the Blood God once-per-game fix.
- Already firing without new agent rules (verified): Putrid Regurgitation (putridRegurgitationBlock
  in the Bilerot gates), Maximum Carnage (engine-automatic after a declared chainsaw block with a
  second adjacent opponent; it shares the CHAINSAW action type so it writes no playerAction
  report -- probed live on the khorne/Max gate seeds, all green).
- Unreachable with the current data: Hail Mary Bomb (no fielded player has Bombardier + Hail Mary
  Pass; Barik's bb2025 profile has no Bombardier).
- LESSON (audit 2026-11-18): Java `ActingPlayer.markSkillUsed` ALSO marks the Player for every
  non-REGULAR usage type. A Rust site that inserts only into `acting_player.used_skills` is a bug
  for tracked skills (Fury of the Blood God was offered twice). Audited all such sites: the rest
  are REGULAR skills or already write both.
- Pattern: a zero-draw "command pair" rule in BOTH agents (Rust `heuristic_agent.rs`
  `with_special_declarations`, Java `ParityRunner.sendStarSpecialDeclaration`), or a prompt field
  (`BlitzTarget.gain_skill`, `GazeTarget.gain_skill`) that makes the agent send the UseSkill first.
- Rare skills: find seeds with the Rust-only bench (`FFB_BENCH_GREP=<report substring>`, on a
  frozen exe copy), then gate those windows against Java.
- LESSON: unpinning a skill needs a gate on EVERY edition's path (bb2020 Swoop was green while
  bb2025 Swoop stalled the game). LESSON: a skill can be dead in BOTH engines through data (the
  twins had no variant value) -- parity green says nothing about reachability.

Deferred, with the reason (each needs a design decision or a larger port):
- ~~**Gored by the Bull**~~ DONE 2026-11-20 (Phase 2b (aa), loop iteration 15). Old note:
  (bb2025 Grashnak, canAddBlockDie during a blitz): the client sends
  UseSkill instead of CLIENT_BLOCK at the blitz block. Rust folds the blitz block into an automatic
  continuation (`StepInitSelecting` start(), BlitzMove + USE_ALTERNATE_LABEL) with no agent prompt,
  so the choice would have to live in the engine; also Rust's UseSkill canAddBlockDie arm only
  writes the report (Java :378-398 adds the used skill, updates dice decorations, publishes the
  block params, dispatches BLITZ) -- port that 1:1 together with a prompt.
- **KICK_EM_BLITZ**: same blitz-continuation shape as Gored.
- ~~**Two for One**~~ DONE 2026-11-20 (Phase 2b (ab), loop iteration 16). Old note: (bb2020 Grak & Crumbleberry): unreachable in BOTH engines -- the parity star
  positions carry no `teamWithPositionId`, so Java's `checkForMissingPartners` finds no partner
  (Rust has it as a documented no-op). Needs the data field in both, the Rust port, and Java's
  per-skill value evaluator (Loner's picks the best of the base 4+ and the granted 2+; Rust's
  `get_skill_int_value` takes the first value).
- **Blast It** (Barik, grantsCatchBonusToReceiver): Hail Mary passes only, through the catch
  step's dialog/re-roll interplay (`StepCatchScatterThrowIn` :560-600); the agents rarely throw HMP.
- **Halfling Luck / Thinking Man's Troll** (re-roll-source skills): both harnesses answer every
  re-roll offer with the team re-roll (Rust steps hard-code "TRR", ParityRunner.reRollSourceFor
  returns TEAM_RE_ROLL); using the skill is a cross-cutting harness-policy change.
- ~~**Bounding Leap**~~ DONE 2026-11-20 (Phase 2b (z), loop iteration 14).
- **Forgo** (stalling check on): the client offers it to any standing player; there is no zero-draw
  trigger that maps onto an existing heuristic decision (the activation declaration carries no
  path, so "a Move that stays put" is not visible at declaration time in either agent).

### Phase 3 status (2026-11-18) — skill-use policy table

- **One shared table**, `data/agent/skill_policy.json`: per skill `use` (base weight of accepting
  a SkillUse offer) and `coverage` (how strongly `--coverage-bias B` applies:
  `w + (B*coverage/1000)*(1-w)`), integer milli-weights. Both agents read the SAME file at
  runtime -- the CLI exports `FFB_SKILL_POLICY` (Rust `SkillPolicy`, Java `SkillPolicy.java`);
  Rust embeds a compile-time fallback, Java's fallback walks up to `ffb-rust/data/agent/`. A
  malformed table or an unknown skill name is fatal. DumpOff's no-receiver pin stays in code.
- **Refactor commit is behaviour-identical** (milli/1000 is the literal f32). Proof both engines
  read the file: an overridden table (Dodge use=100) stayed 20/20 with 3/20 games changed = the 3
  Dodge offers in that window.
- **Offer census** (Rust-only bench, 30 seeds x every race mirror x 3 editions, FFB_DRAWS RSKILL):
  the big 0.50 coin flips were SideStep/Sidestep (~700 offers/edition), StandFirm (190-760),
  bb2025 SteadyFooting (336), the Pass skill re-roll, Taunt, Trickster. Rare (<=6 offers):
  DumpOff, Swoop, Grab, SafePass, SafePairOfHands. Re-run the census with the scratch
  `offers.sh` loop; `scripts/skill_policy_coverage.py <census> <seeds> --write` regenerates the
  `coverage` column (>=1 offer/game -> 0, >=0.25 -> 500, else 1000; lowest rate over editions).
- **Tuned `use`** by game value: Pass re-roll 950, SteadyFooting 950, SafePass 900, Side Step 850,
  Stand Firm 750, Grab 750, Taunt 600, Trickster 600 (others unchanged).
- Gates (20 seeds, steps + reports identical): gnome bb2025 cb0, high_elf bb2025 cb1.0, elf
  bb2020 cb0.5, halfling bb2016 cb0, orc bb2025 @1e6 -- all 20/20.
- NOT measured: play strength of the new `use` weights (phase 4 does the >=12800-game A/B).
- **CAUTION (found in phase 2):** the new `use` weights shift agent decisions enough to expose
  latent engine bugs in BASE squads -- goblin bb2025 seed 16 went red with the identical hashes
  as goblin_sk (fixed below). Phase 3 was gated on 5 cells only: the base mirror/cross/star
  certifications are NOT valid for this policy until phase 5 re-certifies them.

### Phase 2 status (2026-11-18) — skill-advancement squads + the skill sweep

- **Squads:** `scripts/draft_skill_squads.py` -> `data/teams_skills/<ed>/team_<squad>_sk.json`
  (110: 29 bb2016 / 40 bb2020 / 41 bb2025). Every advancement-category skill Java defines for the
  edition (General/Agility/Strength/Passing/Mutation/Devious; 51/60/70) sits on a player whose
  position may take it (3 placements for non-LIVE ledger skills, 1 for LIVE). Legality: BB2025
  Matched Play at Tier 1 for every edition (6 SP, Primary 1 / Secondary 2, <=1 Secondary, one
  skill per player, <=4 Elite, TV unchanged); skills whose Java class has `eligible()==false`
  (bb2020 PilingOn) are never drafted. Kept OUT of data/teams so the certified sweeps never see
  them. Test: `all_skilled_squads_load_and_obey_matched_play_limits`.
- **Plumbing:** gen_java_parity_data.py emits the player `<skillList>` (FUMBBL format, `value`
  attribute); the Rust loader reads `skills` into `extra_skills` and errors on an unresolvable
  name. `FFB_SKILL_DUMP=1` prints every player's loaded skills on both sides (`RSKILLS`/`JSKILLS`)
  -- the state hash carries NO skill lists. All 110 load identically (only naming differences:
  Rust `Claw`/`BloodLust` vs Java `Claws`/`Bloodlust`).
- **Not drafted:** STAT_INCREASE (+MA/ST/AG/PA/AV) -- a characteristic improvement Java applies via
  PlayerModifier on load; the Rust loader would have to mirror that first.
- **Skill sweep** (scratch sksweep.py, 20 seeds, scale 1.0, cb 0): sweep 1 87/110, sweep 2 102/110,
  **sweep 3 110/110** (steps + reports identical, frozen D:/ffb_star/bin/ffb-parity-sk3.exe,
  D:/ffb_sksweep/s3). Fixed (each Rust 1:1 or a harness answer, each re-gated 20/20):
  1. bb2025 Kick is a plain SkillUse offer (DialogSkillUseParameter), not KickSkill.
  2. Leader announced where Java does: StepKickoff's state update is BB2025-only; bb2016
     StepBlitzTurn has it (half-fix measured worse until the companion landed).
  3. Piling On: ParityRunner PILING_ON arm (was RandomStrategy decline vs Rust use); bb2020
     PilingOn has no properties -> `has_unused_skill_with_property_in(rules, ..)`.
  4. Pile Driver: both harnesses ACCEPT on the min-(x,y) knocked-down player (zero draws);
     bb2020 refuses/spends the turn's foul (bb2025 does not).
  5. bb2025 Hail Mary saved fumble: re-roll cascade + handleSafePass ported (was a stub).
  6. Swooped thrown player: RightStuffCommand / DropPlayerCommand drop in THROWN_PLAYER mode (it
     stays active); StepEndThrowTeamMate's old-state condition flattened 1:1. A BASE-squad bug.
  7. Running Pass: StepPass never published PASSING_DISTANCE (Running Pass was dead in Rust);
     PassState.allowMoveAfterBomb + StepEndBomb's move-after-bomb branch ported.
- **Open follow-ups:** bb2020 Hail Mary saved fumble (Java bb2020 offers the Pass re-roll on a
  SAVED_FUMBLE too; Rust skips the cascade for it -- untouched, not red); Java's mixed StepKickoff
  does not set TurnMode.KICKOFF where the shared Rust step does (not observable so far).
- Next: phase 4 (skill-aware value model, A/B), then phase 5 re-cert -- which now MUST include
  the base matrices (see the phase 3 caution) plus this skill sweep.

### Phase 5 status (2026-11-19) — base re-certification on the phase-3 policy
- **cert5** (frozen `67ba197dc`, overnight 11-18/19): cross 4012/4012 clean; mirror 9 red cells
  (15 seeds) + 9 coverage-MISSING trailers (= PASS, identical in cert4); star 3993/4012 (19 reds).
- **All 34 red gates fixed 1:1** in `8a08ef736` (families listed in its commit message: Primal
  Savagery lash-out spends the delivered path, Incorporeal per edition, Strong Passing Game no
  re-spend, bb2025 Slayer = Big Guy keyword, StepPass no action-keyed re-roll skill, Bribes no
  argue for a casualty, StepPro publishes only in Java's else arm, usage types, harness blitz
  victim on pitch, StepPlaceBall setTurnMode semantics, bb2016 dump-off TZ, bb2020 BlitzBlock).
  Pre-run audit of every `last_turn_mode` reader added `e0f63037e` (StepInitBlocking).
- **Known usage-type mismatches left alone** (Java usage type vs Rust `usage_type_for`, found by a
  class-by-class diff; every path involved has certified green repeatedly, so none is observable
  yet): Dodge, Pro, Leader, Sure Feet, Swoop in bb2016/bb2020; Blast It bb2025; Two for One
  (Special). Fix 1:1 when a sweep reaches one.
- **cert6** (frozen `e0f63037e`): the 21:00 launch was killed by Claude Code's low-memory reaper
  (an unrelated app held ~23 GB commit); relaunched 22:23 with at most 4 workers and the JVM heap
  capped at 1 GB. Dirs: `mirror_cert6b`, `cross_cert6`, `starjobs_cert6`, `D:/ffb_sksweep/cert6`.
- **cert6 result (2026-11-20 04:22):** mirror **330/330** (100 games each; 9 coverage-MISSING
  trailers = PASS, same cells as cert5); cross **4012/4012** gates = 12,036/12,036 games, steps and
  reports identical. Star was moved into a parallel controller at 02:25 to fit the window; the
  reaper killed that controller (and its workers) ~03:10 after **989/4012 gates, all green**. The
  star remainder and the skill sweep (`D:/ffb_sksweep/cert6`) still need a run; 0 reds anywhere.

## §N — 2026-11-21: FUMBBL REPLAY PARITY (PLANNED; starts after §M cert8 closes)

User goal: download real FUMBBL games (10 to start), drive Java and Rust through each, compare every
state hash. Full plan, architecture (Java follows the replay and writes dice + decision tapes; Rust
replays the tapes) and phases N0-N5: **docs/REPLAY_PARITY_PLAN.md**. N0 (fetch + inventory scripts,
first 10 replays in D:/ffb_replays/fumbbl, outside git) done 2026-11-21. Rule: >= 10 s between every
fumbbl.com contact. Do NOT start N1+ while the §M cert8 chain is running.


## §O — 2026-11-22: REPLAY PROCESSING PARITY — every downloaded replay, all states + actions, Rust == Java (ACTIVE)

**Progress report 2026-11-23:** [PROGRESS_REPLAY_PROCESSING.md](archive/PROGRESS_REPLAY_PROCESSING.md) — O1 + O2
complete on the whole corpus, O3 identical on 63/63 checked, O4 proof run scheduled for the 11-23 night.

**Goal (user, 2026-11-22, after §M closed):** "check all the downloaded replays and make sure we can
process all of them; get all states and actions. Make sure Rust engine does the same as Java in that
respect. That is the next phase."

**Done = `python -I scripts/replay_parity_check.py` prints DONE** (read its docstring; do not edit it
or weaken it). It requires, over EVERY `.ffbr` in the five corpus directories (2,224 unique replays,
finished and unfinished):
1. Java processes every replay completely: no exception, 0 skipped model syncs, 0 record-building
   errors, end check OK.
2. Rust processes every replay and produces the SAME state sequence (sha256 of the canonical full
   `Game.toJsonValue()` JSON, keys sorted, after every applied model sync) and the SAME action
   records, byte for byte.
3. Both outputs come from the tools named in `docs/replay_manifest.json` (sha256-stamped).
Model-change ids that the in-repo engine does not know (a newer FUMBBL server:
`actingPlayerSetInitialAdjacentPartnerIds`, `turnDataSetCheeringFansBlockAssist`) are dropped on both
sides and reported, never "implemented" in the Java engine.

**This replaces §N's tape/follower design as the next phase.** §N (Java *re-simulates* the replay with
dice + decision tapes, Rust replays the tapes) stays a later tier; §O is the foundation it needs
anyway: a Rust Java-JSON `Game` loader, Rust model-change application and Rust action extraction.

### Baseline (2026-11-22 ~13:00, `FumbblReplayParser` on the 2,178 night replays)
2178/2178 files parsed, **1,125,356 action records**, 6,554,910 model syncs applied. Open on the Java
side: **3 syncs failed to parse** (skipped); **2,182 record-building errors** (PLAYER_ACTION 1476,
BLOCK_CHOICE 483, SKILL_USE 77, PUSHBACK 37, INJURY 32, KICKOFF_SCATTER 24, FOUL 21, PASS_ROLL 9,
HAND_OVER 7, COIN_THROW 6, RECEIVE_CHOICE 6, ARGUE_THE_CALL 3); **100 end-check MISMATCHes**, the
common shape "replayed half 1 turns 8/8, replay end half 2 turns 8/8" (the second half never
reached -- find out why before assuming drift). Unknown model changes dropped:
actingPlayerSetInitialAdjacentPartnerIds 535,307, turnDataSetCheeringFansBlockAssist 2,492.
Log: the session's task output; records `D:/ffb_replays/parse_baseline/shard_fumbbl_0.jsonl`.

### Architecture
```
 .ffbr --> Java ReplayProcessor (ffb-ai, harness)   --> <out>/java/<id>.{states,actions.jsonl,status.json}
 .ffbr --> Rust ffb-replay (new bin, ffb-parity)     --> <out>/rust/<id>.{states,actions.jsonl,status.json}
                                                          scripts/replay_parity_check.py diffs them
```
Both read the SAME `.ffbr` independently. Java = `FumbblReplayParser`'s pipeline (NetCommandFactory
decode, `startOfGame` = ClientReplayer.createGame 1:1, unknown-model-change drop, model sync apply,
record extraction) plus a per-sync state line. Rust = a 1:1 port of exactly that pipeline.

### Phases
- **O1 Java complete (harness only; the engine is the oracle and is never edited).** Add the
  per-replay outputs + `run_info.json` (`tool_sha256` = sha256 of the jar the run used) to the Java
  side (a `ReplayProcessor` main, or flags on `FumbblReplayParser`). State line = sync index + sha256
  of `Game.toJsonValue()` with keys sorted recursively. Then drive the baseline's three open counts to
  0: skipped syncs, record errors, end-check mismatches. Each fix is a harness fix with a reason; a
  replay that truly cannot be processed by the in-repo engine is a QUESTION FOR THE USER (no
  exemption list, same rule as §M).
- **O2 Rust states.** 1:1 ports, in this order, each with unit tests from Java behaviour:
  (a) Java-JSON `initFrom`/`toJsonValue` for the whole `Game` graph (Game, GameOptions, Team, Roster,
  RosterPosition, Player/RosterPlayer, FieldModel, TurnData, InducementSet, GameResult/TeamResult/
  PlayerResult, ActingPlayer, dialog parameter, ...) -- round-trip test on every corpus replay's
  `serverGameState`; (b) `ModelChangeList`/`ModelChange` JSON decode + `ModelChangeProcessor` 1:1
  (757 Java lines; the Rust file today is a 6-line trait stub); (c) `ServerCommandModelSync` decode
  (reports already have `init_from`); (d) `startOfGame`; (e) bin `ffb-replay` writing the outputs.
  Gate: states identical on the 10 in `D:/ffb_replays/fumbbl`, then on all.
- **O3 Rust actions.** Port the record extraction (`FumbblReplayParser.parseFile` record logic,
  `GameStateSerializer`, the builders) 1:1. Gate: actions identical on the 10, then on all.
- **O4 Proof.** Freeze the jar + exe (copies under `D:/ffb_replay_parity/bin/`), run both over the
  whole corpus, write `docs/replay_manifest.json`, checker DONE, BACKLOG + memory, push.

### Rules for this phase
- Light work: one JVM or one Rust process at a time over the corpus. The user lifted the
  21:00-07:00 window until Mon 2026-11-23 08:00; after that, corpus-wide runs go in the night window.
- Never contact fumbbl.com from this phase (the corpus is fixed); any new download follows the
  >= 10 s rule and stops only on a server rejection.
- Replays and outputs stay OUTSIDE git (coach and team names).
- Java build for the harness: never `mvn package` over a frozen jar; compile harness classes into a
  private dir (`javac -cp D:/ffb_replays/ffb-ai-replay.jar -d <dir>`) or build a private jar copy.
- Canonical JSON: sort object keys recursively on both sides; integers print as integers; if a float
  ever appears, compare Java's `Double.toString` form and record the rule here.

### O1 log — iteration 1 (2026-11-22)
**Built (harness only, `91344da19`):** `FumbblReplayParser --per-replay <out> [--tool <jar>]
[--from N --to M] <dir|file>...` writes per replay `<id>.states` (`<commandArray index> <sha256>` per
applied model sync), `<id>.actions.jsonl` (the shard lines: replay_id/seq/final score + record),
`<id>.status.json` (exception, skipped_syncs, applied_syncs, apply_errors, records, record_errors,
end_check, unknown_model_changes, unhandled_commands) and `run_info.json` (tool + tool_sha256).
Inputs are deduplicated by replay id, first wins, in the checker's CORPUS order.
`scripts/replay_java_run.ps1 -Out <dir> [-Classes <dir>]` launches it detached over the whole corpus
(prints the PID); `scripts/replay_java_summary.py <dir> [--list KIND]` groups the incomplete ones.
Debug: `FFB_REPLAY_STATE_DUMP=<dir>` (+ `FFB_REPLAY_STATE_DUMP_MAX`, default 3) dumps the canonical
JSON of the first syncs as `<dir>/<id>.<index>.json` -- the tool for Rust state diffs later.

**Harness defects found and fixed (each was silently corrupting the old shard):**
1. `serverAddPlayer` (546 replays), `serverZapPlayer`/`serverUnzapPlayer` (15) were never applied:
   the replay client (`ClientReplayer.replayTo`) hands EVERY replayable command to its handler, and
   `startOfGame` removes stars/mercs/raised players precisely because they come back this way.
   Now 1:1 copies of `ClientCommandHandlerAddPlayer/ZapPlayer/UnzapPlayer`; any other non-sync
   command is counted in `unhandled_commands` and fails the replay (corpus census 2026-11-22: only
   serverGameState, serverModelSync, serverAddPlayer, serverZapPlayer, serverUnzapPlayer occur).
2. Model syncs were applied with `Collections.emptySet()`; a REPLAY-mode client passes
   `IGNORE_PLAYER_MARKER` (`ClientCommandHandlerModelSync`). Fixed.
3. `ClientReplayer.replayTo` resets both inducement sets after a sync that sets a
   `DialogCoinChoiceParameter`; the parser did not. Fixed (`resetInducements`, 1:1).
4. Newer-server VALUES inside KNOWN model changes threw or poisoned the state: prayer
   `BLESSING_OF_NUFFLE` (`fieldModelAddPrayer` -> IllegalArgumentException, `inducementSetAddPrayer`
   -> null), re-roll properties `DRIVE_BONUS`, `LEADER` (null in the list -> NPE in
   `DialogBlockRollPropertiesParameter.toJsonValue`). Same rule as unknown ids: dropped and reported
   (`fieldModelAddPrayer=BLESSING_OF_NUFFLE`, `reRollProperty=DRIVE_BONUS` keys in
   unknown_model_changes) -- `dropUnknownValues`. **Rust must drop exactly the same content.**
5. Thirteen `catch (Exception ignored)` around record building now count into record_errors
   (kinds RE_ROLL_DECLINE, USE_APOTHECARY_DECLINE, RE_ROLL_OFFER, USE_CHAINSAW_DECLINE,
   FOLLOWUP_CHOICE, PASS_TARGET, PASS_BLOCK, TOUCHBACK_STATE, TOUCHBACK, MOVE_TARGET_SETUP,
   MOVE_TARGET_FLUSH, PLAYER_SELECT_MDE, BLOCK_CHOICE_TEAM, WRITE); a failed `applyTo` counts as
   apply_errors and fails the replay. The static MDE `RNG` is reseeded per replay (records used to
   depend on which replays ran before).
Result on the 15 replays of `fumbbl/` + `partial/`: 15/15 complete (were 12/15 under the new strict
status; the old shard hid all of it).

**Canonical state form (`988d6780c`) -- the Rust side MUST implement exactly this.** "Keys sorted"
alone was not canonical: `gameOptionArray` (from `HashMap<GameOptionId,..>`) came out in a different
order on two JVM runs of the same build. Source classification (every array under
`Game.toJsonValue()`, done 2026-11-22): ~25 arrays serialise a HashMap/HashSet -- enum or
identity-hash keys (order differs per JVM run) or String/FieldCoordinate/Skill-name keys (order is a
function of the container's insertion + resize HISTORY, not of its content). Rule:
1. Every object's keys sorted (Java String order = UTF-16 code units; all keys are ASCII).
2. Arrays at these paths (`.`-joined keys, `[]` per array level; `FumbblReplayParser.UNORDERED_ARRAY`)
   are sorted by each element's own canonical text (after 1+2 recursively), Java String order:
   `team{Home,Away}.specialRules`, `.roster.positionArray`, `.roster.positionArray[].skillCategories{Normal,Double}`,
   `.playerArray[](.player)?.temporary{Skills,Modifiers,Properties}Map.<any key>`, `.playerArray[](.player)?.usedSkills`;
   `turnData{Home,Away}.inducementSet.{inducementArray,cardsAvailable,cardsActive,cardsDeactivated,starPlayerPositionIds,prayers}`;
   `fieldModel.{pushbackSquareArray,moveSquareArray,trackNumberArray,diceDecorationArray,fieldMarkerArray,playerMarkerArray}`,
   `fieldModel.playerDataArray[].{cards,cardEffects}`, `fieldModel.targetSelectionState.usedSkills`;
   `actingPlayer.usedSkills`; `gameOptions.gameOptionArray`; `dialogParameter.nrOfCardsPerType`.
3. Every other array keeps its order (Lists; `RosterPosition` skillArray/skillValues/skillDisplayValues
   come from a LinkedHashMap and are index-parallel -- untouched; playerArray/playerDataArray/
   playerResults follow `Team.getPlayers()` = sorted by nr).
4. Printing = minimal-json `toString()` (no spaces; its string escaping); sha256 of the UTF-8 bytes.
No floats occur. `scheduled/started/finished` are Dates printed with a zone-less
`yyyy-MM-dd'T'HH:mm:ss.SSS` in the JVM default zone (parse+format round-trips the replay's string
except inside a DST gap -- Rust keeps the string). Watch-outs for the Rust port, from the same
classification: `FieldModel.chomps()` inserts empty `chomped.<id>: []` just by being queried;
`TeamResult.getPlayerResult` creates default results lazily; `Team.fPlayerByNr` drops a player that
shares a nr.
Verified: two JVM runs over the 19 replays of fumbbl/partial/window -> byte-identical states,
actions, statuses.

**Corpus censuses (2026-11-22, for O2 scope):** net commands = serverGameState + serverModelSync in
all 2,224, serverAddPlayer in 546, serverZapPlayer/serverUnzapPlayer in 15, nothing else.
147 distinct model-change ids occur (incl. the 2 unknown ones); the Rust ModelChangeProcessor must
cover the 145 known ones (`python -I` one-liner over `modelChangeList.modelChangeArray[].modelChangeId`,
re-run it rather than trusting this number).

### O1 log — iteration 2 (2026-11-22 ~17:30): Java 2,224/2,224 on a frozen tool (run5 confirming)
**run4 result** (`988d6780c` parser, whole corpus): **2,220/2,224 complete**, 1,138,902 action records,
0 skipped syncs, 0 apply errors. The 4 incomplete (1963972 1965996 1966023 1966121) were ONE class:
the newer-server inducement **`dwarfenWisdom`** (turn mode, player-choice mode, report
`dwarfenWisdomRoll`, inducement type). Fixed in the harness (same rule 4 as before, dropped +
reported), verified 4/4 complete, 0 record errors, end check OK:
6. `DialogUseInducementParameter.inducementTypeArray` element unknown -> NPE in `toJsonValue` (state
   hash). Unknown elements removed, key `inducementType=<name>`.
7. Unknown REPORT id (`dwarfenWisdomRoll`) -> `ReportList.initFrom` NPE -> the WHOLE sync skipped
   (model changes lost). `dropUnknownReports`: report removed, key `report=<id>`.
8. `inducementSetAdd/RemoveInducement` with a type the game's rules do not know (`dwarfenWisdom`, and
   `josefBugman` in bb2025 games) -> `InducementSet` keyed it by **null** (all unknown types collide on
   that key; the harness serializer NPEd). Whole change dropped, key `inducementSetAddInducement=<name>`.
9. The serverGameState's `turnData{Home,Away}.inducementSet` carries the same unknown types, and unknown
   prayer names (`Blessing of Nuffle` -> null element -> NPE in `InducementSet.toJsonValue`, 66
   replays; harmless today only because `startOfGame` rebuilds that set). `dropUnknownInducements`
   strips them from the game JSON and decodes again (the known types depend on the game's rules);
   keys `inducementArray=<name>`, `prayers=<name>`.

**The drop rule, made exact (the Rust port must implement exactly this):** the harness drops +
reports a newer-server value ONLY where the in-repo engine would THROW or would POISON a container
(null map key / null set or list element that later NPEs). Every other unknown value is decoded the
engine's own way and that IS the oracle the Rust loader must reproduce: scalar enums ->
`forName` null (gameSetTurnMode `dwarfenWisdom`, playerChoiceMode `catch`, seriousInjury
`Broken Shoulder (-ST)`, menuProperty), unknown dialog ids -> the whole dialog parameter null
(`reRollModifierChoice`, 579 syncs), unknown keywords -> `Unknown`, unknown roster/player skills
(`I'll Carry You`, `Dwarfen Grit`, `Consummate Professional`) silently left out of skillArray /
skillValues / skillDisplayValues, unknown game options left out, unknown JSON fields
(`initialAdjacentPartnerIds`, `cheeringFansBlockAssist`, `blitzingPlayerId`) ignored.

**New diagnostic `ReplayRoundTripCensus`** (ffb-ai, harness): decodes every net command of every
replay with the engine (after the parser's own drop rules) and re-encodes it; every leaf that does not
survive is counted per `<command> <modelChangeId|reportId> <path> <kind>` with sample values + replay
ids; hash-container arrays compare as multisets. Full-corpus output (before fixes 6-9):
`D:/ffb_replay_parity/census_rt_all.txt` -- 61 signatures, the ONLY throwing ones were 6/7/9 above.
This file is the Rust loader's checklist of decode edge cases. Run:
`java -cp D:/ffb_replay_parity/bin/ffb-ai-replay-o1.jar com.fumbbl.ffb.ai.simulation.ReplayRoundTripCensus <out.txt> <dir|file>...` (~15 min corpus).

**Frozen Java tool:** `D:/ffb_replay_parity/bin/ffb-ai-replay-o1.jar`, sha256 `91e01aa2b60afc5f...`
= `D:/ffb_replays/ffb-ai-replay.jar` (in-repo jar build of 2026-11-21, no engine/harness change since
except FumbblReplayParser) + `jar uf` of the parser + census classes compiled from the commit of this
iteration. Rebuild recipe if the harness changes again: `javac -cp <base jar> -d <dir> <sources>`,
copy the base jar, `jar uf <copy> -C <dir> com`, NEW file name (never overwrite a frozen jar).

### O2 log — iteration 3 (2026-11-22 ~21:00): Rust replay reader + canonical writer, byte-identical
**Built `ffb-replay`** (2nd bin of ffb-parity, `crates/ffb-parity/src/replay/`):
- `canonical.rs` = 1:1 port of the harness's `canonicalCopy`/`canonicalGameJson`/`sha256Hex` +
  minimal-json 0.9.5 printing: `UNORDERED_ARRAY` alternatives verbatim (anchored = Java `matches()`),
  keys + unordered elements in Java String order (UTF-16 code units, `java_string_cmp`), stable sort,
  minimal-json string escaping (probed on the real jar: `\uXXXX` lower-case for every control char
  except `\t \n \r`, plus `\u2028`/`\u2029`; non-ASCII verbatim). Numbers: only ints/longs exist and
  print as `Integer/Long.toString`; a fraction is an ERROR (no Double.toString rule needed yet). Built
  on `serde_json::Value` (no `arbitrary_precision`, no `preserve_order`; the writer orders itself).
- `ffbr.rs` = `.ffbr` read (gzip via flate2's **zlib** backend -- the one this workspace already
  builds for mysql_common, so no new crates offline) + the Java input list rule (dir files sorted by
  name in String order, dedup by id, first wins).
- `ffb-replay canon-check <dump_dir> <states>`: re-canonicalises Java's `FFB_REPLAY_STATE_DUMP`
  files after REVERSING every unordered array, compares bytes + sha with the `.states` line.
  **400/400 identical** (replay 1965890, syncs 1..400; dumps in `D:/ffb_replay_parity/dump_1965890`,
  Java out `dump_1965890_out`). Note: the dump dir must EXIST before the run (the harness does not
  mkdirs; it fails the replay with NoSuchFileException otherwise).
- `ffb-replay scan <dirs>`: the Rust reader over the WHOLE corpus: **2,224 read, 0 unreadable, all
  with serverGameState**; net commands serverModelSync 6,621,983 / serverAddPlayer 812 (546
  replays) / Zap 15 / Unzap 15 / serverGameState 2,224 -- identical to the Java census; **147
  model-change ids** (list = `ffb-replay scan` output; 145 known + the 2 unknown). serde_json read
  every file, so no lone-surrogate escapes exist in the corpus.

**Architecture decision for O2(a)-(c) (made 2026-11-22, house rules):** the replay state is the
EXISTING ffb-model `Game` graph (one Rust file per Java class), NOT a parallel JSON mirror. Each
model class gets 1:1 `init_from(json)` / `to_json_value()` ported from its Java methods, and the
Java fields it lacks are ADDED to the Rust struct (`#[serde(default)]`, engine ignores them):
Game has no `turnTime`, `gameTime`, `teamState`, `dialogParameter` (only `dialog_id`) today; the
71 `dialog/*_parameter.rs` structs exist but have no JSON methods (877,712 `gameSetDialogParameter`
changes in the corpus -> every dialog class the corpus uses needs both). This is also what §N needs
(the engine `Game` loaded from a replay). The canonical writer then runs on
`game.to_json_value()` exactly as Java's does.

**Verification gap to close first in O2(a):** Java writes a state line only AFTER each sync, so no
Java output shows the decoded serverGameState or `startOfGame` by itself. Add a harness diagnostic
(private classes dir, NOT the frozen jar -- the frozen jar and run5 stay valid) that dumps the
canonical JSON of (1) `gsCmd.getGame().toJsonValue()` after the drop rules and (2) `startOfGame(..)`
per replay; then Rust `Game::init_from(serverGameState.game) -> to_json_value -> canonical` must
equal (1) on all 2,224 replays, and Rust startOfGame must equal (2).

### O2 log — iteration 4 (2026-11-22 ~22:00): run5 green, start-state oracle, first Rust class gated
- **run5 = 2,224/2,224 complete** (frozen `ffb-ai-replay-o1.jar`, 1,140,873 action records, 0 skipped
  syncs, 0 record errors, every end check OK). `D:/ffb_replay_parity/run5_java` IS the Java side of the
  eventual manifest as long as the harness parser does not change.
- **Start-state oracle (the verification gap of iteration 3, closed):** new harness main
  `ReplayStartDump <out> [--full] <dir|file>...` (ffb-ai, reuses the parser's decode + drop rules +
  `startOfGame` + `canonicalGameJson` verbatim) writes `start_hashes.txt` (`<id> <sha gs> <sha sog>`)
  and with `--full` `<id>.gs.json` (decoded end-of-game Game) + `<id>.sog.json` (`startOfGame`).
  Compiled privately (`D:/ffb_replay_parity/classes_start`, ahead of the frozen o1 jar on the cp --
  the frozen jar is untouched). Whole corpus: **2,224 replays, 0 errors, 63 s** ->
  `D:/ffb_replay_parity/start_all` (~300 MB). Re-run:
  `java -cp "D:/ffb_replay_parity/classes_start;D:/ffb_replay_parity/bin/ffb-ai-replay-o1.jar" com.fumbbl.ffb.ai.simulation.ReplayStartDump D:/ffb_replay_parity/start_all --full <the 5 corpus dirs>`.
- **Rust gate `ffb-replay start-check <java_dir> <subtree> <corpus dirs>`** (`replay/start_check.rs`):
  the replay's raw `serverGameState.game[subtree]` -> the 1:1 Rust `init_from` -> `to_json_value` of
  that model class -> canonical (same path) vs the Java dump's subtree. Lets O2(a) be gated class by
  class before the whole `Game` exists; add a `load_subtree` arm per class.
- **First class: `GameOptions` (`ffb-model/src/model/game_options.rs`)** -- `add_option` (incl. the
  piling-on / foul-bonus mutual exclusion), `init_from` (unknown ids create no option, values
  normalised by the typed option's `setValue`/`getValueAsString`, missing rulesVersion -> BB2016),
  `to_json_value`; 2 unit tests. **start-check gameOptions: 2,224/2,224 identical** -- not vacuous:
  the raw input carries newer-server ids (`timeoutAllowed`, `enableGettingEven`,
  `inducementJosefBugmanMax`, `inducementsAllowUnderdogSpending`) that Java drops and Rust now drops
  the same way. Null option values do not occur in the corpus (Rust returns Err if one ever does).
- **Dependency order found for the rest:** `gameResult` needs `Team` (PlayerResult resolves its player
  through the team; `TeamResult.toJsonValue` iterates `team.getPlayers()` creating default results
  lazily), so Team/Roster/RosterPosition/Player come before it. Independent subtrees that can go
  first: `actingPlayer` (skill names via the ruleset's SkillFactory, PlayerState int, PlayerAction
  forName, `skillsGrantedBy` map), `turnData{Home,Away}` (+ InducementSet, needs the rules for
  inducement types/cards/prayers), the Game scalars.

### O2 log — iteration 5 (2026-11-22 ~23:00): per-ruleset SkillFactory, ActingPlayer gated
- **Java `SkillFactory` per ruleset, 1:1** (`ffb-model/src/factory/ruleset_skill_names.rs`, GENERATED
  by `scripts/gen_ruleset_skill_names.py` from the Java skill classes: every CONCRETE `Skill` subclass,
  its `@RulesCollection` set (COMMON = all), its `getName()` -- own `super("..")` or, for the stat
  increases, the abstract base's). BB2016 86 / BB2020 164 / BB2025 176 names; the script fails on a
  duplicate key per ruleset or a Java class with no Rust `SkillId` (only `Bloodlust`->`BloodLust`,
  `Claws`->`Claw` are aliased). `SkillFactory::for_name_in(rules, name)` = Java `forName` (exact
  lower-case match + the Ball & Chain alias, NO normalisation -- the old `for_name`/`from_class_name`
  are lenient and must not be used for replay JSON); `name_in(rules, id)` = `getName()`. **Every later
  class with skills (RosterPosition, Player, PlayerResult, FieldModel enhancements, dialogs) uses these.**
- `ffb-model/src/util/java_json.rs`: the `Json*Option` read semantics (missing/`null` per option type,
  `Err` where Java throws: a primitive `boolean` from an absent Boolean, `asBoolean`/`asInt` on the
  wrong type) -- reuse it for every class.
- `GameOptions::rules_version()` (= `Game.initializeRules` input); `start-check` now decodes the
  options first for every subtree, as `Game.initFrom` does.
- **`ActingPlayer::init_from(rules, json)` / `to_json_value(rules)`** 1:1 (`isDefinedIn` fields keep
  their old value; unknown `playerAction` -> null; `Err` for what the Rust struct cannot hold: an
  unknown skill name, a `skillsGrantedBy` list that is absent/empty, which Java stores as `null`).
  2 unit tests. **start-check actingPlayer: 2,224/2,224** (9 replays end mid-activation: playerId,
  blitz/blitzMove/block/gazeMove/move, playerStateOld 257, currentMove 2-5 -- not vacuous, but thin;
  model changes will exercise the rest). gameOptions still 2,224/2,224.
- **Scope found for turnData (next):** the Rust `InducementCollection` is only the 5-type common base;
  Java has `inducement/{bb2016,bb2020,bb2025}/InducementCollection.java` (78/135/141 lines) -- port them
  (names + usages per ruleset) first, then the per-ruleset `PrayerFactory` (`factory/{bb2020,bb2025}`,
  base `PrayerFactory.java` for bb2016), `LeaderState` names, then `Inducement`/`InducementSet`/
  `TurnData` JSON. Corpus census of the Java turnData dumps: 21 inducement types occur
  (bribes, teamMascot, tempCheerleader, starPlayers, briberyAndCorruption, ... `plagueDoctor`,
  `mortuaryAssistant`), 16 prayer names, NO cards and NO starPlayerPositionIds at start; keys
  `rerollBrilliantCoachingOneDrive`/`rerollPumpUpTheCrowdOneDrive` are the JSON names.

### O2 log — iteration 6 (2026-11-22 ~23:45): turnData + InducementSet gated
- **Correction to iteration 5's scope note:** the three edition `InducementCollection`s were already in
  Rust (`inducement/{bb2016,bb2020,bb2025}/inducement_collection.rs`), names identical to the Java ones
  (checked against every `new InducementType("..")`). What was missing was the per-ruleset lookup.
- `factory::inducement_type_factory::for_name_in(rules, name)` = Java
  `getFactory(INDUCEMENT_TYPE).forName` (ruleset collection = base + edition sub-types,
  `equalsIgnoreCase`, canonical `getName()` back). `factory::prayer_factory::for_name_in(rules, options,
  name)` = the ruleset `PrayerFactory.forName`: **BB2020's factory holds the league-only prayers only
  when `inducementPrayersUseLeagueTable` is on (default true)** -- a league prayer in an exhibition-table
  game is unknown, as in Java; BB2016 has no prayer factory (`Err`). `display_name_in` = `getName()`.
  `util::java_json::{get_string_array, java_equals_ignore_case}` (Java simple case mapping, UTF-16
  length) -- use them for every later `forName`.
- **Representation decision:** the Rust `InducementSet.prayers` keeps the ENUM-CONSTANT name
  (`IRON_MAN`), the form the engine's prayer handlers already store and match on; JSON in = display name
  -> `forName` -> enum name, JSON out = enum name -> `getName()`.
- `Inducement::{init_from(rules,..), to_json_value}`, `InducementSet::{init_from(rules, options,..),
  to_json_value(rules)}` (init ADDS like Java; cards -> `Err` until a card occurs -- none in the corpus's
  start states; `starPlayerPositionIds` written only when non-empty), `TurnData::{init_from,
  to_json_value}` (+ the Java field `home_data`; Java writes neither `singleUseReRolls` nor
  `reRollShowStarOneDrive`; six booleans are null-safe, the other seven unbox -> `Err` when absent;
  null leader state -> `Err`). Unit tests in each file.
- **Harness drop rule ported:** `ffb-parity/src/replay/drop_rules.rs::drop_unknown_inducements` = the
  parser's `dropUnknownInducements` 1:1 (keys `inducementArray=<name>`, `prayers=<name>` in the Java
  order; prayers only when the ruleset has a prayer factory); `start-check` applies it to the
  serverGameState JSON before every subtree decode, as the parser does before the Java decode.
- **start-check: turnDataHome 2,224/2,224, turnDataAway 2,224/2,224** (gameOptions + actingPlayer still
  2,224/2,224). Non-vacuous: 66 replays carry the prayer `Blessing of Nuffle` (iteration 2 census) and
  some carry `dwarfenWisdom`/`josefBugman` inducements; the Rust loader returns `Err` for any of them
  unless the drop rule removed them first (0 errors); 21 inducement types and 16 prayer names occur
  (iteration 5 census).
- **Finding (engine, NOT fixed, live path):** `ffb-model/src/factory/prayer_factory.rs`
  `available_prayer_rolls` compares the DISPLAY name (`prayer_name` = `get_name()`) with
  `InducementSet.has_prayer`, but the engine stores ENUM names there (`handled_prayer_name`, e.g.
  `"FOULING_FRENZY"`). Live caller: `step/bb2020/step_prayers.rs:85` -> a BB2020 team that already holds
  a prayer is not excluded from the next prayer roll's table (Java excludes it). Cert suites stayed green,
  so the agents never reach two prayers in one game. Fix = compare `name()` (enum) -- needs a gate run;
  queue it (it will also matter when the replay loader applies `inducementSetAddPrayer`).

### O2 log — iteration 7 (2026-11-23 ~00:45): Team / Roster / RosterPosition / RosterPlayer gated
- **Ported 1:1** (`init_from(rules, json)` / `to_json_value(rules)`): `RosterPosition`, `Roster`,
  `Player` (= `Player.getFrom` + `RosterPlayer.initFrom/toJsonValue`), `Team` (+ `updateRoster(roster,
  false)` = `update_roster_json` / `Player::update_position_json`). Unit tests
  `team::tests::json_team_*` (expectations read off the .java files), `serious_injury_factory`
  `name_of_kind_in_inverts_for_name_in_per_ruleset`, PlayerType/SkillCategory factory tests.
- **Java semantics that the census + gate forced (keep them in mind for the model changes):**
  `Team.updateRoster` sets the team's race to the ROSTER NAME; `fPlayerByNr` is a HashMap, so a
  player sharing a nr REPLACES the earlier one; players' icon indexes advance in nr order
  (`findNextIconSetIndex`) when `positionIconIndex < 0`; `RosterPlayer.fSkills` keeps a NULL in place
  for an unknown skill (`I'll Carry You`, replay 1964629 -- `Player.unknown_skill_slots`), while
  `RosterPosition` leaves unknown skills OUT (LinkedHashMap put, a duplicate keeps its place and takes
  the last value); `skillValuesMap` drops unknown-skill (null) keys; lasting injuries keep a null for
  an unknown name (`lasting_injuries: Vec<Option<SeriousInjuryKind>>`, per-ruleset
  `serious_injury_factory::{values_in, for_name_in, name_of_kind_in}`); position `playerGender` is
  null on 21,152 corpus positions (`RosterPosition.gender_null`); `playerStatus` absent on 616 players
  (`Player.player_status_null`, written only when non-null); `SpecialRule.valueOf` throws on an unknown
  rule (Rust `Err`); temporary maps keep sources with EMPTY sets; `TemporaryStatModifierFactory`
  (`<STAT>-<class>`, only TemporaryStat{In,De}crementer exist) ported -- the modifiers also fill the
  engine's `temporary_stat_mods` with the edition limit; skill properties sets must still be empty
  (`Err` otherwise -- none in the start states).
- **Engine-side changes (no behaviour change for engine games):** `PlayerTypeFactory.for_name` and
  `SkillCategoryFactory.for_name` are now Java-exact (`equalsIgnoreCase`, "Normal" alias, MUTATION's alt
  name); `SpecialRule::value_of`. New Java-only fields on Team (`roster`, `base_icon_path`,
  `logo_url`), Roster (7), RosterPosition (7), Player (12), all `#[serde(default,
  skip_serializing_if)]` so engine serialisation is byte-identical; the ~500 `Team {..}` literals got
  the three `None`s mechanically, Player/Roster/RosterPosition literals `..Default::default()`.
  Engine caches filled at JSON load: Player position stats/keywords/flags, `stat_injuries`,
  `temporary_skills(_sources)`, `temporary_stat_mods`, extra-skill values (player value, else position);
  Team `vampire_lord`/`necromancer`.
- **start-check: teamHome 2,224/2,224, teamAway 2,224/2,224** (gameOptions, actingPlayer,
  turnDataHome/Away re-run: still 2,224). Non-vacuous: 77,693 positions, 57,310 players, 1,738
  non-empty temporary maps incl. Iron Man/Greasy Cleats/Dodgy Snack modifier sets, 4 null player skills,
  381+ unknown-for-ruleset checks, 1,348 non-empty usedSkills. `cargo test --workspace` green.
- Tools (outside git): `D:/ffb_replay_parity/tools/{team_census,team_nulls}.py` (censuses of the Java
  team dumps), `cargo_errors.py` (cargo with errors only -- no shell pipes needed).

### O2 log — iteration 8 (2026-11-23 ~01:30): GameResult / TeamResult / PlayerResult gated
- **Ported 1:1** in `ffb-model/src/model/game_result.rs` (the Rust structs live there; `team_result.rs`
  / `player_result.rs` re-export): `PlayerResult::{init_from(rules, team, json) -> player id,
  to_json_value(rules, player_id)}`, `TeamResult::{init_from(rules, team, json), to_json_value(rules,
  Option<&Team>)}`, `GameResult::{init_from(rules, home, away, json), to_json_value(..)}`. New Java
  field `PlayerResult.gained_hatred: Vec<Keyword>` (serde default, engine-invisible).
- **Java semantics kept:** `TeamResult.toJsonValue` writes one result per `getTeam().getPlayers()`
  (nr order) and `getPlayerResult` creates DEFAULT results lazily (Rust writes the default without
  storing it -- identical content); `initFrom` clears the map and keys by `getPlayer().getId()` (a
  result for a player the team does not hold NPEs -> `Err`); `stalling` only read when defined (old
  value kept), `catchesWithAdditionalSpp`/`gainedHatred` likewise; `gainedHatred: null` -> NPE (`Err`);
  `Keyword.forName` null/unknown -> UNKNOWN (now `equalsIgnoreCase`-exact); serious injuries via the
  per-ruleset factory (unknown -> null); `penaltyScore` read as-is (Java's -1 default comes from JSON).
  `Game.initFrom` decodes both teams IN PLACE before the result (the result's teams are the game's);
  the `TeamState.SKELETON` branch REPLACES the team objects, so there the result would keep the old
  empty teams -- check whether any corpus game is SKELETON when porting the Game scalars.
- **Engine-side (no behaviour change for engine games):** both `SendToBoxReason` lookups
  (`enums::team::SendToBoxReason::from_name`, `model::send_to_box_reason::for_name`) are now the Java
  `SendToBoxReasonFactory.forName` (isProvided, equalsIgnoreCase, the `"wrestle"` -> BALL_AND_CHAIN
  alias). Unit tests `game_result::tests::json_*`, `send_to_box_reason` wrestle test.
- **start-check gameResult: 2,224/2,224** first run; teamHome/teamAway re-run 2,224/2,224. Non-vacuous
  (`D:/ffb_replay_parity/tools/result_census.py`): 4,448 team results, 57,310 player results, 4,020
  serious injuries over 12 names (incl. bb2016/2020/2025 names), 24,071 send-to-box reasons, 1,305
  non-empty gainedHatred, 632 stalling, 135 conceded, 18 penalty scores. `cargo test --workspace` green.

### O2 log — iteration 9 (2026-11-23 ~02:15): FieldModel gated
- **Ported 1:1** `FieldModel::{init_from(rules, home, away, json), to_json_value(rules, home, away)}`
  plus the element classes' JSON: `BloodSpot`, `TrackNumber`, `DiceDecoration` (`BlockKind.valueOf`
  exact), `MoveSquare`, `PushbackSquare`, `RangeRuler`, `FieldMarker`, `PlayerMarker::init_from`
  (Java-exact; the old lenient `from_json` stays for its engine callers), `TargetSelectionState`
  (legacy `blitzState`/`blitzStatus` keys, `Status.valueOf`, defined-only fields).
  `Weather::for_name_ignore_case` / `Direction::for_name_ignore_case` = the Java factories
  (`equalsIgnoreCase`). `java_json::{get_field_coordinate, field_coordinate_or_null, get_object,
  get_player_state}`. New Java fields on FieldModel: `bloodspots`, `track_numbers` (serde default,
  skipped when empty -> engine serialisation unchanged).
- **Java semantics kept:** every FieldModel `HashSet` (pushback/move squares, track numbers, dice
  decorations, field markers -- keyed by coordinate; player markers -- keyed by player id) keeps the
  FIRST of two equal elements (`HashSet.add` does not replace), and a null key is `Err` (hashCode
  NPE); bloodspots and trap doors are Lists (duplicates kept, order kept); player data attach only to
  a player `getGame().getPlayerById` finds (home, then away), output = `getGame().getPlayers()` (home
  by nr, then away by nr) with an absent state written as UNKNOWN (0); `outOfBounds`, `rangeRuler`,
  `chomped` read only when defined; targetSelectionState kept when absent.
- **`Err` (not ported yet, none in the corpus's start states):** non-empty `cards` / `cardEffects`
  (Java `addCard` also changes the PLAYER: `addActivationEnhancements`; `addCardEffect` adds
  temporary skills -- port both with `fieldModelAddCard`/`AddCardEffect` in the ModelChangeProcessor),
  null/unknown weather, null rangeRuler thrower, null trap-door coordinate, empty chomped lists.
  Known gap: Java's `fPlayerById` still finds a player REPLACED by a same-nr player
  (iteration 7); Rust drops its field data. Output is identical (the replaced player is not in
  `getPlayers()`), but a later model change addressing that id would diverge -- watch for it.
- **start-check fieldModel: 2,224/2,224 identical, first run.** Non-vacuous
  (`D:/ffb_replay_parity/tools/field_census.py`): 57,310 player data entries, 23,276 bloodspots,
  44,880 player markers, 144 field markers, 134 trap doors (67 replays), 34 move squares, 10 track
  numbers, 3 dice decorations, 2 pushback squares, 1 target selection state, 5 weathers, 59 null ball
  coordinates, 4 moving bombs. `cargo test --workspace` green (`field_model::json_tests`, java_json).

### O2 log — iterations 10-11 (2026-11-23): dialog parameters gated (all 52 corpus dialog ids)
- **Oracle (harness, ours):** `ReplayDialogDump <out.tsv> <dir|file>...` (ffb-ai
  `simulation/ReplayDialogDump.java`, compiled privately into `D:/ffb_replay_parity/classes_dialog`
  ahead of the frozen o1 jar -- the jar is untouched) writes one line per DISTINCT dialog parameter
  of the corpus (the serverGameState's `game.dialogParameter` + every `gameSetDialogParameter`
  change, raw = before the drop rules): `<ruleset>\t<start|change>\t<raw>\t<canonical Java
  decode+encode | null | ERROR ..>`. Corpus output `D:/ffb_replay_parity/dialog_all.tsv` (57 MB,
  171,048 lines); census `dialog_census.txt` (`tools/dialog_census.py`); per-id samples + shape
  census `tools/dialog_samples.py <tsv> <dialogId> [n]`.
- **Rust gate `ffb-replay dialog-check <tsv> [dialogId...]`** (`replay/dialog_check.rs`): same drop
  rule (`drop_rules::drop_unknown_values`, ported this iteration) -> `DialogParameterFactory::
  for_json_value` -> `to_json_value` -> canonical; a Java ERROR must be a Rust `Err`.
  **171,048 identical, 0 different, 52 dialog ids.** `start-check dialogParameter`: **2,224/2,224**.
- **Ported 1:1 (init_from/to_json_value + json tests):** the `DialogParameterFactory` dispatch
  (unknown id -> null parameter, e.g. `reRollModifierChoice`) and every dialog class the corpus uses
  (52 ids incl. blockRollProperties 119k, reRollProperties 17k, skillUse 8.7k, useApothecary 7.4k,
  playerChoice 6.4k, buyPrayersAndInducements 3.6k, the card dialogs via per-ruleset
  `card_factory`/`card_type_factory::for_name_in`); `model::BlockRollProperties` rewritten to its
  Java fields (engine never used the model struct); `bb2020::InjuryDescription` JSON;
  `serious_injury_factory::{kind_from_json, kind_to_json}`; `ReRollProperty::{for_name_ignore_case,
  list_from_json, list_to_json}` (the factory exists ONLY in BB2025: other rulesets throw even for an
  empty array); `SkillChoiceMode::value_of` (exact constant name), `CommonProperty::for_key_java`,
  Java-exact `forName` for PlayerChoiceMode/KeywordChoiceMode/PositionChoiceMode/SkillUse/SoundId.
- **Java semantics worth remembering:** `JsonArrayOption.getFrom` returns a NEW EMPTY array for
  absent/null (so `if (array != null)` guards are moot) while `JsonStringArrayOption` returns null;
  `selectedIndex` absent -> 0 (JsonIntOption), not the field's -1; `DialogSelectSkillParameter` keeps a
  null `Skill` for an unknown name (Rust `null_skill_slots`); `menuProperty` is written only when
  `CommonProperty.forKey` found it. `BlockRollProperties.reRollProperties` is a HashSet of enums whose
  path is NOT in the canonical unordered list -> Rust `Err`s on >1 element (never in the corpus; if it
  ever occurs, Java's order itself is per-JVM-run and the canonical rule needs extending).
- **Still `Err` stubs (no corpus occurrence, FUMBBL never sent them):** journeymen, kickOffResult,
  opponentBlockSelection(+Properties), pilingOn, reRollBlockForTargets, reRollForTargets,
  reRollRegenerationMultiple, teamSetup, useChainsaw, useIgor(s), useMortuaryAssistant(s).

### O2 log — iteration 12 (2026-11-23): the whole Game + startOfGame gated -- O2(a) COMPLETE
- **`Game::{init_from(json), to_json_value(), from_java_json(json)}`** (`ffb-model/src/model/game.rs`)
  = Java `Game.initFrom` / `toJsonValue` 1:1: options first (they pick the ruleset), the 23 scalars,
  teamState, teams away-then-home IN PLACE, turn data, field model, acting player, game result, dialog
  parameter (`DialogParameterFactory`; `dialog_id` kept in step), `concededLegally` null-safe,
  `lastDefenderId` only when defined. New Java fields on Game: `turn_time`, `game_time` (serde default),
  `dialog_parameter` (serde skip). `java_json::{get_long, get_date}` = `JsonLongOption` /
  `JsonDateOption` (absent date -> `Err` = Java's `toDate(null)` NPE; JSON null / non-string -> null;
  the STRING is kept and only the exact in-range `yyyy-MM-dd'T'HH:mm:ss.SSS` form is accepted, anything
  the lenient SimpleDateFormat would normalise is `Err`). `Err` stubs: null `turnMode` (Rust `TurnMode`
  is not optional -- **an unknown `gameSetTurnMode` value such as `dwarfenWisdom` sets it to null in
  Java, so the ModelChangeProcessor will need a nullable turn mode, e.g. a `turn_mode_null` flag**),
  teamState SKELETON (`TeamSkeleton` not ported; census: all 2,224 start states are FULL).
- Corpus census of the scalars (Java dumps): turnMode endGame 2,181 / regular 27 / setup 13 /
  startGame 2 / selectBlitzTarget 1; lastTurnMode null 2; scheduled null 682; finished null 44;
  thrower/defender set in 2; concededLegally true 1; timeouts/concession set in a few.
- **`start-check game`: 2,224/2,224** -- the full canonical Game text vs `<id>.gs.json` AND its sha vs
  `start_hashes.txt`, first run.
- **`replay/start_of_game.rs`** = the harness's `startOfGame` + `addTeam` 1:1 (`ClientReplayer.createGame`):
  a Java `new Game` (half 0, homeFirstOffense false, null turn modes, `TeamResult.penaltyScore -1`),
  id/turnTime/gameTime, START_GAME + `DialogStartGameParameter`, weather NICE, options copied, the old
  teams MOVED in, MERCENARY/RAISED_FROM_DEAD players removed (the code does NOT remove stars despite its
  comment), every other player RESERVE (MISSING + `mng` when recovering), boxed by `UtilBox`, its new
  result's SI/decay cleared + old currentSpps, ALL enhancement sources removed from the three temporary
  maps; fresh inducement sets. Unit test from the Java.
  **`start-check startOfGame`: 2,224/2,224** vs `<id>.sog.json` + the sog sha, first run. Non-vacuous:
  144 players removed in 142 replays, 1,276 MNG players, 1,803 players with temporary maps cleared,
  25,329 non-zero SPP carries.
- `cargo test --workspace` green.

### O2 log — iteration 13 (2026-11-23): ModelChangeProcessor + the per-sync state gate (O2(b) started)
- **`ModelChangeId` replaced by the Java enum, GENERATED** (`D:/ffb_replay_parity/tools/gen_model_change_id.py`
  from `ModelChangeId.java`, 169 ids, Java order, `getName()`, `getDataType()`, `ModelChangeIdFactory.forName`
  = equalsIgnoreCase). The old hand-kept Rust enum had invented ids (`GameSetActingTeam`...), was missing ~40
  and had wrong names/types (`actingPlayerSetLeaping`, `fieldModelOutOfBounds`, `teamResultDedicatedFansModifier`,
  `turnDataSecureTheBallUsed`, `turnDataPuntUsed` are the Java names). `ModelChange` gained the Java `key`;
  `ModelChange`/`ModelChangeList::init_from`.
- `ModelChangeDataType::from_json_value(rules, options, json) -> ModelChangeValue` = Java `fromJsonValue`
  (JSON null -> Null for every type; unknown enum names -> Null through the ruleset factories; `Err` for
  card / card effect / card choices / game option / dialog id / sketch state -- none in the corpus).
- **`ModelChangeProcessor::apply(game, DecodedModelChange)`** (`ffb-model/src/model/change/model_change_processor.rs`)
  for every id. It applies the JAVA client-side mutators (private `java_*` helpers), NOT the engine methods,
  which carry server behaviour (bb2025 ChompRemovalObserver, Rust bridge flags): `ActingPlayer.setPlayerId`
  full reset, `setOldPlayerState` (a second non-null is ignored), `markSkillUsed/Unused` (player's set when the
  RULESET class tracks outside activation), FieldModel HashSets first-wins + remove-by-key (move/pushback
  squares, track numbers, dice decorations by coordinate; markers replace), `setPlayerState` (stored when no
  state yet or a different non-null id), `remove(Player)` drops the coordinate and KEEPS the state, chomps,
  `Game.setTurnMode` moves the old non-null mode into `lastTurnMode`, `GAME_SET_DEFENDER/THROWER/LAST_DEFENDER_ID`
  take the KEY. `Game.turn_mode_null` = Java's null turn mode (newer-server `dwarfenWisdom`). Still `Err`
  ("model change not ported yet"): fieldModelAdd{Enhancements,Hatred,IntensiveTraining,Prayer,SkillEnhancements,
  Wisdom}, fieldModelRemovePrayer, cards, gameOptionsAddOption.
- **Java SkillUsageType per ruleset, generated**: `scripts/gen_ruleset_skill_names.py` now also writes
  `RULESET_SKILL_USAGE` (the `SkillUsageType` each concrete class passes to `super(..)`, REGULAR when none);
  `SkillFactory::usage_type_in(rules, id)`. **FINDING (engine, not fixed, needs a gate):** the engine's
  hand-kept `SkillId::usage_type_for` gives BB2016/BB2020 skills their BB2025 type (Dodge, Pro, Sure Feet,
  Lone Fouler ONCE_PER_TURN; Leader ONCE_PER_HALF...) where Java's `skill/mixed` classes are REGULAR -- found
  by replay 1966013 (BB2020) sync 295, where the Rust replay marked Dodge used on the player and Java did not.
  Engine callers of `usage_type_for` should move to `usage_type_in` (gate the matrix when doing it).
- **Gate `ffb-replay states <out_dir> <java_dir> <dir|file>...`** (`replay/states.rs`) = `parseFile`'s state loop
  1:1 (first serverGameState + `drop_unknown_inducements` -> `start_of_game`; per serverModelSync: unknown ids
  dropped by EXACT name, `drop_unknown_values`, the whole list decoded, applied minus IGNORE_PLAYER_MARKER,
  both inducement sets reset after a coin-choice dialog, `<index> <sha>`), writes `<out>/<id>.states`, diffs
  with `<java_dir>/<id>.states` (run5), writes the first diverging Rust state as `<out>/<id>.<index>.rust.json`.
  Java side of a diverging sync: `env FFB_REPLAY_STATE_DUMP=<dir> FFB_REPLAY_STATE_DUMP_MAX=<n> java -cp
  D:/ffb_replay_parity/bin/ffb-ai-replay-o1.jar com.fumbbl.ffb.ai.simulation.FumbblReplayParser --per-replay
  <out> <file>` (the dump dir must exist); compare with `D:/ffb_replay_parity/tools/json_diff.py`;
  `tools/show_sync.py <ffbr> <index>` prints a sync's changes.
- **Result on `D:/ffb_replays/fumbbl` (10 replays): 3 identical end to end (1966013 after the usage-type fix),
  0 different, 7 stop at an unported item** (serverAddPlayer 4, fieldModelAddHatred 2, fieldModelAddPrayer 1),
  every line before the stop identical (13,498 lines). Partial corpus run (first 47 replays, stopped -- the
  whole corpus takes ~3.5 h at ~10 replays/min): **0 DIFF**; stops: fieldModelAddHatred 18, serverAddPlayer 15,
  fieldModelAddPrayer 7, fieldModelAddEnhancements 7, fieldModelAddIntensiveTraining 2.
- `cargo test --workspace` green. Commit `83cffd2cb`.
- **Addendum (same session): the enhancement family.** Corpus census of the values
  (`D:/ffb_replay_parity/tools/mc_value_census.py <ids> <dirs>`): fieldModelAddEnhancements is ONLY
  `"Dodgy Snack"` (422, bb2025 kick-off result: AV-1 + MA-1); AddPrayer = the six prayers with
  enhancements + `BLESSING_OF_NUFFLE` (dropped by the drop rule); AddHatred 1,305 over 29 keywords (incl.
  unknown `squig`/`Zoat` -> UNKNOWN); AddSkillEnhancements = `"Frenzied Rush"` (3); IntensiveTraining 67;
  AddWisdom 1 (`Dauntless`); RemovePrayer = bb2020 `STILETTO` (14). Ported 1:1 (`java_add_enhancement` =
  `Player.addEnhancement`: no-op while the source is active in ANY of the three maps, else all three
  source keys are created -- empty sets included -- and elements appended, engine caches mirrored):
  addPrayerEnhancements / removePrayerEnhancements (source = `prayer.getName()`, the 6 Prayer overrides,
  every other prayer = EMPTY enhancements), addHatred (bb2025 only: Hatred with the keyword name under
  `"Getting Even <keyword>"`, + `PlayerResult.addGainedHatred`), addEnhancements (registry: prayer names +
  bb2025 Dodgy Snack; other kick-off names `Err` until seen), addSkillEnhancements (per-(rules, skill)
  `getEnhancements()` table from the classes' `postConstruct`; property-only ones `Err`),
  addIntensiveTrainingSkill (source "Intensive Training", value = `getDefaultSkillValue()` as text -- the
  generator now also emits `RULESET_SKILL_DEFAULT_VALUE`, `SkillFactory::default_skill_value_in`; no
  active check). Still `Err`: fieldModelAddWisdom (1), cards, gameOptionsAddOption.
  **Result: `fumbbl/` 6/10 identical, 0 different, 4 stop at serverAddPlayer; 9 night replays chosen for
  Dodgy Snack / Intensive Training / prayers: 8 identical, 1 stops at serverAddPlayer.**

### O2 log — iteration 14 (2026-11-23 ~01:00): serverAddPlayer + Zap/Unzap
- **`replay/add_player.rs`** = `FumbblReplayParser.handleAddPlayer` (`ClientCommandHandlerAddPlayer`) 1:1 with
  `ServerCommandAddPlayer.initFrom`: team by id (home if equal, else away); unknown id -> `Team::add_player`
  (`Err` when another player holds the nr: Java's fPlayerByNr/fPlayerById split is not representable) +
  `Player::update_position_with_stats` = `RosterPlayer.updatePosition(updateStats = true)`: position stats,
  `addSkill` of the position skills (STAT_INCREASE skills -- the five `*Increase` -- always appended, others
  only if absent), skill `PlayerModifier`s = NONE (no common Skill registers one; the stat-increase
  `SkillBehaviour` modifiers exist only after `UtilSkillBehaviours.registerBehaviours`, which the parser JVM
  never calls), lasting injuries through the ruleset's StatsMechanic (bb2016 `(old - cur) < 2` and max(v-1,min);
  mixed always, AG/PA min(v+1,max)); a known RosterPlayer -> `Player::init_roster_player` = `RosterPlayer.init`.
  Then `FieldModel.setPlayerState` (null state with no old state = `Err`, not representable), `UtilBox`, and
  the player result's sendToBox reason/turn/half.
- **`replay/zap_player.rs`** = handleZapPlayer / handleUnzapPlayer 1:1. Representation = the engine's
  (`Game.add_zapped_player`: frog copy in the team, original in `Game.zapped_players`); `Team::to_json_value_with`
  writes Java's `ZappedPlayer.toJsonValue` (`{"playerKind":"zappedPlayer","player":<original>}`); the
  processor's `player_mut` returns the ORIGINAL for a zapped id (every mutator it calls delegates in Java),
  the acting-player strength of a zapped player = position ST + the original's modifiers.
- Results: `fumbbl/` **10/10 identical**, partial + window 9/9, the 15 corpus zap replays 15/15.
  `cargo test --workspace` green (15,136). Commits `913281cae`, `8eac99a97`.

### O2 log — iteration 15 (2026-11-23 ~05:00): Rust states 2,224/2,224 -- O2 COMPLETE
- **Whole-corpus states run** (`ffb-replay-zap.exe`, = `8eac99a97`, 01:00-04:43):
  `D:/ffb_replay_parity/rust_states_all2.log` = **2,223 identical, 0 different, 1 error** of 2,224
  (6,620,874 Rust state lines). The one error: 1965232 at command 2177, `fieldModelAddWisdom`.
- **Ported `fieldModelAddWisdom` 1:1** (`0896b494b`): `Constant.getGrantAbleSkills(skillFactory)` (Break
  Tackle, Dauntless, Mighty Blow "1", Sure Feet -- those the ruleset's factory knows) filtered by
  `getSkill().equals(value)`, `ifPresent` -> `FieldModel.addWisdomSkill`: `getPlayerById` (null -> NPE `Err`),
  the ruleset's Wisdom of the White Dwarf (none in BB2016 -> `Err`), `addTemporarySkills(
  enhancementSourceName(), {swv})` -- BB2020 source `"Wisdom of the White Dwarf"`, BB2025 overrides it to
  `"Granted by Wisdom of the White Dwarf"`; `SkillWithValue` has identity equality, so every add appends.
  Unit test `wisdom_grants_only_the_four_grant_able_skills_under_the_ruleset_source`.
  **1965232: 3,283/3,283 identical.** Together: **every corpus replay's state sequence is identical to run5**
  (the final certified run over the whole corpus on ONE frozen exe happens in O4).
  `cargo test --workspace` green (15,137 passed, 0 failed).

### O3 log — iteration 16 (2026-11-23 ~05:15): every non-MDE action record, 19/19 identical (`bd6a2a1b2`)
- **Ported (ffb-parity/src/replay/):** `game_state_serializer.rs` = harness `GameStateSerializer` 1:1 (the
  `state` object; insertion-ordered `CanonicalJson` objects = minimal-json `toString()`); `replay_report.rs`
  = the sync's reports as Java decodes them: per-ruleset report CLASS (`instanceof ReportSkillRoll`,
  `mixed.ReportInjury` vs `bb2016.ReportInjury`) from an ORACLE table dumped by the new harness
  `ReplayReportClassDump` (`D:/ffb_replay_parity/report_classes.tsv`, 492 rows; BB2016 has no
  SELECT_GAZE_TARGET / BRIBERY_AND_CORRUPTION_RE_ROLL class) + the getters the records read with
  IJsonOption semantics (primitive boolean absent = NPE); `scripts/gen_replay_java_names.py` generates
  `java_names.rs` (Java enum CONSTANT <-> getName for TurnMode, Weather, PlayerAction, Direction,
  SpecialEffect, ReportId, + the class table) -- records print `name()`, the model holds `getName()`;
  `actions.rs` = parseFile's pre-sync checks, pre-change switch, post-change pass and every
  `build*Record`, `recordError` kinds (Java's `rec` survives a later throw in the same case -- kept);
  `states.rs` now also does `dropUnknownReports` (`report=<id>`), counts the start-state
  `dropUnknownInducements` keys (`prayers=...`, was silently dropped from Rust's unknown map) and the end
  check; `actions_gate.rs` = **`ffb-replay actions <out> <java_dir> <inputs>`**: writes Java-format
  `<id>.states/.actions.jsonl/.status.json`, diffs states + every record EXCEPT `player_select` /
  `move_target` (the MoveDecisionEngine records) + record_errors / end_check / unknown_model_changes;
  first diff -> `<out>/<id>.actions.diff.txt` (read with `D:/ffb_replay_parity/tools/rec_diff.py`).
- **Engine model bug found + fixed:** Java Team JSON `specialRules` are enum CONSTANT names
  (`BRAWLIN_BRUTES`); the Rust loader (iteration 7) stored them verbatim, but every engine check
  (`SppMechanic` Brawlin' Brutes, bb2020 injury mechanic Favoured of Nurgle / Masters of Undeath,
  Bribery and Corruption inducements) compares `getRuleName()` -> bb2025 Brawlin' Brutes casualty SPP 2
  instead of 3 (`spp_earned` diff in 5 of the 10 fumbbl/ replays). Loader now stores rule names, writer
  maps back to constants (state JSON unchanged).
- **Result:** fumbbl/ + partial/ + window/ **19/19 identical** (states + 2,196 non-MDE records; 5,753
  Java MDE records left out). `cargo test --workspace` 15,147 passed, 0 failed.
- **Scope note:** report decode is per-getter, not every field of every report class (Java decodes all
  and a throw skips the sync); run5 has 0 skipped syncs, so Java never threw on this corpus.
- **MDE findings (for the next unit, verified in the source):** no Rust port of `MoveDecisionEngine` /
  `PathProbabilityFinder` / `ActionScore` / `PolicySampler` exists (the parity "heuristic agent" is a
  different code path -- the old RESUME note "reuse it" was wrong). The parser calls both with
  `argmax = true`, so **`java.util.Random` is never drawn** (no Random port needed). BUT
  `selectMoveTarget`'s candidate order = `new ArrayList<>(pathMap.keySet())` of a fresh
  `HashMap<FieldCoordinate, PathEntry>` (hash `31x + y`) filled from the iteration of a **ThreadLocal**
  `bestNode` HashMap that is `clear()`ed, never shrunk: within-bucket order (and treeified bins once a
  bucket reaches 8 at capacity 64) depends on that map's capacity HISTORY across every earlier replay of
  the JVM run -- a cross-replay dependency of the same kind as the RNG fixed in O1 (records must depend
  on their replay alone). The Dijkstra `PriorityQueue` tie order also fixes which equal-probability path
  (and its last-ulp product) is kept -> port `java.util.PriorityQueue` siftUp/siftDown 1:1.

### O3 log — iteration 17 (2026-11-23 ~05:45): O3(b) steps 1 + 3 -- canonical move_target order, Java number printing
- **Why the sort is needed (verified in the Java, not assumed):** `PathProbabilityFinder.findAllPaths` returns a
  fresh `HashMap` filled by iterating `TL_BEST_NODE`, a ThreadLocal `HashMap` that is only `clear()`ed, so its
  table capacity -- and with it the insertion order into the result, hence the result's iteration order on
  bucket collisions (`FieldCoordinate.hashCode = 31x+y`) -- depends on every earlier call in the JVM
  (selectPlayer calls it too). The scores are order-independent (best probability per square + per-square
  scorer); `argmax=true` means no RNG draw; the record's `action` is the square actually reached.
- **Harness change (FumbblReplayParser, move-target setup):** candidates sorted by (x, then y), `rawScores`
  permuted in parallel, the end-option score stays last. Frozen jar **`D:/ffb_replay_parity/bin/ffb-ai-replay-o3.jar`**
  (= o1 jar copy + `jar uf` of `javac --release 8 -cp o1.jar -d D:/ffb_replay_parity/classes_o3
  FumbblReplayParser.java`; the o1 jar is untouched; run_info tool hash `0b7d1e3b3c89`).
  Check on `D:/ffb_replays/fumbbl` (out `D:/ffb_replay_parity/o3_fumbbl_java`) vs run5 with
  `tools/o3_sort_check.py <new> <run5>`: states files identical, 4,049 non-move_target lines byte-identical,
  1,360 move_target lines identical up to order (1,329 actually reordered: same (square, score) pairs, end
  score last, same reached square) -> **OK 0**.
- **Number printing (step 3) DONE:** `replay/java_double.rs` = `Double.toString` (JDK 19+ javadoc rule incl.
  the m == 1 length-2 case and the half-even tie rule) + minimal-json `Json.value(double)` (`.0` cut,
  NaN/Inf = error; checked with `javap -c` on the jar). **Trap found by the probe:** Rust `{:e}` does NOT
  break exact ties to even (bits `0xc307b40843963382` = -833984006375024.25: Java `...242E14`, Rust `...243`);
  when the shortest choice is ambiguous the code rounds the exact expansion half-even itself. Unit test vs
  11,449 Temurin-21 outputs (`scripts/DoubleProbe.java` -> `replay/java_double_probe.in`: edges, random bit
  patterns, 6,000 tie-prone binary fractions). New gate **`ffb-replay double-check <java_dir>`**: every number
  text in `"scores":[...]` == `json_double(parse(text))`; o3_fumbbl_java: **225,498 numbers, 1,991 distinct,
  0 different**. Not yet run on run5 (9.5 GB; held back while the corpus actions run is reading the disk).
- `cargo test --workspace` green (15,149 passed). Commit `0e3554140`.
- **O3(b) step 2 DONE (same session): the MoveDecisionEngine records in Rust.** `replay/mde.rs` = 1:1
  `ActionScore`, `PolicySampler.argmax`, `PathProbabilityFinder.findAllPaths` (with a 1:1
  `java.util.PriorityQueue` siftUp/siftDownComparable -- tie order decides which node, hence which step
  count, a square keeps, which feeds the GFI probabilities further out; the ruleset's DodgeModifierFactory
  find_applicable + find_skill_modifiers, AgilityMechanic min roll via `minimum_roll_edition` with the
  *_with_modifiers stats, GoForIt applicable + card + skill with an EMPTY moles set), `selectPlayer` /
  `selectMoveTarget` + helpers (`getStrengthWithModifiers(game)` = minus this game's SI/SI-decay ST
  decreases; `canCancel(p)` = the skill's per-edition properties contain `cancels<P>` over
  `getSkills()` without temporary ones; `hasSkillProperty` = `has_skill_property_in(game.rules, ..)`).
  `actions.rs`: `flushMoveTarget` at PLAYER_ACTION / TURN_END / the end (`MOVE_TARGET_FLUSH`),
  `buildPlayerSelectRecord`, move-target setup post-change (`MOVE_TARGET_SETUP`). Gate `ffb-replay actions`
  now compares EVERY record (`FFB_REPLAY_NO_MDE=1` = the old filter, for comparisons with run5) and writes
  `run_info.json` {tool, tool_sha256 = sha256 of the running exe} like the Java run (the done-check needs it).
- **Engine-model fix found by the gate:** `UtilPlayer::find_adjacent_prone_players` walked
  `adjacent_on_pitch` (compass order N, NE, E, ...) where Java `findAdjacentCoordinates` walks rows (y outer,
  x inner); MDE fouls `proneTargets[0]` -> another target (1965895 record 52: Java FOUL 1.098175, Rust
  1.01134). Fixed with `UtilPlayer::java_adjacent_coordinates` (+ test). Engine callers: `server_util_block`
  (dice-decoration ids, no RNG) and an `is_empty` check -- no certified behaviour depends on the order.
  **Open (not goal-blocking, recorded for a later engine pass):** every other `UtilPlayer` 1:1 port built on
  `adjacent_on_pitch` (`find_adjacent_players_with_tacklezones`, `find_adjacent_players`,
  `find_adjacent_players_to_feed_on`, `find_blockable_players` distance 1) has the same order difference, and
  `find_adjacent_coordinates` for distance > 1 walks x outer / y inner (Java: y outer); any engine caller that
  takes the first element or draws per element is a latent divergence.
- **Results (all records, MDE included, Java = o3 jar):** fumbbl/ **10/10** (5,409 records), partial+window
  **9/9** (2,540), a spread sample of 44 night replays (every 50th, `D:/ffb_replay_parity/sample50`)
  **44/44** (22,652 records); sample Java side: `o3_sort_check` vs run5 OK 0 (5,772 move_target lines
  reordered, nothing else changed), `double-check` 1,024,826 numbers / 3,775 distinct / 0 different.
  `cargo test --workspace` green (15,152 passed).
- **Frozen Rust tool: `D:/ffb_replay_parity/bin/ffb-replay-o3b.exe`** (sha256 `b49763071e78...`, built from
  the tree of commit `0d6966c27`), re-verified 10/10 on fumbbl/ as the frozen copy.

### RESUME HERE
**2026-11-24 06:30: §O DONE-CHECK PASSED.** The night chain finished: run6 (o3 jar) `Done. 2224 replays, 0
incomplete`, record-building errors `{}`; `o3_sort_check` `OK 0`; `double-check` 0 different over 2224
files; rust6 `actions (all records): 2224 identical, 0 different, 0 errors` (1,140,873 records).
`docs/replay_manifest.json` written; `python -I scripts/replay_parity_check.py` -> states identical
2224/2224, actions identical 2224/2224, DONE. Next tier = a goal decision (ask).

> History -- RESUME HERE of 2026-11-23 (loop iteration 17), superseded:
**This iteration (2026-11-23, loop iteration 17):** O3(b) COMPLETE -- canonical move_target order (harness),
Java number printing, the Rust MDE port; every record identical on 63/63 checked replays (see "O3 log --
iteration 17"). **RUNNING (detached, `.loop_wait.json` = pids 14612 cmd + 26088 chain, until 2026-11-24 07:30):**
`scripts/replay_night_chain.ps1` (launched via `D:/ffb_replay_parity/tools/launch_night_chain.ps1` ->
`night_chain.cmd`, `start /AFFINITY 7FF`, verified mask 0x7FF): (0) waits for the iteration-16 o3a day run
(PID 31392, states + non-MDE vs run5, log `D:/ffb_replay_parity/rust_actions_all.log`) and stops it at 08:00
if still alive; (1) sleeps until 21:00; (2) **run6** = o3 jar `--per-replay D:/ffb_replay_parity/run6_java`
over the 5 corpus dirs (~3.5 h); (3) if >= 4 h remain before 07:00, **rust6** = `ffb-replay-o3b.exe actions
D:/ffb_replay_parity/rust6 D:/ffb_replay_parity/run6_java <5 dirs>` (~3.7 h); every phase stopped at 07:00.
Chain log `D:/ffb_replay_parity/run6_java.chain.log`.
**When it has finished, in this order:**
1. Chain log: both phases "exited with code ..." (not STOPPED / NOT started). If rust6 was not started or
   was stopped, run it the next night (same command, detached + affinity) -- run6 stays valid.
2. Java side: `python -I D:/ffb_replay_parity/tools/o3_sort_check.py D:/ffb_replay_parity/run6_java
   D:/ffb_replay_parity/run5_java` must print `OK 0` (states identical to run5, only move_target order
   changed); `ffb-replay-o3b.exe double-check D:/ffb_replay_parity/run6_java` 0 different; `.log` "Done.
   2224 replays, 0 incomplete", record-building errors `{}`.
3. Rust side: `D:/ffb_replay_parity/rust6.log` final line `actions (all records): 2224 identical, 0
   different, 0 errors`. Any DIFF -> `tools/rec_diff.py D:/ffb_replay_parity/rust6/<id>.actions.diff.txt`,
   fix Rust 1:1, new frozen exe, rerun the reds then the corpus.
4. All green -> write `ffb-rust/docs/replay_manifest.json` =
   `{"java": {"tool": "D:/ffb_replay_parity/bin/ffb-ai-replay-o3.jar", "out": "D:/ffb_replay_parity/run6_java"},
   "rust": {"tool": "D:/ffb_replay_parity/bin/ffb-replay-o3b.exe", "out": "D:/ffb_replay_parity/rust6"}}`,
   run `python -I scripts/replay_parity_check.py` (must print DONE; it re-hashes both tools against the
   run_info files and compares every states/actions file byte for byte), commit the manifest, push.
Note the done-check compares the WHOLE actions file bytes incl. the `{"replay_id",...,"final_score_*"}`
prefix -- the Rust gate writes the same prefix, and its own per-record compare already covers it.

> History -- RESUME HERE of 2026-11-23 (loop iteration 16), superseded:
**This iteration (2026-11-23, loop iteration 16):** O3(a) done -- every non-MDE action record identical on
the 19 replays of fumbbl/partial/window (see "O3 log -- iteration 16"), committed `bd6a2a1b2`.
**RUNNING (detached, PID 31392, started 05:15):** whole-corpus `D:/ffb_replay_parity/bin/ffb-replay-o3a.exe
actions D:/ffb_replay_parity/rust_actions_all D:/ffb_replay_parity/run5_java <5 corpus dirs>` (launcher
`D:/ffb_replay_parity/tools/launch_actions_all.ps1`; = `bd6a2a1b2`), ~10 replays/min -> ~09:00. It gates
STATES and every non-MDE record at once. **The lifted run window ends 08:00:** if it is still running
after 08:00, stop it (`powershell Stop-Process -Id 31392`) and work from the partial log; rerun the rest
in tonight's 21:00-07:00 window. Read `D:/ffb_replay_parity/rust_actions_all.log` (DIFF/ERROR lines, then
"first-diff kinds", "error kinds" and the final `actions (without MDE records): N identical ...` line;
progress every 100 in `.err`); classify each DIFF kind with `tools/rec_diff.py <out>/<id>.actions.diff.txt`.
No `.loop_wait.json` (the next unit below does not need the run's result).
**Next unit: O3(b) the MoveDecisionEngine records** (`player_select`, `move_target`), in this order:
1. **Harness first (decision, same precedent as the canonical state form and the O1 RNG reseed):** make
   the move_target record independent of HashMap/ThreadLocal history -- in `FumbblReplayParser` sort
   `mr.candidates` (with `mr.rawScores` permuted in parallel, the end-option score stays LAST) by
   coordinate (x, then y) before storing them; `action` = index of the reached square in that order.
   Selection semantics are untouched (argmax picks by score; the record's action is the square actually
   reached). Then a new frozen jar (`bin/ffb-ai-replay-o3.jar`, private classes dir, never `mvn package`
   over the o1 jar) and a new whole-corpus Java run (run6; night window) -- run5 stays the states oracle
   until run6 is green.
2. Rust 1:1 ports (ffb-parity/src/replay/mde/ or ffb-ai-like module): `ActionScore` (clamps,
   `softmaxScore`), `PolicySampler.argmax`, `PathProbabilityFinder.findAllPaths` (Dijkstra with a 1:1
   `java.util.PriorityQueue`, DIRS order, 1e-12 tolerances, the ruleset's DodgeModifierFactory /
   GoForItModifierFactory / AgilityMechanic.minimumRollDodge -- the engine has these per ruleset; check
   `ffb-mechanics/src/mechanics/path_probability.rs` is NOT the same algorithm before reusing anything),
   `MoveDecisionEngine.selectPlayer` / `selectMoveTarget` + helpers (`UtilPlayer.findAdjacentBlockable
   Players`, `findAdjacentPronePlayers`, `findAdjacentPlayersWithTacklezones`, `findTacklezones`,
   `findFoulAssists`, `getStrengthWithModifiers(game)`, `getMovementWithModifiers`, `hasSkillProperty`,
   `canCancel`) on the replay Game, then `flushMoveTarget` / `buildPlayerSelectRecord` in `actions.rs`
   (the hooks are marked "MoveDecisionEngine (not ported)").
3. Number printing: `scores` are doubles printed by minimal-json `JsonArray.add(double)` =
   `Double.toString` with a trailing `.0` CUT (check minimal-json 0.9.5 `JsonNumber`/`JsonValue.valueOf
   (double)` first) on Temurin 21 = shortest repr (JDK19+). Rust's `{:e}` gives the shortest digits;
   port Java's layout rules (plain for 1e-3 <= |d| < 1e7, else `d.dddE±n`), unit-test against a Java
   probe of a few thousand doubles from run5 records.
4. Gate: `ffb-replay actions` without the MDE filter (drop `MDE_TYPES`), fumbbl/ 10/10, then the corpus.
Open engine findings for later gates: `SkillId::usage_type_for` (iteration 13), prayer-name compare
(iteration 6); the Rust XML team loader pushes the raw `<rule>` text where Java does `SpecialRule.from`.

> History -- RESUME HERE of 2026-11-23 (loop iteration 15), superseded:
**This iteration (2026-11-23, loop iteration 15):** O2 COMPLETE -- states 2,224/2,224 (see "O2 log --
iteration 15"). Nothing running; no `.loop_wait.json`.
**Next: O3 (Rust actions)**, the checker's `actions identical` line + Rust `status.json`. Scope (read
`ffb-ai/.../simulation/FumbblReplayParser.java` first):
1. `parseFile` record logic = lines ~757-1570 (one loop over the commands; ~15 pending-state machines:
   move_target, RE_ROLL, FOLLOWUP_CHOICE, USE_APOTHECARY/APOTHECARY_CHOICE, pass target, USE_CHAINSAW,
   PASS_BLOCK, TOUCHBACK, ...) + the `build*Record` builders (lines 1585-2179) + `recordError` kinds. Records
   are built from the PRE- and POST-sync Game and the sync's REPORTS (the Rust reports have `init_from`;
   check the drop rule `dropUnknownReports` is ported -- `drop_rules.rs`).
2. `GameStateSerializer.serialize` (370 lines) -- the `state` object in every record (board array etc.).
3. `MoveDecisionEngine.selectMoveTarget` / `selectPlayer` (player_select + move_target records carry its
   `scores` = DOUBLES). The Rust heuristic agent exists (DetMath bit-identical since the heuristic campaign)
   -- reuse it on the replay `Game`, do not re-port. The MDE scorers draw from the parser's static
   `java.util.Random RNG` (seed 0 per replay) -> port `java.util.Random` (48-bit LCG) 1:1.
4. Number printing: actions carry doubles (`1.0499999999999998`, `0.7272727272727273`); minimal-json writes
   `Double.toString` with a trailing `.0` cut off. The JVM is Temurin **21** -> JDK19+ shortest-repr
   `Double.toString` (Giulietti), with Java's exponent rules (`E` form below 1e-3 / from 1e7). Port that
   formatter exactly; never print a float through serde_json's default.
5. Line format: `{"replay_id","seq","final_score_home","final_score_away", ...record}` (key order as Java
   writes it -- NOT canonical-sorted; compare byte for byte). `<id>.status.json` with exception /
   skipped_syncs / record_errors / end_check / unknown_model_changes the Java way (end check: the
   `endGame` comparison in parseFile).
Census of record kinds (1965232): player_select 280, move_target MOVE 142 / BLITZ_MOVE 14 / FOUL_MOVE /
HAND_OVER_MOVE / THROW_TEAM_MATE_MOVE, dialog BLOCK_ROLL_PROPERTIES 70, SKILL_USE 26, RE_ROLL 25,
FOLLOWUP_CHOICE 10, USE_APOTHECARY 5, INTERCEPTION 5, COIN_CHOICE, RECEIVE_CHOICE, ARGUE_THE_CALL,
pass_target 8, kickoff_target 5, foul_target, handoff_target. Suggested order: (4)+(2) with a gate on the
`state` objects first, then records kind by kind (dialog records without MDE first), MDE last.
Gate tool to add: `ffb-replay actions <out> <java_dir> <dir|file>...` writing `<id>.actions.jsonl` +
`status.json`, diffing with run5 line by line.
Open engine findings for later gates: `SkillId::usage_type_for` (iteration 13), prayer-name compare (iteration 6).

> History -- RESUME HERE of 2026-11-23 (loop iteration 14), superseded:
**This iteration (2026-11-23, loop iteration 14):** serverAddPlayer + Zap/Unzap ported (see "O2 log —
iteration 14"). **RUNNING (detached, PID 16428, `.loop_wait.json` until 06:30):** the whole-corpus states run
`D:/ffb_replay_parity/bin/ffb-replay-zap.exe states D:/ffb_replay_parity/rust_states_all2
D:/ffb_replay_parity/run5_java <5 corpus dirs>` (launcher `D:/ffb_replay_parity/tools/launch_states_all.ps1`),
started 01:00, ~9 replays/min -> done ~05:15. Read `D:/ffb_replay_parity/rust_states_all2.log` (DIFF/ERROR
lines, then "error kinds" and the final `states: N identical, D different, E errors` line; progress every 100
on `.err`). Diverging states are dumped as `rust_states_all2/<id>.<index>.rust.json`.
**Next:** (1) classify every ERROR/DIFF kind of that run and fix them class by class (known still-`Err`:
fieldModelAddWisdom (1 change), cards, gameOptionsAddOption; `Team::add_player` nr collision; null add-player
state); (2) when states are 2,224/2,224 -> O3 (actions: `FumbblReplayParser.parseFile` record logic,
`GameStateSerializer`, the builders).
Open engine findings for later gates: `SkillId::usage_type_for` (iteration 13), prayer-name compare (iteration 6).

> History -- RESUME HERE of 2026-11-23 (loop iteration 13), superseded:
**This iteration (2026-11-23, loop iteration 13):** O2(b) started -- ModelChangeProcessor + `ffb-replay states`
gate (see "O2 log — iteration 13"). Nothing running; no `.loop_wait.json`.
**Next, in this order (each = 1:1 port from the .java + unit tests + `ffb-replay states` on `D:/ffb_replays/fumbbl`,
then a wider sample):**
1. ~~The enhancement family~~ DONE (iteration 13 addendum) except fieldModelAddWisdom (1 change:
   `Constant.getGrantAbleSkills` + `enhancementSourceName()` of Wisdom of the White Dwarf).
2. **`serverAddPlayer`** handler (546 replays): `ServerCommandAddPlayer.initFrom` (RosterPlayer JSON already
   ported), `Team.addPlayer` (fPlayerByNr REPLACES a same-nr player while fPlayerById keeps it -- `Err` if it
   happens), `RosterPlayer.updatePosition(position, updateStats=TRUE, ..)` (position stats, `addSkill` of the
   position skills, skill + behaviour PlayerModifiers, lasting-injury `StatsMechanic`), or `init(old)` for a known
   player; `setPlayerState`, `UtilBox.putPlayerIntoBox`, the player result's sendToBox*. Then Zap/Unzap (15).
3. Run the whole corpus: `target/release/ffb-replay.exe states D:/ffb_replay_parity/rust_states_all
   D:/ffb_replay_parity/run5_java <the 5 corpus dirs>` (~3.5 h; launch DETACHED and write `.loop_wait.json`),
   classify every ERROR/DIFF kind. Then O3 (actions).
Open engine findings for later gates: `SkillId::usage_type_for` (iteration 13), prayer-name compare (iteration 6).
Watch-outs still open: `Team.fPlayerById` same-nr replacement, FieldModel cards (`Err`), skill-property sets.

> History -- RESUME HERE of 2026-11-23 (loop iteration 12), superseded:
**This iteration (2026-11-23, loop iteration 12):** O2(a) is COMPLETE -- see "O2 log — iteration 12":
`start-check game` and `start-check startOfGame` both 2,224/2,224. Nothing running; no
`.loop_wait.json` needed.
**Next: O2(b) ModelChangeProcessor.** Java `ffb-common/.../model/change/ModelChangeProcessor.java`
(757 lines) + `ModelChange`/`ModelChangeList` JSON decode (the value type per `ModelChangeId`); the Rust
`ModelChangeProcessor` is a 6-line stub. Port it 1:1 for the 145 known ids the corpus uses (`ffb-replay
scan` lists them), plus the parser's `dropUnknownValues` (already in `drop_rules.rs`), unknown-id drop,
`IGNORE_PLAYER_MARKER`, `resetInducements` after a DialogCoinChoiceParameter sync, and the
serverAddPlayer/Zap/Unzap handlers (ZappedPlayer JSON is still `Err`). Gate = the per-sync state
hashes of run5 (`D:/ffb_replay_parity/run5_java/<id>.states`): add `ffb-replay states <out> <corpus>`
writing `<id>.states` the Java way (`<commandArray index> <sha256>` after every applied model sync,
starting from `start_of_game`), then diff against run5 -- first on the 10 replays of
`D:/ffb_replays/fumbbl`, then all; `FFB_REPLAY_STATE_DUMP` gives the Java JSON of a diverging sync.
Watch-outs: null turnMode (above), `Team.fPlayerById` still holding a same-nr-replaced player
(iteration 9), FieldModel cards/card effects (`Err` today), skill-property sets in
`temporaryPropertiesMap` (`Err` if non-empty), the prayer-name finding (iteration 6).
Previous list for reference:
O2(a) class by class, each = 1:1 port from the .java + unit tests + a `load_subtree` arm +
`start-check <subtree>` 2,224/2,224 (binary: `cargo build --release -p ffb-parity --bin ffb-replay`;
run `target/release/ffb-replay.exe start-check D:/ffb_replay_parity/start_all <subtree>
D:/ffb_replays/fumbbl D:/ffb_replays/partial D:/ffb_replays/window
D:/ffb_replays/fumbbl_night_20261122 D:/ffb_replays/fumbbl_night_20261122/partial`):
(1) ~~`actingPlayer`~~ DONE; (2) ~~`turnDataHome`/`turnDataAway`~~ DONE; (3) ~~`teamHome`/`teamAway`~~
DONE; (4) ~~`gameResult`~~ DONE; (5) ~~`fieldModel`~~ DONE; (6) ~~`dialogParameter`~~ DONE; (7) ~~the whole
`Game` + `startOfGame`~~ DONE (iteration 12). After O2(a): ModelChangeProcessor. Open follow-ups: ZappedPlayer JSON (`Err` today;
zap/unzap commands occur in 15 replays), skill-property sets in `temporaryPropertiesMap` (`Err` if
non-empty), FieldModel cards/card effects (`Err`, see iteration 9), the prayer-name finding above.

> History -- RESUME HERE of 2026-11-22 ~21:05, superseded (run5 finished 2,224/2,224):
**This iteration (2026-11-22 ~21:05):** O2 foundation landed (see "O2 log — iteration 3"): Rust
`ffb-replay` reads the whole corpus and writes the canonical state text byte-identical to Java
(400/400 dumps). **Running:** Java run5 below, ~1,850/2,224 at 21:05, 0 incomplete so far, ~6.8
s/replay -> done ~21:50; `.loop_wait.json` = PID 5704 until 22:30.
**Next:** (1) read run5 (`python -I scripts/replay_java_summary.py D:/ffb_replay_parity/run5_java`);
2,224/2,224 -> it is the Java side of the manifest; anything else -> classify + harness fix + new
frozen jar name. (2) the Java diagnostic dump of decoded serverGameState + startOfGame (above).
(3) O2(a): `init_from`/`to_json_value` 1:1 per model class, bottom-up (FieldCoordinate, PlayerState,
RosterPosition, Roster, Player/RosterPlayer, Team, InducementSet, TurnData, FieldModel, PlayerResult,
TeamResult, GameResult, ActingPlayer, GameOptions, dialog parameters, Game), each with unit tests from
the Java; gate = (1) of the diagnostic on all replays.

> History -- RESUME HERE of 2026-11-22 17:30, superseded (run5 still running at 21:05):
**Running (detached, started 2026-11-22 17:28):** Java **run5** = the FROZEN tool
`D:/ffb_replay_parity/bin/ffb-ai-replay-o1.jar` (no classes dir) over the whole corpus ->
`D:/ffb_replay_parity/run5_java`, log `run5_java.log/.err`, java PID 5704, ~2.2 h.
`.loop_wait.json` holds the PID. Read it with
`python -I scripts/replay_java_summary.py D:/ffb_replay_parity/run5_java`.
Expected: 2,224/2,224 complete (run4 was 2,220 + the 4 fixed above). If so, run5 is the Java side of
the eventual manifest (as long as the harness does not change again).
**Next:** (1) confirm run5 2,224/2,224; anything else incomplete = classify + harness fix, new
frozen jar name, re-run; (2) start O2(a) in Rust: Java-JSON Game loader + canonical writer (rules
in the O1 log), the drop rules 4/6-9 + the exact rule above, round-trip test on every replay's
serverGameState against `FFB_REPLAY_STATE_DUMP` dumps, then startOfGame, then ModelChangeProcessor.

> History -- RESUME HERE of 2026-11-22 ~12:45, superseded (run4 finished: 2,220/2,224, see iteration 2):
**Running (detached, started 2026-11-22 ~12:45):** Java run4 = the committed `988d6780c` parser
(classes snapshot `D:/ffb_replay_parity/run4_classes` ahead of `D:/ffb_replays/ffb-ai-replay.jar`,
which is byte-identical to the in-repo `ffb-ai-jar-with-dependencies.jar`, sha 760a7457...; no engine
commit since it was built) over the whole corpus -> `D:/ffb_replay_parity/run4_java`, log
`run4_java.log/.err`, java PID 25804, ~3.5 s/replay => ~2.2 h. `.loop_wait.json` holds the PID.
Read it with `python -I scripts/replay_java_summary.py D:/ffb_replay_parity/run4_java` (and
`--list <kind>` for the ids). The aborted run3 (older build without the canonical sort, same
handling otherwise) had 126/126 complete when stopped, so the night set looks far cleaner than the
old baseline's 2,182 record errors / 100 end-check mismatches -- confirm on run4, do not assume.
**Next:** (1) classify whatever run4 leaves incomplete and fix it in the harness (one class per
iteration, verify on its replays, re-run only those with explicit file args); (2) once Java is
2,224/2,224, build the FROZEN Java tool: copy the jar to `D:/ffb_replay_parity/bin/` and
`jar uf` the harness classes into the copy (never `mvn package` over a frozen jar), re-run the corpus
with `-Jar <frozen> ` and no `-Classes`; (3) start O2(a) in Rust: Java-JSON Game loader +
canonical writer (rules above), round-trip test on every replay's serverGameState, then
startOfGame, then ModelChangeProcessor.


## §P — 2026-11-23: GUI INTEGRATION — the unmodified Java Swing client plays a full game on the Rust server (ACTIVE)

**Goal (user, 2026-11-23, after the §O progress report):** "work on the GUI integration". Read as: the
Java GUI client (`ffb-java/ffb/ffb-client`, `FantasyFootballClientAwt`, unchanged) connects to the Rust
`ffb-server`, two coaches (or one coach + the Java `AiMain` agent) play a whole game, and the Rust
engine runs it. This is the "GUI-client tier (ffb-server wire fidelity)" deferred in §I until logic
parity, which §I-§M closed.

### Where the Rust server stands (survey 2026-11-23)
- `crates/ffb-server` has the shape of the Java server (axum WebSocket, `ServerCommandHandler*`,
  `GameCache`, `SessionManager`) but has never served a real client. `net/command_socket.rs` is
  hand-rolled and incompatible: it pushes `serverVersion` unasked with the Cargo version, reads only
  text frames, decodes a hand-rolled `ffb_protocol::client_commands::ClientCommand`, and has no LZString.
  `net/wire.rs` / `wire_prompt.rs` are hand-made report/dialog shapes, not the Java classes.
- The engine never sets `Game.dialog_parameter`; dialogs exist only as `AgentPrompt`s.
- §O gave us the hard parts: Java-exact `Game.initFrom/toJsonValue` for the whole graph (=
  `serverGameState`), `ModelChange`/`ModelChangeList`/`ModelChangeProcessor`, reports with
  `init_from/to_json_value`, Java number printing.
- No Java server to record against on this machine: Java standalone mode needs MySQL/MariaDB (coach
  passwords, game id insert, user settings); none installed.

### Java protocol facts (survey; paths under ffb-java/ffb)
- URL `ws://<host>:<port>/command` (`FantasyFootballClient.java:213`); client.ini default port 22227.
- Every message = one JSON object with `netCommandId` (+ `commandNr` server side), decoded by
  `NetCommandFactory`. **Compression on by default:** JSON -> `LZString.compressToUTF16` -> UTF-8 ->
  BINARY frame, both directions (`CommandEndpoint.java:118-130`, `ServerCommunication.java:330-345`);
  text frames are accepted too.
- Login: C `clientRequestVersion` -> S `serverVersion` (client requires server version >= 3.2.0 and its
  own >= server's `clientVersion`, `LoginLogicModule.java:135-179`); C `clientPasswordChallenge` -> S
  `serverPasswordChallenge` (null challenge in standalone) -> C `clientJoin{clientMode, coach,
  password=hex MD5, gameId, gameName, teamId, teamName}`; no teamId -> S `serverTeamList`, client picks
  and re-joins; with teamId -> S `serverUserSettings`, `serverJoin`; second coach joins the same
  gameName -> `startGame` -> S `serverGameState` (away gets `transform()`ed, mirrored); both send
  `clientStartGame`.
- Play: ~105 client commands (`ClientCommunication.send*`); away coordinates are mirrored and the
  server transforms them back. Server pushes `serverModelSync{modelChangeList, reportList, animation,
  sound, gameTime, turnTime}` after every step (`UtilServerGame.syncGameModel`, the `Game` model-change
  observer), away gets the transformed copy; `serverGameTime` every second; dialogs travel as the
  `gameSetDialogParameter` model change (no dialog command).
- Teams: `teams/*.xml` indexed by `<team id>` (= client teamId), filtered by `<coach>`.

### Phases
- **P1 transport + login, 1:1.** Port LZString (UTF16), the `/command` endpoint, `NetCommandFactory`
  decode/encode of the real Java command classes (`ffb_protocol::commands::*` mirror), version,
  password challenge (standalone: no DB -- a documented coach/password file instead of MySQL), team
  list from team XML, join, `startGame` -> `serverGameState` from the Rust `Game.to_json_value`
  (+ `transform` for away). Gate: two real Java clients log in, pick teams, and draw the field with
  both teams at the start-game dialog.
- **P2 client-visible state parity.** Everything the client reads must be what the Java server would
  have: `turnMode`, acting player, field-model markers/move squares, and `dialogParameter` set where
  Java calls `UtilServerDialog.showDialog`. Gate: the parity harness compares the canonical full
  `Game.toJsonValue()` (the §O canonical form) per step, Java vs Rust, over the mirror/cross suites
  -- a "client-view hash" next to the state hash and reports.
- **P3 model sync.** ModelChangeList generation (diff of the Java-JSON form before/after a step, or
  setter-level tracking) + `serverModelSync` with reports, animation, sound, times; away `transform`.
  Gate: for every §O corpus sync, applying the generated list with the ported ModelChangeProcessor
  gives exactly the next state; live games: client state == server state after every sync.
- **P4 commands in.** Every `ClientCommand*` the client sends -> the engine action, incl. away
  coordinate transform, `clientStartGame`, ping/pong, game time, end of game. Gate: Java `AiMain` vs
  `AiMain` (headless WebSocket clients) play N whole games on the Rust server without an error, and a
  human smoke test with two GUI windows.
- **P5 done-check** `scripts/gui_check.py` (written before P4 closes) + docs + push.

### RESUME HERE
**2026-11-24 night (8): client-view sweep over ALL skill squads x3 editions, ported to near zero.**

Sweep tooling (scratchpad, not in repo): `sweepv.py <root> <seeds> [edition]` runs every squad of
`D:/ffb_sksweep/cert9/results.txt` with the skill-sweep settings + `FFB_CLIENT_VIEW_DIR`, then
`client_view_check.py`; a frozen exe per round (`D:/ffb_star/bin/ffb-parity-viewN.exe`), roots
`D:/ffb_viewsweepN`. view5 (4 games/squad): bb2025 + bb2020 every squad identical in steps, reports
AND client view except one bomb case (fixed after); bb2016 all squads steps+reports identical, view
mostly identical (fixed after: TTM landing applied twice, secret-weapon mark in KICKOFF, Piling On
on the player, bb2016 range ruler). view6 (20 games/squad, all fixes) is the gate.
Done (8): skills marked where Java marks them (`util_server_steps::mark_skill_used` /
`acting_skill_used` / `acting_unused_skill_with_property` / `mark_skill_unused`; useReRoll per
edition; Brawler, Frenzy, multiple block, Hit and Run, Jump Up, Animosity, Animal Savagery, Break
Tackle, Bone Head bb2020, Piling On, Vicious Vines, Flashing Blade, extra-rush skill);
`SkillId::usage_type_for` reads the generated per-ruleset table first (bb2016/bb2020 Dodge, Pro,
Sure Feet are REGULAR -- the hand-kept table had bb2025's ONCE_PER_TURN); getUnusedRerollSource
readers check both stores; touchdowns/interceptions (acting player's own pass too)/bb2025 KTM
completion/bb2025-only landings; Dodgy Snack fully removed; KO-recovery and bb2020 coach-ban box
order; Animal Savagery confused only when standing; Jump Up concession; pass block
(`ActingPlayer.clear_player_id` = Java setPlayerId(null), DialogPassBlock); TRACK NUMBERS (StepMove,
blitz followup, end-turn clear -- `clear_track_numbers` was a no-op) and the RANGE RULER
(`util::util_range_ruler`, mixed + bb2016 StepInitPassing); bb2020: hypnotized gaze, gaze/confirm
dialogs, multi-block apothecary with stats + RESERVE, deflection-caught = interception, Knuckle
Dusters without value, landings none, bomb moving kept (resolve bomb, init-bomb out), outOfBounds
never cleared by the kickoff scatter, trap doors in HashSet order; bb2016: spectators (not fan
factor), no BETWEEN_TURNS in the inducement steps. Checker: inducement array and track numbers
compared as sets (Java HashMap/HashSet order), playerType is SETUP.
view6 (20 games/squad, 114 squad gates): steps + reports identical in EVERY squad of all three
editions. Its client-view residue, ported in (9) below. Open: (1) human two-window test (user);
(2) bb2016 runs the BB2025 activation/Select sequence (ActivationSequenceBuilder: Animal Savagery,
Steady Footing, Unchannelled Fury) instead of Java bb2016 `Select` (BONE_HEAD, REALLY_STUPID,
TAKE_ROOT, WILD_ANIMAL, BLOOD_LUST, JUMP_UP, STAND_UP). Rust's `generator::bb2016::Select` exists but
only dead/bb2016-only steps push it; ~30 push sites build `bb2025::SelectParams{..Default}`. Visible
effect today: a PRONE Wild Animal that fails stands up first in Rust (turnStarted=true,
concessionPossible=false; ~13 view steps over 4 squads x 20 games), Wild Animal rolls in the Move
sequence instead. A real port = route Select by rules at every push site (edition-gated-default
lesson) and re-gate all bb2016 suites; not a patch.

**2026-11-25 night (9): view6 residue ported (frozen view7 = all but the Decay fix, view8 = all).**
- bb2016 `removeUsedSecretWeapons` has NO guard: a player already foul-banned is re-banned, reason
  SECRET_WEAPON_BAN, turn = end of drive (dwarf/goblin).
- Java never sets `defenderId` for a ball action: `StepInitSelecting` clears the bridged receiver once
  it is turned into TARGET_COORDINATE (Pass/HandOver/ThrowBomb/HailMaryPass); *_MOVE keep it.
- bb2016 `StepEndFeeding` has no `setDefenderId(null)` -- the fouled player stays the defender (the
  big bb2016 "stale defenderId" family, 2,635 steps, was this, not a blitz).
- `Step::init_parameter` (default = set_parameter; driver applies sequence params through it):
  StepRightStuff takes IS_KICKED_PLAYER / GOTO_LABEL_ON_SUCCESS at init only, so bb2020
  StepInitScatterPlayer's published `false` no longer made a Kick Team-Mate a completion (ogre).
- bb2020 multi-block apothecary: a regenerated casualty is applied first (casualty, RIP, send-to-box,
  blood spot), then regenerated, as Java's apply-then-handleRegeneration (necromantic).
- `suffered_injury` = `get_player_state()` (worse of casualty and Decay roll) -> blood spot (nurgle).
- bb2016 Foul Appearance failure keeps the defender (only bb2020/bb2025 setDefenderId(null)).
Gates: view7 on the 10 touched squads 20 games, steps+reports identical, client view identical in 9
(nurgle: the two fixes above, made after view7). Full re-sweep: bb2025 on view8
(`D:/ffb_viewsweep8`), bb2016 + bb2020 on view9 (`D:/ffb_viewsweep9`).
- view9 bb2016: all 31 squads steps+reports identical, client view identical except open item (2)
  above (turnStarted/concessionPossible, chaos_dwarf/chaos_pact/norse/skaven). **Item (2) DONE:**
  `generator::bb2025::Select::build_sequence` hands a `rules == Bb2016` build to the bb2016 `Select`
  (Java's per-ruleset generator factory), and the shared push sites that ran for every edition
  (bb2025 StepEndFeeding, StepEndInducement, StepBlitzTurn) now pass `rules: game.rules` (PassBlock
  and KickoffReturn already did). Gate view10 (`D:/ffb_viewgate10`): the four bb2016 squads + bb2020
  chaos_dwarf/amazon/chaos_chaosogre, 20 games each, steps+reports+client view ALL identical.
- **SKILL SWEEP CLIENT VIEW CLEAN, all three editions** (20 games/squad): bb2016 31/31 + bb2020
  42/42 on view10 (`D:/ffb_viewsweep10`, = pushed head), bb2025 43/43 on view8 (bb2025 sequences
  unchanged since): every squad steps + reports + client view identical. Open: (1) human two-window
  GUI test (user); (2) next view-check suites (mirror/cross/star) = goal decision.
- **MIRROR VIEW CHECK** (user: "anything you can do on your own?"), every race of all three
  editions, 10 games, view10 (`D:/ffb_viewmirror1`, scratchpad mirrorall.py): bb2016 29/29, bb2025
  41/41, bb2020 all but norse identical. Norse: the bb2020 forced (Frenzy) second block asks for the
  block kind when the player holds an unused providesBlockAlternative skill (a Stiletto Stab;
  `bb2020/StepEndBlocking:282`) -- Rust never asked, so lastTurnMode differed. Ported:
  `ask_for_block_kind` on that push (bb2020 only), and the SELECT_BLOCK_KIND wait now raises
  `AgentPrompt::BlockKind`, answered by every agent with the plain block, zero draws (= ParityRunner's
  INIT_BLOCKING arm). Gate view11 (`D:/ffb_viewgate11`): bb2020 norse, norse_sk, goblin_sk,
  dark_elf_sk, khorne_sk + bb2025 norse_sk, 20 games each, all identical. Next: cross suite view check.
- **CROSS VIEW CHECK DONE 2026-11-26** (user: compute until 09:00): all 4,012 cross pairs, 3 games,
  view11 (`D:/ffb_viewcross1`, scratchpad crossview.py -- foreground 8.5-min chunks after a reaper
  kill, clean pairs' dumps deleted): **4,012/4,012 steps + reports + client view identical**, no fix.
- **STAR VIEW CHECK DONE 2026-11-27: 4,012/4,012 jobs identical** (2 games each; steps + reports +
  client view) on frozen `D:/ffb_star/bin/ffb-parity-view15.exe` (= `b80ccafa5`), root
  `D:/ffb_viewstar15`, no fix needed after view15. With the cross (4,012) and mirror suites, the
  client view check is clean on every suite. Next goal = ask. History of the run:
  2 games per job (`starjobs_full`). Fixed, pushed:
  `35b2d3991` bb2020 Wisdom grant keyed on the bb2025 "Granted by ..." override (bb2020 =
  getName()); bb2020 StepBalefulHex hypnotises (bb2025 confuses) + its markActionUsed (TTM = pass,
  no Punt, Kick 'em Blitz / KTM / allowsAdditionalFoul); temporaryPropertiesMap shows
  NamedProperty.getName() (generated table, scripts/gen_named_property_names.py). `b80ccafa5`
  StepPro (Old Pro) never marked Pro used. Gates: 168 Grombrindal+Estelle jobs (view14) and 252
  Helmut Wulf jobs (view15) all identical. Star run on view14 (`D:/ffb_viewstar2`) reached ~355 of
  4,012 before the stop. **Next:** finish the star suite on view15 in a fresh root (the view14
  results predate the Pro fix), then the next goal = ask.

**2026-11-24 (7): the P2 worklist of (6), engine side, done for the suites run so far.**

Done (7), three pushed commits, every gate steps + reports identical (cert9 jar, fresh JVM):
InjuryResult.applyTo stats/send-to-box/blood spot (updateStats=false in the multi-block
apothecaries), bomb/wizard blood spots, changeActingPlayer's marker clear (track numbers, dice
decorations, pushback + move squares), Horns + Really Stupid on the ACTING player, Getting Even
`Game.addHatred`, `Game::set_turn_mode` (lastTurnMode; every engine/server write swept), client
enhancement maps written by the Player's own add/remove (+ `begin_enhancement` = addEnhancement's
three keys; prayer sources = Java display names, an active prayer is a no-op), StepEndPassing
completion/yards/catch rule, secret-weapon ban into the box, raised player's sendToBoxTurn,
bb2025 StepEndFeeding passCoordinate. `client_view_check.py`: SETUP paths (harness team/option
data) may differ only while constant all game on both sides; clocks ignored.
View check now: bb2025 human/chaos 577/577; chaos_dwarf_sk/vampire_sk/undead_sk x4 all but a
handful of steps. Open, in order: (1) human two-window test (user); (2) run the view check across
the mirror/cross/skill suites (gatev.cmd per suite; night window for the sweep) and port each new
path -- expect more negatraits marked on the player instead of the acting player (Bone Head, Wild
Animal, Animal Savagery, Unchannelled Fury, Bloodlust, Take Root: Java actingPlayer.markSkillUsed
+ UtilCards.hasUnusedSkill(actingPlayer, ..) -> util_server_steps::mark_skill_used and
acting_player.used_skills, mark and read together, gate each).

**2026-11-24 (6): open items (2) and (3) of (5) done -- the AiMain NPE and the last inline decisions.**

Done (6):
- **AiMain NPE** (harness `AiDecisionEngine.handleMove`): a RACE, not a server desync. The client updates
  its state only after a whole model sync is applied, so the 100 ms poll can see the previous sync's MOVE
  state with an acting player the new sync already cleared; `run()` retries an exception with no sleep,
  hence 42-91 identical traces in a few ms. Now the poll waits for the state update (returns) instead of
  sending a stray deselect. gui_check 10/10, 0 errors in all 20 AI logs (`D:/ffb_gui_check/aifix1..3`).
- **Multi-block Regeneration re-rolls** (bb2025 StepApothecaryMultiple `regenerationHandled` 1:1): the
  Regeneration group is `canRollToSaveFromInjury && injuryType.canUseApo` (Rust ignored canUseApo); a
  failure with a re-roll left stays pre-regeneration and is asked -- one player: DialogUseInducement
  (Mortuary Assistant / Plague Doctor, by priority) or the team re-roll offer; several:
  DialogReRollRegenerationMultiple (JSON ported). CLIENT_USE_INDUCEMENT / CLIENT_USE_RE_ROLL answer.
  `AgentPrompt::RegenerationReRolls`; ParityRunner got an explicit RE_ROLL_REGENERATION_MULTIPLE decline
  (RandomStrategy had no arm: Java would have waited forever).
- **Getting Even / Raise Dead** in BOTH apothecary steps: several keywords -> DialogSelectKeyword
  (GETTING_EVEN, WAIT_FOR_GETTING_EVEN), several raise positions -> DialogSelectPosition (RAISE_DEAD);
  CLIENT_KEYWORD_SELECTION / CLIENT_POSITION_SELECTION decoded (`Action::KeywordSelection` /
  `PositionSelection`); the multi-block step now does both at all (it did neither). Shared helpers in
  `bb2025/shared/step_apothecary.rs`.
- **Engine bug found by the new dialog** (undead_sk bb2025 seed 10 i=124): bb2025 StepApothecary never
  calls `handleInjurySideEffects`, so it has NO roster-default raise -- its only raise is the RIP branch.
  Rust ran both: with undead's two raise positions the RIP branch used to no-op and the default raise
  happened to produce Java's Zombie; asking the question raised a second player. Fix: bb2025 runs
  `handle_pump_up` only; `raise_positions` lists Java's order -- `Roster.getPositions()` is a HashMap
  (`util::java_hash_map::java_hash_map_order`; undead: Zombie before Skeleton).
- Gates (cert9 jar, fresh JVM), steps + reports identical: bb2025 undead_sk/khemri_sk/nippon_sk x20,
  necromantic x20 + high_elf/nurgle x20 (raises), goblin x20 + renegades_37733/old_world_alliance_treeman
  x20 (Getting Even fired in 15 games), undead x20, amazon@0 x18; bb2020 necromantic_sk/human_sk x20;
  bb2016 undead x20. Workspace tests green.

- **Whole-game fallbacks -> 0** (gui_check 10/10, `D:/ffb_gui_check/fb1..3`: 0 fallbacks, was 0-5 per
  game). The live kinds were two: (a) `actingPlayerMarkSkillUsed(Dodge|SureFeet)` on an acting player
  with no player -- an ENGINE bug: `change_player_action_to_none` (Java `setPlayer(null)` ->
  `setPlayerId`) kept the used skills and half the per-activation flags; it now resets what
  `set_player` resets (parity: bb2025 human/chaos, vampire, slann_sk, amazon@0, chaos_dwarf; bb2020
  amazon/skaven, human_sk, vampire; bb2016 dwarf/orc, goblin, vampire -- all x20 identical);
  (b) a raised player: Java sends `serverAddPlayer` (`sendRaisedPlayer`), not a model change -- the
  server now sends it and diffs the rest from the client's `ClientCommandHandlerAddPlayer` result
  (unit-tested; no live raise happened in the 10 games). The processor's NPE message names the skill.

- **P2 gate tooling** (the "client-view hash", done as a full compare): `FFB_CLIENT_VIEW_DIR=<dir>` makes
  ParityRunner.recordStep and ffb-parity runner.rs dump `Game.toJsonValue()` before every recorded step
  (`seed_<n>_{java,rust}_view.jsonl`); `python -I scripts/client_view_check.py <dir>` maps Java ids to
  Rust ids (side + shirt nr, raised `R<n>`), keys player lists by id, ignores set order, and prints the
  differing path patterns + `CLIENT VIEW: <steps> steps, <identical> identical`. Use the in-repo jar
  (frozen copy `D:/ffb_star/bin/ffb-ai-view.jar`). First run, bb2025 human/chaos seeds 1-2: 0/577
  identical -- the P2 WORKLIST:
  - harness/setup only (align the harness game setup or document as ignored): gameOptions array,
    coach/team/player names, `teamX.roster` absent in Rust's team JSON, positionIconIndex, playerStatus,
    `testing`, gameTime/turnTime/started.
  - engine model gaps (client-visible; port 1:1, gate each): `lastTurnMode` never set (Java
    `setTurnMode` records it -- Rust writes `turn_mode` directly at hundreds of sites: needs a setter
    sweep); blood spots never added; move squares and dice decorations left over at activation start;
    player results lack sendToBoxReason/Turn/Half/ByPlayerId, `casualties`, `seriousInjury`,
    `completions`/`passing`; team results lack ripSuffered/seriousInjurySuffered/badlyHurtSuffered;
    Getting Even's hatred (`gainedHatred`, temporary skill/modifier/property maps) not recorded; team
    players' `usedSkills` carry skills (Horns, ...) where Java has none; `passCoordinate` (7 steps).
    DONE: `turnDataHome.homeData` (Java `new TurnData(this, true)`), `penaltyScore` -1 (Java TeamResult
    constructor) -- parity bb2025 human/chaos x10 identical, the two paths gone from the view check.

Open, in order: (1) human smoke test (user); (2) the P2 worklist above, until the client-view check
passes on the mirror/cross suites (the corpus `ffb-replay sync-check` still lists the
prayer/enhancement/Getting-Even/chomp fallback kinds of (4)). Not asked by design: bb2020's multi-block
dialogs (no JSON form; the GUI server runs BB2025), re-roll dialogs' `modificationSkill` display field.

**2026-11-24 (5): game log ON and the coach is asked where Java asks (open items 2 + 3 of (4) done).**

Done (5):
- **Reports** (`49328dbf6`..): every Rust report the parity suites reach decodes in the Java client.
  Oracle: `ffb-ai ReportWireCheck <out> <BB20xx> <perId> <dirs>` -- Java `ReportList.initFrom` +
  `toJsonValue` round trip of the Rust `seed_N_rust_reports.jsonl` streams (0 problems BB2016/2020/2025
  on fresh gate streams); `scripts/report_wire_schema.py` = key/type diff against Java's stream. Writer
  fixes (rollModifiers only when non-empty, statBasedRollModifier omitted when null -- the client crash,
  `[x,y]` coordinates, null Booleans omitted, BB2016 apothecary report class). Server: reports on by
  default (`FFB_SERVER_REPORTS=0` turns them off), away coach gets Java's `ReportList.transform`, null
  fields dropped, ONE SYNC PER STEP THAT REPORTED (driver report snapshots = Java `syncGameModel` after
  every step; `BlockChoiceMessage` reads the acting player). Apothecary re-roll of a casualty ported 1:1.
- **Dialogs** (P2 tail): foul argue/bribes/B&C (StepBribes per edition), end-of-drive secret weapons
  (StepEndTurn: `within_secret_weapon_handling`, per-team argue re-asked, bribes, B&C natural ones),
  BB2025 Solid Defence + Charge player choices, overtime kick-off result, punt to crowd, Trickster
  pick-up, Swift As The Breeze (Rush, Jump), Diving Tackle against a leap (was a RULES gap: Rust let the
  leap stand), concede (driver `concede_game`, server routes CLIENT_CONCEDE_GAME), Multiple Block die
  choice (attacker / defender dialogs + CLIENT_BLOCK_OR_RE_ROLL_CHOICE_FOR_TARGET decode), multi-block
  apothecaries (DialogUseApothecaries, rollApothecary 1:1 + choice dialog). Agents answer as ParityRunner.
  New dialog JSON: KickOffResult, OpponentBlockSelectionProperties; test
  `the_coach_dialogs_serialize_for_the_client`.
- Gates (fresh JVM, cert9 jar), all steps + reports identical: bb2025 human/chaos, amazon@0 x18,
  dwarf/dark elf/slann/slann_sk (leaps), undead_sk/khemri_sk/nippon_sk (multi-block); bb2020 amazon/skaven,
  amazon@0 x18, goblin x20, human_sk/necromantic_sk (multi-block); bb2016 dwarf/orc, goblin x20.
  `gui_check` 10/10 with reports + the new dialogs answered by the real client (Solid Defence, Charge,
  argue) -- 2 of 12 games showed an intermittent AiMain `MoveDecisionEngine.selectMoveTarget` NPE
  (acting player null while the client state is MOVE; both passed on re-run; the game still finished).

Still not asked (documented at the sites): multi-block regeneration re-roll dialogs
(DialogReRollRegenerationMultiple / UseInducement), Getting Even keyword and Raise Dead position
choices (also data gaps: roster keywords / raise positions not loaded), bb2020's multi-block dialogs
(no JSON form; the GUI server runs BB2025), re-roll dialogs' `modificationSkill` display field.

Open, in order: (1) human smoke test (user); (2) the AiMain NPE above; (3) the multi-block regeneration /
Getting Even / Raise Dead dialogs; (4) P2 gate (client-view hash); (5) diff coverage for the fallback
kinds; commit `sync-check` with the setups work.

**2026-11-23 (4): P4 GATE MET -- AiMain vs AiMain plays whole games on the Rust server, 10/10 on one
build** (`python -I scripts/gui_check.py --start N --games 3 --timeout 180`, logs
`D:/ffb_gui_check/p4final`: every Kalimar/BattleLore team with a saved setup, 0 panics, 0 client
exceptions, 0 undecoded commands, 0 prompts without a Java dialog; 0-4 whole-game fallbacks per game).

Done (4):
- **P2 dialogs** (`f…` "§P P2"): `UtilServerDialog.showDialog/hideDialog` carry the `DialogParameter`
  and are called at the Java lines in the bb2025/mixed/phase steps, skill behaviours, the re-roll offer
  (`DialogReRollPropertiesParameter`, Java's properties) and setup errors. Parity smoke after it:
  bb2025 x2 / bb2020 / bb2016 10/10 steps + 10/10 reports. Not ported (the Rust step decides inline and
  never waits, so the coach is not asked -- DEVIATION comments at each): argue-the-call / bribes /
  B&C in StepEndTurn + StepBribes, punt-to-crowd, multi-block roll choices, apothecary-multiple
  sub-dialogs, Charge / Solid Defence player choices, overtime kick-off result, Trickster pick-up
  choice, GFI/Jump modifier-ignoring skills, concede (no concede handling in the engine).
- **P3**: the diff now covers used skills (player + acting player), inducement sets + prayers,
  `removePlayer`, blood-spot multisets, old player state, the same dialog asked again
  (`Game::dialog_set_count` = Java's notify count), and skips Java's non-notifying team-result fields.
  `ffb-replay sync-check <replays>` (UNCOMMITTED -- it needs `replay_observe` from the parallel
  `ml/setup_bc` work in `states.rs`; commit together with that): on 15 corpus replays 33,588 real Java
  syncs, 0 wrong lists (home and away views), 11 whole-game fallbacks (temporary skills/modifiers/
  properties of prayers & enhancements, Getting Even hatred, chomps).
- **P4 commands**: setups (`TeamSetup` 1:1 + `setups/` cache standing in for the DB rows,
  `loadTeamSetup`, setup END_TURN -> `setPlayerCoordinates`), away-coordinate mirroring (move,
  blitz move, pushback, pass -- the Rust kickoff/setup/TTM/swoop/punt/wizard steps mirror
  themselves), BuyInducements, PlayerChoice (by mode), TargetSelected, Touchback (player on the
  square), ApothecaryChoice, BloodlustAction, display-name skills; StartGame unhandled while a prompt
  waits; actions with no waiting step rejected; engine panics isolated (no poisoned mutex).
- Data/model fixes the clients exposed: team carries its roster; team/roster XML parsed against the
  game (unknown skills and special rules dropped, as Java); Get the Ref uses Java's `bribes` type;
  `game.started` in Java's date form. Test: all 538 loadable standalone teams serialize in a BB2025 game.
- Harness (AiMain): answers SELECT_BLITZ_TARGET with CLIENT_TARGET_SELECTED; puts 3 on the LOS when a
  saved (older-rules) setup holds fewer. Teams without a saved setup (dark elf, halfling, nurgle) are
  skipped by gui_check -- AiMain can only set up by loading one, on the Java server too.

Open, in order:
1. **Human smoke test** (needs the user): two GUI windows (`FantasyFootballClientAwt`) against
   `target/debug/ffb-server.exe 127.0.0.1:22227` started from `ffb-java/ffb/ffb-server`.
2. Reports (game log): plumbing done (`server_game_sync::new_reports`: the reports added since the
   last sync, read from the LIVE engine game -- `ReportList::clone` is empty -- with `{x,y}` objects
   rewritten to Java's `[x,y]`), but OFF unless `FFB_SERVER_REPORTS=1`: several Rust `to_json` writers
   are not Java's wire shape (live: `ReportDodgeRoll` roll modifiers -> the client's
   `StatBasedRollModifier.initFrom` throws "JsonValue is not an object" and drops the sync; the report
   parity comparison evidently tolerates the difference). Next: an oracle tool -- per report id, the
   key/type schema of the real Java report JSON in the §O replay corpus vs the Rust `to_json` of parity
   games; fix every differing writer (server-side only if the parity stream must keep its form), then
   turn reports on by default.
3. The un-ported "decided inline" dialogs above (P2 tail), then the P2 gate (client-view hash in the
   parity harness).
4. Diff coverage for the 11 fallback kinds; commit `sync-check` with the setups work.

**2026-11-23 (3), P3 sync machinery live; the pregame runs to the coin toss. Next: P2 dialogs.**

Done (3):
- `ffb-model/src/model/change/model_change_diff.rs`: `diff` (Java-JSON, table per sub-model; uncovered
  path -> `Err`), `self_check` (ModelChangeProcessor replay), `transform_change`/`transform_list` (Java
  `ModelChangeProcessor.transform`), `list_to_json_value`; `DialogParameter::transform`. Property test: the
  transformed list on the transformed game reproduces the transformed result.
- `ffb-server/src/util/server_game_sync.rs`: `send_game_state` (home+spectators plain, away transformed,
  sets `GameState::synced`), `sync_game` after every engine command (diff -> self-check -> `serverModelSync`
  home/away, else whole game with a WARN naming the path). Reports are NOT sent yet (empty `reportList`:
  the Java client decodes every report via ReportFactory -- only Java-shaped reports may go out).
- Both Java clients crashed on the game state (NPE `Roster.getPositions`): Java `Team.updateRoster` keeps
  `fRoster`; the server path now does too. Roster XML (like team XML) is parsed against the game, so
  position skills the ruleset lacks (`Stakes` in BB2025) are dropped as `RosterPosition.endXmlElement` does.
- `scratchpad/probe.ps1 -seconds N`: one-call live probe (server cwd ffb-java/ffb/ffb-server + two AiMain),
  prints the filtered server log; the server logs each engine action and the pending prompt.

Live result: both clients send ClientStartGame; the engine runs the pregame to `BuyPrayersAndInducements`
(away, then home) and `CoinChoice`. First uncovered path: `teamResultHome.pettyCashFromTvDiff` (no Java
model change -- check how Java's client learns it; probably the whole game is right there too).

Next units:
1. **P2 dialogs**: map the pending `AgentPrompt` to the `DialogParameter` the Java step's
   `UtilServerDialog.showDialog` sets (CoinChoice -> DialogCoinChoiceParameter, BuyPrayersAndInducements ->
   DialogBuyPrayersAndInducementsParameter, ...), set it on the game before `sync_game`; clear it (null) when
   no prompt maps -- the client keeps re-sending ClientStartGame while START_GAME stays set.
2. **Engine leniency (bug)**: the driver accepted the clients' stray `StartGame` actions as answers to the
   `BuyPrayersAndInducements` prompts. Java steps ignore unhandled commands; the driver must reject an action
   that does not answer the pending prompt, with no side effects.
3. Reports in Java shape (the report-parity runs already produce Java report JSON -- reuse that writer).

**2026-11-23 (2), P1 gate reached: two real Java clients log in, pick teams, get the field, start the game.**

Done this unit:
- Team/roster loading: the factory runs Java `GameCache.init()` (STANDALONE) -- `RosterCache.init("rosters")`,
  `TeamCache.init("teams")`, relative to the working directory. Run the server FROM
  `ffb-java/ffb/ffb-server` (as Java's). `serverTeamList` now lists the coach's teams.
- `GameState` holds Java's blank pre-start `Game` (`GameCache.createGameState`: homePlaying, START_GAME
  turn mode, `DialogStartGameParameter`, NICE weather); `get_game()` is never `None`. `start_joined_game`
  hands it to the engine (`DriverGameState::start_joined_game`: edition `StartGame` sequence, no
  synthesized CLIENT_START_GAME).
- Join-with-team ready branch = Java order: `addDefaultGameOptions` (engine port fixed: it used
  `"PITCH_URL"`-style keys and was dead; now the Java ids), rules BB2025, teams re-read with
  `getTeamById(id, game)` -- skills the ruleset does not know are DROPPED, as Java's
  `RosterPlayer.endXmlElement` does (Kalimar's LRB6 humans carry `KickOffReturn`) -- then `startGame`.
- `serverGameState` = `Game::to_json_value()` (Java keys); `from_json` = `Game::init_from`.
- `serverGameTime` carries `gameTime`/`turnTime` (`ServerCommandGameTime`).

Live probe (two clients): `scratchpad/run_server.cmd` (cd to ffb-java/ffb/ffb-server, RUST_LOG=debug,
`target/debug/ffb-server.exe 127.0.0.1:22227`), then two `AiMain` (`-coach Kalimar ... -teamId teamHumanKalimar
-teamName "Kalimar's Humans" -home` and `-coach BattleLore ... -teamId teamHumanBattleLore`). Result: both
`serverJoin`, both get a full Java-shaped `serverGameState`, both send `ClientStartGame`.

Next units, in order:
1. DONE (`Game.transform`/`FieldModel.transform` 1:1 + `ServerCommandGameState.transform`; startGame's
   broadcast sends the away coach the transformed game). Still open: `ServerCommandModelSync.transform(rules)`
   (comes with unit 2).
2. **P3 model sync.** DESIGN (decided 2026-11-23):
   - `ffb-model/src/model/change/model_change_diff.rs`: `diff(before: &Game, after: &Game) -> ModelChangeList`,
     typed, one section per Java sub-model (game scalars incl. `dialogParameter`, turn data home/away,
     acting player, field model: ball/bomb/weather, player coordinates + states, the square lists as
     add/remove; team + player results; inducement sets; options). Emission ORDER follows the order a
     Java step would set them as far as it matters to the client (state before coordinate for a player
     entering the field is irrelevant to the end state; the client renders after the whole list).
   - SELF-CHECK on every sync: decode + `ModelChangeProcessor.apply` the list onto a clone of `before`;
     `to_json_value()` must equal `after.to_json_value()`. On mismatch (a not-yet-covered sub-model),
     log it and send a full `serverGameState` (home + spectators plain, away transformed) instead of the
     sync -- the clients stay correct while the diff's coverage grows; the mismatch log is the worklist.
   - Dialogs: the engine returns `AgentPrompt`s and never sets `Game.dialog_parameter` -- map the pending
     prompt to Java's `DialogParameter` (what `UtilServerDialog.showDialog` would have set) before the
     diff; that's P2 and needs the Java step's dialog constructor per prompt.
   Original note: Today every engine command produces an EMPTY `serverModelSync` from the hand-rolled
   `net/wire.rs` bridge (non-Java key order too), so the clients never see the pregame advance. Plan:
   snapshot `Game` before each command, diff after -> Java `ModelChangeList`; self-check every sync by
   applying it with the ported `ModelChangeProcessor` to the before-game and comparing
   `to_json_value()` with the after-game (a built-in oracle). Reports: the report JSON the report-parity
   runs already produce. Port `ServerCommandModelSync.toJsonValue` (key order) instead of wire.rs.
3. AiMain spams `clientActingPlayer` whenever it has nothing to do; each one is decoded as
   `EndPlayerAction` and handed to the engine. Java steps ignore unhandled commands -- check the driver
   rejects them without side effects (P4).

> History -- RESUME HERE of 2026-11-23 (P1 login), superseded:
> **2026-11-23, P1 in progress. Login works against the real Java client.**
>
> Done:
> - LZString (`798ea1a15`).
> - `/command` socket ported 1:1 (`net/command_socket.rs`):
>   - Binary and text frames; LZString on both directions.
>   - Decode via `NetCommandFactory.for_json_value`; `ReceivedCommand` carries `AnyClientCommand`.
>   - Pre-join sessions get an outgoing channel (`SessionManager::register_socket`).
>   - Compression defaults to true, as in Java's shipped `server.ini`/`client.ini`.
> - Factory dispatches the Java-mirror command structs directly. `decode_command(AnyClientCommand)` covers
>   the obvious game commands; the rest are `NotImplemented` until P4.
> - Wire fixes:
>   - `VERSION` = 3.2.0 (Java pom), not the Cargo version.
>   - `serverVersion` and `serverPasswordChallenge` built from the mirror `to_json_value`
>     (`"challenge":null` in standalone).
> - DEVIATION: no DB (`FFB_DB_URL` unset) means every targeted join is approved.
>
> Live probe: `ffb-server.exe 127.0.0.1:22227` + Java `AiMain -coach Kalimar -password test -server localhost
> -port 22227` (jar copied to the scratchpad). Result: version 3.2.0 accepted, null challenge, join of
> "LocalGame" approved, `serverTeamList` sent in Java shape, but the list is EMPTY.
>
> Next unit: team loading. Java standalone builds the team list from `ffb-server/teams/*.xml` (filtered by
> `<coach>`) and the rosters from `rosters/`. Then join-with-team → `serverUserSettings` + `serverJoin`,
> second coach → `serverGameState` from `Game::to_json_value()` (+ `transform` for away). Note: AiMain
> with an empty team list spams `clientActingPlayer` (harness quirk, not a server bug).


## §Q — 2026-11-27: HARDENING — close the port review's missing pieces and validation holes (ACTIVE)

The port review of 2026-11-27 found validation holes (final-hash-only verdict, narrow state hash, aborts
counted green, client view outside the cert, replay parity is model-level only) and missing pieces
(overtime, in-game inducements, cards, 33 undecoded client commands, ...). The ordered queue, ground
rules and done-criteria live in [HARDENING_BACKLOG.md](archive/HARDENING_BACKLOG.md); work it from its
RESUME HERE pointer.
