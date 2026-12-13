## Counts

- Upstream commits `1888d612..origin/master` (head `25e2eec3e`): 875, of which 223 merges (146 merges with no own change).
- Touching `ffb-server/src/main` or `ffb-common/src/main`: **420** (25 of them merges whose combined diff touches those trees). These are the rows of `delta.csv`.
- Not in `delta.csv`: client/resources only 248, docs / CI / repo 23, other (tools, statetest, poms, server tests) 20, tests (+client) 18.

| kind | commits |
|---|---|
| behaviour | 233 |
| game-option | 8 |
| protocol | 16 |
| data | 9 |
| client-only | 26 |
| refactor | 125 |
| debug | 3 |
| **total** | 420 |

By edition (a commit is counted once, as bb2016 / bb2020 / bb2025 when it touches one edition only, "mixed" when several or a mixed package, "common" when edition-neutral):

| kind | bb2016 | bb2020 | bb2025 | mixed | common |
|---|---|---|---|---|---|
| behaviour | 0 | 4 | 197 | 17 | 15 |
| game-option | 0 | 1 | 4 | 0 | 3 |
| protocol | 0 | 0 | 7 | 4 | 5 |
| data | 0 | 0 | 6 | 0 | 3 |
| client-only | 0 | 0 | 7 | 1 | 18 |
| refactor | 0 | 1 | 67 | 12 | 45 |
| debug | 0 | 0 | 1 | 0 | 2 |
| **all** | 0 | 6 | 289 | 34 | 91 |

## Behaviour and game-option commits by mechanic (time order)

`n` is the row in `delta.csv`; "master" is the date the commit reached upstream master. Replay buckets: OLD build = master before 2026-10-23, NEW build = master by 2026-11-21 (see the version section).

### ill carry you (20)

- n38 `aafc98172` 2026-04-26 (master 2026-07-07, v3.2.3, bb2025/common, behaviour) **[T2?]**: Implements Grak & Crumbleberry I'll Carry You: skill use in StepInitSelecting/StepInitMoving removes the partner from the pitch and grants Dodge+Break Tackle; new StepPlaceCarriedPlayer at the start of bb2025 EndPlayerAction places the partner (coach picks via DialogInformationOkay + field coordinate when >1 square)
- n41 `a4cd4ed81` 2026-04-28 (master 2026-07-07, v3.2.3, bb2025, behaviour): I'll Carry You: remembers whether the carried player had the ball and puts the ball back with him on placement/undo
- n42 `4071b2654` 2026-04-28 (master 2026-07-07, v3.2.3, bb2025, behaviour): I'll Carry You usable from bb2025 StepSelectBlitzTarget (skill use + undo on cancel); ReportSkillUse now names the player
- n43 `c1d0bca58` 2026-04-29 (master 2026-07-07, v3.2.3, bb2025, behaviour): StepPlaceCarriedPlayer: no free square while carrier is on sideline/endzone -> carried player crowd-pushed (InjuryTypeCrowdPush, throw-in if ball, END_TURN); EndPlayerAction adds APOTHECARY(CROWD_PUSH)
- n44 `502c8619e` 2026-04-29 (master 2026-07-07, v3.2.3, bb2025, behaviour): StepPlaceCarriedPlayer: no free square and not on the edge -> coach picks an occupied square, carried player lands like TTM (hit player, ScatterPlayer sequence, turnover per END_TURN_WHEN_HITTING_ANY_PLAYER_WITH_TTM)
- n49 `5d8107ffa` 2026-04-30 (master 2026-07-07, v3.2.3, bb2025, behaviour): bb2025 scatter-player steps carry IS_CARRIED_PLAYER; a carried player landing on someone does not get Lethal Flight SPP (grantsSppWhenHittingOpponentOnTtm); TTM paths publish false (no change)
- n50 `68b3c2965` 2026-04-30 (master 2026-07-07, v3.2.3, bb2025, behaviour): I'll Carry You: ball removed from the pitch while its carrier is carried; occupied-square scatter uses PICKED_UP thrown state
- n81 `f8daae546` 2026-06-03 (master 2026-07-07, v3.2.3, bb2025/common, behaviour): New option: carried player scatters from the carrier's square when the carrier is down or no free square; unconditionally the carried-player scatter sequence gains an APOTHECARY(THROWN_PLAYER) step
- n95 `1113e0562` 2026-06-20 (master 2026-07-07, v3.3.0, bb2025/common, behaviour): I'll Carry You (Grak/Crumbleberry, not in 3.2.0) WIP: new StepIllCarryYou/IllCarryYou sequence; multiple adjacent carried partners tracked; player-choice dialog when several; skill marked used on placement not pickup; toggling skill off undoes pickup
- n96 `7a6484a7b` 2026-06-20 (master 2026-07-07, v3.3.0, bb2025, behaviour): ICY WIP: StepIllCarryYou drops END_PLAYER_ACTION handling, skips if already carrying; InitMoving pushes Move sequence and InitSelecting pushes Select sequence before ICY step
- n97 `55f1f7506` 2026-06-20 (master 2026-07-07, v3.3.0, bb2025, behaviour): ICY: skill usage ONCE_PER_HALF -> ONCE_PER_TURN; un-toggling skill only undoes pickup if player has not acted
- n102 `d650b9c7e` 2026-06-23 (master 2026-07-07, v3.3.0, bb2025, behaviour): ICY: always shows the player-choice dialog (no auto pickup of a single partner); StepSelectBlitzTarget undo-pickup on skill toggle-off
- n104 `45ba003db` 2026-06-23 (master 2026-07-07, v3.3.0, bb2025, behaviour): ICY: removes the skill toggle (un-use) paths in InitMoving/InitSelecting/SelectBlitzTarget; using the skill in InitMoving always pushes Move + ICY sequence
- n107 `e21439eb6` 2026-06-24 (master 2026-07-07, v3.3.0, bb2025, behaviour): ICY usage ONCE_PER_TURN -> ONCE_PER_HALF again
- n111 `48f6c543b` 2026-06-25 (master 2026-07-07, v3.3.0, bb2025, behaviour): ICY WIP: ONCE_PER_TURN; StepPlaceCarriedPlayer undoes pickup when carrier is Confused (negatrait failed); using skill while carrying ends the action; debug println
- n112 `c4000f348` 2026-06-25 (master 2026-07-07, v3.3.0, bb2025, behaviour): ICY: removes debug println; InitMoving always pushes Move+ICY again; InitSelecting uses Select sequence (NPE fix)
- n113 `df95fda5f` 2026-06-25 (master 2026-07-07, v3.3.0, bb2025, behaviour): ICY: back to ONCE_PER_HALF; skill-use(false) while carrying in InitSelecting publishes END_PLAYER_ACTION to place carried player
- n114 `5e05120bc` 2026-06-25 (master 2026-07-07, v3.3.0, bb2025, behaviour): bb2025 StepPlaceCarriedPlayer: restore carried player (undo pickup) when activation failed before acting (confused or not active, hasActedIgnoringNegativeTraits false)
- n140 `ba4275266` 2026-07-11 (master 2026-07-19, v3.3.0, bb2025, behaviour): ICY: CarriedPlayer remembers carrierCoordinate (CarriedPlayerCoordinateObserver on carrier moves); StepPlaceCarriedPlayer uses it when carrier is already in the box
- n154 `17ae749fd` 2026-07-18 (master 2026-07-19, v3.3.0, bb2025, behaviour): ICY: carrier coordinate stored at pickup (CarriedPlayer ctor); StepPlaceCarriedPlayer always uses stored carrier coordinate; NPE guard

### command validation (14)

- n137 `1a45f7b3e` 2026-07-08 (master 2026-07-18, v3.3.0, bb2020/bb2025, behaviour) **[T2?]**: mixed StepInitPassing: CLIENT_PASS to an out-of-range target (non Hail Mary) is ignored without changing the model; legal games unaffected
- n170 `7cbcc32a2` 2026-07-25 (master 2026-07-25, v3.3.0, bb2025, behaviour): bb2025 StepInitThrowTeamMate: a second CLIENT_THROW_TEAM_MATE (double click) no longer resets the already chosen thrown player; only affects duplicate commands
- n173 `948263e57` 2026-07-26 (master 2026-07-26, v3.3.0, bb2025, behaviour): bb2025 StepInitThrowTeamMate: TTM command naming an already PICKED_UP player is skipped (SKIP_STEP); reselection of the thrown player otherwise allowed again; duplicate-command guard
- n209 `17f22662d` 2026-08-23 (master 2026-09-04, v3.4.0, bb2016/bb2020/bb2025, behaviour): new EndTurnCommandValidator: CLIENT_END_TURN ignored in StepSetup/StepApplyKickoffResult/StepDwarfenWisdom/StepSwarming when the command's turnMode does not match the game turn mode; StepSwarming also requires awaitingSetup (stale/duplicate end-turn guard)
- n221 `546c2fbcc` 2026-09-04 (master 2026-09-04, v3.4.0, bb2016/bb2020/bb2025, behaviour): EndTurnCommandValidator takes expected turn modes per step (SETUP, SWARMING, DWARFEN_WISDOM, kickoff SOLID_DEFENCE/PERFECT_DEFENCE/HIGH_KICK/QUICK_SNAP); awaitingSetup flag removed; end turn in any other turn mode ignored
- n218 `2986325bc` 2026-09-03 (master 2026-09-06, v3.4.0, bb2025, behaviour) **[T2?]**: bb2025 StepInitMoving/StepInitSelecting: client move paths trimmed (UtilServerPlayerMove.trimUnsafeMoveStack) at the first later square needing a dodge/GFI/jump; the move stops there and waits for a new command (only for paths a normal client would not send)
- n228 `8ae0f7c65` 2026-09-06 (master 2026-09-06, v3.4.0, common, behaviour): UtilServerPlayerMove.trimUnsafeMoveStack (post-snapshot helper): first move-path square that is not adjacent is rejected (empty path) unless it is a flagged jump passing JumpMechanic.isValidJump; affects only malformed/illegal client move commands, legal play unchanged
- n229 `e9cb1348a` 2026-09-06 (master 2026-09-06, v3.4.0, bb2025, behaviour): bb2025 StepInitMoving: when the move stack was emptied by validation (228) goto end-of-move label instead of hanging; only reachable after an illegal move command
- n342 `44dd0f5b7` 2026-11-14 (master 2026-11-14, v3.4.0, bb2025, behaviour): bb2025 StepInitFeeding: the chosen bite victim must be in the offered list (adjacent Thrall or, with Tasty Morsel, adjacent non-Star opponent ST<=3); invalid choices ignored; legit play unchanged
- n382 `d5f4b457b` 2026-12-03 (master 2026-12-05, v3.5.0, bb2025, behaviour): bb2025 StepApothecary/StepApothecaryMultiple ignore apothecary/inducement answers not from the injured team's coach (no effect on legitimate commands)
- n383 `d39d36616` 2026-12-03 (master 2026-12-05, v3.5.0, bb2025, behaviour): bb2025 StepApothecary/StepApothecaryMultiple ignore regeneration re-roll / re-roll-for-target / skill answers not from the injured team's coach
- n386 `22a925262` 2026-12-04 (master 2026-12-05, v3.5.0, bb2025, behaviour): bb2025 StepApothecaryMultiple checks the sender before the pastries branch too
- n402 `1a1594a2e` 2026-12-09 (master 2026-12-09, v3.6.0, bb2025, behaviour): bb2025 StepSwoop accepts the skill-use answer only once, for an offered skill, from the current player
- n416 `dbf7c0891` 2026-12-12 (master 2026-12-12, v3.7.0, bb2016/bb2020/bb2025, behaviour): new BlockCommandValidator in StepInitSelecting/StepInitMoving/StepInitBlocking of all editions ignores CLIENT_BLOCK naming the acting player as defender

### squig rage (14)

