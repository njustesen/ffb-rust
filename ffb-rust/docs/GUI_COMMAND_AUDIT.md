# GUI command audit (2026-12-02)

Read-only audit of the bridge that turns a Java client command into an engine `Action`
(`crates/ffb-server/src/handler/server_command_handler_factory.rs`, `decode_command`) against the
Java client (`ffb-client-logic`) and the BB2025 steps. Owner: `FINISH_BACKLOG.md` R5.2 / R5.10.
Nothing below is fixed unless it says so. Each item needs a unit test and a `gui_check.py` scenario.

**Root pattern.** Java parks a declared player in `StepInitSelecting` and takes every follow-up
command there. Rust dispatches at once, so a human's follow-up lands in `StepInitMoving` (SIM) or
`StepInitBlocking` (SIB), which lack the arms.

Fixed 2026-12-02: the Blitz declaration (`BLITZ_MOVE` without a target selection) and the
move-first declarations (`FOUL_MOVE`, `PASS_MOVE`, `HAND_OVER_MOVE`, `GAZE_MOVE`,
`THROW/KICK_TEAM_MATE_MOVE`, `PUNT_MOVE`) plus the one-to-one menu actions. Not played through
the GUI yet.

Fixed 2026-12-03 (unit tests from the Java arms; not played through the GUI yet): items 1-4
below. New engine actions `ChangePlayerAction` (taken by bb2025 `StepInitMoving`,
`StepInitBlocking`, `StepInitFouling`, `StepInitPunt`, `StepInitThrowTeamMate` and mixed
`StepInitPassing`, emitted when one of those steps is the waiting step), `BlockKind` (the five
`CLIENT_BLOCK` flags; a blitz carries them through `StepEndMoving` into the block sequence) and
`ThrowTeamMateCommand` (one field at a time, `kicked`). A deselect is `EndPlayerAction` in all
six steps. Left open from item 1: Hail Mary Pass still decodes to `Pass` as a declaration, and
bb2025 `StepEndMoving`'s own `CLIENT_ACTING_PLAYER(PUNT)` arm; from item 3: the Furious
Outburst move steps and `StepInitKickTeamMate`.

Also fixed 2026-12-03 (decode tests): from item 6 `CLIENT_USE_FUMBLEROOSKIE` and
`CLIENT_WIZARD_SPELL` with a null spell (cancel); item 8, the skill re-roll button
(`CLIENT_USE_SKILL` of a `canRerollSingleDieOncePerPeriod` skill with a `reRolledAction` is
`UseSkillReRoll`, Java `AbstractStepWithReRoll` :61-68).

**Item 5 needs a decision of design, not a patch.** The specials are declared in two commands
(`ACTING_PLAYER(MOVE)`, then `CLIENT_USE_SKILL`) and Java takes both in `StepInitSelecting`,
which parks after the first. Rust's `StepInitSelecting` takes the agents' folded one-command
form and has already dispatched the Move when the second command arrives. The port that matches
Java is a parking `StepInitSelecting` for a GUI coach (dispatch on the first concrete command);
anything else is a bridge that replays or rewinds an activation. Owner: R5.2.

## Open, most damaging first (all CONFIRMED by reading both sides unless marked)

1. **Mid-activation `CLIENT_ACTING_PLAYER` is always `ActivatePlayer`; `jumping` is never read.**
   SIM has no arm for it. Java `StepInitMoving`:239-258 runs `changePlayerAction(id, action,
   isJumping())`. Broken for a human: Jump / Leap / Pogo (`Action::DeclareJump` exists, never
   emitted), Hypnotic Gaze (`ActingPlayer(GAZE)` after `GAZE_MOVE`), Punt (`ActingPlayer(PUNT)`),
   Pass to an empty square (`ActingPlayer(PASS)`), Hail Mary Pass (mapped to `Pass`), the
   hand-over / TTM / KTM toggles, back-to-`*_MOVE`, `BLITZ_MOVE` after a blitz block.
2. **`CLIENT_BLOCK` flags dropped** (`usingStab/Chainsaw/Vomit/BreatheFire/Chomp`): only
   `defenderId` is kept, so Stab, Chainsaw, Projectile Vomit, Breathe Fire, Chomp, Kick 'em and
   Flashing Blade resolve as a plain block. `Action::Stab` is never emitted.
