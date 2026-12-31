# GUI-only commands (bb2025)

## What this list is

This list names the commands that the bb2025 Java Swing client can send but the fast engine
(`crates/ffb-fast`, `crates/ffb-fast-bridge`) refuses or never lists. A fast game played from the
GUI would hit one of these where the existing Rust engine answers. Only bb2025 counts.

How it was found:
- The engine's `Action` variants marked "Emitted by the server bridge only"
  (`crates/ffb-engine/src/action/mod.rs`) were checked against the fast `act::` codes
  (`crates/ffb-fast/src/rules.rs` :43-290), the fast lister (`crates/ffb-fast/src/legal.rs`), the
  bridge's `action_of` (`crates/ffb-fast-bridge/src/runner.rs` ~1880-2290) and the fast steps'
  "Unported" notes.
- Each command was then traced to the client code that sends it.
- Java client paths below are under `C:/Users/Admin/niels/ffb` (3.2.0); `ffb-client-logic/...`
  stands for `ffb-client-logic/src/main/java/com/fumbbl/ffb/client`. The re-roll-modifier rows
  use the 1121 upstream tree `D:/ffb_scratch/u14_1121`, whose flow the fast MoveDodge follows.
- Engine paths are under `crates/ffb-engine/src/step/bb2025/` unless given in full. Fast paths
  are under `crates/ffb-fast/src/`.

Nothing was run; every row comes from reading the code.

## Commands

### 1. Chainsaw foul
- **Command:** CLIENT_FOUL with `usingChainsaw` true, i.e. `Action::FoulWithChainsaw`.
- **Situation:** A foul (or the foul at the end of a FOUL_MOVE) by a player with an unused
  Chainsaw, chosen from the foul menu.
- **Java client:** `Chainsaw.java` :44-45 (the skill offers the alternative).
  `ffb-client-logic/state/logic/bb2025/FoulLogicModule.java` :65-66 and :196-197 lead to :127-128
  and then the send at :78.
- **Engine:** `shared/step_init_moving.rs` :281-290 dispatches FOUL with `UsingChainsaw(true)`.
  `step_init_fouling.rs` :73-77 sets `using_chainsaw`. `shared/step_init_selecting.rs` :695-714
  publishes USING_CHAINSAW.
- **Fast:** Refused or no code.
  - No act code exists: `rules.rs` :218-220 says "The chainsaw foul is not mapped", and
    `runner.rs` :2090-2091 agrees.
  - `steps/init_fouling.rs` :11-12 lists it as Unported. `steps/init_moving.rs` :166-179 takes
    act::FOUL only, and anything else ends at :197 `Flow::Unported`.
  - `steps/end_moving.rs` :470-481 debug-asserts that USING_CHAINSAW is false.
  - The rows are `docs/fast/tools/unported_classes.tsv` :37 and :130.

### 2. Block kinds chosen at a blitz (Stab / Chainsaw / Projectile Vomit / Breathe Fire / Chomp)
- **Command:** CLIENT_BLOCK with the kind flags, i.e. `Action::BlockKind`
  (`action/mod.rs` :87-94).
- **Situation:** A BLITZ_MOVE player with an unused block-alternative skill clicks the target. The
  client then shows the block-kind menu instead of a plain block.
- **Java client:**
  - The client state is bb2025 `ClientStateBlitz` (`ffb-client/.../state/bb2025/ClientStateBlitz.java`
    :17-23). It drives `BlitzLogicModule.java` :53-54, which calls
    `extension.playerInteraction(player, true, multiBlock)`.
  - `BlockLogicExtension.java` :191-192 opens `blockActionContext` (:86-114). That menu offers
    STAB, CHAINSAW (not at a multiple block), PROJECTILE_VOMIT, BREATHE_FIRE, GORED and BLOCK.
    CHOMP comes through `plugin/bb2025/BlockLogicExtensionPlugin.java` :49-56.
  - The choice goes `performAvailableAction` :123-131 / :155-157, then `block` :169-171, then
    sendBlock with the flags. `BlitzLogicModule.performAvailableAction` :135-136 delegates there.
  - The skills that provide a block alternative are bb2025 `Stab.java` :32-33,
    `Chainsaw.java` :42-44, `ProjectileVomit.java` :18-19, `BreatheFire.java` :18-19,
    `MonstrousMouth.java` :21 and `special/PutridRegurgitation.java` :18-19.