- n351 `d97d0232f` 2026-11-22 (master 2026-12-02, v3.5.0, bb2025/common, behaviour): New bb2025 trait Squig Rage (StepSquigRage/StepEndSquigRage): roll at activation before declaring; on 1-2 must block a marked opponent, else may knock down an adjacent team-mate, else Distracted; StepInitSelecting requires the SQUIG_RAGE action for such players; no change for players without the trait
- n352 `ffd16a666` 2026-11-22 (master 2026-12-02, v3.5.0, bb2025, behaviour): bb2025 SquigRageService.blockTargets: forced Squig Rage block no longer blocked by ILLEGALLY_SUBSTITUTED card effect or by the rager lacking tacklezones (only prone-without-free-stand-up excludes)
- n353 `4c566ffa4` 2026-11-22 (master 2026-12-02, v3.5.0, bb2025, behaviour): bb2025 StepInitSelecting ignores CLIENT_CONFIRM and CLIENT_END_TURN while a Squig Rage forced block is pending; Old Pro / Savage Mauling treat team-mates hurt with ApothecaryMode.SQUIG_RAGE like Animal Savagery (not self-inflicted, maulable); StepSquigRage always uses ReRolledActions.SQUIG_RAGE
- n354 `47f456de4` 2026-11-22 (master 2026-12-02, v3.5.0, bb2025, behaviour): Squig Rage logic moved into GameMechanic hooks (bb2016/bb2020 return false, refactor there); Old Pro, Savage Mauling, StepSelectBlitzTargetEnd split into bb2020/bb2025 copies (bb2020 unchanged); bb2025: the Squig Rage roll alone no longer commits the blitz target or asks confirm-end on deselect, canceled-target skills not marked used, rolled player deactivated when blitz canceled
- n355 `e3198551a` 2026-11-22 (master 2026-12-02, v3.5.0, bb2025, behaviour): new bb2025 trait SquigRestraint (preventsRageRollOfNearbyTeamMates): no Squig Rage roll within 3 squares of a Standing team-mate with it; rage roll only at activation start; bb2025 StallingExtension now counts a restrained Squig Rage ball carrier as stalling
- n356 `3a00229b1` 2026-11-22 (master 2026-12-02, v3.5.0, bb2025, behaviour): bb2025 StepInitSelecting: after the Squig Rage roll no other player may be activated (CLIENT_ACTING_PLAYER for another player skipped) until an action is declared or activation ended
- n358 `5bb6fd95e` 2026-11-22 (master 2026-12-02, v3.5.0, bb2025, behaviour): bb2025 StepEndSquigRage sets actingPlayer.awaitingActionDeclaration once the rage sequence resolves without turnover; activation blocking now keyed on that flag (new model change sent)
- n366 `846e1a8c0` 2026-11-22 (master 2026-12-02, v3.5.0, bb2025, behaviour): bb2025 new DeclaredActionChange: after the Squig Rage roll and before acting, the declared action can be withdrawn (StepInitSelecting, StepSelectBlitzTarget): target selection released, blitzUsed reset, carried partner undone, base restored; GameMechanic.actionForChangingDeclaredAction hook (empty for bb2016/bb2020)
- n367 `55c538e13` 2026-11-22 (master 2026-12-02, v3.5.0, bb2025, behaviour): bb2025 declared-action change extended to Punt (StepInitPunt), Then I Started Blastin', Furious Outburst (new bb2025 StepInitFuriousOutburst: skipping the target choice returns to action selection when changeable, else ends action), drops the sequence and pushes Select; bomb pass state reset on withdraw; old mixed StepInitFuriousOutburst now bb2020 only
- n376 `51da3975b` 2026-12-02 (master 2026-12-02, v3.5.0, bb2025, behaviour): bb2025 StepSelectBlitzTarget: clicking the acting player during blitz target selection after the Squig Rage roll withdraws the blitz instead of ending the activation
- n377 `798d53405` 2026-12-02 (master 2026-12-02, v3.5.0, bb2025, behaviour): bb2025 StepSelectBlitzTarget: withdrawing via click uses returnToActionSelection (clear stack, push Select) - fixes stuck game
- n407 `a68cef3e7` 2026-12-09 (master 2026-12-12, v3.6.0, bb2025, behaviour): bb2025 StepFollowup: Ball & Chain forced into a Block by Squig Rage gets the regular follow-up choice (not forced follow-up)
- n419 `e38ee4ad1` 2026-12-12 (master 2026-12-12, v3.6.1, bb2025, behaviour): ServerUtilBlock.updateDiceDecorations: no block dice decorations on team-mates for a Ball & Chain block forced by Squig Rage (model changes only)
- n420 `9946dfdfd` 2026-12-13 (master 2026-12-13, v3.6.1, bb2025, behaviour): bb2025 StepSquigRage sets mustCompleteAction before changing action to Block so dice decorations skip team-mates (model-change order)

### re-roll dialogs (12)

- n167 `61df45fe6` 2026-07-25 (master 2026-07-25, v3.3.0, bb2025, behaviour) **[D16]**: bb2025 StepPass / ThrowTeamMateBehaviour (Ballista): re-roll dialog now carries the acting player's unused re-roll skill (new UtilServerReRoll overloads resolve reRollSkill), so Ballista is offered/named in pass and TTM re-roll dialogs; PassBehaviour line removal is a no-op
- n195 `89c9e67de` 2026-08-08 (master 2026-08-08, v3.3.0, common, behaviour) **[D16?]**: ReRollService: when the caller passes reRollSkill null, the re-roll skill is now always resolved from the acting player's unused re-roll sources -> every Player-based askForReRollIfAvailable dialog (all editions) can now carry a re-roll skill (e.g. Ballista, Pro-like skills)
- n216 `d82393300` 2026-08-31 (master 2026-08-31, v3.4.0, common, behaviour): ReRollService: re-roll skill resolved from the passed player (UtilCards.getRerollSource) when it is not the acting player, from the acting player's unused sources otherwise (e.g. catcher's Catch skill in catch re-roll dialogs)
- n217 `d56f686bf` 2026-09-02 (master 2026-09-02, v3.4.0, common, behaviour): same fix in legacy UtilServerReRoll overloads: reRollSkill from the passed player; the (player, modificationSkill) overload now always uses getRerollSource(player) (no unused check)
- n232 `e53915518` 2026-09-07 (master 2026-10-23, v3.4.0, bb2025, behaviour) **[D3]**: bb2025 StepMoveDodge: every dodge re-roll prompt (also without modifier options) shown as reRollModifierChoice dialog, team re-roll properties stripped when an every-turn skill re-roll (Dodge) is offered; reverted by 233 (net zero)
- n234 `d93a19f48` 2026-09-08 (master 2026-10-23, v3.4.0, bb2016/bb2020/bb2025/common, behaviour) **[D3]**: RollMechanic.askForReRollIfAvailable now takes ReRollRequest (bb2016/bb2020 refactor only); bb2025 StepMoveDodge routes all remaining dodge re-roll prompts (incl. plain failed dodge needing team re-roll, Diving Tackle re-roll prompt) through ReRollService with ReRollModifierChoiceDialogParameterFactory -> dialog reRollModifierChoice instead of reRollProperties; team re-roll properties dropped when an every-turn re-roll skill is offered; cancelled Dodge skill explicitly ignored
- n321 `666d08759` 2026-10-31 (master 2026-11-04, v3.4.0, bb2025/common, behaviour) **[K11,D15?,D13]**: bb2025 RollMechanic: a plain TEAM_RE_ROLL now spends Leader first (one-drive re-rolls only when sent explicitly; snapshot spent BC/PUTC/SotS before Leader and reported them); dialogs offer each team re-roll source (findTeamReRollProperties: MASCOT, TRR, one-drive, LEADER); an unavailable source counts as a failed re-roll; Pro+fallback combos rebuilt (Pro on block re-rolls only the selected die); StepBlockRoll/StepBlockRollMultiple now list MASCOT before TRR
- n324 `e9f17d18a` 2026-11-01 (master 2026-11-04, v3.4.0, bb2025, behaviour) **[K11]**: bb2025 RollMechanic.findUsedTeamReRollSource: plain TEAM_RE_ROLL = Leader, then regular re-roll, one-drive (single use) only if nothing else is left; a combined source with an unavailable mascot now skips the mascot and still uses its team/single-use part (was rejected)
- n325 `b6fedf466` 2026-11-01 (master 2026-11-04, v3.4.0, bb2025, behaviour) **[D5?]**: bb2025 command validation via new OfferedReRollSourceService: StepBlockRoll/StepBlockRollMultiple/AbstractStepWithReRoll/StepApothecary(Multiple)/StepSwoop/StepDauntlessMultiple/StepFoulAppearanceMultiple ignore re-roll commands whose source the current dialog did not offer (legit play unchanged); bb2016/bb2020 RollMechanic get findTeamReRollProperties (TRR only) and isReRollSourceOffered=true, no change there
- n372 `b605b58f6` 2026-11-30 (master 2026-11-30, v3.4.1, common, behaviour): ReRollService no longer derives a skill re-roll when the caller set it explicitly to null (Dodge cancelled by Tackle re-offered); reverted by 373 (net no change)
- n373 `db595fa79` 2026-11-30 (master 2026-11-30, v3.4.1, bb2016/bb2020, behaviour): reverts 372; bb2016/bb2020 StepMoveDodge pass the Tackle-cancelled Dodge skill as ignoreSkills to askForReRollIfAvailable so the Dodge skill re-roll is not offered in the re-roll dialog (restores pre-ReRollService behaviour of our snapshot)
- n374 `1ee92fdf8` 2026-11-30 (master 2026-11-30, v3.4.1, bb2020, behaviour): bb2020 StepMoveDodge: only the Dodge skill actually cancelled by Tackle is ignored when asking for re-rolls (not any unavailable skill re-roll source)

### optional roll modifiers (11)

- n19 `1179e94be` 2026-04-02 (master 2026-04-02, v3.2.0, bb2025, behaviour): bb2025 StepMoveDodge: after an Arm Bar player choice the step fails the dodge directly instead of re-entering the re-roll path (prevented an extra dodge re-roll); also getUnusedSkillWithProperty(...).isPresent() fix (Optional was compared != null, so the BT+DT check ran for players without Break Tackle - effectively harmless)
- n165 `c84a23c86` 2026-07-24 (master 2026-07-24, v3.3.0, bb2025, behaviour): bb2025 StepMoveDodge: ReportModifiedDodgeResultSuccessful only added when a canAddStrengthToDodge skill exists (no report with null skill); report-stream only
- n225 `a7e157805` 2026-09-06 (master 2026-10-23, v3.4.0, bb2020, behaviour): bb2020 Consummate Professional loses its single-die re-roll (skeleton); restored by 226, no net change
- n226 `02ec68aa9` 2026-09-06 (master 2026-10-23, v3.4.0, bb2025, behaviour) **[K7,D3?]**: bb2025 optional dodge modifiers: Break Tackle (and new bb2025 Consummate Professional +1) no longer applied automatically; StepMoveDodge rolls plain, then offers DODGE_MODIFIER_CHOICE (modifier combos + re-roll) on failure or when Diving Tackle would make it fail, marks chosen skills used with ReportSkillUse; DivingTackleBehaviour simplified; move-square minimumRollDodge uses best optional-modifier preview; bb2016/bb2020 AgilityMechanic preview = old calculation; bb2020 Consummate Professional re-roll restored
- n237 `beeff0090` 2026-09-18 (master 2026-10-23, v3.4.0, bb2025, behaviour) **[K20]**: bb2025 AgilityMechanic.minimumRollDodgePreview (move-square minimumRollDodge) now adds the DIVING_TACKLE modifier when an eligible diving tackler exists (K20); bb2025 StepMoveDodge no longer auto-uses a lone Dodge skill re-roll when ending the turn would trigger a stalling rock (StallingExtension.wouldEndOfTurnTriggerStallingRoll, turn<=6, ENABLE_STALLING_CHECK) -> coach gets the re-roll dialog; DodgeModifierSelectionService drops single optional skills that give the same bonus as a cheaper (more often usable) single skill, changing which modifier options are offered
- n239 `2717f2c61` 2026-09-18 (master 2026-10-23, v3.4.0, bb2025/common, behaviour) **[D3]**: bb2025 StepPickUp rework: failed pick-up keeps the die; Consummate Professional (optional PickupModifier) offered with the re-roll in a reRollModifierChoice dialog (replaces reRollProperties); Sure Hands auto-used only when no modifier option and no stalling-trigger, else asked; chosen modifier re-evaluates the same die with ReportSkillUse addAgilityModifier; Secure the Ball keeps old prompt. Common: RollModifier.optional, OptionalRollModifierService, AgilityModifierSelectionService
- n240 `8e93330c3` 2026-09-20 (master 2026-10-23, v3.4.0, bb2025, behaviour): bb2025 StepPickUp: drops the stalling check from 239, Sure Hands re-roll is auto-used again whenever no Consummate Professional option exists
- n262 `fd2b24a5c` 2026-10-11 (master 2026-10-23, v3.4.0, bb2025, behaviour): bb2025 StepJump: the skill that ignores jump modifiers after the roll (Swift As The Breeze) no longer gets its own skill-use dialog. It is one of the options in the reRollModifierChoice rescue dialog, accepted only when the unmodified roll succeeds. Picking it marks it used, reports PASS_JUMP_WITHOUT_MODIFIERS, and the opposing coach is still asked about Diving Tackle, which can no longer trip.
- n267 `0391fa3ec` 2026-10-15 (master 2026-10-23, v3.4.0, bb2025, behaviour): bb2025 StepMoveDodge: Swift As The Breeze (canChooseToIgnoreDodgeModifierAfterRoll) is offered as an option in the reRollModifierChoice dialog. It no longer gets a separate skill-use dialog with ReportModifiedDodgeResultSuccessful, and a selected ignore skill also ignores DT. Modifier choices and skill re-rolls are accepted only when the open dialog offered them. The dodge move-square preview drops bonuses from skills that are not usable every turn. StepJumpUp rejects re-roll skills it did not offer. The DivingTackleBehaviour description is aware of the ignore skill.
- n349 `b3d067bf7` 2026-11-21 (master 2026-11-22, v3.5.0, bb2025, behaviour): bb2025 StepCatchScatterThrowIn: catch of an inaccurate pass keeps CATCH_MISSED_PASS (no -1 scatter modifier; was turned into a scattered-ball catch); catch skill re-roll for a missed pass is never automatic
- n350 `ef7d6ddc8` 2026-11-21 (master 2026-11-22, v3.5.0, bb2025/common, behaviour): bb2025 StepResolvePass: inaccurate bombs land with CATCH_MISSED_BOMB, so catching them has no -1 bouncing modifier; only bombs bouncing off an empty square keep it

