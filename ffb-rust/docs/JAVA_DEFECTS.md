# Java engine defects

Defects found in **stock Java** (`ffb-common` / `ffb-server`) during the parity campaign.

Java is the reference: we port what it does, including where it disagrees with the printed
rulebook. These entries are the exceptions — cases where Java does something no interpretation of
the rules supports, and which we can demonstrate with a probe. They are recorded here so that a
Rust deviation is never silent, and so a future Java update can be checked against the list.

**House rule for every entry.** The defect is ported 1:1 and is the DEFAULT Rust behaviour, so the
two engines stay byte-comparable. The correction ships alongside it behind an explicit
configuration flag on `Game::defect_fixes` (`ffb-model/src/model/java_defect_fixes.rs`), default
`false`. Turning a flag on makes Rust deliberately diverge from Java, and any parity gate run with
it on is not a parity measurement.

**Every entry has a Rust flag and is confirmed by unit tests on both sides.** Each Rust test
(`jd00N_*`) runs the defect with the flag off (Java's behaviour) and on (the rules'),
and `JavaDefectFixes::all_fixed()` turns every flag on.

**Java-defect tests are not parity tests and live apart from them.** The Rust ones are one file per
defect in `ffb-rust/crates/ffb-engine/src/java_defects/` (`jd001_punt_distance.rs` …
`jd010_getting_even.rs`). Each file is included by the test module of the step it exercises, as a
module named `java_defect`, so it can use that step's private items:

```bash
cargo test -p ffb-engine java_defect              # only the Java-defect tests
cargo test --workspace -- --skip java_defect      # everything else
```

**In the parity suites a defect is not a failure.** When stock Java throws and Rust, which ports the
defect, stops at the same state, the game counts as a match if every step up to the stop agrees
(`comparator.rs`, `MIRRORED_JAVA_CRASH`); the gate's verdict line names how many such games it held.
A Java exception that Rust does not mirror (Rust plays on, or stops elsewhere) is still a failure.