3. **Deselect (`CLIENT_ACTING_PLAYER` with a null id) becomes `EndPlayerAction`**, which SIB,
   `step_init_throw_team_mate`, `mixed/pass/step_init_passing`, `step_init_punt` and
   `step_init_fouling` do not take. A declared Block cannot be cancelled.
4. **`CLIENT_THROW_TEAM_MATE` needs both fields; the client sends player and square separately;
   `kicked` is ignored.** Throw and Kick Team-Mate unusable.
5. **`CLIENT_USE_SKILL` for "declare, then use skill" specials** reaches SIM, which knows three
   skills only. Lost: Treacherous, Raiding Party, Look Into My Eyes, Baleful Hex, Black Ink,
   Catch of the Day, Zoat auto-gaze, Putrid Regurgitation, Shot to Nothing, the Incorporeal
   toggle. The engine has a folded `PlayerActionChoice` for each; the bridge emits none.
   `StepSelectBlitzTarget` lacks the same arms plus `CLIENT_CONFIRM`.
   **Fixed 2026-12-08 (parking StepInitSelecting for the GUI, unit tests; not played through the
   GUI yet):** while bb2025 StepInitSelecting waits, the bridge turns a GUI CLIENT_ACTING_PLAYER
   for MOVE, BLOCK, FOUL(_MOVE), PASS(_MOVE), HAND_OVER(_MOVE), GAZE(_MOVE) or PUNT_MOVE into
   `Action::DeclarePlayer` (`gui_declaration`): Java :107-142 then the no-dispatch tail
   :479-486 (`prepareStandingUp`, park). The follow-up command dispatches in the same step: the
   existing CLIENT_MOVE / CLIENT_PASS / CLIENT_HAND_OVER / CLIENT_USE_SKILL (the specials,
   :347-416) arms, and new arms for CLIENT_FOUL (:218-227), CLIENT_GAZE (:247-254), CLIENT_BLOCK
   with its flags (:229-246) and CLIENT_USE_TEAM_MATES_WISDOM (:425-428, `Action::UseTeamMatesWisdom`,
   decoded). forceDispatch actions, the target-opening BLITZ_MOVE, stand-up / remove-confusion and
   the specials with an engine choice of their own keep their folded declaration; the agents'
   path is unchanged (smoke + flow gate 55/55). `StepSelectBlitzTarget` done the same evening:
   the seven specials' CLIENT_USE_SKILL and CLIENT_USE_TEAM_MATES_WISDOM push the step back under
   their sequence (Java :104-164), CLIENT_CONFIRM (:165-168) and the confirm-end-action dialog on
   deselecting an acted blitzer (:223-226); 3 tests, smoke + flow gate 55/55. **gui_check 2/2**
   on the parking build (amazon v chaos, chaos dwarf v dwarf: 0 panics, 0 client exceptions,
   0 undecoded, 0 missing dialogs, 0 ignored commands) -- the AiMain clients declare every
   activation with CLIENT_ACTING_PLAYER, so each one now parks and dispatches on the follow-up.
   The specials and Wisdom themselves are not reached by AiMain (R5.10's scenarios).
6. **Dropped although a BB2025 step waits:** `CLIENT_THROW_KEG` (and the `THROW_KEG` declaration
   deselects at once), `CLIENT_USE_FUMBLEROOSKIE`, `CLIENT_USE_TEAM_MATES_WISDOM`,
   `CLIENT_SET/UNSET_BLOCK_TARGET_SELECTION`, `CLIENT_WIZARD_SPELL` with a null spell (cancel),
   `CLIENT_USE_RE_ROLL` with "Bribery and Corruption" and the Mascot / Pro sources (Mascot /
   Pro fixed in R5.2b; Bribery and Corruption fixed 2026-12-07: the accepted re-roll that
   StepEndTurn / StepBribes take at their dialog, decode test). Re-read 2026-12-08: THROW_KEG
   (R5.1b, `ThrowKegDeclare` / `ThrowKegAt`), USE_FUMBLEROOSKIE (decoded to the step's
   `UseSkill { Fumblerooskie }` arm), SET / UNSET_BLOCK_TARGET_SELECTION (applied to the field
   model while StepInitSelecting waits, tests) and the null wizard spell (StepWizard's cancel)
   are all handled now; **only `CLIENT_USE_TEAM_MATES_WISDOM` is left**, owned by item 5.
7. **Still wrong in `player_action_to_choice`:** `ALL_YOU_CAN_EAT` and `HAIL_MARY_BOMB` end the
   action instead of waiting for `CLIENT_PASS`; ~~`KICK_EM_BLITZ` starts a normal blitz-target
   selection~~ (fixed 2026-12-07: `PlayerActionChoice::KickEmBlitz`, force-dispatched raw as
   Java's forceDispatch :71 / StepInitSelecting :128-133, the BlitzMove sequence follows; step +
   decode tests, smoke 15/15); ~~`PUTRID_REGURGITATION_*` do not clear the target selection~~
   (stale, checked 2026-12-07: the client switches to PUTRID_REGURGITATION_BLITZ during the
   blitz move, which the bridge routes to bb2025 StepInitMoving's `ChangePlayerAction` arm, and
   that arm clears the target selection as Java :248-253 since the item 1 fix; test
   `an_acting_player_command_with_putrid_regurgitation_blitz_clears_the_target_selection`).
   Re-read 2026-12-07: `ALL_YOU_CAN_EAT` now maps to `PlayerActionChoice::AllYouCanEat`, the
   same activation the agents send before their separate `Pass` (legal_actions :267-280, star
   suite Cindy), so that half looks stale; `HAIL_MARY_BOMB` maps to `ThrowBomb` and drops the
   Hail Mary flag, still open: Java StepInitSelecting :268-271 dispatches the acting player's
   `HAIL_MARY_BOMB` on `CLIENT_PASS`, and Rust bb2025 StepInitSelecting :863 would too, but the
   engine has no `PlayerActionChoice` for it (nor for `HAIL_MARY_PASS`), so the fix is a new
   choice plus its arm, owned with item 1. **Fixed 2026-12-07 22:00:** `HailMaryBombDeclare` /
   `HailMaryPassDeclare` (bb2025 :119-139, bb2020 :118-138: passState reset, action changed, no
   dispatch, wait for CLIENT_PASS, which dispatches the acting action). Found on the way:
   Rust `PlayerAction::is_bomb` counted HAIL_MARY_BOMB, Java `isBomb` (:91-93) does not (no
   THROW_BOMB delegate); now 1:1. Step, decode and enum tests; smoke 15/15, goblin bb2025 +
   bb2020 10/10. Item 7 is closed.
8. ~~**Skill re-roll button** (`CLIENT_USE_SKILL` with `reRolledAction`) is emitted as `UseSkill`,
   not `UseSkillReRoll` (effect SUSPECTED: Halfling Luck, Thinking Man's Troll).~~ Stale, checked
   2026-12-08: `decode_command`'s ClientUseSkill arm emits `UseSkillReRoll` for a used skill with
   `reRolledAction` and `canRerollSingleDieOncePerPeriod` (Java AbstractStepWithReRoll :61-68),
   test in `server_command_handler_factory.rs` (Consummate Professional, declined and plain cases).
9. ~~**`CLIENT_PLAYER_CHOICE`** for `INDOMITABLE`, `LORD_OF_CHAOS`, `DIVING_CATCH` becomes
   `SelectPlayer` with the first id; those steps take other actions / all ids.~~ Fixed
   2026-12-07: the decode carries every id and the mode (Diving Catch takes the ids), and
   INDOMITABLE / LORD_OF_CHAOS become `IndomitableChoice` / `LordOfChaosChoice` with the first
   id, as Java's steps read `getPlayerId()` (decode test).
10. ~~**No "is this the coach who may act" check** outside setup and Solid Defence.~~ Fixed
    2026-12-07: the bridge drops a command whose sender is not the waiting prompt's addressee
    (`command_from_addressee`, over `bot::addressee`), the outcome of Java's per-step
    `UtilServerSteps.checkCommandIsFrom*` (UNHANDLED_COMMAND). The addressee of a pushback now
    follows the squares' `homeChoice` (PushbackLogicModule :61/:83; Side Step hands it to the
    defender's coach), which also seats the right bot. Tests; gui_check 2/2 + bots 1/1.
11. **Dropped fields, lower impact:** ~~`CLIENT_END_TURN.turnMode`~~ (fixed 2026-12-07: a
    stale end turn is ignored in bb2020 / bb2025 StepInitSelecting, test), ~~`CLIENT_FOUL.usingChainsaw`~~
    (fixed 2026-12-08: decoded to `Action::FoulWithChainsaw`, which bb2025 StepInitMoving
    dispatches with USING_CHAINSAW, StepEndMoving hands to the Foul sequence with the target and
    StepInitFouling takes directly, as Java's StepInitFouling reads the command at :97; decode +
    EndMoving tests, smoke + goblin 25/25)
    (Java bb2020 / bb2025 StepInitFouling :97 overrides with the command's flag; Rust keeps the
    step parameter; a GUI foul during FOUL_MOVE reaches it through StepInitMoving :192-197
    `dispatchPlayerAction(FOUL)`, so the flag has to follow that path: 34 `Action::Foul` sites),
    ~~`CLIENT_MOVE.ballAndChainRrSetting`~~ (fixed 2026-12-08: a CLIENT_MOVE that carries it
    decodes to `Action::MoveWithBallAndChainRr`; bb2025 / bb2020 StepInitMoving store it
    (:172 / :169) and publish it with the move (:339 / :318), StepInitSelecting publishes
    BALL_AND_CHAIN_RE_ROLL_SETTING (:202 / :184); a move without it stays `Move`, so a stored
    setting is not cleared by a later setting-less GUI move as Java's null would; decode + step
    tests, smoke 15/15), ~~`CLIENT_USE_SKILL.neverUse`~~ (fixed 2026-12-07:
    Java reads it only in bb2020 / bb2025 StepMissedPass for a canReRollHmpScatter skill, so
    a declined Blast It! with neverUse decodes to `Action::UseSkillNeverUse`, which sets
    usingBlastIt false; step + decode tests, smoke 15/15),
    ~~`CLIENT_USE_APOTHECARY.apothecaryType`~~ (fixed 2026-12-07: `Action::UseApothecary`
    carries an optional type, `None` from the agents; bb2025 StepApothecary keeps the coach's,
    :151; step + decode tests, smoke 15/15), ~~`CLIENT_APOTHECARY_CHOICE.playerId`~~ (fixed
    2026-12-07: an optional `player_id` on `Action::ApothecaryChoice`; StepApothecary takes the
    choice only for the injured defender, :137-138, StepApothecaryMultiple picks that player's
    injury, :197-202 -- Java's old-state match is not carried; test, smoke 15/15),
    ~~`CLIENT_USE_RE_ROLL.reRolledAction`~~ (closed 2026-12-08: the Java client copies it from
    the DialogReRollParameter the server built from the step's own `reRolledAction`
    (UtilServerReRoll.askForReRollIfAvailable), so AbstractStepWithReRoll's
    `setReRolledAction(command.getReRolledAction())` re-sets the value the Rust step already
    holds; the bridge keeps the step's), bought stars / mercenaries, ~~`CLIENT_CONFIRM` in
    `StepInitSelecting`~~ (done in R5.2c: the confirm-end-action dialog's Acknowledge ends the
    action, Java :103-106, tested).

## Checked and consistent

Coin / receive choice, start, concede; kick-off, touchback, pushback mirroring; `CLIENT_PASS`,
`CLIENT_HAND_OVER`, `CLIENT_FOUL` targets during a `*_MOVE`; plain block and blitz block; move
paths; block choice, follow-up, the block re-roll family; interceptor, pick-up, punt-to-crowd,
swoop, argue the call, use inducement; `CLIENT_FIELD_COORDINATE` routing; `CLIENT_TARGET_SELECTED`;
synchronous multi-block; the bomb declaration followed by `CLIENT_PASS`.

## Not checked

`step_end_selecting` / `step_end_moving` internals; setup mirroring; Kick-off Return and Pass
Block activations; bomb re-throw; multiple apothecary, keyword / position selection, cards,
weather mage; Trickster, Hit and Run, Safe Pair of Hands squares; multi-block re-rolls.