### bomb (10)

- n17 `b7649000c` 2026-04-02 (master 2026-04-02, v3.2.0, bb2025, behaviour): bb2025 Bomb sequence: new StepRecheckExplodeSkill after the bounce CATCH_SCATTER_THROW_IN - if the bomb bounced onto a player (BOMB_BOUNCES_ON_EMPTY_SQUARES, default true) and the bomber has an unused canForceBombExplosion skill (Kaboom!) a DialogSkillUse is asked again; using it explodes instead of catch; StepInitBomb also persists fBombOutOfBounds
- n28 `f668dfbff` 2026-04-07 (master 2026-04-07, v3.2.3, common, behaviour) **[K3?]**: AbstractInjuryTypeBombWithModifier (bb2020+bb2025): a Ball & Chain defender (placedProneCausesInjuryRoll) hit by a bomb skips the armour roll (armour treated as broken, straight to injury)
- n128 `3d0276b19` 2026-06-28 (master 2026-07-06, v3.3.0, bb2025, behaviour): AbstractInjuryTypeBombWithModifier modification-aware; bb2025 StepSpecialEffect bomb victims wrapped in DropPlayerContext (with DropPlayerFromBombCommand kept)
- n160 `0bceaf9d9` 2026-07-20 (master 2026-07-20, v3.3.0, bb2020/bb2025, behaviour): mixed StepEndBomb: when control returns to the original bomber, its player state base is restored and set active before the prone/stunned deactivation -> extra playerState model change
- n161 `54217e7bb` 2026-07-20 (master 2026-07-20, v3.3.0, bb2020/bb2025, behaviour) **[T4?]**: UtilServerInjury.evaluateInjuryContext: during a bomb turn, sendToBoxTurn uses the original bombardier team's turn number (not the turnData of the team whose turn it nominally is)
- n185 `99d7841c0` 2026-08-02 (master 2026-08-02, v3.3.1, bb2025, behaviour): StepEndBomb (mixed on its branch, lands in bb2025 copy via merge 192): after an intercepted bomb is thrown by another player, re-mark the bomb skill used on the original bomber (reverted in 186)
- n186 `9de75bfba` 2026-08-02 (master 2026-08-02, v3.3.1, bb2025, behaviour): StepEndBomb (lands in bb2025 copy): restoring the original bomber after an intercepted bomb keeps the active flag (no changeActive(true)), so the bomber stays deactivated; bb2020 copy keeps changeActive(true)
- n179 `53afba75b` 2026-08-01 (master 2026-08-06, v3.3.0, bb2025, behaviour): new bb2025 StepEndBomb (mixed copy now BB2020 only) + DropPlayerFromBombCommand: bomb turnover tracked per hit player (TURNOVER_UPDATE), END_TURN accumulates (|=); bb2025 StepSpecialEffect no longer publishes END_TURN directly for BOMB hits
- n180 `1c09490d2` 2026-08-01 (master 2026-08-06, v3.3.0, bb2025, behaviour): bb2025 bomb: turnover only published (TURNOVER_PLAYER_ID) when the hit acting-team player actually goes down; continues 179
- n181 `769f5eae1` 2026-08-01 (master 2026-08-06, v3.3.0, bb2025, behaviour): bb2025 SpecialEffect sequence: StepSteadyFooting gets REVERT_TURNOVER=false so a successful Steady Footing no longer resets END_TURN/END_PLAYER_ACTION; DropPlayerFromBombCommand publishes END_TURN=true when a player goes down; per-player tracking removed again

### dwarfen grit (10)

- n54 `dd6d5323f` 2026-05-03 (master 2026-06-11, v3.2.3, bb2025/common, behaviour): New Josef Bugman skill Dwarfen Grit: defender-side armour re-roll after a broken Block armour roll (DwarfenGritModification, appliesToDefender); ModificationAwareInjuryTypeServer checks defender modifications when the attacker's did not apply; StepHandleDropPlayerContext asks the defender's coach
- n120 `cfc8aa825` 2026-06-27 (master 2026-07-06, v3.3.0, bb2025, behaviour): InjuryTypeDropDodge/DropDodgeForSpp become ModificationAwareInjuryTypeServer (same dice without modifiers); DwarfenGritModification valid for Block, DropDodge, DropDodgeForSpp and needs an actual armour roll
- n121 `c4f069a34` 2026-06-28 (master 2026-07-06, v3.3.0, bb2025, behaviour) **[T4?]**: InjuryContextModification gains validForAllInjuryTypes; Dwarfen Grit (Bugman staff) may re-roll any armour roll of any modification-aware injury type
- n122 `a644fdfb1` 2026-06-28 (master 2026-07-06, v3.3.0, common, behaviour): InjuryTypeDropGFI made modification-aware (same dice otherwise); enables Dwarfen Grit on failed rush; only bb2025 has a matching modification
- n123 `2662578cb` 2026-06-28 (master 2026-07-06, v3.3.0, common, behaviour): InjuryTypeDropJump made modification-aware (arm-bar AV/INJ logic restructured, equivalent); enables Dwarfen Grit on failed jump
- n124 `902d80e24` 2026-06-28 (master 2026-07-06, v3.3.0, bb2025, behaviour) **[T4?]**: InjuryTypeTTMLanding modification-aware; bb2025 StepRightStuff drops landing player via DropPlayerContext (replacing RightStuffCommand) and ThrowTeamMate adds HANDLE_DROP_PLAYER_CONTEXT after STEADY_FOOTING; DwarfenGrit allowed for any team pairing
- n125 `9dbe2674a` 2026-06-28 (master 2026-07-06, v3.3.0, bb2025, behaviour) **[T4?]**: InjuryTypeTTMHitPlayer(ForSpp) modification-aware; bb2025 StepInitScatterPlayer uses DropPlayerContext for the hit player (replacing DropPlayerCommand) and ScatterPlayer adds HANDLE_DROP_PLAYER_CONTEXT
- n127 `eaedf88e6` 2026-06-28 (master 2026-07-06, v3.3.0, bb2025, behaviour) **[T4?]**: InjuryTypeFireball modification-aware; bb2025 StepSpecialEffect fireball via DropPlayerContext; SpecialEffect sequence adds HANDLE_DROP_PLAYER_CONTEXT
- n129 `34dd56ce8` 2026-06-29 (master 2026-07-06, v3.3.0, common, behaviour): InjuryTypeKegHit made modification-aware (equivalent without Dwarfen Grit)
- n130 `47cdda727` 2026-06-29 (master 2026-07-06, v3.3.0, bb2025, behaviour) **[T4?]**: InjuryTypeSabotaged modification-aware; bb2025 StepDropFallingPlayers wraps attacker injury in DropPlayerContext; Block/BlitzBlock add HANDLE_DROP_PLAYER_CONTEXT after attacker STEADY_FOOTING (affects every attacker-down block)

### pass block (9)

- n45 `f6129738a` 2026-04-30 (master 2026-06-19, v3.2.3, mixed, behaviour) **[D9]**: mixed StepPassBlock (bb2020+bb2025): saves the thrower's ActingPlayer.oldPlayerState before Pass Block and restores it afterwards -> extra actingPlayerSetOldPlayerState at end of Pass Block (fixes NPE in bb2025 Take Root during Give and Go after On The Ball)
- n277 `5293995a0` 2026-10-23 (master 2026-10-23, v3.4.0, bb2025, behaviour): bb2025 StepMoveDodge.findSkillReRollSource: skill re-rolls (Dodge) are allowed during TurnMode.PASS_BLOCK moves (On The Ball), not only REGULAR/BLITZ.
- n278 `b3664af23` 2026-10-23 (master 2026-10-24, v3.4.0, bb2020/bb2025, behaviour): mixed StepPassBlock: On The Ball pass block is allowed during an opposing Dump-off. The active team keeps playing, the interrupted acting player is excluded, and its full ActingPlayer state (new snapshot/restoreFrom) and the defender are restored afterwards. The bb2020 part is reverted by 279.
- n280 `1cc47fa52` 2026-10-23 (master 2026-10-24, v3.4.0, bb2025, behaviour): bb2025 StepPassBlock: clears defenderId during the dump-off pass block (restored afterwards), so the pass blocker's move sequence does not offer Dump-off to the ball carrier again.
- n281 `43a845f6c` 2026-10-24 (master 2026-10-24, v3.4.0, bb2025, behaviour): bb2025: a dump-off pass block uses the new turn mode DUMP_OFF_PASS_BLOCK. It allows team re-rolls but not Pro (RollMechanic.isProReRollAvailable), DumpOffBehaviour skips Dump-off in it, and the target selection state is cleared and restored. The new TurnMode.isPassBlock() replaces PASS_BLOCK checks (no turnover, no GFI, 3-square move limit).
- n283 `351cdeed9` 2026-10-24 (master 2026-10-24, v3.4.0, bb2025/common, behaviour): During DUMP_OFF_PASS_BLOCK the interrupted player keeps its MOVING state and active flag (UtilActingPlayer no longer resets it to STANDING; StepPassBlock leaves its state alone). bb2025 StepInitSelecting rejects selecting a MOVING player in pass block modes. The model-change sequence differs.
- n291 `34f903640` 2026-10-25 (master 2026-10-27, v3.4.0, bb2025, behaviour): bb2025 PassMechanic.passModifiers: during a dump-off, the tackle zone of the acting blocker who stood up for the block/blitz now counts against the thrower. Before, it was subtracted. The pass roll modifier changes.
- n318 `e0cc1b05e` 2026-10-30 (master 2026-10-30, v3.4.0, bb2025, behaviour): bb2025 StepPassBlock: at the end of the pass block clears move squares and recomputes them for the action interrupted by a dump-off; a falling pass blocker only ended his own move (this last part reverted in 319)
- n319 `ea4c4c2da` 2026-10-30 (master 2026-10-30, v3.4.0, bb2025, behaviour): bb2025 StepPassBlock: reverts 318's drop handling, a pass blocker falling over ends the pass block again; net change vs 317 is only the move-square clear/recompute at pass-block end (model changes)

### catch (8)

- n210 `722b34784` 2026-08-24 (master 2026-08-28, v3.4.0, bb2025, behaviour): bb2025 StepCatchScatterThrowIn refactor (catchCoordinate/directCatcher) but DivingCatchPhase default becomes ASK_ACTIVE which the old divingCatch() does not handle -> intermediate state with Diving Catch not asked; completed by 212
- n212 `c9f8dc6b4` 2026-08-28 (master 2026-08-28, v3.4.0, bb2025, behaviour): bb2025 StepCatchScatterThrowIn: Diving Catch rework (NAF recommendation) - acting team then other team asked via playerChoice CATCH to pick one catcher among direct catcher + Diving Catch players, ball/bomb moved to the chosen player; old DECLARE_DIVING_CATCH/DIVING_CATCH flow removed; DEFLECTED/DEFLECTED_BOMB/FAILED_DEFLECTION_CONVERSION branches and scatterBomb removed; local-start BOMB_BOUNCES_ON_EMPTY_SQUARES=false (local games only)
- n214 `6e57db67b` 2026-08-30 (master 2026-08-30, v3.4.0, bb2025, behaviour): bb2025 diving catchers must have a usable skill (standing, not distracted) via hasUsableSkillProperty
- n251 `e8f51dc98` 2026-10-06 (master 2026-10-23, v3.4.0, bb2025/common, behaviour) **[D3]**: bb2025 StepCatchScatterThrowIn: failed catch keeps the die; Catch skill re-roll no longer auto-used on a CATCH_SCATTER (loose/bouncing ball) or when failing would trigger a stalling rock -> offered in reRollModifierChoice dialog with Catch as reRollSkill; team re-roll prompt and Consummate Professional also via reRollModifierChoice (replaces reRollProperties); Blast It keeps its own prompts; catch-attempt state reset on scatter/bounce
- n252 `52830c0f4` 2026-10-06 (master 2026-10-23, v3.4.0, bb2025, behaviour): bb2025 StepCatchScatterThrowIn.mayUseSkillReRollAutomatically: CATCH_BOMB also never auto-uses the Catch re-roll (asked instead)
- n273 `ad1e00437` 2026-10-23 (master 2026-10-23, v3.4.0, bb2025, behaviour): bb2025 StepCatchScatterThrowIn: no ReportCatchRoll when the die was rescued by optional modifiers (modifierSelected). Report stream only, no dice change.
- n285 `5a74e346f` 2026-10-25 (master 2026-10-27, v3.4.0, bb2025, behaviour): bb2025 StepDropFallingPlayers: when Strip Ball knocks the ball loose during a POW pushback (BALL_KNOCKED_LOSE parameter), the knocked-down defender's DropPlayerContext is not eligible for Safe Pair of Hands, so the ball bounces.
- n418 `1545f53ae` 2026-12-12 (master 2026-12-12, v3.6.1, bb2025, behaviour): bb2025 StepCatchScatterThrowIn: CATCH_ACCURATE_PASS_EMPTY_SQUARE handled like accurate pass, Diving Catch of an accurate pass in an empty adjacent square no longer gets the -1 scatter modifier