- **Engine:** `shared/step_init_moving.rs` :246-269 publishes all five flags for a blitz.
  `step_init_blocking.rs` :111-122 and `shared/step_init_selecting.rs` :620-626 handle the same
  flags.
- **Fast:** No code; the step accepts only a plain block.
  - `steps/init_moving.rs` :125-144 takes act::BLOCK only and sets USING_CHAINSAW to 0 (:139).
  - `steps/init_blocking.rs` :105-130 takes only a plain block. Its doc comment at :107 says
    "`Action::BlockKind`, `Action::Stab` and `Action::ChangePlayerAction` have no fast action".
  - `steps/end_moving.rs` :470-487 debug-asserts that every kind flag is false.
  - The engine's own lister also offers none of these for bb2025:
    `crates/ffb-engine/src/legal_actions/mod.rs` :1013-1034 returns `None` at :1016-1018.
- **Not counted:** Declaring STAB, CHAINSAW and the rest as the action from the select menu is not
  GUI-only. The fast lists those declarations (`legal.rs` DECLARABLE :2951-2955), and
  `bb2025/BlockLogicModule.java` :56-61 sends the flags from the declared action.
- **Second path:** SELECT_BLOCK_KIND after a Ball and Chain move, which needs the option
  ALLOW_SPECIAL_BLOCKS_WITH_BALL_AND_CHAIN.
  - Java: bb2025 `StepEndMoving.java` :233-247 and `StepInitBlocking.java` :189-206.
  - Client: `ClientStateSelectBlockKind` (bb2025) :24-29 and `BlockKindLogicModule.java` :35-77.
  - Fast: `steps/init_blocking.rs` :4-7 ports the wait, but only a plain BLOCK can answer it.

### 3. Hail Mary bomb declaration
- **Command:** CLIENT_ACTING_PLAYER(HAIL_MARY_BOMB), i.e. `PlayerActionChoice::HailMaryBombDeclare`
  (`action/mod.rs` :436).
- **Situation:** A THROW_BOMB player who can pass to any square (Hail Mary Pass skill, no
  blizzard) switches to the Hail Mary bomb.
- **Java client:** `ffb-client-logic/state/logic/bb2025/BombLogicModule.java` :57-62 offers it
  when `isHailMaryPassActionAvailable` holds (`LogicModule.java` :634-639). The send is at
  :108-116 (`sendActingPlayer(HAIL_MARY_BOMB)` at :114). The client state is
  `ffb-client/.../bb2025/ClientStateBomb.java` :19.
- **Engine:** `shared/step_init_selecting.rs` :856-873 changes the action and waits for
  CLIENT_PASS.
- **Fast:** Refused or never listed.
  - `steps/end_selecting.rs` :579-587 debug-asserts and returns `Flow::Unported`.
  - `steps/pass_steps.rs` :1299-1300 debug-asserts.
  - DECLARABLE (`legal.rs` :2928-2967) does not contain HailMaryBomb.
  - The rows are `unported_classes.tsv` :15 and :65-66.

### 4. Re-roll modifier choice at a dodge (Break Tackle, ignore-a-modifier skills)
- **Command:** CLIENT_RE_ROLL_MODIFIER_CHOICE, i.e. `Action::ReRollModifierChoice`
  (`action/mod.rs` :220-224).
- **Situation:** A dodge roll fails, and the player can add Break Tackle (+1 to +3 by ST, which
  the dialog shows as -3..-1) or a skill with CAN_CHOOSE_TO_IGNORE_DODGE_MODIFIER_AFTER_ROLL. The
  dialog combines a re-roll choice with a modifier choice.
- **Java client (1121):** `DialogReRollModifierChoiceHandler.java` :58-60 calls
  `sendReRollModifierChoice` (`ClientCommunication.java` :256-257). The server side is
  `StepMoveDodge.java` :191, and the dialog's options come from
  `ReRollModifierChoiceDialogParameterFactory.java` :36-69.
