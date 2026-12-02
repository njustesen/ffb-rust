# Dispatch worklist (generated)

<!-- python -I scripts/dispatch_worklist.py ; source: crates/ffb-engine/src/step/java_step_dispatch_open.txt -->

Every step and edition where `make_step_for` builds another class than Java's `StepFactory`
(FINISH_BACKLOG §R4.2), cheapest first. `java diff` = changed code lines between the Java class of
that edition and the Java class whose port serves it today; `twin` = the Rust file of the edition's
class with its code lines against the Java class's.

**118 open rows: 1 with identical Java code, 51 that differ by 1-20 lines, 66 larger; 4 have no Rust twin file.**

| java diff | step | edition | Java class | served today by the port of | Rust twin | twin / Java lines |
|---:|---|---|---|---|---|---:|
| 0 | HANDLE_DROP_PLAYER_CONTEXT | bb2020 | `bb2020/StepHandleDropPlayerContext.java` | `bb2025/shared/StepHandleDropPlayerContext.java` | `bb2020/step_handle_drop_player_context.rs` | 120 / 138 |
| 1 | INIT_FOULING | bb2020 | `bb2020/foul/StepInitFouling.java` | `bb2025/foul/StepInitFouling.java` | `bb2020/foul/step_init_fouling.rs` | 105 / 127 |
| 1 | INIT_KICKOFF | bb2016 | `mixed/kickoff/StepInitKickoff.java` | `bb2025/kickoff/StepInitKickoff.java` | `mixed/kickoff/step_init_kickoff.rs` | 50 / 46 |
| 1 | INIT_KICKOFF | bb2020 | `mixed/kickoff/StepInitKickoff.java` | `bb2025/kickoff/StepInitKickoff.java` | `mixed/kickoff/step_init_kickoff.rs` | 50 / 46 |
| 1 | INIT_THROW_TEAM_MATE | bb2020 | `bb2020/ttm/StepInitThrowTeamMate.java` | `bb2025/ttm/StepInitThrowTeamMate.java` | `bb2020/ttm/step_init_throw_team_mate.rs` | 117 / 145 |
| 2 | ALWAYS_HUNGRY | bb2020 | `bb2020/ttm/StepAlwaysHungry.java` | `bb2025/ttm/StepAlwaysHungry.java` | `bb2020/ttm/step_always_hungry.rs` | 187 / 154 |
| 2 | BLOCK_CHOICE | bb2020 | `bb2020/block/StepBlockChoice.java` | `bb2025/block/StepBlockChoice.java` | `bb2020/block/step_block_choice.rs` | 241 / 194 |
| 2 | FALL_DOWN | bb2020 | `bb2020/move/StepFallDown.java` | `bb2025/move/StepFallDown.java` | `bb2020/move_/step_fall_down.rs` | 69 / 67 |
| 2 | HIT_AND_RUN | bb2020 | `bb2020/block/StepHitAndRun.java` | `bb2025/block/StepHitAndRun.java` | `bb2020/block/step_hit_and_run.rs` | 158 / 155 |
| 2 | INIT_ACTIVATION | bb2020 | `bb2020/shared/StepInitActivation.java` | `bb2025/shared/StepInitActivation.java` | `bb2020/shared/step_init_activation.rs` | 39 / 22 |
| 2 | LOOK_INTO_MY_EYES | bb2020 | `bb2020/StepLookIntoMyEyes.java` | `bb2025/StepLookIntoMyEyes.java` | `bb2020/step_look_into_my_eyes.rs` | 79 / 165 |
| 2 | MOVE | bb2020 | `bb2020/move/StepMove.java` | `bb2025/move/StepMove.java` | `bb2020/move_/step_move.rs` | 114 / 100 |
| 2 | MVP | bb2020 | `bb2020/end/StepMvp.java` | `bb2025/end/StepMvp.java` | `bb2020/end/step_mvp.rs` | 181 / 188 |
| 2 | RAIDING_PARTY | bb2020 | `bb2020/StepRaidingParty.java` | `bb2025/StepRaidingParty.java` | `bb2020/step_raiding_party.rs` | 78 / 252 |
| 3 | BLOOD_LUST | bb2020 | `bb2020/shared/StepBloodLust.java` | `bb2025/shared/StepBloodLust.java` | `bb2020/shared/step_blood_lust.rs` | 198 / 92 |
| 3 | BRIBES | bb2020 | `bb2020/foul/StepBribes.java` | `bb2025/foul/StepBribes.java` | `bb2020/foul/step_bribes.rs` | 108 / 204 |
| 3 | HAND_OVER | bb2016 | `action/pass/StepHandOver.java` | `bb2025/pass/StepHandOver.java` | `action/pass/step_hand_over.rs` | 53 / 65 |
| 3 | HAND_OVER | bb2020 | `action/pass/StepHandOver.java` | `bb2025/pass/StepHandOver.java` | `action/pass/step_hand_over.rs` | 53 / 65 |
| 3 | KICKOFF | bb2016 | `mixed/kickoff/StepKickoff.java` | `bb2025/kickoff/StepKickoff.java` | `mixed/kickoff/step_kickoff.rs` | 49 / 64 |
| 3 | KICKOFF | bb2020 | `mixed/kickoff/StepKickoff.java` | `bb2025/kickoff/StepKickoff.java` | `mixed/kickoff/step_kickoff.rs` | 49 / 64 |
| 3 | SHADOWING | bb2020 | `bb2020/move/StepShadowing.java` | `bb2025/move/StepShadowing.java` | `bb2020/move_/step_shadowing.rs` | 208 / 93 |
| 3 | TAKE_ROOT | bb2020 | `bb2020/shared/StepTakeRoot.java` | `bb2025/shared/StepTakeRoot.java` | `bb2020/shared/step_take_root.rs` | 171 / 86 |
| 3 | THROW_TEAM_MATE | bb2020 | `bb2020/ttm/StepThrowTeamMate.java` | `bb2025/ttm/StepThrowTeamMate.java` | `bb2020/ttm/step_throw_team_mate.rs` | 197 / 88 |
| 4 | DROP_DIVING_TACKLER | bb2016 | `bb2016/StepDropDivingTackler.java` | `mixed/move/StepDropDivingTackler.java` | `bb2016/step_drop_diving_tackler.rs` | 55 / 64 |
| 4 | KICKOFF_RESULT_ROLL | bb2020 | `bb2020/kickoff/StepKickoffResultRoll.java` | `bb2025/kickoff/StepKickoffResultRoll.java` | `bb2020/kickoff/step_kickoff_result_roll.rs` | 77 / 68 |
| 6 | FOUL_APPEARANCE | bb2016 | `bb2016/StepFoulAppearance.java` | `mixed/StepFoulAppearance.java` | `bb2016/step_foul_appearance.rs` | 112 / 59 |
| 6 | INIT_END_GAME | bb2020 | `bb2020/end/StepInitEndGame.java` | `bb2025/end/StepInitEndGame.java` | `bb2020/end/step_init_end_game.rs` | 62 / 76 |
| 6 | INTERCEPT | bb2020 | `bb2020/pass/StepIntercept.java` | `bb2025/pass/StepIntercept.java` | `bb2020/pass/step_intercept.rs` | 267 / 187 |
| 6 | PLAYER_LOSS | bb2020 | `bb2020/end/StepPlayerLoss.java` | `bb2025/end/StepPlayerLoss.java` | `bb2020/end/step_player_loss.rs` | 63 / 60 |
| 7 | HAIL_MARY_PASS | bb2020 | `bb2020/pass/StepHailMaryPass.java` | `bb2025/pass/StepHailMaryPass.java` | `bb2020/pass/step_hail_mary_pass.rs` | 160 / 83 |
| 7 | PUSHBACK | bb2020 | `bb2020/block/StepPushback.java` | `bb2025/block/StepPushback.java` | `bb2020/block/step_pushback.rs` | 206 / 201 |
| 8 | CATCH_OF_THE_DAY | bb2020 | `bb2020/StepCatchOfTheDay.java` | `bb2025/StepCatchOfTheDay.java` | `bb2020/step_catch_of_the_day.rs` | 142 / 147 |
| 8 | TREACHEROUS | bb2020 | `bb2020/StepTreacherous.java` | `bb2025/StepTreacherous.java` | `bb2020/step_treacherous.rs` | 130 / 126 |
| 8 | WINNINGS | bb2020 | `bb2020/end/StepWinnings.java` | `bb2025/end/StepWinnings.java` | `bb2020/end/step_winnings.rs` | 38 / 42 |
| 9 | BLACK_INK | bb2020 | `bb2020/StepBlackInk.java` | `bb2025/StepBlackInk.java` | `bb2020/step_black_ink.rs` | 123 / 147 |
| 10 | BALEFUL_HEX | bb2020 | `bb2020/StepBalefulHex.java` | `bb2025/StepBalefulHex.java` | `bb2020/step_baleful_hex.rs` | 171 / 186 |
| 10 | END_FURIOUS_OUTBURST | bb2020 | `bb2020/StepEndFuriousOutburst.java` | `bb2025/StepEndFuriousOutburst.java` | `bb2020/step_end_furious_outburst.rs` | 65 / 60 |
| 10 | STAND_UP | bb2020 | `bb2020/move/StepStandUp.java` | `bb2025/move/StepStandUp.java` | `bb2020/move_/step_stand_up.rs` | 184 / 145 |
| 11 | INIT_BLOCKING | bb2020 | `bb2020/block/StepInitBlocking.java` | `bb2025/block/StepInitBlocking.java` | `bb2020/block/step_init_blocking.rs` | 169 / 202 |
| 11 | PLACE_BALL | bb2020 | `bb2020/shared/StepPlaceBall.java` | `bb2025/shared/StepPlaceBall.java` | `bb2020/shared/step_place_ball.rs` | 109 / 176 |
| 12 | BLITZ_TURN | bb2020 | `bb2020/StepBlitzTurn.java` | `bb2025/kickoff/StepBlitzTurn.java` | `bb2020/step_blitz_turn.rs` | 79 / 57 |
| 12 | HYPNOTIC_GAZE | bb2020 | `bb2020/move/StepHypnoticGaze.java` | `bb2025/move/StepHypnoticGaze.java` | `bb2020/move_/step_hypnotic_gaze.rs` | 120 / 104 |
| 13 | END_FOULING | bb2020 | `bb2020/foul/StepEndFouling.java` | `bb2025/foul/StepEndFouling.java` | `bb2020/foul/step_end_fouling.rs` | 91 / 79 |
| 14 | BLOCK_CHAINSAW | bb2020 | `bb2020/block/StepBlockChainsaw.java` | `bb2025/block/StepBlockChainsaw.java` | `bb2020/block/step_block_chainsaw.rs` | 205 / 152 |
| 14 | RESOLVE_PASS | bb2020 | `bb2020/pass/StepResolvePass.java` | `bb2025/pass/StepResolvePass.java` | `bb2020/pass/step_resolve_pass.rs` | 174 / 108 |
| 15 | END_SCATTER_PLAYER | bb2020 | `bb2020/ttm/StepEndScatterPlayer.java` | `bb2025/ttm/StepEndScatterPlayer.java` | `bb2020/ttm/step_end_scatter_player.rs` | 83 / 98 |
| 16 | INIT_FEEDING | bb2020 | `bb2020/shared/StepInitFeeding.java` | `bb2025/shared/StepInitFeeding.java` | `bb2020/shared/step_init_feeding.rs` | 222 / 193 |
| 16 | MISSED_PASS | bb2020 | `bb2020/pass/StepMissedPass.java` | `bb2025/pass/StepMissedPass.java` | `bb2020/pass/step_missed_pass.rs` | 208 / 170 |
| 16 | TAKE_ROOT | bb2016 | `bb2016/StepTakeRoot.java` | `bb2025/shared/StepTakeRoot.java` | `bb2016/step_take_root.rs` | 122 / 81 |
| 17 | CATCH_SCATTER_THROW_IN | bb2020 | `bb2020/shared/StepCatchScatterThrowIn.java` | `bb2025/shared/StepCatchScatterThrowIn.java` | `bb2020/shared/step_catch_scatter_throw_in.rs` | 798 / 685 |
| 19 | BREATHE_FIRE | bb2020 | `bb2020/StepBreatheFire.java` | `bb2025/block/StepBreatheFire.java` | `bb2020/step_breathe_fire.rs` | 204 / 167 |
| 19 | END_FEEDING | bb2020 | `bb2020/shared/StepEndFeeding.java` | `bb2025/shared/StepEndFeeding.java` | `bb2020/shared/step_end_feeding.rs` | 95 / 89 |
| 21 | END_INDUCEMENT | bb2020 | `bb2020/inducements/StepEndInducement.java` | `bb2025/inducements/StepEndInducement.java` | `bb2020/inducements/step_end_inducement.rs` | 102 / 100 |
| 21 | PLAYER_LOSS | bb2016 | `bb2016/end/StepPlayerLoss.java` | `bb2025/end/StepPlayerLoss.java` | `bb2016/end/step_player_loss.rs` | 69 / 57 |
| 22 | BLOCK_BALL_AND_CHAIN | bb2016 | `bb2016/block/StepBlockBallAndChain.java` | `mixed/block/StepBlockBallAndChain.java` | `bb2016/block/step_block_ball_and_chain.rs` | 55 / 72 |
| 23 | END_PASSING | bb2020 | `bb2020/pass/StepEndPassing.java` | `bb2025/pass/StepEndPassing.java` | `bb2020/pass/step_end_passing.rs` | 232 / 243 |
| 23 | SELECT_BLITZ_TARGET | bb2020 | `bb2020/StepSelectBlitzTarget.java` | `bb2025/StepSelectBlitzTarget.java` | `bb2020/step_select_blitz_target.rs` | 156 / 233 |
| 23 | WIZARD | bb2016 | `bb2016/StepWizard.java` | `mixed/StepWizard.java` | `bb2016/step_wizard.rs` | 148 / 146 |
| 24 | SETUP | bb2020 | `bb2020/kickoff/StepSetup.java` | `bb2025/kickoff/StepSetup.java` | `bb2020/kickoff/step_setup.rs` | 104 / 116 |
| 27 | GO_FOR_IT | bb2020 | `bb2020/move/StepGoForIt.java` | `bb2025/move/StepGoForIt.java` | `bb2020/move_/step_go_for_it.rs` | 210 / 217 |
| 27 | SPECIAL_EFFECT | bb2020 | `bb2020/StepSpecialEffect.java` | `bb2025/special/StepSpecialEffect.java` | `bb2020/step_special_effect.rs` | 178 / 143 |
| 28 | DISPATCH_SCATTER_PLAYER | bb2020 | `bb2020/ttm/StepDispatchScatterPlayer.java` | `bb2025/ttm/StepDispatchScatterPlayer.java` | `bb2020/ttm/step_dispatch_scatter_player.rs` | 84 / 113 |
| 28 | FOLLOWUP | bb2020 | `bb2020/block/StepFollowup.java` | `bb2025/block/StepFollowup.java` | `bb2020/block/step_followup.rs` | 208 / 165 |
| 28 | TRICKSTER | bb2020 | `bb2020/block/StepTrickster.java` | `bb2025/block/StepTrickster.java` | `bb2020/block/step_trickster.rs` | 193 / 191 |
| 30 | END_FEEDING | bb2016 | `bb2016/StepEndFeeding.java` | `bb2025/shared/StepEndFeeding.java` | `bb2016/step_end_feeding.rs` | 79 / 76 |
| 31 | INIT_END_GAME | bb2016 | `bb2016/end/StepInitEndGame.java` | `bb2025/end/StepInitEndGame.java` | `bb2016/end/step_init_end_game.rs` | 78 / 91 |
| 31 | MVP | bb2016 | `bb2016/end/StepMvp.java` | `bb2025/end/StepMvp.java` | `bb2016/end/step_mvp.rs` | 121 / 195 |
| 34 | MULTI_BLOCK_FORK | bb2020 | `bb2020/multiblock/StepMultipleBlockFork.java` | `bb2025/mutliblock/StepMultipleBlockFork.java` | `bb2020/multiblock/step_multiple_block_fork.rs` | 133 / 107 |
| 34 | THEN_I_STARTED_BLASTIN | bb2020 | `bb2020/StepThenIStartedBlastin.java` | `bb2025/StepThenIStartedBlastin.java` | `bb2020/step_then_i_started_blastin.rs` | 249 / 165 |
| 37 | BLITZ_TURN | bb2016 | `bb2016/StepBlitzTurn.java` | `bb2025/kickoff/StepBlitzTurn.java` | `bb2016/step_blitz_turn.rs` | 63 / 76 |
| 37 | END_INDUCEMENT | bb2016 | `bb2016/StepEndInducement.java` | `bb2025/inducements/StepEndInducement.java` | `bb2016/step_end_inducement.rs` | 97 / 90 |
| 38 | WISDOM_OF_THE_WHITE_DWARF | bb2020 | `bb2020/StepWisdomOfTheWhiteDwarf.java` | `bb2025/StepWisdomOfTheWhiteDwarf.java` | `bb2020/step_wisdom_of_the_white_dwarf.rs` | 51 / 106 |
| 39 | SWOOP | bb2016 | `mixed/ttm/StepSwoop.java` | `bb2025/ttm/StepSwoop.java` | `mixed/ttm/step_swoop.rs` | 107 / 162 |
| 39 | SWOOP | bb2020 | `mixed/ttm/StepSwoop.java` | `bb2025/ttm/StepSwoop.java` | `mixed/ttm/step_swoop.rs` | 107 / 162 |
| 40 | SPECIAL_EFFECT | bb2016 | `bb2016/StepSpecialEffect.java` | `bb2025/special/StepSpecialEffect.java` | `bb2016/step_special_effect.rs` | 172 / 126 |
| 41 | PASS_BLOCK | bb2016 | `bb2016/pass/StepPassBlock.java` | `mixed/pass/StepPassBlock.java` | `bb2016/pass/step_pass_block.rs` | 70 / 236 |
| 42 | INIT_INDUCEMENT | bb2020 | `bb2020/inducements/StepInitInducement.java` | `bb2025/inducements/StepInitInducement.java` | `bb2020/inducements/step_init_inducement.rs` | 80 / 149 |
| 43 | END_BLOCKING | bb2020 | `bb2020/block/StepEndBlocking.java` | `bb2025/block/StepEndBlocking.java` | `bb2020/block/step_end_blocking.rs` | 567 / 396 |
| 47 | END_SELECTING | bb2020 | `bb2020/move/StepEndSelecting.java` | `bb2025/shared/StepEndSelecting.java` | `bb2020/move_/step_end_selecting.rs` | 427 / 406 |
| 48 | END_THROW_TEAM_MATE | bb2020 | `bb2020/ttm/StepEndThrowTeamMate.java` | `bb2025/ttm/StepEndThrowTeamMate.java` | `bb2020/ttm/step_end_throw_team_mate.rs` | 127 / 138 |
| 51 | INIT_FEEDING | bb2016 | `bb2016/StepInitFeeding.java` | `bb2025/shared/StepInitFeeding.java` | `bb2016/step_init_feeding.rs` | 147 / 146 |
| 51 | PASS | bb2020 | `bb2020/pass/StepPass.java` | `bb2025/pass/StepPass.java` | `bb2020/pass/step_pass.rs` | 354 / 254 |
| 52 | END_BOMB | bb2016 | `bb2016/special/StepEndBomb.java` | `mixed/special/StepEndBomb.java` | `bb2016/special/step_end_bomb.rs` | 81 / 80 |
| 53 | INIT_BOMB | bb2020 | `bb2020/special/StepInitBomb.java` | `bb2025/special/StepInitBomb.java` | `bb2020/special/step_init_bomb.rs` | 121 / 181 |
| 53 | INIT_MOVING | bb2020 | `bb2020/move/StepInitMoving.java` | `bb2025/move/StepInitMoving.java` | `bb2020/move_/step_init_moving.rs` | 265 / 306 |
| 54 | BLOOD_LUST | bb2016 | `bb2016/StepBloodLust.java` | `bb2025/shared/StepBloodLust.java` | `bb2016/step_blood_lust.rs` | 126 / 57 |
| 54 | RIGHT_STUFF | bb2020 | `bb2020/ttm/StepRightStuff.java` | `bb2025/ttm/StepRightStuff.java` | `bb2020/ttm/step_right_stuff.rs` | 243 / 182 |
| 58 | SETUP | bb2016 | `bb2016/StepSetup.java` | `bb2025/kickoff/StepSetup.java` | `bb2016/step_setup.rs` | 133 / 140 |
| 60 | INIT_INDUCEMENT | bb2016 | `bb2016/StepInitInducement.java` | `bb2025/inducements/StepInitInducement.java` | `bb2016/step_init_inducement.rs` | 103 / 141 |
| 61 | INIT_SELECTING | bb2020 | `bb2020/shared/StepInitSelecting.java` | `bb2025/shared/StepInitSelecting.java` | `bb2020/shared/step_init_selecting.rs` | 187 / 442 |
| 62 | KICKOFF_SCATTER_ROLL | bb2020 | `bb2020/StepKickoffScatterRoll.java` | `bb2025/kickoff/StepKickoffScatterRoll.java` | `bb2020/step_kickoff_scatter_roll.rs` | 199 / 169 |
| 63 | PRAYERS | bb2020 | `bb2020/StepPrayers.java` | `bb2025/start/StepPrayers.java` | `bb2020/step_prayers.rs` | 90 / 76 |
| 71 | PICK_UP | bb2020 | `bb2020/move/StepPickUp.java` | `bb2025/move/StepPickUp.java` | `bb2020/move_/step_pick_up.rs` | 192 / 168 |
| 84 | STAND_UP | bb2016 | `bb2016/StepStandUp.java` | `bb2025/move/StepStandUp.java` | `bb2016/step_stand_up.rs` | 161 / 131 |
| 86 | MOVE_BALL_AND_CHAIN | bb2016 | `bb2016/move/StepMoveBallAndChain.java` | `mixed/move/StepMoveBallAndChain.java` | `bb2016/move_/step_move_ball_and_chain.rs` | 150 / 119 |
| 94 | INIT_BOMB | bb2016 | `bb2016/special/StepInitBomb.java` | `bb2025/special/StepInitBomb.java` | `bb2016/special/step_init_bomb.rs` | 86 / 134 |
| 97 | BRIBES | bb2016 | `bb2016/foul/StepBribes.java` | `bb2025/foul/StepBribes.java` | `bb2016/foul/step_bribes.rs` | 136 / 152 |
| 100 | INTERCEPT | bb2016 | `bb2016/pass/StepIntercept.java` | `bb2025/pass/StepIntercept.java` | `bb2016/pass/step_intercept.rs` | 244 / 155 |
| 105 | SWARMING | bb2016 | `mixed/kickoff/StepSwarming.java` | `bb2025/kickoff/StepSwarming.java` | `mixed/kickoff/step_swarming.rs` | 201 / 81 |
| 105 | SWARMING | bb2020 | `mixed/kickoff/StepSwarming.java` | `bb2025/kickoff/StepSwarming.java` | `mixed/kickoff/step_swarming.rs` | 201 / 81 |
| 107 | END_PASSING | bb2016 | `bb2016/pass/StepEndPassing.java` | `bb2025/pass/StepEndPassing.java` | `bb2016/pass/step_end_passing.rs` | 217 / 169 |
| 110 | DROP_FALLING_PLAYERS | bb2016 | `action/block/StepDropFallingPlayers.java` | `bb2025/shared/StepDropFallingPlayers.java` | **none** | 0 / 67 |
| 110 | DROP_FALLING_PLAYERS | bb2020 | `action/block/StepDropFallingPlayers.java` | `bb2025/shared/StepDropFallingPlayers.java` | **none** | 0 / 67 |
| 112 | END_MOVING | bb2020 | `bb2020/move/StepEndMoving.java` | `bb2025/move/StepEndMoving.java` | `bb2020/move_/step_end_moving.rs` | 308 / 252 |
| 115 | JUMP | bb2020 | `bb2020/move/StepJump.java` | `bb2025/move/StepJump.java` | `bb2020/move_/step_jump.rs` | 177 / 282 |
| 162 | END_TURN | bb2020 | `bb2020/StepEndTurn.java` | `bb2025/StepEndTurn.java` | `bb2020/step_end_turn.rs` | 312 / 823 |
| 203 | INIT_SCATTER_PLAYER | bb2020 | `bb2020/ttm/StepInitScatterPlayer.java` | `bb2025/ttm/StepInitScatterPlayer.java` | `bb2020/ttm/step_init_scatter_player.rs` | 229 / 232 |
| 223 | MOVE_DODGE | bb2020 | `bb2020/move/StepMoveDodge.java` | `bb2025/move/StepMoveDodge.java` | `bb2020/move_/step_move_dodge.rs` | 202 / 365 |
| 266 | PASS | bb2016 | `bb2016/pass/StepPass.java` | `bb2025/pass/StepPass.java` | `bb2016/pass/step_pass.rs` | 251 / 235 |
| 296 | BLOCK_ROLL_MULTIPLE | bb2020 | `bb2020/multiblock/StepBlockRollMultiple.java` | `bb2025/mutliblock/StepBlockRollMultiple.java` | `bb2020/multiblock/step_block_roll_multiple.rs` | 364 / 380 |
| 314 | APOTHECARY | bb2020 | `bb2020/StepApothecary.java` | `bb2025/shared/StepApothecary.java` | `bb2020/step_apothecary.rs` | 343 / 312 |
| 321 | BLOCK_ROLL | bb2020 | `bb2020/block/StepBlockRoll.java` | `bb2025/block/StepBlockRoll.java` | `bb2020/block/step_block_roll.rs` | 243 / 322 |
| 340 | APOTHECARY | bb2016 | `bb2016/StepApothecary.java` | `bb2025/shared/StepApothecary.java` | `bb2016/step_apothecary.rs` | 290 / 286 |
| 385 | APPLY_KICKOFF_RESULT | bb2020 | `bb2020/StepApplyKickoffResult.java` | `bb2025/kickoff/StepApplyKickoffResult.java` | `bb2020/step_apply_kickoff_result.rs` | 625 / 614 |
| 567 | APOTHECARY_MULTIPLE | bb2020 | `bb2020/multiblock/StepApothecaryMultiple.java` | `bb2025/mutliblock/StepApothecaryMultiple.java` | `bb2020/multiblock/step_apothecary_multiple.rs` | 237 / 367 |
| 582 | END_TURN | bb2016 | `bb2016/StepEndTurn.java` | `bb2025/StepEndTurn.java` | `bb2016/step_end_turn.rs` | 298 / 549 |
| ? | WEATHER_MAGE | bb2020 | `mixed/inducements/StepWeatherMage.java` | `?` | **none** | 0 / 86 |
| ? | WEATHER_MAGE | bb2025 | `mixed/inducements/StepWeatherMage.java` | `?` | **none** | 0 / 86 |