### bretonnian pastries (7)

- n311 `51c3d8e2f` 2026-10-28 (master 2026-12-05, v3.4.0, bb2025, behaviour): bb2025 StepApothecaryMultiple (double attacker down): a successful pastries roll now puts the player in Reserves over his other KO/Stunned results (was left KO/Stunned on the pitch); pastries offered at most once per player in the step (no second offer/use for a second KO)
- n313 `c980737fe` 2026-10-28 (master 2026-12-05, v3.4.0, bb2025, behaviour): bb2025 StepApothecaryMultiple: pastries not offered for a player with an apothecary-treated injury (USE_APOTHECARY/WAIT_FOR_APOTHECARY_CHOICE/RESULT_CHOICE) or another unresolved casualty; a success drops all his other injuries from the re-apply set
- n335 `80c2a782b` 2026-11-09 (master 2026-12-05, v3.4.0, bb2025, behaviour): bb2025 StepApothecary/StepApothecaryMultiple (KnockoutReserveService.isAnswer): pastries answer accepted only from the injured player's coach, for that player, with no inducement or a KNOCKOUT_RESERVE one; StepApothecaryMultiple regeneration branch only takes no/regeneration inducements (command validation)
- n380 `05cba2085` 2026-12-02 (master 2026-12-05, v3.5.0, bb2025, behaviour): bb2025 KnockoutReserveService: pastries also offered for KO injuries with null apothecary status; uses InducementSet.forUsage; StepApothecaryMultiple legacy team id resolved while executing
- n381 `852ed6dec` 2026-12-03 (master 2026-12-05, v3.5.0, bb2025, behaviour): bb2025 StepApothecary/StepApothecaryMultiple: Bretonnian Pastries offered inside the apothecary dialog(s) (alone if no apothecary is asked), declining apothecary dialog declines pastries, no second offer; KO-only eligibility; casualty path unchanged (K12 is about casualties, not this)
- n384 `0368b7453` 2026-12-04 (master 2026-12-05, v3.5.0, bb2025, behaviour): bb2025 KnockoutReserveService.use: failed pastries roll resets the offer (DO_REQUEST / NO_APOTHECARY) so the apothecary dialog is shown again (more pastries or the apothecary); success sets USE_PASTRIES
- n389 `40bd49f83` 2026-12-04 (master 2026-12-05, v3.5.0, common, game-option): UtilServerStartGame local/test games add INDUCEMENT_BRETONNIAN_PASTRIES_MAX=5 (affects harnesses that use the local test-game defaults)

### jump (7)

- n241 `b8da8b8b3` 2026-09-20 (master 2026-10-23, v3.4.0, bb2016/bb2020/bb2025/mixed, behaviour) **[D3?]**: New bb2025 StepJumpUp + bb2025 JumpUpBehaviour (bb2016/bb2020 keep old StepJumpUp/JumpUpBehaviour, only moved to mixed/bb2020 packages): failed Jump Up keeps the die and offers only Consummate Professional via reRollModifierChoice dialog with NO team/Pro re-roll (re-rolls restored in 245); fails immediately when no option. Intermediate WIP state
- n245 `9c8c8060c` 2026-10-03 (master 2026-10-23, v3.4.0, bb2025, behaviour) **[D3]**: bb2025 JumpUpBehaviour/StepJumpUp: failed Jump Up again offers team re-roll / Pro (via ReRollService + ReRollModifierChoiceDialogParameterFactory) together with Consummate Professional; net vs snapshot (241+245): Jump Up re-roll asked with reRollModifierChoice dialog instead of reRollProperties, ReportJumpUpRoll reRolled flag set on the re-roll
- n250 `6124c73a1` 2026-10-06 (master 2026-10-23, v3.4.0, bb2020/bb2025/common/mixed, behaviour) **[D3?]**: bb2025 StepJump: Consummate Professional optional jump modifier offered with re-rolls in reRollModifierChoice dialog (default reRollProperties dialog still used when no modifier option and re-roll possible); skill jump re-roll auto-used only when no option and no stalling trigger; when failing would trigger a stalling rock, free jump modifiers (Leap, Very Long Legs, Pogo/ignore-tacklezones) are NOT applied unless selected (JumpContext.freeModifiersOptional) changing the needed roll; Diving Tackle on a jump now also asks after a used re-roll if modifier options exist
- n255 `1a9a8aba5` 2026-10-09 (master 2026-10-23, v3.4.0, bb2016/bb2020/bb2025/common, behaviour) **[K20]**: bb2025 jump move-square preview (minimumRollJumpPreview) applies all available optional modifiers (e.g. Consummate Professional) and adds the Diving Tackle jump modifier of an eligible tackler (jump analogue of K20); bb2016/bb2020 preview unchanged (logic moved into mechanic); bb2025 StepJump: under the stalling condition free jump skills (Leap/VLL/Pogo, usage REGULAR) are asked one by one with a skillUse dialog (with stalling explanation message) before the re-roll/modifier dialog and before the Diving Tackle decision; free skills excluded from reRollModifierChoice options
- n257 `34e36f1e9` 2026-10-10 (master 2026-10-23, v3.4.0, bb2025, behaviour): bb2025 StepJump: once the coach declines a free jump modifier skill (Leap/Pogo, only asked under the stalling condition), no modifiers or re-rolls are offered any more and the jump fails, including in the Diving Tackle look-ahead. JumpModifierSelectionService.findFreeSkills offers a free skill only when the roll could still succeed with every remaining modifier.
- n259 `7a87d992b` 2026-10-10 (master 2026-10-23, v3.4.0, bb2025, behaviour): bb2025 StepJump: the Bounding Leap (canIgnoreJumpModifiers) declaration is resolved once, before the first roll, and kept through re-rolls and the Diving Tackle answer. Before, it was re-evaluated on every pass and usingDivingTackle was forced to false. With it declared, DT cannot trip the jumper. The Bounding Leap re-roll is left out of the DT rescue dialog. JSON fix: USING_MODIFIER_IGNORING_SKILL_BEFORE_ROLL now stores the right field.
- n260 `00f0ace62` 2026-10-11 (master 2026-10-23, v3.4.0, bb2025, behaviour): bb2025 StepJump: the Bounding Leap re-roll is used automatically whenever the skill was declared, and is never listed as a re-roll in dialogs. Otherwise the coach decides when there are modifier options or a stalling roll is at stake. CLIENT_USE_SKILL is accepted only for the pending free skill or an unused after-roll ignore skill. Modifier choices skip skills the player lacks or has used.

### dwarfen wisdom (6)

- n58 `6de4a3ebb` 2026-05-06 (master 2026-06-09, v3.2.3, bb2025/common, behaviour) **[K19]**: New bb2025 StepDwarfenWisdom x2 (kicking then receiving team) after SETUP in Kickoff: offers DialogUseInducement(dwarfenWisdom); on use rolls D3, player-choice dialog, chosen players re-set up; StepBuyInducements adds dwarfenWisdom for teams that bought Josef Bugman
- n59 `07231f4da` 2026-05-06 (master 2026-06-09, v3.2.3, bb2025, behaviour) **[K19]**: Dwarfen Wisdom inducement consumed only once players are selected (was at the D3 roll)
- n60 `29be02bbf` 2026-05-06 (master 2026-06-09, v3.2.3, bb2025/common, behaviour) **[K19]**: Buying Josef Bugman is replaced at end of StepBuyInducements by Bugman's XXXXXX (+KO recovery) and Dwarfen Wisdom inducements; Dwarfen Wisdom only offered while uses are left
- n68 `ac3deea69` 2026-05-07 (master 2026-06-09, v3.2.3, bb2025, behaviour) **[K19]**: StepDwarfenWisdom throws on an empty player selection instead of leaving; inducement always consumed when the choice arrives
- n84 `cddbe82fd` 2026-06-09 (master 2026-06-09, v3.3.0, bb2025, behaviour) **[K19]**: bb2025 StepDwarfenWisdom: players in the reserve box are set PRONE (base RESERVE -> PRONE) while Dwarfen Wisdom re-setup runs so they cannot be set up; extra playerState model changes
- n286 `edddf92a1` 2026-10-25 (master 2026-10-25, v3.4.0, bb2025, behaviour): bb2025 StepDwarfenWisdom (Josef Bugman re-setup): eligible players not chosen for re-setup, which were deactivated to lock them in place, are reactivated before the kick-off, so kick-off events such as Charge treat them as unmoved. StepDwarfenWisdom is not in 3.2.0; the inducement itself is K19, introduced by an earlier commit.

### leader / team captain re-roll (6)

- n90 `581341a53` 2026-06-16 (master 2026-06-21, v3.3.0, bb2025, behaviour) **[K5]**: bb2025 StepMasterChef.setLeaders: only Leaders whose coordinate is on the pitch (not box) at start of half are registered, so Leader team re-roll is only granted if Leader was on pitch at half start
- n71 `5f87cd7f6` 2026-05-22 (master 2026-07-07, v3.2.3, bb2025, behaviour) **[K10]**: bb2025 RollMechanic.useTeamReRoll: when Team Captain saves the re-roll the Leader re-roll is not marked USED
- n76 `87b9fb036` 2026-05-22 (master 2026-07-07, v3.2.3, bb2025, behaviour) **[K10,K11?,D15?]**: bb2025 RollMechanic.useTeamReRoll: the re-roll source the coach selected (Brilliant Coaching / Pump Up / Star of the Show / Leader) is the one consumed and reported, falling back to special one-drive -> Leader -> TEAM_RE_ROLL; report always names the used source; Leader marked USED only if not saved by Team Captain
- n155 `ea244a6d7` 2026-07-19 (master 2026-07-19, v3.3.0, bb2025, behaviour) **[D1,K5?]**: bb2025 StepMasterChef: Leaders with unused Leader skill are marked used (playerMarkSkillUsed) at half start, then only on-pitch ones registered; Player.markUsed(ISkillProperty) added
- n317 `a7f1bfe9a` 2026-10-30 (master 2026-10-30, v3.4.0, bb2025, behaviour): bb2025 RollMechanic: PASS_BLOCK no longer prohibits team re-rolls; TRR/single-use/mascot availability, consumption, Team Captain and mascot reports use the thrower's (non-playing) team during PASS_BLOCK, so the active team's players can re-roll during a pass block (previously no team re-roll at all in PASS_BLOCK)
- n397 `5f36d8db7` 2026-12-09 (master 2026-12-09, v3.6.0, bb2025, behaviour) **[K10?]**: bb2025 RollMechanic: Team Captain no longer rolls a d6 to save team re-rolls or mascot (die removed); canSaveReRolls renamed includesProWithoutAdvancement (advancement counting only); makes the K10 Team Captain/Leader interaction moot after 2026-12-09

### diving tackle (5)

- n106 `95f4deee4` 2026-06-24 (master 2026-07-08, v3.3.0, bb2025, behaviour): bb2025 StepMoveDodge: when the pre-Diving-Tackle re-roll (dtRerollAsked) fails to be used (e.g. Loner/Pro fails) the original successful dodge stands and DT is decided next, instead of failing the dodge outright
- n258 `0ecef1a05` 2026-10-10 (master 2026-10-23, v3.4.0, bb2025, behaviour): bb2025 StepJump.checkDivingTackle: after a successful jump the opposing coach always gets the DIVING_TACKLE player-choice dialog when there is an eligible tackler, even when DT cannot trip the jumper. Before, the server sent a WOULD_NOT_HELP report and showed no dialog. The rescue dialog ("Diving Tackle can make this jump fail") comes first, only when DT would trip the jumper; the after-roll ignore-modifier skill gets its own dialog in that path.
- n264 `f728404b6` 2026-10-13 (master 2026-10-23, v3.4.0, bb2025, behaviour): bb2025 StepJump: on a failed jump, the rescue options/combinations include the modifier of a Diving Tackle that is not yet declared (new DivingTackleModifierService), with an explanation message. This changes which modifier options the reRollModifierChoice dialog offers.
- n269 `3dd1b7256` 2026-10-21 (master 2026-10-23, v3.4.0, bb2025, behaviour): bb2025 StepMoveDodge.offerRescue: the rescue options/combinations include the modifier of a Diving Tackle that could still be declared (DivingTackleModifierService.dodgeModifiers), with an explanation message. The "player choice skip" part of the subject is not in the server/common diff (client).
- n405 `7cea3b6aa` 2026-12-09 (master 2026-12-12, v3.6.0, common, behaviour): UtilPlayer.findEligibleDivingTacklers excludes pinned (chomped or rooted) players