**On the Java side:**
`ffb-java/ffb/ffb-ai/src/test/java/com/fumbbl/ffb/ai/defects/JavaDefectsTest.java` builds a headless
game (`DefectFixture`: parity teams, scripted dice through the `Fortuna` delegate, the real step
sequence driven with the client commands a coach sends) and asserts what the unmodified engine does.
If a Java update fixes a defect, its test fails and the entry must be revisited. The same file holds
the tests that settled the suspects listed under [Checked: not defects](#checked-not-defects).

```bash
cd ffb-java/ffb && mvn -o -q test -pl ffb-ai -am -Dtest=JavaDefectsTest -Dsurefire.failIfNoSpecifiedTests=false
```

---

## JD-001 — a re-rolled punt distance keeps a stale `outOfBounds`, then throws

| | |
|---|---|
| **Where** | `ffb-server/.../step/bb2025/punt/StepPuntDistance.java` (`executeStep`, `leave`) |
| **Surfaces as** | `IllegalStateException: Unable to determine throwInDirection` from `ffb-common/.../mechanics/bb2025/ThrowInMechanic.java:52` |
| **Effect** | The step never sets a next action, so its `StepResult` keeps the `CONTINUE` its constructor set. The game cannot advance and the harness gives up (`END_REASON: stuck_step`). |
| **Found on** | `dark_elf` bb2025 @1.0 seed 28, BACKLOG §H.39 |
| **Rust flag** | `defect_fixes.punt_distance_clears_out_of_bounds` (default `false` = defect) |
| **Test** | `jd001_rerolledPuntDistanceKeepsStaleOutOfBoundsAndThrowInThrows`: distance 6 west from x=5 goes off the pitch, the team re-roll lands it on (3,5), `outOfBounds` is still set, the step publishes a THROW_IN from (3,5), and `ThrowInMechanic` throws on that square |

### The rules situation is valid

Both halves of the trigger are explicit in the BB2025 rulebook's Punt Special Action
(`rules/core_rules/08_skills_and_traits.md:380-386`):

> "Roll a D6 to determine the direction the ball is kicked, and then a second D6 to determine how
> many squares in that direction the ball will travel. If this player has the Kick Skill, they may
> re-roll either or both of these dice"

and the ball ending up "in the crowd" is a named outcome of the action. So a punt that leaves the
pitch and then has its DISTANCE re-rolled onto the pitch is ordinary play, not a harness artefact —
and Java offers that re-roll itself, through `UtilServerReRoll.askForReRollIfAvailable`.

### The defect

`StepPuntDistance.executeStep` sets the flag but never clears it — there is no `else` branch, and
`setOutOfBounds(false)` appears nowhere in the class:

```java
FieldCoordinate ballIndicatorCoordinate = coordinateFrom.move(direction, distance);
if (!FieldCoordinateBounds.FIELD.isInBounds(ballIndicatorCoordinate)) {
    ballIndicatorCoordinate = findLastSquareOnPitch(distance - 1);
    fieldModel.setOutOfBounds(true);          // set here, cleared nowhere
}
fieldModel.setBallCoordinate(ballIndicatorCoordinate);
```

On the re-roll the method runs again from the top. An in-bounds landing skips the branch entirely,
so `outOfBounds` is still `true` from the FIRST roll, while the ball is now on an ordinary interior
square. `leave()` then reads that stale flag:

```java
if (fieldModel.isOutOfBounds()) {
    publishParameter(new StepParameter(END_TURN, true));
    publishParameter(new StepParameter(CATCH_SCATTER_THROW_IN_MODE, CatchScatterThrowInMode.THROW_IN));
    publishParameter(new StepParameter(THROW_IN_COORDINATE, fieldModel.getBallCoordinate()));
}
```

and publishes a throw-in from that interior square. `ThrowInMechanic.interpretThrowInDirectionRoll`
handles only edge squares (`x < 1`, `x > 24`, `y < 1`, `y > 13`) and throws on anything else.

### Evidence

Stack probe on `dark_elf` bb2025 @1.0 seed 28 (`StepResult.setNextAction` + a `Throwable` catch in
`StepCatchScatterThrowIn.executeStep`, both since reverted):

```
JAVA_DIE rng=46 d6=6 from=...StepPuntDistance.executeStep:108     <- out of bounds, flag set
JNEXTACT set=CONTINUE by: <- StepPuntDistance.java:129(executeStep)  <- re-roll offered
JREROLLA pick=0 use=true                                            <- re-roll accepted
JAVA_DIE rng=47 d6=2 from=...StepPuntDistance.executeStep:108     <- lands ON the pitch
JCSTI enter mode=THROW_IN phase=ASK_HOME throwIn=(2,5) catcher=null
JAVA_DIE rng=48 d6=5 from=...DiceRoller.rollThrowInDirection:231
JCSTI THREW java.lang.IllegalStateException: Unable to determine throwInDirection.
JCSTI   at ...mechanics.bb2025.ThrowInMechanic.interpretThrowInDirectionRoll(ThrowInMechanic.java:52)
JCSTI   at ...step.bb2025.shared.StepCatchScatterThrowIn.throwInBall(StepCatchScatterThrowIn.java:820)
STUCK_STEP: CATCH_SCATTER_THROW_IN unadvanced for 501 iters
```

`(2,5)` is interior on a 26x15 pitch, so no branch of the direction table applies.

Note what the exception does NOT do: nothing reports it, and the step's `StepResult` keeps the
`CONTINUE` set by its own constructor (`StepResult:28`). That is why the step looks "parked at
CONTINUE with no dialog outstanding" — BACKLOG §H.34 spent an iteration looking for the line that
set it, and there is none. The exception is thrown synchronously inside the harness's injection of
the re-roll answer, and `ParityRunner.injectCaptured` (`catch (RuntimeException e)`, ~:5599) clears
the dialog without logging it. That is a harness catch, not a stock-Java one. In stock Java the
exception leaves the step the same way JD-002's does.

### What Rust does

Default (flag `false`): Rust reproduces the stale flag and publishes the same throw-in from the same
interior square. Rust's `StepCatchScatterThrowIn` then makes no progress, mirroring Java's swallowed
exception, and the driver's no-progress guard ends the game — the same observable outcome as Java's
`STUCK_STEP`, reached without a panic.

Flag `true`: `StepPuntDistance` clears `out_of_bounds` on an in-bounds landing, the punt resolves as
a normal catch, and the game continues. This is the behaviour the rules describe, and it is NOT
parity-comparable against stock Java.

Rust also spends the throw-in direction die before stopping (Java's `throwInBall` rolls it before
`interpretThrowInDirectionRoll` throws). The harness names the swallowed exception: a STUCK_STEP at
CATCH_SCATTER_THROW_IN with `isOutOfBounds()` and an interior ball square prints
`JAVA_CRASH ... JD-001` and ends the game as `java_crash`, so the §Q1.2 verdict reports it as a
JAVA-CRASH instead of an unexplained stuck game (2026-11-28; underworld_37844 v dark_elf bb2025 @1.0
seed 3, the BACKLOG §Q1.2b repro).

---

## JD-002 — a Sneaky Git foul on a Ball & Chain player dereferences a null armour roll

| | |
|---|---|
| **Where** | `ffb-server/.../skillbehaviour/bb2025/SneakyGitBehaviour.java:97` (the `StepReferee` hook); the bb2016 (`:88`) and bb2020 (`:97`) hooks have the same unguarded read |
| **Surfaces as** | `NullPointerException: Cannot load from int array because "armorRoll" is null` out of `StepReferee.executeStep` |
| **Effect** | Uncaught in the stock engine: the game ends where the step threw, in the state it had before `StepReferee` ran (no report, no next action). In the headless harness it first escaped `main` and killed the JVM, so the crashed seed AND every seed queued behind it produced no Java log (goblin bb2025 @1.0: seed 67 crashed, 68–100 reported as failures). |
| **Found on** | `goblin` bb2025 @1.0 seed 67, BACKLOG §H.47; closed §H.49 |
| **Rust flag** | `defect_fixes.referee_survives_missing_armour_roll` (default `false` = defect) |
| **Test** | `jd002_refereeOnABallAndChainFoulThrowsNpe`: a foul on a prone Fanatic leaves `isArmorBroken()` true with `getArmorRoll() == null`, and `StepReferee.start()` throws the NPE |

### The rules situation is valid

A Fanatic (Ball & Chain) may be fouled like any other prone player. `UtilServerInjury.handleInjury`
marks a `placedProneCausesInjuryRoll` victim's armour as broken WITHOUT rolling (lines 72–76), so
the injury context of that foul carries `armorRoll == null` and `isArmorBroken() == true`.

### The defect

The hook reads the armour dice whenever the fouler lacks Sneaky Git OR the armour is broken:

```java
if (!game.isActive(NamedProperties.foulBreaksArmourWithoutRoll) && (!UtilCards.hasSkill(actingPlayer, skill)
    || state.injuryResultDefender.injuryContext().isArmorBroken() || ...)) {
    int[] armorRoll = state.injuryResultDefender.injuryContext().getArmorRoll();
    refereeSpotsFoul = (armorRoll[0] == armorRoll[1]);      // null for a Ball & Chain victim
}
```

There is no null guard, and the auto-broken branch is exactly the one where no dice exist.

### What Rust does

The same as JD-001: the defect is ported as its OBSERVABLE outcome and the correction sits behind a
flag. In `step/action/foul/step_referee.rs`, when Java's branch would read the armour dice and there
are none, the step returns `Continue` having touched nothing — no report, no event, no next action —
so the driver's no-progress guard ends the game exactly where Java's exception does. With
`defect_fixes.referee_survives_missing_armour_roll` on, "no armour dice" reads as "no armour
doubles" and the referee goes on to the injury dice as Java's next line would; that is the only
reading the rules support (there were no armour dice to be doubles). Test
`jd002_missing_armour_roll_stalls_by_default_and_reads_injury_dice_when_fixed`.

### What the harness does

`ParityRunner.run` catches a `RuntimeException` thrown by a step or dialog handler, prints
`JAVA_CRASH seed=… step=…` with the stack trace, sets `END_REASON: java_crash`, and finalises the
log like a `stuck_step` game: every step up to the crash is flushed with its post-hash, then
`game_end` carries the pre-crash state. Rust's log ends at the same index with the same hash, so
the seed compares — goblin bb2025 @1.0 seed 67 ends at `i=10`, hash `71be2728309848e2`, on both
sides. `ParityRunner.main` keeps a second catch as a backstop so an exception outside the game loop
still cannot void the seeds queued behind it. Neither engine is patched; the crash still happens in
stock Java on every run.

---

JD-003 is not a defect. It is now [PQ-001](#pq-001-formerly-jd-003--the-bb2016-card-deck-order-is-jvm-identity-hash-order),
a parity quirk.

---

## JD-004 — a bb2020 re-rolled leap spends its team re-roll again after the Diving Tackle answer

| | |
|---|---|
| **Where** | `ffb-server/.../step/bb2020/move/StepJump.java` `executeStep` (:165): `if (JUMP == getReRolledAction() && !TRUE.equals(useIgnoreModifierAfterRollSkill)) { if (getReRollSource() == null \|\| !useReRoll(...)) handleFailure }` -- no `usingDivingTackle == null` guard (bb2025's StepJump has one) |
| **Surfaces as** | A failed leap, re-rolled with a team re-roll, succeeds; the opposing coach is asked about Diving Tackle; on the answer `executeStep` runs again and `useReRoll(TEAM_RE_ROLL)` decrements the bank a second time (second ReportReRoll; a Loner player rolls Loner again and can turn the made leap into a failure) |
| **Effect** | One team re-roll paid twice for one re-roll. No rule supports it. The second spend has no availability check: `RollMechanic.updateTurnDataAfterReRollUsage` (bb2020, :346) decrements `reRolls` unconditionally, so a team that spent its last re-roll ends with `-1`. |
| **Found on** | §Q2.10 code audit, 2026-11-27 (bb2020 games run Rust's shared StepJump) |
| **Rust flag** | `defect_fixes.leap_reroll_spent_once` (default `false` = defect) |
| **Test** | `jd004_bb2020LeapSpendsTheTeamReRollAgainAfterDivingTackleAnswer`: leap 1, team re-roll (bank 1 → 0), re-rolled 4 makes it but not with Diving Tackle's -2; the away coach names the tackler and the bank goes to **-1** |

### What Rust does

Ports it 1:1 (`step/bb2025/move_/step_jump.rs`, bb2020 branch of `execute_step`): after a Diving
Tackle answer with a JUMP re-roll recorded, the source is spent again and a failed spend fails the
leap; the leap then re-reads the same roll. Flag `true`: the answer spends nothing (bb2025's guard).
Rust test `jd004_bb2020_diving_tackle_answer_spends_the_re_roll_again_unless_fixed` (bank 0 → -1
by default, stays 0 with the flag).

---

## JD-005 — a bb2025 dodge re-roll is spent again after the Arm Bar choice

| | |
|---|---|
| **Where** | `ffb-server/.../step/bb2025/move/StepMoveDodge.java`: `executeStep` (~:221-238) spends the re-roll whenever `getReRolledAction() == DODGE`; `failDodge` (~:284-287) shows the `ARM_BAR` player choice when two or more Arm Bar players qualify; the `CLIENT_PLAYER_CHOICE` (ARM_BAR) answer (~:203-206) runs `executeStep` again |
| **Surfaces as** | A dodge that fails after a team re-roll, next to two or more Arm Bar opponents: when the choice is answered, the re-roll is spent a second time (a second `ReportReRoll`) and a fresh dodge die is rolled |
| **Effect** | One failed, re-rolled dodge costs two team re-rolls and gets a third dodge roll, and that third roll counts: if it passes, a dodge that failed twice ends with the dodger standing. No rule supports it. |
| **Found on** | `chaos` bb2025 seed 28 i=60, BACKLOG §H.46 |
| **Rust flag** | `defect_fixes.arm_bar_choice_keeps_failed_dodge` (default `false` = defect) |
| **Test** | `jd005_bb2025ArmBarChoiceSpendsTheReRollAgainAndRollsAThirdDodge`: dodge 1, team re-roll 1 (bank 2 → 1), two Arm Bar players so the away coach chooses; the answer spends a second re-roll (bank 0), rolls a third die (6), and the dodger stays up |

### What Rust does

Ports it 1:1 (`step/bb2025/move_/step_move_dodge.rs`): the Arm Bar answer re-enters `execute_step`
with the DODGE re-roll still recorded, so the source is spent again and the dodge is re-rolled.
Flag `true`: the answer only names the Arm Bar player and the failed dodge falls (no re-roll, no
die). Rust test `jd005_arm_bar_answer_re_runs_the_re_roll_unless_fixed`.

---

## JD-006 — ending the turn during a Furious Outburst dereferences a null target selection

| | |
|---|---|
| **Where** | `ffb-server/.../step/bb2025/StepEndFuriousOutburst.java:71` (bb2020 `:67`): `fieldModel.getTargetSelectionState().getSelectedPlayerId()` with no null check |
| **Surfaces as** | `NullPointerException` out of `StepEndFuriousOutburst.executeStep` |
| **Effect** | `mixed/StepInitFuriousOutburst.executeStep` reaches `END` without setting a `TargetSelectionState` on three paths: the end-turn branch, a prone or stunned player, and no skill or no eligible target. Only the end-player-action branch (`.cancel()`) and the target branch set one. The `CLIENT_END_TURN` handler (~:78-82) makes the first path reachable from a real client, so a coach who ends the turn at the Furious Outburst prompt crashes the step. |
| **Found on** | code reading while driving Furious Outburst live (`5b073d8d1`; BACKLOG.md ~:1113-1127) |
| **Rust flag** | `defect_fixes.furious_outburst_survives_missing_target` (default `false` = defect) |
| **Test** | `jd006_endTurnAtFuriousOutburstPromptThrowsNpe`: the bb2025 Furious Outburst sequence shows the target prompt; `CLIENT_END_TURN` from the acting coach throws the NPE out of `StepEndFuriousOutburst` |

### What Rust does

Since 2026-11-28 Rust reproduces it as JD-002 does: `step/bb2025/step_end_furious_outburst.rs` (the
live step for bb2020 and bb2025) returns `Continue` having touched nothing when there is no target
selection, so the driver's no-progress guard stops the game where Java's exception does. Flag
`true`: no selection reads as no target and the activation ends normally (the previous Rust
behaviour). Rust test `jd006_missing_target_selection_stops_by_default_and_ends_the_activation_when_fixed`.
No certified gate reaches the path (both agents deselect a stale Furious Outburst before declaring
it); four Swiftvine star gates × 20 seeds were unchanged by the switch.

---

## JD-007 — modification-aware injury types interpret the MEMBER context, not the alternate one

| | |
|---|---|
| **Where** | `ffb-server/.../injury/injuryType/ModificationAwareInjuryTypeServer.java`. Its own comment (:24) says subclasses "MUST NOT use the injuryContext member". But eleven subclasses end `injuryRoll` with the three-argument `setInjury(pDefender, gameState, diceRoller)`, which (`InjuryTypeServer.java:84-85`) interprets the **member** context: BlockProne, BlockStunned, BreatheFire, Stab and their `ForSpp` twins, plus ProjectileVomit, QuickBite and ThenIStartedBlastin. (Block, Foul and Chainsaw use the four-argument form and are not affected.) |
| **Surfaces as** | When an armour modification creates an alternate context (bb2025 Master Assassin re-rolls a Stab's armour; Old Pro), `injury(…, alternateInjuryContext)` runs `injuryRoll` on the alternate, and `setInjury` then interprets the ORIGINAL context. The original's armour held and it has no injury roll, so `interpretInjury` returns nothing and `setInjury` makes a casualty roll (d16 + d6) on it. |
| **Effect** | The armour re-roll breaks the armour and the injury is rolled, but that roll is never interpreted: the alternate context ends with no injury, the original with a casualty roll it should never have had and no injury either. Whichever context is applied, **the victim is not hurt**, and two dice the rules never call for are spent. |
| **Found on** | Skitter Stab-Stab, skaven vs human bb2025 seed 1 (BACKLOG §L, `af63a4ce1`); it also cleared underworld vs dark_elf bb2025 |
| **Rust flag** | `defect_fixes.modified_injury_interprets_alternate_context` (default `false` = defect) |
| **Test** | `jd007_rerolledStabArmourInterpretsTheOriginalContext`: armour 1+1 holds, Master Assassin re-roll 6+6 breaks, injury 4+4 (a KO) is rolled on the alternate; then d16=3, d6=3 are rolled on the original; the alternate's state is `null`, and after the coach takes the re-roll and the result is applied the victim is still STANDING |

### In plain terms

A ModificationAware injury type handles a skill that changes an armour or injury roll after the fact
by building a second, "alternate" injury context beside the original. One example is bb2025 Master
Assassin, which re-rolls a failed Stab armour roll. Everything for the alternate must be written to
the alternate. Eleven of the types call the shortcut `setInjury(defender, gameState, diceRoller)`,
which always works on the object's own field, the ORIGINAL context. So when the re-rolled armour
breaks:

1. the injury dice are rolled and stored on the alternate (correct);
2. the shortcut then interprets the original, whose armour held and which has no injury roll, finds
   nothing, and rolls a casualty for it (wrong: two dice the rules never call for);
3. the alternate is never interpreted, so the injury the dice showed is never decided.

The coach then chooses whether to use the re-roll. Either way the applied context carries no injury,
and the Stab that broke armour does nothing. Block, Foul and Chainsaw pass the context explicitly
and are not affected.

### What Rust does

Ports it 1:1: a trait flag `interprets_member_injury` on the eleven types, a `defer_interpretation`
context flag, and `set_injury_java_member` (`ffb-engine/src/injury.rs`, ~:682). Flag `true`
(`modification_aware_injury_type_server.rs`): those types interpret the injury on the alternate
context like every other type, and the original gets no casualty roll. Rust test
`jd007_master_assassin_reroll_interprets_the_original_unless_fixed` (`injury_type_stab.rs`).

---

## JD-008 — a bb2025 Pitch Invasion on a Ball & Chain player loses the chain injury

| | |
|---|---|
| **Where** | `ffb-server/.../step/bb2025/kickoff/StepApplyKickoffResult.java` `stunPlayers` (~:813-825) calls `UtilServerInjury.stunPlayer`. For a `placedProneCausesInjuryRoll` player, `dropPlayer` (~:339-342) does not change the player state: it rolls `InjuryTypeBallAndChain` and only *publishes* `INJURY_RESULT`. The bb2025 `Kickoff` generator has no `APOTHECARY` step to consume it. |
| **Surfaces as** | The Pitch Invasion report lists the Fanatic as stunned, the chain armour/injury dice are spent, and the player stays STANDING. |
| **Effect** | The injury is rolled but never applied. Ball & Chain also converts stun to KO, so the rules outcome is at least a KO. |
| **Found on** | `goblin` bb2025 seed 28, BACKLOG §H.47(a) |
| **Rust flag** | `defect_fixes.pitch_invasion_applies_chain_injury` (default `false` = defect) |
| **Test** | `jd008_pitchInvasionRollsTheChainInjuryButLeavesTheFanaticStanding`: the bb2025 Kickoff sequence has no APOTHECARY step; `stunPlayers` picks the Fanatic (d1), rolls its injury (6+6, then a casualty roll), lists it as affected, and leaves it STANDING |

### What Rust does

Ports it 1:1 (`step/bb2025/kickoff/step_apply_kickoff_result.rs`). The chain injury is rolled and,
in bb2025, not handed on, so the Fanatic stays STANDING. bb2020's sequence does consume it. Test
`a_pitch_invasion_discards_scatter_parameters_and_bb2025_drops_the_chain_injury`. Flag `true`: bb2025
hands the INJURY_RESULT on too, and the kick-off sequence's apothecary step applies it as in bb2020
(same dice). Rust test `jd008_bb2025_pitch_invasion_hands_on_the_chain_injury_only_when_fixed`.

Upstream fixed it (2b9c0a9ee, PR #295, master 2026-08-06; in the 0909 oracle): `stunPlayers`
pushes APOTHECARY + CONSUME_PARAMETER for each stunned player and the Ball & Chain injury is a
fixed 5+5. Rust follows that behind the ServerRevision switch `BALL_AND_CHAIN_PITCH_INVASION`; the
defect (and this flag) applies at revisions before it.

---

JD-009 was withdrawn: see [Checked: not defects](#checked-not-defects).

---

## JD-010 — bb2016/bb2020: a successful Getting Even roll stops the game

| | |
|---|---|
| **Where** | `ffb-common/.../model/Game.java` `addHatred` (~:616) records the gained hatred, then `FieldModel.addHatred` looks up the ruleset's skill with `canBeGainedByGettingEven`. Only bb2025 defines one. |
| **Surfaces as** | `NullPointerException` out of `StepGettingEven`; the game stops. |
| **Effect** | A bb2016/bb2020 game with a Getting Even player cannot go on after a successful roll. |
| **Found on** | arena game on FUMBBL replay 1832851's teams (bb2020), 2026-11-29 (HARDENING_BACKLOG Q6.6) |
| **Rust flag** | `defect_fixes.getting_even_survives_missing_skill` (default `false` = defect) |
| **Test** | `jd010_bb2020GettingEvenHatredThrowsNpeAfterRecordingIt`: `Game.addHatred` on a bb2020 game throws the NPE, with the gained hatred already on the player's result |

### What Rust does

`model_change_processor::add_hatred` records the hatred, then fails as Java does. Default: the step
returns without going on (`StepOutcome::cont()`), so the driver's no-progress guard ends the game
where Java's exception does (it used to `panic!`, which killed the whole arena process). Flag `true`:
the hatred stays recorded and the game goes on without the temporary skill. Rust test
`jd010_bb2020_successful_getting_even_roll_stops_unless_fixed`.

---

## JD-011 — a foul on a prone Ball & Chain player with an apothecary hangs at StepReferee

| | |
|---|---|
| **Where** | `ffb-server/.../step/action/foul/StepReferee.java:97`: `executeStep` runs the hooks only when `injuryResultDefender != null`, and otherwise sets no next action. `setParameter` (:63-70) takes an `INJURY_RESULT` only in `ApothecaryMode.DEFENDER`. |
| **Surfaces as** | No exception: the game waits at `StepReferee` forever. The harness ends it as `stuck_step`. |
| **Effect** | The JD-002 situation (armour of a prone Ball & Chain victim broken without a roll, `UtilServerInjury.handleInjury` :71-75) when the victim's team has an apothecary. The report stream ends foul, injury (no armour roll), apothecaryRoll; the referee then has no defender injury result and the game cannot go on. |
| **Found on** | goblin at home, bb2025 seed 11, against black_orc + Grak, renegades + Grashnak, wood_elf + Swiftvine (20-seed star pass, 2026-12-04; FINISH_BACKLOG Log "OPEN 2"). The cert suites' own seeds have not reached it. |
| **Rust flag** | none; Rust ports the hang (the step waits, `no_prompt`), and the gate counts "java stuck_step, rust no_prompt" at the same step and hash as mirrored (`JAVA-HANG`). |
| **Traced** | 2026-12-14 (UPSTREAM_BACKLOG U6.4), with the harness's new `FFB_SERVER_TRACE=1` (Java's own `publishes` / `receives` / `consumes` lines) on the cert24 exe. The second HANDLE_DROP_PLAYER_CONTEXT publishes INJURY_RESULT once; APOTHECARY(DEFENDER), REFEREE and every step below receive it, and none consumes it (`StepApothecary` :244-259, `StepReferee` :61-73 return true without `consume`). So in the plain JD-002 case the referee does hold the result and its hook throws on the null armour roll (goblin + Scrappa v wood_elf + Swiftvine, seed 11: `JAVA_CRASH ... "armorRoll" is null`, mirrored). The hang needs the other branch, where the apothecary first asks the coach (DO_REQUEST, a dialog wait) and then rolls; none of the three recorded cells reaches that branch any more (the agents' choices changed after 12-04: goblin v black_orc and v renegades on seed 11 now play to the whistle with every line green). What loses the result on the dialog path is therefore not traced; the entry stays open until a game reaches it again, when `FFB_SERVER_TRACE=1` on that one seed shows it. |

### What the harness does

`comparator.rs` counts "java stuck_step, rust no_prompt" as a mirrored defect (decided 2026-12-07)
when every step up to the stop agrees, like JD-002's mirrored exception. The gate names it
`JAVA-HANG`. A Java hang met by a Rust no-progress stop (`stalled`) is still a failure.

---

## JD-012 — ending the turn at a kickoff Blitz's blitz-target window leaves no step

| | |
|---|---|
| **Where** | `ffb-server/.../step/bb2025/StepSelectBlitzTarget.java:206-211`: on `endTurn` it clears the WHOLE step stack and pushes an EndPlayerAction sequence. In a kickoff Blitz (Charge!) turn the stack held the rest of the kickoff (`generator/bb2025/Kickoff.java:50-56`, KICKOFF_ANIMATION … END_KICKOFF), and `bb2025/shared/StepEndFeeding.java:96-115` pushes an end only for REGULAR and KICKOFF_RETURN, not BLITZ. |
| **Surfaces as** | No exception: after the EndPlayerAction sequence no step is left, and the game waits forever. |
| **Effect** | The Java client offers End Turn there (`TurnDiceStatusComponent:183-187` default arm, `MoveLogicModule:207` sends it with turn mode `selectBlitzTarget`), so a coach can end a game this way. |
| **Found on** | R9.1 BC set bc2, seed 1182829: a Charge!, a star declares a blitz, the policy's fallback ends the turn; the Rust server waited 1800 s. The Java tape replay accepts the same command (TapeReplay, command 564). |
| **Rust flag** | none; Rust ports it (`step/bb2025/step_select_blitz_target.rs`, `with_clear_stack`). |

### What the harness does

The BC model agent (`ffb-parity/src/model_agent.rs`, `avoid_kickoff_blitz_dead_end`) answers an
End Turn at that window with the window's END_MOVE (the acting player selected,
`SelectBlitzTargetLogicModule` :118-120), which gives up the blitz and leaves the kickoff to go on.

---

## JD-013 — bb2025 head: a Diving Catch choice on a thrown-in ball is never asked

| | |
|---|---|
| **Where** | Head oracle only (upstream DIVING_CATCH_CHOICE, c9f8dc6b4; 3.2.0 has the older declare flow). `ffb-server/.../step/bb2025/shared/StepCatchScatterThrowIn.java` (u14head): a throw-in re-runs the step through `pushCurrentStepOnStack()` + NEXT_STEP (:482-484, :513); the CATCH_THROW_IN run calls `askForDivingCatch` (:414-416, :517-579), which shows the CATCH player choice and returns without setting a next action. `StepResult.reset` (:33-37) keeps the old NEXT_STEP, so `StepExecutor` (:115-121, :146-148) moves on. |
| **Surfaces as** | No exception: the step is dropped with its dialog unanswered, the next step's `hideDialog` clears it, and the ball stays where the throw-in landed, still moving: no catch, no bounce. |
| **Effect** | A thrown-in ball landing next to an opposing (or own) Diving Catch player is never caught or bounced. Any re-run of the step that reaches `askForDivingCatch` behaves the same; a first run (kick-off, pass) waits for the answer as intended. |
| **Found on** | cert33h skill suite, slann_sk bb2025 seed 1312930 i=32 (u14head, `ffb-ai-cert33h.jar`): Rust asked H6 (Diving Catch, adjacent to the landing square) and bounced the ball, Java ended the turn with the ball at (11,7). Confirmed with probes in a copy of the head jar (`D:/ffb_scratch/sk33h/u14_f7`, probes only, not an oracle): the dialog is shown, then the next CATCH_SCATTER_THROW_IN instance runs inside the same `StepExecutor.execute`. |
| **Rust flag** | `diving_catch_dialog_keeps_step` (`step/bb2025/shared/step_catch_scatter_throw_in.rs` carries Java's next action in `java_next_step`); tests `java_defects/jd013_throw_in_diving_catch.rs` (flag off / on) and `the_step_carries_javas_next_action_across_runs`. |
| **Java test** | None: the in-repo engine is 3.2.0, which has no catch-choice flow; the head behaviour is shown by the probe above. |

---

# Server defects

Defects of the stock Java **server** (outside the engine, so no `Game::defect_fixes` flag): ported
1:1, recorded with the run that shows them on the unmodified Java server.

## SD-001 — standalone init-db makes `ffb_games_serialized.serialized` a BLOB, too small for a game

| | |
|---|---|
| **Where** | `ffb-server/.../db/DbInitializer.java:157` `serialized BLOB` (64 KiB), whatever the dialect; `GameState.toJsonValue()` (:469-513) serializes the whole game log, every `serverModelSync` of the game. |
| **Surfaces as** | From mid second half the serialized-game update fails, `MysqlDataTruncation: Data too long for column 'serialized'` and the `*** DbTransaction Content ***` header in the log, and the transaction rolls back -- the games-info update with it. The game plays on; the database keeps the state of the last save that fitted. |
| **Effect** | A standalone server restarted late in a game resumes it from an older save (or, at the end, never records it as finished). FUMBBL's own schema is not in the repo; the standalone one is what the Java tree ships. |
| **Found on** | 2026-12-09 (R5.10), the unmodified Java server (`ffb-server.zip` of the in-repo build) on MariaDB 11.4 with its own init-db: AiMain v AiMain, Amazons v Chaos; the last save fitted at half 2 turn 2 (64,707 bytes), 24 failing updates after. The Rust server on the same database and init-db fails the same way (last save half 2 turn 5, 63,914 bytes): its log JSON is 1.55 MB of 1.62 MB (993 model syncs). |
| **Rust** | Ported: `db_initializer.rs` writes `BLOB`, and the failure is logged and rolled back as Java's DbTransaction does. |

## SD-002 — the game-state JSON leaves out fields, so a resumed game is not the same game

| | |
|---|---|
| **Where** | `toJsonValue` / `initFrom` pairs that skip fields the game uses: `ActingPlayer` (strength, dodging, jumping, hasJumped, wasProne, forgone and more), `StepGoForIt` (`fBallandChainGfi`, :288-296), `InjuryContext` (`fSufferedInjury`), bb2025 `StepPushback` (`state.pushbackStack`, :240-269), and `FieldModel`'s transient `fPlayerIdByCoordinate` (rebuilt in player-data order by `initFrom` :1236-1254, so on a square two players share `getPlayer` no longer returns the one who arrived last). |
| **Surfaces as** | A game written by `GameState.toJsonValue` and read back by `initFrom` plays differently from the original: a resumed blitz charges its after-block GO_FOR_IT a square, an apothecary step skips `InjuryResult.applyTo`'s stats and blood spot, a deselect sends no `actingPlayerSetStrength`, a chain push loses its first Pushback (the second push moves only the occupant). |
| **Effect** | A game resumed from the database (a server restart, `GameCache` reload) mid-action can differ from the uninterrupted game. |
| **Found on** | 2026-12-09 (R6.1c/d), the replay follower, which copies the game through this JSON before every probed command: each gap showed as a correct command that no longer matched the replay (1887698 sync 407 for the pushback stack). The follower carries the fields across by reflection (`ReplayFollow.copy`). |
| **Rust** | Mirrored, checked 2026-12-13 (U6.4) from the code. The server's load (`ffb-server` `GameState::init_from` → `DriverGameState::from_json`) reads only the Java-shaped JSON, and `to_json_value` writes no `Step::unsaved_json`; only the harness's `reload_from_json` carries those across, as the Java follower does. Per field: the steps' unsaved state (bb2016 `StepGoForIt.ballAndChainGfi`, bb2025 `StepPushback.pushbackStack`, `StepMoveBallAndChain`, `StepKickoffReturn`) and `InjuryContext.suffered_injury` are lost; the ActingPlayer fields Java does not write come back at their defaults (`Game::from_java_json` builds a new game; `acting_player.rs` `init_from` reads the same keys as Java :553-592); `FieldModel::init_from` re-stamps arrivals in player-data order, so a shared square answers as Java's rebuilt `fPlayerIdByCoordinate` does. |

## SD-003 — an `InjuryTypeServer` in the game-state JSON cannot be read back

| | |
|---|---|
| **Where** | `InjuryTypeServerFactory.serverType` (:72-74) matches server classes by `clazz.getTypeParameters()[0]`; the concrete classes declare no type parameter of their own, so the lambda throws `ArrayIndexOutOfBoundsException: Index 0 out of bounds for length 0`. Reached from `IJsonOption.INJURY_TYPE_SERVER` ("injuryType") in `SteadyFootingContext.initFrom` (:106-107) and `StepFallDown`. |
| **Surfaces as** | `GameState.initFrom` throws for any saved game whose step stack holds a `StepSteadyFooting` with an injury type (or a `StepFallDown`). |
| **Effect** | Such a game cannot be resumed at all. |
| **Found on** | 2026-12-09 (R6.1c/d), the replay follower on 1887698 (the stack trace through `StepSteadyFooting.initFrom`). The follower drops the key before `initFrom` and carries the object across (`ReplayFollow.stripInjuryTypeServer`). |
| **Rust** | Ported 2026-12-13 (UPSTREAM_BACKLOG U6.4): `GameState::init_from` (`ffb-server/src/game_state.rs`, the DB and backup load) refuses a game whose `fallDown` step or `steadyFooting` context holds a non-null `injuryType`, with Java's message; test `a_saved_server_injury_type_cannot_be_read_back_sd003`. Before, Rust read it back and resumed a game Java cannot. The harness's resume check (`reload_from_json`) does not apply it, as the Java follower strips the key. |

---

# Parity quirks

Not defects: Java does something the rules allow, but in a way that makes it hard to compare against.

## PQ-001 (formerly JD-003) — the bb2016 card deck order is JVM identity-hash order

| | |
|---|---|
| **Where** | `ffb-common/.../inducement/bb2016/Cards.java` (`allCards()` is a `HashSet<Card>`; `Card` has no `hashCode`), `ffb-server/.../CardDeck.java` (`build` adds `allCards()` in that order), `DiceRoller.drawCard` (`draw(rollDice(deckSize) - 1)`) |
| **Surfaces as** | The same die draws a different card from run to run, and between fresh `Cards` instances in one JVM |
| **Effect** | Java cannot replay its own card draw from its dice. Not a rules error: the rule is "a random card of the bought type", and Java does draw one. Only WHICH card a die value maps to is undefined. |
| **Found on** | §Q3.3b, 2026-11-27: three fresh `bb2016.Cards` in one JVM printed three different orders (`scratchpad/cardorder/CardOrder.java`) |
| **Rust flag** | none: there is no Java behaviour to reproduce |

### What Rust does

Ports the draw 1:1 (deck per card type, minus the cards already held, die of the deck's size, index
`die - 1`) over a fixed order: the order the cards are declared in `bb2016/Cards.java`, the only
stable order Java's source defines. The decision (user, 2026-11-27) is not to pin the JVM's identity
hash (`-XX:hashCode=2`): it would change every identity-hashed collection in the oracle and tie Rust
to HashMap tree-bin internals, to reproduce an order that is not part of the rules.

### What the gates check

The buy step up to the draw: same dice in the same order, same costs, same card type, same
`cardsBought` report. Which card was drawn is not compared. Card PLAY is gated on fixed hands handed
to both teams by the harness before kick-off (§Q3.3a), so no random draw decides a play gate.

---

# Checked: not defects

Suspects raised during the campaign, each settled by a test in `JavaDefectsTest.java`. Java does
what the rules say here, or the problem was in our harness.

| Suspect | Test | Verdict |
|---|---|---|
| **Diving Tackle hint (was JD-009).** bb2020/bb2025 `DivingTackleBehaviour` adds the Diving Tackle modifier to `dodgeModifiers` rather than `dodgeModifiersWithBT`, so `strengthModifierCanBeAdded` is always false in that branch. | `notADefect_divingTackleHintWithBreakTackleSpent` | The branch only runs when the dodger has no unused Break Tackle, where a "will force the use of BREAK TACKLE" hint would itself be wrong. Java shows no such hint, which is correct. |
| **bb2016 Diving Tackle marks Break Tackle used on a dodge it trips.** | `notADefect_bb2016DivingTackleMarksBreakTackleThatMadeTheRoll` | Break Tackle is marked used only when it is what made the roll before Diving Tackle's -2 (AG2/ST4, roll 3: AG needs 4, ST needs 2), which is a real use. The dodge then fails, a turnover, so the marking has no consequence. |
| **A Badly Hurt player left on the pitch** (khorne bb2020 @0 seed 93, 2026-08, §H.30). | `notReproduced_badlyHurtIsAlwaysBoxed` | `InjuryResult.applyTo` is the only place Java writes an injury state, and it boxes every KO and casualty. 1,100 current games (khorne, undead, necromantic, nurgle, orc and human; all three editions) never left a removed player on a pitch square. Not reproducible. The harness boxing in `ParityRunner.resetCurrentTeam` and `runner.rs` stays as a guard. |
| **bb2020: a kicked player who lands in the crowd** takes a crowd-push injury, not `InjuryTypeKTMCrowd`. | `notADefect_bb2020KickedPlayerIsNotFlaggedForTheScatter` | bb2020 `StepDispatchScatterPlayer` does not pass `IS_KICKED_PLAYER` on, so the KTM-crowd branch is dead in bb2020. BB2020 Kick Team-mate follows the Throw Team-mate rules except on a fumble, and a thrown player landing in the crowd suffers Injury by the Crowd (`rules/bb2020/core_rules`, "LANDING IN THE CROWD"). Java matches the rule. |
| **`StepBlockStatistics` NPE after a Dump-Off** (dark_elf seed 55, 2026-08). | `notADefect_dumpOffThenBlockStatistics` | It happened only while the harness could not answer the dump-off pass. Driven as the real client drives it (a Quick Pass; `DumpOffLogicModule` can send nothing else), the turn mode is restored, the blocker is still the acting player, the block is counted and nothing throws. |
| **Animal Savagery: `catcherId` is null after a give at the end of a move.** | `notADefect_animalSavageryInTheGiveAfterAMoveDoesNotRoll` | Animal Savagery is rolled once per activation, and in a move-then-give it was already rolled in the Move sequence, before any catcher existed. The Pass sequence's step makes no roll, so `catcherId` is never read. |

**Harness follow-up found on the way.** For a dump-off with no receiver, both agents answer
`CLIENT_ACTING_PLAYER(null)` (`1c1108257`). A real client cannot send that in the dump-off state.
In Java it ends the blocker's whole activation and leaves the turn mode at `DUMP_OFF`, at
INIT_SELECTING with no acting player. Both engines do it the same way, so parity holds, but the path
is one no real game reaches. The client's only move is a pass to any square in Quick Pass range,
including an empty one.