- **Engine:** `step_move_dodge.rs` :1169.
- **Fast:** Refused.
  - `steps/move_dodge.rs` :9-15 and :49-55 mark it Unported. `has_modifier_option` (:267-292)
    detects when the wait would arise.
  - :782-791 debug-asserts that USING_BREAK_TACKLE, USING_MODIFYING_SKILL and
    SELECTED_DODGE_MODIFIER_SKILLS are false.
  - act::RE_ROLL_MODIFIER_CHOICE (92, `rules.rs` :272-276) exists only for StepJump with Swift as
    the Breeze (`steps/mod.rs` :780-781).
  - The row is `unported_classes.tsv` :196.
- **The same command at other steps (1121):** StepPickUp :149, StepIntercept :128,
  StepCatchScatterThrowIn :224, StepRightStuff :170 and StepJumpUp :101. These are the Consummate
  Professional modifier options. The fast engine refuses those situations at step entry
  (`entry::class_c`):
  - `steps/pick_up.rs` :35, :271-273;
  - `steps/jump_up.rs` :20, :112-114;
  - `steps/catch_scatter_throw_in.rs` :60, :579;
  - `steps/pass_steps.rs` :1696, :1949-1951 (intercept);
  - `steps/right_stuff.rs` :22, :206-209;
  - `steps/block_roll.rs` :46.

  The engine's arms are `step_pick_up.rs` :196, `step_intercept.rs` :500,
  `step_catch_scatter_throw_in.rs` :412, `step_right_stuff.rs` :265 and `step_jump.rs` :785.

### 5. Ball and Chain re-roll setting on a move
- **Command:** CLIENT_MOVE carrying SETTING_RE_ROLL_BALL_AND_CHAIN, i.e.
  `Action::MoveWithBallAndChainRr` (`action/mod.rs` :46).
- **Situation:** Any move of a Ball and Chain player. The coach sets the re-roll policy in the game
  menu.
- **Java client:** `ffb-client-logic/state/logic/MoveLogicModule.java` :284-285 sends the setting
  with every CLIENT_MOVE (`ClientCommunication.java` :178-179). The menu is
  `GamePlayMenu.java` :365-394.
- **Engine:** `shared/step_init_moving.rs` :120 and `shared/step_init_selecting.rs` :1214.
- **Fast:** No code. `steps/init_moving.rs` :12 and :47 keep ballAndChainReRollSetting UNSET.
  `steps/move_ball_and_chain.rs` :9-11 says "Unported: a re-roll setting".
- **Note:** The GUI's default setting may behave like UNSET. That was not checked.

### 6. Blast It! "never use"
- **Command:** CLIENT_USE_SKILL with `neverUse` true, i.e. `Action::UseSkillNeverUse`
  (`action/mod.rs` :203).
- **Situation:** A missed pass by a player with Blast It!. The skill dialog shows a "not for this
  action" button when `usingBlastIt` is still unset.
- **Java client:** `DialogSkillUse.java` :31-35. `DialogSkillUseHandler.java` :64-75 sets
  `useNever` true when choice two is taken without a modifying skill. The send is
  `ClientCommunication.java` :274-279.
- **Java server:** bb2025 `StepMissedPass.java` :84-100 (never use sets usingBlastIt to false) and
  :140-148 (the dialog with showNeverUse).
- **Engine:** `step_missed_pass.rs` :188-201.
- **Fast:** No command. `steps/pass_steps.rs` :1644-1667 says "The 'never use' answer has no
  command here", and `state.rs` :1179-1182 agrees.
- **Note:** Never-use probably plays like declining each time, but that is not proven.

### 7. Named Pro re-roll for a block die (Pro team re-roll / Pro mascot fallback)
- **Command:** `Action::UseNamedProReRollForBlock` (`action/mod.rs` :120-123): a Pro re-roll for a
  block die that names its source.
- **Situation:** At the block roll the coach picks a Pro team re-roll or the Pro mascot fallback in
  the block-roll dialog.
- **Java client (1121):** `DialogBlockRollPropertiesHandler.java` :102-105 opens the fallback
  dialog in `AbstractReRollDialogHandler.java` :33-57. The send is `ClientCommunication.java`
  :264.