### inducements (5)

- n82 `dd87f2817` 2026-06-09 (master 2026-06-09, v3.3.0, bb2025, behaviour) **[K19]**: Merge of PR #251 (Infamous Staff Josef Bugman): carries no own changes, but brings the branch to master: bb2025 StepBuyInducements swaps Bugman for Bugman's XXXXXX (KO recovery bonus) + Dwarfen Wisdom inducement, new kickoff StepDwarfenWisdom (re-set up D3 players, roll report), StepEndTurn changes, Dwarfen Grit skill
- n53 `b7f707453` 2026-05-02 (master 2026-06-13, v3.2.3, bb2025/common, game-option): bb2025 StepBuyInducements: underdog treasury allowance (MAX_UNDERDOG_ALLOWANCE) becomes 0 when the new option is off; default keeps old behaviour
- n211 `dfb059cf3` 2026-08-28 (master 2026-08-28, v3.4.0, bb2025, behaviour): bb2025 StepBuyInducements: with USE_PREDEFINED_INDUCEMENTS the inducement gold fields default to 0 and used gold = cost of the predefined set (NPE fix; only that option path)
- n296 `1f850a9cb` 2026-10-26 (master 2026-12-05, v3.4.0, bb2025, behaviour): New bb2025 inducement Bretonnian Pastries (0-1, 15k). In StepApothecary/StepApothecaryMultiple, after the apothecary is declined or unavailable, a Knocked Out player's team gets a useInducement dialog. If used: ReportInducement, then D6, and 2+ moves the player to Reserves instead of KO. It is never offered if the apothecary treated the player. Only KO, not casualties, so not an explanation of K12.
- n336 `975982fa7` 2026-11-09 (master 2026-12-05, v3.4.0, common, behaviour): Bretonnian Pastries no longer purchasable unless the game options set a maximum above 0

### prayers (5)