- **Engine:** `driver.rs` :2375-2378 and `server_command_handler_factory.rs` :2332.
- **Fast:** No code.
  - `steps/block_roll.rs` :47 marks it "a named Pro composition (`UseNamedProReRollForBlock`, no
    action kind)".
  - act::USE_PRO_BLOCK (`rules.rs` :170) carries no source, and the lister sets b=0
    (`legal.rs` :3641-3647).
  - `runner.rs` :2220-2222 maps only the bare variant.

### 8. Indomitable at a multiple block (StepDoubleStrength)
- **Command:** CLIENT_USE_SKILL(Indomitable), or CLIENT_PLAYER_CHOICE in mode INDOMITABLE.
- **Situation:** A bb2025 multiple block with two defenders whose blocker has Indomitable.
- **Java server:** `StepDoubleStrength.java` :35-37 (BB2025 is in its rules collection), :71-90
  (both commands) and :111-119 (both dialogs). The skill is `skill/mixed/special/Indomitable.java`
  :17-24.
- **Java client:** `DialogSkillUseHandler.java` :75 and `DialogPlayerChoiceHandler.java` :64-70
  (`sendPlayerChoice` :68-69).
- **Engine:** `crates/ffb-engine/src/step/mixed/multiblock/step_double_strength.rs` :106-125. It
  waits at :63-81 with no agent prompt.
- **Fast:** Never listed. `steps/multi_block.rs` :548-592: the list offers nothing at that wait,
  and IndomitableChoice has no fast kind (:553-556). See also `docs/fast/COVERAGE_STATUS.md`
  :1193-1196.

### 9. Change of action during an activation (`ChangePlayerAction`)
- **Command:** CLIENT_ACTING_PLAYER naming the same player with a new action, i.e.
  `Action::ChangePlayerAction` (`action/mod.rs` :66).
- **Situations:**
  - A BLOCK player clicks himself and the client sends BLITZ_MOVE.
  - Under Blood Lust a BLOCK or BLITZ player switches to MOVE.
  - A HAIL_MARY_BOMB player switches back to THROW_BOMB.
- **Java client:**
  - `ffb-client-logic/state/logic/bb2025/BlockLogicModule.java` :38-41 (BLITZ_MOVE) and :116-117
    (MOVE under Blood Lust);
  - `BlitzLogicModule.java` :109-112 (MOVE under Blood Lust);
  - `bb2025/BombLogicModule.java` :110-111 (back to THROW_BOMB).
  - The Jump toggle at `BlitzLogicModule.java` :104-107 is covered by act::DECLARE_JUMP and is not
    counted.
- **Java server:** bb2025 `StepInitBlocking.java` :166-175.
- **Engine:** `step_init_blocking.rs` :123-132, `step_init_fouling.rs` :78-87,
  `shared/step_init_moving.rs` :466, `step_init_throw_team_mate.rs` :192 and
  `step_init_punt.rs` :63-75.
- **Fast:** No act code. `steps/init_blocking.rs` :107, `steps/init_fouling.rs` :11 and
  `steps/init_throw_team_mate.rs` :10 list it as unported.

### 10. End Turn while the Black Ink / Zoat gaze choice is open
- **Command:** CLIENT_END_TURN at StepBlackInk or StepAutoGazeZoat (`act::END_TURN`).
- **Situation:** The choice dialog for the gaze victim is open, and the coach clicks End Turn in
  the side bar.
- **Java client:**
  - The dialog is not modal. `Dialog` extends `JInternalFrame` (`dialog/Dialog.java` :33, :41-42),
    and `DialogPlayerChoice` passes closeable=false (:30).
  - The server shows it with stopTurnTimer false (bb2025 `StepBlackInk.java` :165-166,
    `StepAutoGazeZoat.java` :165-166), so waitingForOpponent stays false.
  - The base `DialogHandler.isEndTurnAllowedWhileDialogVisible` returns true (:76-77), and only
    `DialogUseInducementHandler` overrides it. `DialogManager.isEndTurnAllowed` :277-278 therefore
    lets the button through (`ui/TurnDiceStatusComponent.java` :425-437).
  - The turn mode stays REGULAR, and the acting player keeps his action: bb2025
    `StepEndSelecting.java` :273-274 dispatches without changing it. Black Ink is used from the
    MOVE menu (`MoveLogicModule.java` :173-177, :189-193), so the client stays in MOVE.
  - `MoveLogicModule.endTurn` (:203-208) then calls `sendEndTurn`.
- **Java server:** `StepBlackInk.java` :101-105 and `StepAutoGazeZoat.java` :101 take
  CLIENT_END_TURN.
- **Fast:** Accepted but never listed. `docs/fast/tools/accepted_unlisted.tsv` :11-12 class it as
  client_never_sends. See the next section: that claim looks wrong.

### Declarations the fast lister never names (not settled)
These declarations are sent by bb2025 `SelectLogicModule.java`:
- STAND_UP (:143);
- STAND_UP_BLITZ (:146);
- REMOVE_CONFUSION (:169);
- KICK_EM_BLITZ (:219);
- FORGO (:238).

The fast lists ACTIVATE only from DECLARABLE (`legal.rs` :2928-2967, used at :2290-2312 and
:2734-2747), which contains none of them. The bridge maps the engine's StandUp, StandUpBlitz and
KickEmBlitz to act::ACTIVATE (`runner.rs` :1954-1970), and `init_selecting.rs` :1350 handles
RemoveConfusion. So the fast takes them but does not list them.

Not checked:
- whether the client's menu really offers each of them in bb2025 (the action-context builder was
  not read);
- whether each one plays differently from a listed declaration (for example STAND_UP against
  MOVE followed by END_PLAYER_ACTION).

The engine lister also leaves out StandUp and StandUpBlitz on purpose
(`legal_actions/mod.rs` :75, :118).

### Folded encodings (not GUI-only)
These engine variants differ from a fast code only in how they are encoded, and a folded fast code
exists for each:
- DeclarePlayer;
- ThrowTeamMateCommand (fast `THROW_TEAM_MATE`; `init_throw_team_mate.rs` :10 still lists it);
- ThrowKegAt / ThrowKegDeclare;
- UseTeamMatesWisdom;
- Pushback (against `PUSH_TO`; engine `step_pushback.rs` :242).

## Claimed never sent by the client

These are the client_never_sends rows of `docs/fast/tools/accepted_unlisted.tsv` and
`unported_classes.tsv` :378.

| Row | Claim | My reading |
|---|---|---|
| accepted_unlisted :2 InitFeeding MOVE | FEED choice dialog, choice only | **Agree.** `DialogPlayerChoiceHandler.java` :68-69 sends the choice only. bb2025 `shared/StepInitFeeding.java` :101-124 takes CLIENT_PLAYER_CHOICE only. While a dialog shows, field clicks are off (`ClientStateAwt.isClickable` :351-353). |
| accepted_unlisted :3 Followup PUSH_TO | follow-up dialog, choice only | **Agree.** `DialogFollowupChoiceHandler.java` :35. |
| accepted_unlisted :6 RightStuff USE_SKILL | no Swoop button in the re-roll dialog | **Agree.** bb2025 `StepRightStuff.java` :238-247: Swoop is used automatically at :240-243, and the dialog at :245-246 names no skill. The options come from bb2025 `RollMechanic.java` :598-604. |
| accepted_unlisted :10 RaidingParty END_TURN | no end-turn path | **Agree.** Both waits run in TurnMode.RAIDING_PARTY (`StepRaidingParty.java` :188-191, :255-258), so the client state is RAIDING_PARTY. `RaidingPartyLogicModule` (mixed, :18) does not override `endTurn`, and the base `LogicModule.endTurn` is empty (:83-84). The button is drawn, but clicking it sends nothing. |
| accepted_unlisted :11 AutoGazeZoat END_TURN | "a modal dialog whose handler sends the choice only" | **Looks wrong.** The dialog is a non-modal `JInternalFrame`, and End Turn stays allowed. The client stays in its MOVE state, whose `endTurn` sends CLIENT_END_TURN (row 10 above), and `StepAutoGazeZoat.java` :101 takes it. |
| accepted_unlisted :12 BlackInk END_TURN | handler sends the choice only | **Looks wrong** for the same reason. The handler does send only the choice, but End Turn comes from the side-bar button, not the dialog (`StepBlackInk.java` :101-105). |
| unported_classes :378 dump-off by the active team | the client blocks opponents only | **Agree.** `BlockLogicExtension.isValidBlitzTarget` :210-219 requires `game.getTeamAway().hasPlayer(player)`, and in each client's own model the away team is the opponent. |