- n16 `44a4a49ff` 2026-04-01 (master 2026-04-01, v3.2.0, bb2025, behaviour): bb2025 prayer 8 Blessing of Nuffle: Pro now goes to one random player (RandomSelectionPrayerHandler, 1 player) instead of a coach-chosen player (PlayerChoiceMode dialog); ALSO leaves a debug hard-coded prayer roll 8 in StepPrayers (removed by #24) - every bb2025 prayer was 8 in between
- n24 `c94dc4f2b` 2026-04-04 (master 2026-04-04, v3.2.2, bb2025, behaviour): Removes the hard-coded prayer roll 8 added in #16 (restores random bb2025 prayers)
- n284 `5a4bee139` 2026-10-25 (master 2026-10-25, v3.4.0, bb2025, game-option): bb2025 StepPrayers: when INDUCEMENT_PRAYERS_COST is 0, no additional underdog prayers are granted instead of a division by zero.
- n287 `5ba9f662b` 2026-10-25 (master 2026-10-25, v3.4.0, bb2020, game-option): bb2020 StepPrayers: INDUCEMENT_PRAYERS_COST 0 means 0 prayers instead of a division by zero.
- n343 `73a2da642` 2026-11-14 (master 2026-11-14, v3.4.0, bb2025, behaviour): bb2025 ThrowARock generator: no longer pushes its own APOTHECARY + CATCH_SCATTER_THROW_IN (surrounding inducement sequence has them), so the Throw a Rock injury is applied/counted once

### regeneration (5)

- n1 `50459b214` 2026-03-21 (master 2026-04-01, v3.1.3, bb2025, behaviour): bb2025 StepApothecary: handles CLIENT_USE_SKILL for Thinking Man's Troll (canRerollSingleDieOncePerPeriod) to re-roll a failed Regeneration; CLIENT_USE_RE_ROLL for REGENERATION now accepts any re-roll source (was TEAM_RE_ROLL only) via new rerollRegen()
- n2 `0adeece84` 2026-03-21 (master 2026-04-01, v3.1.3, bb2025, behaviour): bb2025 StepApothecaryMultiple: same as #1 for multi-block apothecary - TMT skill use re-rolls the matching failed regen, any ReRollSource accepted for CLIENT_USE_RE_ROLL REGENERATION
- n11 `063cfd3bb` 2026-03-22 (master 2026-04-01, v3.2.0, bb2025/common, behaviour): bb2025 StepApothecaryMultiple: with no regeneration inducement the failed-regen dialog is now offered whenever findReRollOptions(REGENERATION) can actually re-roll (mascot/TRR/Pro/TMT...), not only when a TRR is available; dialog carries per-player reRollOptions instead of inducementType
- n12 `a2a84ca4d` 2026-03-25 (master 2026-04-01, v3.2.0, bb2025, behaviour): bb2025 StepApothecaryMultiple: new command path re-rolls regen for the chosen target with the chosen source; null target/source = decline all
- n15 `34a656a7e` 2026-04-01 (master 2026-04-01, v3.2.0, bb2025, behaviour): bb2025 RollMechanic: REGENERATION added to passiveReRollActions so Pro is never offered for a Regeneration re-roll (workaround for double self-cas regen)

### chomp (4)

- n406 `268a985bb` 2026-12-09 (master 2026-12-12, v3.6.0, bb2025, behaviour): bb2025 Trickster and new bb2025 StepFirstMoveFuriousOutburst release all chomps the player is involved in (FieldModel.releaseAllChomps, ReportChompRemoved); mixed StepFirstMoveFuriousOutburst becomes bb2020 only (unchanged)
- n413 `3e260320d` 2026-12-11 (master 2026-12-12, v3.6.0, bb2025, behaviour): bb2025 StepTrickster/StepBlockRollMultiple: stored OLD_DEFENDER_STATE no longer restores a chomp released by Trickster (pushback no longer prevented)
- n415 `495f156ae` 2026-12-12 (master 2026-12-12, v3.7.0, bb2025, behaviour): bb2025 StepChomp drops the !isStandingUp check so a player that stood up (no roll / Jump Up) may chomp (refined by 417)
- n417 `ec2a9d6e8` 2026-12-12 (master 2026-12-12, v3.7.0, bb2025, behaviour): bb2025 StepChomp: a player that stood up may chomp only during a blitz (net vs snapshot: standing-up blitzer can now chomp)

### getting even (4)

- n144 `c090a6396` 2026-07-18 (master 2026-07-18, v3.3.0, bb2025, behaviour) **[K17]**: bb2025 StepGettingEven: no Getting Even roll for Star players
- n145 `484de8a27` 2026-07-18 (master 2026-07-18, v3.3.0, bb2025/common, game-option): bb2025 StepApothecary/StepApothecaryMultiple skip Getting Even when DISABLE_GETTING_EVEN set
- n148 `ee5cf6c52` 2026-07-18 (master 2026-07-18, v3.3.0, bb2025/common, game-option): Option inverted; default keeps Getting Even on
- n159 `c512d46f4` 2026-07-20 (master 2026-07-20, v3.3.0, bb2025, behaviour) **[K17]**: bb2025 StepGettingEven: also skipped for Mercenaries and Infamous Staff

### skill: taunt (4)

- n70 `bf8e33160` 2026-05-22 (master 2026-06-19, v3.2.3, bb2025, behaviour): bb2025 StepFollowup: Taunt (forceOpponentToFollowUp) only if usable for the defender's pre-block state (superseded by #72/#78)
- n72 `76e63e18a` 2026-05-22 (master 2026-06-19, v3.2.3, bb2025, behaviour): Taunt gated: no Taunt dialog if the defender (pre-block state) is not standing or is distracted (superseded by #78)
- n78 `c3c495221` 2026-05-22 (master 2026-06-19, v3.2.3, bb2025, behaviour): Taunt check uses the defender's current state (standing and not distracted) instead of the pre-block state
- n184 `f441545ba` 2026-08-01 (master 2026-08-02, v3.3.1, bb2025, behaviour): bb2025 StepFollowup: forceOpponentToFollowUp (Taunt) no longer requires the defender to be standing (only not distracted), so the Taunt skill-use dialog is asked also when the defender was knocked down

### swoop / bullseye (4)

- n398 `3d4a1f1db` 2026-12-09 (master 2026-12-09, v3.6.0, bb2025, behaviour): bb2025 Bullseye: one TTM scatter may be re-rolled (skill-use dialog after each scatter, StepInitScatterPlayer rolls scatters one by one); superb throw scatters 2 instead of landing in target (old skip-scatter dialog in ThrowTeamMateBehaviour removed)
- n400 `b0a3bc4e6` 2026-12-09 (master 2026-12-09, v3.6.0, bb2025, behaviour): bb2025 StepInitScatterPlayer: reduced (2) scatter on superb throw is optional, skill-use dialog before the first scatter
- n401 `47f9fcbb4` 2026-12-09 (master 2026-12-09, v3.6.0, bb2025, behaviour): bb2025 StepSwoop: on a superb throw Swoop and Bullseye reduced scatter asked in one dialog; choosing Bullseye publishes USING_BULLSEYE
- n404 `93d2af347` 2026-12-09 (master 2026-12-09, v3.6.0, bb2025, behaviour): bb2025 Bullseye scatter re-roll dialog without Never-use; coach asked for each scatter while the re-roll is unused

### concession (3)

- n136 `5318035de` 2026-07-08 (master 2026-07-18, v3.3.0, bb2025, behaviour): bb2025 concession: StepInitEndGame publishes awarded touchdowns (2 - winner score); new StepAssignTouchdowns asks winner to pick player(s) for each awarded TD (admin mode random), clears conceding team touchdowns
- n157 `d0c1610be` 2026-07-19 (master 2026-07-19, v3.3.0, bb2025, behaviour): bb2025 StepInitEndGame.adjustScore: all SPP-relevant player results of the conceding team cleared (touchdowns, casualties, completions, MVP, etc.) -> extra model changes
- n175 `85d65415b` 2026-07-28 (master 2026-07-28, v3.3.0, bb2025, behaviour) **[K4?]**: bb2025 StepPlayerLoss: 3+ advancement count now via SkillMechanic.countAdvancements (skillInfos with Category.PLAYER, Team Captain/Pro offset) instead of getSkills() minus position skills; changes which players roll rollPlayerLoss on illegal concession

### crowd push (3)

- n147 `c82018424` 2026-07-18 (master 2026-07-18, v3.3.0, bb2020/bb2025, behaviour): Turnover when acting-team player leaves pitch: StepPushback (own team pushed out without ball), mixed StepMoveBallAndChain (B&C into crowd), mixed StepTrapDoor (no ball needed), TtmToCrowdHandler (thrown player into crowd); bb2020 part reverted by n=150
- n150 `58e232d7b` 2026-07-18 (master 2026-07-18, v3.3.0, bb2020/bb2025, behaviour): Restricts n=147 to BB2025: bb2020 StepPushback/B&C/trap door/TTM-to-crowd back to old turnover rules; new bb2025 StepMoveBallAndChain/StepTrapDoor subclasses and bb2025 StepInitScatterPlayer keep the turnover
- n219 `dc7135988` 2026-09-03 (master 2026-09-04, v3.4.0, common, behaviour): InjuryTypeCrowd (all editions): attacker injury modifiers (e.g. Mighty Blow) no longer applied to crowd-push injury rolls (attacker passed as null to findInjuryModifiers)

### dodge on stumble (3)

- n326 `fa3406ca3` 2026-11-01 (master 2026-11-12, v3.4.0, bb2025, behaviour) **[dodgeBlockAlways]**: bb2025 StepBlockDodge + AbstractDodgingBehaviour split from mixed: whether the defender is asked to use Dodge/Watch Out! on a Stumble follows the defending coach's setting, default Always, so the server asks on every Stumble (snapshot asked only on a critical push: chain push, sideline/endzone, over LoS); Situational/WideZone keep the critical-push test; bb2020 unchanged
- n337 `a8758a311` 2026-11-11 (master 2026-11-12, v3.4.0, bb2025/common, behaviour): bb2025 DodgeBlockChoiceService: Wide Zone mode treats the 4 columns nearest each end zone as critical (Situational keeps the end-zone column); only for coaches with those non-default settings
- n338 `a43be1b60` 2026-11-12 (master 2026-11-12, v3.4.0, bb2025/bb2020, behaviour) **[dodgeBlockAlways?]**: bb2025 DodgeBlockChoiceService: a missing setting now counts as Situational (was Always); bb2025 StepMoveBallAndChain: no Whirling Dervish re-roll prompt when the coach has no reRollBallAndChain setting (was ask); same B&C change in bb2020 reverted by 339

### kickoff (3)

- n22 `e571c04ed` 2026-04-03 (master 2026-04-03, v3.2.1, common, behaviour) **[T4?]**: StepTouchback (all editions): ball given to a coordinate without a player no longer publishes CATCH_KICKOFF scatter; turn mode set to REGULAR (was KICKOFF) when the touchback ball is placed -> different gameSetTurnMode model changes at touchback
- n168 `8f648efa4` 2026-07-25 (master 2026-07-25, v3.3.0, bb2025, behaviour) **[T4?]**: StepTouchback split: bb2025 copy sets TurnMode.KICKOFF (not REGULAR) after the touchback ball is placed so the defensive team keeps Cheering Fans assists until the kickoff sequence ends; bb2016/bb2020 copy unchanged (REGULAR)
- n320 `462645d09` 2026-10-31 (master 2026-10-31, v3.4.0, bb2025, behaviour): bb2025 StepApplyKickoffResult Dodgy Snack: always calls UtilServerGame.updatePlayerStateDependentProperties and updatePlayerMarkings after the rolls (markings were only updated when an enhancement was added); model-change sequence only, no dice change

### stalling (3)

- n23 `58555bf7e` 2026-04-03 (master 2026-04-03, v3.2.1, bb2025, behaviour) **[D6]**: bb2025 StepStallingPlayer: "did not stall after all" reported only when the player was flagged stalling (isStalling) and then got rid / scored; resetStalling moved after the check
- n126 `79a862196` 2026-06-28 (master 2026-07-06, v3.3.0, bb2025, behaviour) **[T4?]**: InjuryTypeThrowARockStalling modification-aware; bb2025 StallingExtension uses DropPlayerContext and EndPlayerAction/EndTurn sequences add HANDLE_DROP_PLAYER_CONTEXT after STEADY_FOOTING
- n371 `e2c702e68` 2026-11-25 (master 2026-11-25, v3.4.1, bb2025, behaviour): bb2025 EndPlayerAction/EndTurn sequences: STEADY_FOOTING after stalling rock gets REVERT_END_TURN=false so a saved stalling player no longer overwrites END_TURN/END_PLAYER_ACTION (fixes stuck game after pass); superseded by 395

### throw team-mate (3)

- n101 `108f0c3f4` 2026-06-21 (master 2026-06-21, v3.3.0, bb2025, behaviour): bb2025 StepEndThrowTeamMate cast the Move generator to bb2020.Move (ClassCastException when a Blood Lust thrower moves on after TTM); now base Move; RadingParty->RaidingParty rename (refactor)
- n164 `9dbc01c1f` 2026-07-23 (master 2026-07-23, v3.3.0, bb2025, behaviour): bb2025 StepRightStuff: thrown player out of bounds / down a trapdoor now always publishes END_TURN=true (was = thrownPlayerHasBall); StepInitScatterPlayer no longer publishes END_TURN itself for crowd landing (de-duplication)
- n166 `88a18c1c8` 2026-07-24 (master 2026-07-24, v3.3.0, bb2025, behaviour): bb2025 TtmMechanic.canThrow: removed the ST>=5 requirement for the TTM action (Player.hasUsableSkillProperty(prop, game) overload removed, unused)

### ball and chain (2)

- n177 `2b9c0a9ee` 2026-07-31 (master 2026-08-06, v3.4.0, bb2025/common, behaviour) **[K3]**: InjuryTypeBallAndChain (all editions): injury roll HARD-CODED to {5,5} (diceRoller.rollInjury() commented out, still so at upstream HEAD) -> no injury dice rolled for B&C knockdowns; bb2025 StepApplyKickoffResult pitch invasion: stunned players get APOTHECARY+CONSUME_PARAMETER steps pushed with the right team's ApothecaryMode (was always HOME); bb2025 StepApothecary DO_REQUEST with no apothecary left falls through to DO_NOT_USE (no dialog)
- n339 `2a91b9486` 2026-11-12 (master 2026-11-12, v3.4.0, bb2020, behaviour): bb2020 StepMoveBallAndChain: reverts 338, asks for the re-roll again when no setting is present; net zero vs 337

### chainsaw (2)

- n163 `aacc69585` 2026-07-22 (master 2026-07-22, v3.3.0, bb2025, behaviour): bb2025 StepBlockChainsaw + new bb2025 StepFoulChainsaw: kickback DropPlayerContext requiresArmourBreak true->false, so the chainsaw user is always knocked down on kickback even if armour holds (bb2020 StepFoulChainsaw only moved mixed->bb2020, unchanged)
- n222 `6cdddc1c0` 2026-09-04 (master 2026-09-04, v3.4.0, bb2025, behaviour): bb2025 StepDropFallingPlayers: attacker falling on a failed block vs a Chainsaw defender uses InjuryTypeBlock(REGULAR, allowAttackerChainsaw=false) -> defender's Chainsaw armour modifier no longer applied

### foul (2)

- n33 `421834c89` 2026-04-17 (master 2026-04-17, v3.2.3, bb2025, behaviour) **[K1?]**: bb2025 StepEndFouling uses the bb2025 Move generator (was bb2020 Move) for move-on after a foul; NOTE: per docs/UPSTREAM_MERGE.md this commit is already taken early into our snapshot
- n69 `c7d5669ea` 2026-05-22 (master 2026-06-19, v3.2.3, bb2025, behaviour): bb2025 StepEndFouling clears game.defenderId at the end of a foul (gameSetDefenderId null model change; no stale defender context afterwards)

### foul appearance (2)

- n156 `ef74589d0` 2026-07-19 (master 2026-07-19, v3.3.0, bb2025, behaviour): bb2025 Block sequence: JUMP_UP moved before FOUL_APPEARANCE, STAND_UP step removed; FoulAppearanceBehaviour failure no longer knocks a standing-up player back prone
- n206 `9519cdc3f` 2026-08-21 (master 2026-08-23, v3.4.0, bb2025, behaviour) **[K1?]**: bb2025 StepEndMoving: game.setDefenderId(null) at the end of every move so a stale defender (e.g. from Shadowing) does not trigger a Foul Appearance roll in the following sequence

### interception (2)

- n207 `c44abb0d5` 2026-08-23 (master 2026-08-23, v3.4.0, bb2025, behaviour): new bb2025 Stunty (mixed copy now BB2020 only) without passesAreInterceptedEasier: passes by Stunty players no longer get the easier-interception modifier in bb2025
- n249 `26f0b80dd` 2026-10-06 (master 2026-10-23, v3.4.0, bb2025/common, behaviour) **[D3]**: bb2025 StepIntercept: failed interception keeps the die; skill re-roll (Catch etc.) auto-used only when no Consummate Professional option; otherwise team re-roll/skill re-roll + CP offered via reRollModifierChoice dialog (replaces reRollProperties); easy intercept gets no modifier options

### josef bugman (2)

- n56 `358f20146` 2026-05-05 (master 2026-06-09, v3.2.3, bb2025/common, behaviour): Josef Bugman becomes a purchasable bb2025 staff inducement (100k, max 1); StepBuyInducements no longer auto-adds Bugman's XXXXXX for teams with a canReRollOnesOnKORecovery player; REROLL_ONES_ON_KOS dropped from explicitly selected inducements
- n57 `f25ace7e0` 2026-05-06 (master 2026-06-09, v3.2.3, bb2025, behaviour): bb2025 StepEndTurn KO recovery: no more re-roll of a 1 (REROLL_ONES_ON_KOS); instead the ADD_TO_KO_RECOVERY inducement value is added to the recovery modifier with the Bloodweiser keg

### move squares (2)

- n263 `2934cf180` 2026-10-11 (master 2026-10-23, v3.4.0, bb2025/common, behaviour): bb2025 move-square preview (JumpModifierFactory undeclared path and AgilityMechanic.minimumRollDodgePreview) counts only optional modifier skills usable every turn (REGULAR/ONCE_PER_TURN). This changes the minimumRollDodge values of the move squares the server sends. Adds SkillUsageType.isUsableEveryTurn. The DT-in-preview logic (cf. K20) already existed before this commit.
- n341 `e5bfba150` 2026-11-12 (master 2026-11-12, v3.4.0, bb2025, behaviour) **[D11?]**: bb2025 StepInitMoving: recomputes move squares (UtilServerPlayerMove.updateMoveSquares) for the actual position before each move step and ends the move if the target has no move square (rejects extra rushes from modified clients); extra move-square model changes per step

### negatraits (2)

- n26 `8d971ca81` 2026-04-06 (master 2026-04-06, v3.2.3, bb2025, behaviour) **[D8]**: bb2025 AnimalSavagery/BoneHead/ReallyStupid behaviours: a player failing while standing up is set PRONE with the CONFUSED bit (was prone without confused)
- n347 `219e85348` 2026-11-19 (master 2026-11-19, v3.4.0, bb2025, behaviour): bb2025 ReallyStupidBehaviour: adjacent Distracted team-mates no longer give the +2 helper bonus

### punt (2)

- n31 `cd255e12b` 2026-04-15 (master 2026-04-15, v3.2.3, bb2025, behaviour): bb2025 StepPuntDirection/StepPuntDistance always set FieldModel outOfBounds (false when in bounds) so a re-rolled punt that lands in bounds is not still treated as out of bounds
- n169 `5e31bd67d` 2026-07-25 (master 2026-07-25, v3.3.0, bb2025, behaviour): bb2025 StepCatchScatterThrowIn publishes new BALL_OUT_OF_BOUNDS when a scatter leaves the field (throw-in); bb2025 StepEndPunt treats it as END_TURN, so a punt going out of bounds is a turnover

### secure the ball (2)

- n368 `658695091` 2026-11-22 (master 2026-11-22, v3.5.0, bb2025, behaviour): bb2025 StepPickUp: failed Secure the Ball roll asks re-roll via ReRollService ignoring all of the player's skills (no Sure Hands offer); team re-roll etc. still offered
- n369 `ab1d426db` 2026-11-22 (master 2026-11-22, v3.5.0, bb2025, behaviour): bb2025 StepPickUp Secure the Ball re-roll prompt ignores only Sure Hands (new property canRerollPickUp on common SureHands) instead of all skills

### sidestep/grab (2)

- n74 `53edd9e15` 2026-05-22 (master 2026-06-19, v3.2.3, bb2025/common, behaviour) **[K8]**: bb2025 GrabBehaviour/SidestepBehaviour: by default Grab is not used in a Blitz and does not cancel Sidestep (defender gets the Sidestep dialog); new option true restores old behaviour - default changes behaviour
- n396 `e707f646b` 2026-12-09 (master 2026-12-09, v3.6.0, bb2025, behaviour) **[K8]**: GameOptionFactory default flipped: Grab cancels Sidestep on a Blitz again (Nov 2026 FAQ); reverses K8 for games after 2026-12-09 (replay-era server had default false = K8)

### skill: lone fouler (2)

- n289 `cba4c422f` 2026-10-25 (master 2026-10-27, v3.4.0, bb2025, behaviour): bb2025 LoneFoulerModification (largely reverted by 292): Lone Fouler is usable regardless of assists, the re-roll is evaluated without foul assists, and it is also offered when armour breaks on a double or when ending the turn would trigger a stalling roll.
- n292 `97d96e790` 2026-10-25 (master 2026-10-27, v3.4.0, bb2025, behaviour): bb2025 LoneFoulerModification: the no-assists requirement is back (any offensive or defensive foul assist makes it unavailable), and assist stripping is dropped. Net change against before 289: Lone Fouler is also offered when the armour breaks on a double (sending-off risk) or when the end of turn would trigger a stalling roll, not only on unbroken armour. It is skipped when foulBreaksArmourWithoutRoll is active or there is no armour roll.

### skill: tentacles (2)

- n18 `0b530bc1d` 2026-04-02 (master 2026-04-02, v3.2.0, bb2025, behaviour): bb2025 TentaclesBehaviour publishes SKIP=true when the mover is held in place; bb2025 StepPickUp skips the pick-up (no pick-up roll) for a player held in place by Tentacles on the ball square
- n199 `4206851c2` 2026-08-08 (master 2026-08-08, v3.4.0, bb2025, behaviour): bb2025 TentaclesBehaviour: when the mover is held in place, END_PLAYER_ACTION=true is published (activation ends instead of continuing)

### skill: trickster (2)

- n393 `15a4fc06e` 2026-12-06 (master 2026-12-12, v3.4.1, bb2025, behaviour): bb2025 Move sequence adds StepTrickster(FOR_GAZE) before HYPNOTIC_GAZE: a gazed Trickster player may move away (skill-use dialog), pick-up steps pushed if placed on bouncing ball
- n410 `3251a6f1f` 2026-12-10 (master 2026-12-12, v3.7.0, bb2025, behaviour): bb2025 Trickster also usable vs Black Ink, "Excuse Me, Are You a Zoat?" (TricksterService pushes StepTrickster before confusion) and Look Into My Eyes (StepTrickster before steal roll); TricksterTrigger replaces FOR_GAZE; pushed pick-up failure goes to own SCATTER_BALL

### steady footing (2)

- n162 `6285f48f7` 2026-07-22 (master 2026-07-22, v3.3.0, bb2025, behaviour): bb2025 StepSteadyFooting: no Steady Footing roll/dialog for a player who is already prone or stunned (fails straight away)
- n395 `d2e1502ec` 2026-12-09 (master 2026-12-09, v3.6.0, bb2025, behaviour) **[T4?]**: bb2025 StepSteadyFooting only during the player's own activation (acting player, not pass block / kick-off return, bomb turns only original bombardier); stalling rock and Throw a Rock bypass Steady Footing (STEADY_FOOTING step removed from EndPlayerAction/EndTurn/ThrowARock) - fewer Steady Footing dialogs/rolls

### turn timer (2)

- n20 `c095b1f71` 2026-04-02 (master 2026-04-02, v3.2.0, common, game-option): New option TIMEOUT_ALLOWED; syncTime only advances turn time when it is enabled (default true, and UtilServerStartGame creates it false but the addOption is commented out) - no change with defaults; rest is formatting
- n21 `4ad6592c1` 2026-04-03 (master 2026-04-03, v3.2.1, common, game-option): syncTime always tracks turn time; TIMEOUT_ALLOWED now only gates setting timeoutPossible=true (no change with default true)

### wizard (2)

- n187 `30400b7fd` 2026-08-02 (master 2026-08-06, v3.3.1, bb2025, behaviour): new bb2025 StepWizard (mixed copy now BB2020 only): Fireball/Lightning also hit prone and stunned players (addToAffectedPlayers no longer filters PRONE/STUNNED)
- n188 `be46e5920` 2026-08-02 (master 2026-08-06, v3.3.1, bb2025, behaviour): bb2025: Lightning spell removed (StepWizard ignores LIGHTNING; Lightning armour/injury modifiers removed from bb2025 ArmorModifiers/InjuryModifiers)

### acting player (1)

- n361 `51de049cf` 2026-11-22 (master 2026-12-02, v3.5.0, common, behaviour): ActingPlayer.hasActedIgnoringNegativeTraits now true when forgone even with no used skills (was only inside the skill predicate); used by SkillMechanic.eligibleForPro (bb2020/bb2025) and StepTreacherous; practically unreachable edge case

### apothecary (1)

- n30 `55ffd9303` 2026-04-14 (master 2026-04-14, v3.2.3, bb2025, behaviour) **[T4?]**: bb2025 StepApothecaryMultiple: all injuryResult.applyTo calls pass updateStats=true (were false) -> game-result stats (casualties/SPP-relevant playerResult changes) now recorded for multi-block injuries; double-attacker-down reserve branch reordered

### argue the call (1)

- n346 `5f95b1d62` 2026-11-18 (master 2026-11-18, v3.4.0, bb2025, behaviour): bb2025 StepEndTurn Argue the Call: coach ban decided on the natural roll (natural 1) instead of the roll modified by Biased Referee

### drop player context (1)

- n119 `b7a07e7f6` 2026-06-27 (master 2026-07-06, v3.3.0, bb2025, behaviour) **[T4?]**: bb2025 StepFallDown publishes DROP_PLAYER_CONTEXT instead of dropping the player itself; HANDLE_DROP_PLAYER_CONTEXT added after FALL_DOWN in Move/BlitzMove/BlitzBlock: failed falls can offer injury-modification skill dialog (Dwarfen Grit), move squares refreshed there, step/model-change order changes

### hatred (1)

- n146 `e2334d816` 2026-07-18 (master 2026-07-18, v3.3.0, bb2025, behaviour) **[K4?]**: Hatred gained by Getting Even no longer counts as advancement: bb2025 SkillMechanic.calculatePlayerLevel and StepPlayerLoss.countAdvancements (concession player-loss eligibility)

### hit and run (1)

- n73 `476352626` 2026-05-22 (master 2026-06-19, v3.2.3, bb2025, behaviour): bb2025 StepEndBlocking: Hit and Run (canMoveAfterBlock) not offered after a Projectile Vomit block

### injury modifier prompt (1)

- n204 `08a7ec97d` 2026-08-09 (master 2026-08-14, v3.4.0, bb2025, behaviour): reverts 203; bb2025 StepHandleDropPlayerContext: skill-use dialog for an attacker-side injury modification is now addressed to injuryContext.fAttackerId (if set) instead of the acting player

### injury reports (1)

- n391 `a23d4af39` 2026-12-04 (master 2026-12-04, v3.6.0, bb2025, behaviour): bb2025 StateMechanic: after a declined injury modification (e.g. Crushing Blow) the post-regeneration report no longer repeats the armour roll (report stream only, no dice)

### pass (1)

- n394 `1c5ceb093` 2026-12-09 (master 2026-12-09, v3.6.0, bb2025, behaviour): bb2025 PassMechanic.evaluatePass: modified result 1 (non-natural) is INACCURATE, only <=0 or natural 1 fumble; PassBehaviour Hail Mary minimumRoll lowered by 1 (report)

### plague ridden (1)

- n158 `2ef664d8c` 2026-07-19 (master 2026-07-19, v3.3.0, bb2025, behaviour): bb2025 InjuryMechanic.canRaiseInfectedPlayers: Plague Ridden only raises when acting action is Block/Blitz/Vicious Vines (PlayerAction.isBlock); isBlockAction renamed isBlockOrSpecialAction elsewhere (refactor)

### projectile vomit (1)

- n77 `778143d60` 2026-05-22 (master 2026-06-19, v3.2.3, bb2025, behaviour) **[K2]**: bb2025 StepEndBlocking: canMoveOn excludes usingVomit - a Projectile Vomit blitz ends the activation (no move-on)

### right stuff (1)

- n248 `9e238e2e1` 2026-10-06 (master 2026-10-23, v3.4.0, bb2025/common, behaviour) **[D3]**: bb2025 StepRightStuff (TTM/KTM landing): failed landing keeps the die; Consummate Professional offered with re-rolls in reRollModifierChoice dialog (replaces reRollProperties ask); Swoop re-roll auto-used only when no modifier option, otherwise listed as reRollSkill in the dialog; FUMBLED_PLAYER_LANDS_SAFELY report only on a fresh roll

### self-inflicted injury (1)

- n99 `bc130db9d` 2026-06-21 (master 2026-06-21, v3.3.0, bb2020/bb2025, behaviour) **[D10]**: bb2025 StepBlockChainsaw kickback, bb2025 StepBreatheFire failure and mixed StepProjectileVomit self-hit now pass the acting player as attacker of his own injury (injury report attackerId set, attacker-side injury modification lookup); bb2020 PV reverted by n=100

### skill: kick-off return (1)

- n213 `fe318e2d8` 2026-08-29 (master 2026-08-29, v3.4.0, bb2025, behaviour): new bb2025 StepKickoffReturn (old COMMON copy now BB2016/BB2020): Kick-off Return players on the line of scrimmage are no longer excluded, only those adjacent to an opponent with tackle zones

### skill: krump and smash (1)

- n203 `1259a1f14` 2026-08-09 (master 2026-08-14, v3.4.0, bb2025, behaviour): bb2025 KrumpAndSmashModification only when acting player is the attacker (not when the opponent blocks); reverted by 204

### skill: master assassin (1)

- n80 `ea3a52167` 2026-05-22 (master 2026-06-08, v3.2.3, common, behaviour): InjuryTypeStab / InjuryTypeStabForSpp call setInjury with the given injuryContext, so a Master Assassin armour re-roll (modified context) applies the injury to the right context instead of the original Stab context

### skill: raiding party (1)

- n91 `dc4326dbf` 2026-06-16 (master 2026-06-21, v3.3.0, bb2025, behaviour): bb2025 StepSelectBlitzTarget: Raiding Party during a blitz cast the generator to bb2020.RaidingParty (ClassCastException); now uses base generator so the skill works in a BB2025 blitz (crash fix)

### trap door (1)

- n152 `ab2a9be87` 2026-07-18 (master 2026-07-18, v3.3.0, bb2020, behaviour): bb2020 StepTrapDoor: acting-team player falling through a trap door causes a turnover even without the ball

### weather mage (1)

- n25 `2a460b85d` 2026-04-06 (master 2026-04-06, v3.2.3, bb2025, behaviour) **[K16]**: Weather Mage: new bb2025 StepWeatherMage sets FieldModel weather directly (no GameState.replaceWeather) and bb2025 StepEndTurn no longer calls restoreWeather, so the mage's weather stays until the next weather-changing kick-off; bb2020 StepWeatherMage unchanged (moved from mixed to bb2020)

## Protocol changes

Every row whose `protocol` column is filled (new or changed net commands, dialog ids / parameters, model-change ids, report ids, game options, inducement types), in master order.

| n | hash | master | kind | protocol |
|---|---|---|---|---|
| 6 | `886021cf1` | 2026-04-01 | protocol | DialogReRollRegenerationMultipleParameter: new field reRollOptions (JsonArrayOption RE_ROLL_OPTIONS "reRollOptions"); inducementType now omitted when null |
| 10 | `6c62238f5` | 2026-04-01 | protocol | DialogReRollRegenerationMultipleParameter: reRollOptions always serialized (empty array when absent) |
| 11 | `063cfd3bb` | 2026-04-01 | behaviour | DialogReRollRegenerationMultipleParameter.reRollOptions becomes List<ReRollOptions> (reRollProperties + skill per player); ReRollOptions moved to ffb-common |
| 12 | `a2a84ca4d` | 2026-04-01 | behaviour | StepApothecaryMultiple handles ClientCommandUseReRollForTarget (CLIENT_USE_RE_ROLL_FOR_TARGET) for REGENERATION |
| 16 | `44a4a49ff` | 2026-04-01 | behaviour | bb2025 Prayer enum BLESSED_STATUE_OF_NUFFLE renamed BLESSING_OF_NUFFLE ("Blessing of Nuffle") |
| 20 | `c095b1f71` | 2026-04-02 | game-option | GameOptionId TIMEOUT_ALLOWED ("timeoutAllowed", default true) |
| 21 | `4ad6592c1` | 2026-04-03 | game-option | GameOptionId TIMEOUT_ALLOWED |
| 36 | `5d6d29003` | 2026-06-06 | protocol | New ModelChangeId TURN_DATA_SET_CHEERING_FANS_BLOCK_ASSIST ("turnDataSetCheeringFansBlockAssist"); TurnData JSON cheeringFansBlockAssist |
| 56 | `358f20146` | 2026-06-09 | behaviour | InducementType "josefBugman" replaces "bugmansXXXXXX"; GameOptionId INDUCEMENT_JOSEF_BUGMAN_COST/MAX; Usage ADD_TO_KO_RECOVERY, RESETUP_D3_PLAYERS |
| 57 | `f25ace7e0` | 2026-06-09 | behaviour | KnockoutRecovery JSON gains bugmansXXXXXXModifier (ReportKnockoutRecovery) |
| 58 | `6de4a3ebb` | 2026-06-09 | behaviour | InducementType "dwarfenWisdom" (Usage RESETUP_D3_PLAYERS); TurnMode DWARFEN_WISDOM; ClientStateId dwarfenWisdom; PlayerChoiceMode DWARFEN_WISDOM; ReportId DWARFEN_WISDOM_ROLL (ReportDwarfenWisdomRoll) |
| 60 | `29be02bbf` | 2026-06-09 | behaviour | InducementType "bugmansXXXXXX" (ADD_TO_KO_RECOVERY) re-added; josefBugman usage ADD_INFAMOUS_STAFF; player-choice dialog by ids with minimum 1 |
| 82 | `dd87f2817` | 2026-06-09 | behaviour | GameOptionId INDUCEMENT_JOSEF_BUGMAN_COST/_MAX; ReportId + ReportDwarfenWisdomRoll; StepId DWARFEN_WISDOM; ClientStateId DWARFEN_WISDOM; PlayerChoiceMode DWARFEN_WISDOM; inducement Usage BUGMAN/ADD_TO_KO_RECOVERY/RESETUP_D3_PLAYERS |
| 54 | `dd6d5323f` | 2026-06-11 | behaviour | New skill DwarfenGrit (bb2025, once per game) |
| 53 | `b7f707453` | 2026-06-13 | game-option | GameOptionId INDUCEMENTS_ALLOW_UNDERDOG_SPENDING ("inducementsAllowUnderdogSpending", default true) |
| 74 | `53edd9e15` | 2026-06-19 | behaviour | GameOptionId GRAB_CANCELS_SIDESTEP_DURING_BLITZ ("grabCancelsSidestepDuringBlitz", default false) |
| 35 | `d066a210b` | 2026-06-21 | client-only | TurnData JSON gains blitzingPlayerId (no ModelChangeId) |
| 98 | `5faae79bd` | 2026-06-21 | client-only | TurnData json field blitzingPlayerId (IJsonOption BLITZING_PLAYER_ID), no ModelChangeId |
| 38 | `aafc98172` | 2026-07-07 | behaviour | New skill IllCarryYou (bb2025, "I'll Carry You", variants pickup/carried); ModelChangeId ACTING_PLAYER_SET_ILL_CARRY_YOU_AVAILABLE; TurnMode PLACE_CARRIED_PLAYER; ClientStateId placeCarriedPlayer; SkillUse ILL_CARRY_YOU; NamedProperty canCarryPartner |
| 39 | `2c1a5625a` | 2026-07-07 | protocol | ModelChangeId renamed to ACTING_PLAYER_SET_STARTED_ADJACENT_TO_PARTNER ("actingPlayerSetStartedAdjacentToPartner"); ActingPlayer JSON startedAdjacentToPartner; skill variant "pickup" -> "carrier" |
| 81 | `f8daae546` | 2026-07-07 | behaviour | GameOptionId CARRIED_PLAYER_BOUNCES_FROM_CARRIER ("carriedPlayerBouncesFromCarrier", default false); generator CarriedPlayerOccupiedSquare renamed CarriedPlayerScatter |
| 95 | `1113e0562` | 2026-07-07 | behaviour | ModelChangeId ACTING_PLAYER_SET_STARTED_ADJACENT_TO_PARTNER(boolean) -> ACTING_PLAYER_SET_STARTED_ADJACENT_TO_PARTNERS (new ModelChangeDataType STRING_ARRAY); PlayerChoiceMode ILL_CARRY_YOU; StepId ILL_CARRY_YOU; SequenceGenerator.Type IllCarryYou |
| 110 | `1fdee7ea4` | 2026-07-07 | protocol | ModelChangeId ACTING_PLAYER_SET_STARTED_ADJACENT_TO_PARTNERS renamed ACTING_PLAYER_SET_INITIAL_ADJACENT_PARTNER_IDS ("actingPlayerSetInitialAdjacentPartnerIds"); ActingPlayer json initialAdjacentPartnerIds |
| 136 | `5318035de` | 2026-07-18 | behaviour | uses existing PlayerChoiceMode ASSIGN_TOUCHDOWN / StepId ASSIGN_TOUCHDOWNS in bb2025 EndGame |
| 145 | `484de8a27` | 2026-07-18 | game-option | GameOptionId DISABLE_GETTING_EVEN (default false) |
| 146 | `e2334d816` | 2026-07-18 | behaviour | NamedProperties doesNotCountAsAdvancement |
| 148 | `ee5cf6c52` | 2026-07-18 | game-option | GameOptionId DISABLE_GETTING_EVEN replaced by ENABLE_GETTING_EVEN (default true) |
| 212 | `c9f8dc6b4` | 2026-08-28 | behaviour | PlayerChoiceMode CATCH |
| 226 | `02ec68aa9` | 2026-10-23 | behaviour | NetCommandId CLIENT_DODGE_MODIFIER_CHOICE (ClientCommandDodgeModifierChoice); DialogId DODGE_MODIFIER_CHOICE (DialogDodgeModifierChoiceParameter with dodgeModifierOptions + reRollProperties + skill); SkillUse ADD_DODGE_MODIFIER |
| 230 | `7b173dbad` | 2026-10-23 | protocol | DialogId DODGE_MODIFIER_CHOICE renamed RE_ROLL_MODIFIER_CHOICE ("reRollModifierChoice"); DialogDodgeModifierChoiceParameter -> DialogReRollModifierChoiceParameter (field dodgeRoll -> roll, json dodgeModifierOptions -> modifierOptions); NetCommandId CLIENT_DODGE_MODIFIER_CHOICE -> CLIENT_RE_ROLL_MODIFIER_CHOICE ("clientReRollModifierChoice"), ClientCommandReRollModifierChoice; DodgeModifierOption -> ModifierChoiceOption |
| 232 | `e53915518` | 2026-10-23 | behaviour | new server class ReRollOptionsService |
| 234 | `d93a19f48` | 2026-10-23 | behaviour | new server ReRollDialogParameterFactory, ReRollModifierChoiceDialogParameterFactory, ReRollPropertiesDialogParameterFactory; ReRollRequest.dialogParameter |
| 235 | `0c6486691` | 2026-10-23 | client-only | DialogReRollModifierChoiceParameter new field modifierCombinations (json "modifierCombinations") |
| 237 | `beeff0090` | 2026-10-23 | behaviour | none |
| 239 | `2717f2c61` | 2026-10-23 | behaviour | SkillUse ADD_AGILITY_MODIFIER ("addAgilityModifier"); pickup now answers CLIENT_RE_ROLL_MODIFIER_CHOICE |
| 241 | `b8da8b8b3` | 2026-10-23 | behaviour | JumpUpModifier optional flag; ConsummateProfessional JumpUpModifier |
| 248 | `9e238e2e1` | 2026-10-23 | behaviour | RightStuffModifier optional flag; ConsummateProfessional RightStuffModifier |
| 249 | `26f0b80dd` | 2026-10-23 | behaviour | InterceptionModifier optional flag; ConsummateProfessional InterceptionModifier |
| 250 | `6124c73a1` | 2026-10-23 | behaviour | JumpModifier optional flag; new bb2025 JumpModifierFactory/JumpModifierCollection (bb2020 ones moved from mixed, unchanged) |
| 251 | `e8f51dc98` | 2026-10-23 | behaviour | CatchModifier optional flag; ConsummateProfessional CatchModifier |
| 255 | `1a9a8aba5` | 2026-10-23 | behaviour | DialogSkillUseParameter new field messages (json "messageArray"); AgilityMechanic.minimumRollJumpPreview |
| 258 | `0ecef1a05` | 2026-10-23 | behaviour | DialogPlayerChoiceParameter(DIVING_TACKLE) now carries a description string |
| 262 | `fd2b24a5c` | 2026-10-23 | behaviour | Swift As The Breeze moves from DialogSkillUse into a reRollModifierChoice option |
| 281 | `43a845f6c` | 2026-10-24 | behaviour | New TurnMode DUMP_OFF_PASS_BLOCK ("dumpOffPassBlock", seen in gameSetTurnMode) |
| 284 | `5a4bee139` | 2026-10-25 | game-option | existing GameOptionId INDUCEMENT_PRAYERS_COST |
| 287 | `5ba9f662b` | 2026-10-25 | game-option | existing GameOptionId INDUCEMENT_PRAYERS_COST |
| 268 | `aa579730e` | 2026-10-27 | protocol | ClientCommandApothecaryChoice: playerId/playerState/seriousInjury/oldPlayerState replaced by boolean choiceNewInjury (IJsonOption choiceNewInjury) |
| 290 | `5627c5353` | 2026-10-27 | protocol | ClientCommandJoin and ClientCommandJoinReplay gain protocolVersion, clientName, clientVersion (IJsonOption protocolVersion, clientName) |
| 293 | `a02ae611c` | 2026-10-27 | protocol | ClientCommandApothecaryChoice gets playerId back (playerId + choiceNewInjury) |
| 321 | `666d08759` | 2026-11-04 | behaviour | ReRollProperty LEADER (+ per-source BRILLIANT_COACHING/PUMP_UP_THE_CROWD/SHOW_STAR properties now listed explicitly); DialogId RE_ROLL_FALLBACK; new ReRollSources Mascot/Pro/Pro Mascot x Brilliant Coaching/Pump up the Crowd/Star of the Show; ClientCommandUseProReRollForBlock.reRollSource |
| 322 | `5ef01d4d1` | 2026-11-04 | protocol | ReRollProperty SINGLE_USE replaces BRILLIANT_COACHING/PUMP_UP_THE_CROWD/SHOW_STAR; ReRollSources SINGLE_USE_RE_ROLL ("Single Use ReRoll"), MASCOT_SINGLE_USE, PRO_SINGLE_USE, PRO_MASCOT_SINGLE_USE replace the per-type combos from 321 |
| 324 | `e9f17d18a` | 2026-11-04 | behaviour | ReRollSources (no new ids) |
| 325 | `b6fedf466` | 2026-11-04 | behaviour | ReRollProperty SINGLE_USE renamed DRIVE_BONUS; ReRollSources DRIVE_BONUS_RE_ROLL ("Drive Bonus ReRoll"), MASCOT_DRIVE_BONUS, PRO_DRIVE_BONUS, PRO_MASCOT_DRIVE_BONUS |
| 328 | `d0bd0f579` | 2026-11-04 | protocol | DialogReRollForTargetsParameter gains reRollProperties (moved to a new dialog in 329) |
| 329 | `4f32a2865` | 2026-11-04 | protocol | DialogId RE_ROLL_FOR_TARGETS_PROPERTIES + DialogReRollForTargetsPropertiesParameter (reRollProperties) |
| 326 | `fa3406ca3` | 2026-11-12 | behaviour | NetCommandId CLIENT_GAMEPLAY_SETTINGS + ClientCommandGameplaySettings (removed again in 327); CommonProperty SETTING_DODGE_BLOCK (setting.dodgeBlock) with values dodgeBlockAlways/dodgeBlockWideZone/dodgeBlockSituational/dodgeBlockNever; Dodge/Watch Out DialogSkillUseParameter carries defaultValueKey setting.dodgeBlock=dodgeBlockAlways |
| 327 | `6a4f0c052` | 2026-11-12 | protocol | NetCommandId CLIENT_GAMEPLAY_SETTINGS removed; SETTING_DODGE_BLOCK always stored remotely, mirrored into GameState via existing CLIENT_USER_SETTINGS and at join (UtilServerStartGame) |
| 332 | `0dfc73f96` | 2026-11-12 | client-only | DialogId SKILL_SETTINGS |
| 337 | `a8758a311` | 2026-11-12 | behaviour | FieldCoordinateBounds ENDZONE_HOME_WIDE_ZONE/ENDZONE_AWAY_WIDE_ZONE |
| 340 | `a63841023` | 2026-11-12 | refactor | DialogId (RE_ROLL_FALLBACK + SKILL_SETTINGS conflict resolved) |
| 344 | `1c7a152b2` | 2026-11-15 | data | SeriousInjury BROKEN_SHOULDER added (DISLOCATED_SHOULDER kept as legacy) |
| 350 | `ef7d6ddc8` | 2026-11-22 | behaviour | CatchScatterThrowInMode CATCH_MISSED_BOMB |
| 351 | `d97d0232f` | 2026-12-02 | behaviour | PlayerAction SQUIG_RAGE; PlayerChoiceMode SQUIG_RAGE; ReportId SQUIG_RAGE (ReportSquigRage); ApothecaryMode SQUIG_RAGE; ReRolledActions SQUIG_RAGE; StepId SQUIG_RAGE/END_SQUIG_RAGE; skill SquigRage |
| 358 | `5bb6fd95e` | 2026-12-02 | behaviour | ModelChangeId ACTING_PLAYER_SET_AWAITING_ACTION_DECLARATION; ActingPlayer JSON field awaitingActionDeclaration |
| 366 | `846e1a8c0` | 2026-12-02 | behaviour | CLIENT_ACTING_PLAYER with playerAction SQUIG_RAGE for the acting player now means withdraw declared action |
| 296 | `1f850a9cb` | 2026-12-05 | behaviour | New InducementType bretonnianPastries (Usage KNOCKOUT_RESERVE); GameOptionId INDUCEMENT_BRETONNIAN_PASTRIES_COST (15000) / _MAX (1); ReportId BRETONNIAN_PASTRIES_ROLL (ReportBretonnianPastriesRoll); ApothecaryStatus WAIT_FOR_PASTRIES_USE/USE_PASTRIES/DO_NOT_USE_PASTRIES; useInducement dialog with playerId |
| 336 | `975982fa7` | 2026-12-05 | behaviour | GameOptionId INDUCEMENT_BRETONNIAN_PASTRIES_MAX default 1 -> 0 |
| 379 | `bb2cce8a6` | 2026-12-05 | refactor | ReportId SQUIG_RAGE + BRETONNIAN_PASTRIES_ROLL both kept |
| 381 | `852ed6dec` | 2026-12-05 | behaviour | DialogUseApothecaryParameter + InjuryDescription new field inducementType (knockoutReserveInducement); pastries no longer via DialogUseInducement |
| 389 | `40bd49f83` | 2026-12-05 | game-option | GameOptionId INDUCEMENT_BRETONNIAN_PASTRIES_MAX set to 5 |
| 392 | `cbfdf0060` | 2026-12-05 | protocol | JsonStringListMapOption deserializes to modifiable lists, empty -> [] instead of null (FieldModel chomps) |
| 396 | `e707f646b` | 2026-12-09 | behaviour | GameOptionId GRAB_CANCELS_SIDESTEP_DURING_BLITZ default false -> true |
| 397 | `5f36d8db7` | 2026-12-09 | behaviour | ReportTeamCaptainRoll no longer created |
| 398 | `3d4a1f1db` | 2026-12-09 | behaviour | SkillUse BULLSEYE obsolete; StepParameterKey USING_BULLSEYE removed |
| 400 | `b0a3bc4e6` | 2026-12-09 | behaviour | SkillUse REDUCE_TTM_SCATTER |
| 401 | `47f9fcbb4` | 2026-12-09 | behaviour | DialogSkillUseParameter for Swoop now carries Bullseye as modifyingSkill + message |
| 403 | `8b3419f9d` | 2026-12-09 | client-only | DialogSkillUseParameter new field playerCoordinate (thrownPlayerCoordinate) |

