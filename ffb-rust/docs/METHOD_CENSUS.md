# Method census (generated)

<!-- python -I scripts/method_census.py --write ; reads TRANSLATION_TRACKER.md and the two source trees -->

For every Java class that has a Rust file: which of its methods have a Rust `fn` of the same
name in snake_case. Accessors, constructors and JSON / identity plumbing are not counted. A
method without a same-named `fn` is not proven missing (a port may fold a helper into its
caller); the list is a worklist, largest first.

2531 Java classes with a Rust file; 6166 methods counted, 4142 have a Rust fn of the same name (67.2 %); by Java statements 34887 of 44141 (79.0 %).

| package | methods | with a Rust fn | % | statements | in present methods | % |
|---|---:|---:|---:|---:|---:|---:|
| ffb-client-logic: client/ClientData.java | 5 | 5 | 100 | 15 | 15 | 100 |
| ffb-client-logic: client/ClientParameters.java | 3 | 3 | 100 | 14 | 14 | 100 |
| ffb-client-logic: client/Component.java | 7 | 0 | 0 | 7 | 0 | 0 |
| ffb-client-logic: client/FantasyFootballClient.java | 14 | 4 | 29 | 57 | 6 | 11 |
| ffb-client-logic: client/StatusReport.java | 18 | 16 | 89 | 72 | 58 | 81 |
| ffb-client-logic: client/dialog | 11 | 0 | 0 | 54 | 0 | 0 |
| ffb-client-logic: client/factory | 2 | 2 | 100 | 3 | 3 | 100 |
| ffb-client-logic: client/handler | 46 | 30 | 65 | 398 | 314 | 79 |
| ffb-client-logic: client/model | 9 | 8 | 89 | 11 | 9 | 82 |
| ffb-client-logic: client/net | 106 | 97 | 92 | 163 | 121 | 74 |
| ffb-client-logic: client/report | 221 | 219 | 99 | 2997 | 2995 | 100 |
| ffb-client-logic: client/state | 506 | 499 | 99 | 3107 | 3088 | 99 |
| ffb-client-logic: client/ui | 11 | 0 | 0 | 43 | 0 | 0 |
| ffb-client-logic: client/util | 1 | 1 | 100 | 5 | 5 | 100 |
| ffb-common: ApothecaryType.java | 1 | 0 | 0 | 2 | 0 | 0 |
| ffb-common: BlockDiceCategory.java | 5 | 0 | 0 | 8 | 0 | 0 |
| ffb-common: BoxType.java | 2 | 0 | 0 | 4 | 0 | 0 |
| ffb-common: CardEffect.java | 2 | 0 | 0 | 4 | 0 | 0 |
| ffb-common: CardTarget.java | 2 | 0 | 0 | 4 | 0 | 0 |
| ffb-common: ChatCommand.java | 4 | 0 | 0 | 5 | 0 | 0 |
| ffb-common: CommonProperty.java | 1 | 1 | 100 | 1 | 1 | 100 |
| ffb-common: Constant.java | 1 | 0 | 0 | 2 | 0 | 0 |
| ffb-common: DefenderAction.java | 2 | 1 | 50 | 4 | 2 | 50 |
| ffb-common: DiceCategory.java | 6 | 0 | 0 | 11 | 0 | 0 |
| ffb-common: DiceCategoryFactory.java | 2 | 0 | 0 | 9 | 0 | 0 |
| ffb-common: DirectionDiceCategory.java | 6 | 0 | 0 | 12 | 0 | 0 |
| ffb-common: FactoryManager.java | 1 | 0 | 0 | 8 | 0 | 0 |
| ffb-common: FieldCoordinate.java | 5 | 0 | 0 | 45 | 0 | 0 |
| ffb-common: FieldCoordinateBounds.java | 5 | 0 | 0 | 17 | 0 | 0 |
| ffb-common: GameList.java | 7 | 1 | 14 | 20 | 1 | 5 |
| ffb-common: GameListEntry.java | 5 | 0 | 0 | 36 | 0 | 0 |
| ffb-common: InjuryAttribute.java | 1 | 1 | 100 | 1 | 1 | 100 |
| ffb-common: KeyedItemRegistry.java | 3 | 0 | 0 | 6 | 0 | 0 |
| ffb-common: PasswordChallenge.java | 6 | 0 | 0 | 35 | 0 | 0 |
| ffb-common: PlayerAction.java | 3 | 0 | 0 | 3 | 0 | 0 |
| ffb-common: PlayerChoiceMode.java | 3 | 3 | 100 | 177 | 177 | 100 |
| ffb-common: PlayerGender.java | 1 | 0 | 0 | 4 | 0 | 0 |
| ffb-common: PlayerState.java | 22 | 0 | 0 | 46 | 0 | 0 |
| ffb-common: RangeRuler.java | 5 | 0 | 0 | 25 | 0 | 0 |
| ffb-common: ReRollSource.java | 1 | 0 | 0 | 4 | 0 | 0 |
| ffb-common: ReRollSources.java | 1 | 1 | 100 | 1 | 1 | 100 |
| ffb-common: ReRolledAction.java | 1 | 0 | 0 | 2 | 0 | 0 |
| ffb-common: ReRolledActions.java | 1 | 1 | 100 | 1 | 1 | 100 |
| ffb-common: RulesCollection.java | 2 | 0 | 0 | 10 | 0 | 0 |
| ffb-common: TeamList.java | 8 | 1 | 12 | 23 | 1 | 4 |
| ffb-common: TeamListEntry.java | 5 | 0 | 0 | 26 | 0 | 0 |
| ffb-common: TeamSetup.java | 8 | 6 | 75 | 50 | 31 | 62 |
| ffb-common: TurnMode.java | 3 | 3 | 100 | 3 | 3 | 100 |
| ffb-common: bb2016 | 1 | 1 | 100 | 1 | 1 | 100 |
| ffb-common: bb2020 | 1 | 1 | 100 | 1 | 1 | 100 |
| ffb-common: bb2025 | 1 | 1 | 100 | 1 | 1 | 100 |
| ffb-common: dialog | 21 | 12 | 57 | 103 | 88 | 85 |
| ffb-common: factory | 84 | 44 | 52 | 307 | 212 | 69 |
| ffb-common: inducement | 58 | 13 | 22 | 126 | 21 | 17 |
| ffb-common: injury | 44 | 23 | 52 | 68 | 23 | 34 |
| ffb-common: kickoff | 1 | 0 | 0 | 3 | 0 | 0 |
| ffb-common: mechanics | 329 | 319 | 97 | 689 | 659 | 96 |
| ffb-common: model | 416 | 99 | 24 | 1917 | 763 | 40 |
| ffb-common: modifiers | 44 | 18 | 41 | 54 | 20 | 37 |
| ffb-common: net | 50 | 18 | 36 | 214 | 40 | 19 |
| ffb-common: option | 16 | 14 | 88 | 38 | 32 | 84 |
| ffb-common: report | 104 | 20 | 19 | 220 | 69 | 31 |
| ffb-common: skill | 353 | 276 | 78 | 830 | 710 | 86 |
| ffb-common: util | 131 | 93 | 71 | 795 | 503 | 63 |
| ffb-common: xml | 17 | 7 | 41 | 62 | 24 | 39 |
| ffb-server: server/ActiveEffects.java | 5 | 5 | 100 | 5 | 5 | 100 |
| ffb-server: server/CardDeck.java | 5 | 4 | 80 | 10 | 6 | 60 |
| ffb-server: server/DbUpdater.java | 4 | 2 | 50 | 13 | 7 | 54 |
| ffb-server: server/DebugLog.java | 18 | 6 | 33 | 106 | 43 | 41 |
| ffb-server: server/DiceInterpreter.java | 23 | 17 | 74 | 53 | 31 | 58 |
| ffb-server: server/DiceRoller.java | 48 | 3 | 6 | 71 | 20 | 28 |
| ffb-server: server/FantasyFootballServer.java | 8 | 1 | 12 | 108 | 19 | 18 |
| ffb-server: server/GameCache.java | 19 | 7 | 37 | 130 | 33 | 25 |
| ffb-server: server/GameLog.java | 5 | 4 | 80 | 9 | 6 | 67 |
| ffb-server: server/GameState.java | 31 | 4 | 13 | 92 | 4 | 4 |
| ffb-server: server/IdGenerator.java | 2 | 2 | 100 | 2 | 2 | 100 |
| ffb-server: server/InjuryResult.java | 6 | 6 | 100 | 58 | 58 | 100 |
| ffb-server: server/PrayerState.java | 21 | 0 | 0 | 21 | 0 | 0 |
| ffb-server: server/ReplayCache.java | 4 | 3 | 75 | 20 | 18 | 90 |
| ffb-server: server/ReplayState.java | 3 | 2 | 67 | 9 | 2 | 22 |
| ffb-server: server/RosterCache.java | 2 | 2 | 100 | 17 | 17 | 100 |
| ffb-server: server/ServerMode.java | 1 | 1 | 100 | 5 | 5 | 100 |
| ffb-server: server/ServerReplay.java | 3 | 3 | 100 | 7 | 7 | 100 |
| ffb-server: server/ServerReplayer.java | 3 | 3 | 100 | 34 | 34 | 100 |
| ffb-server: server/ServerSketchManager.java | 4 | 3 | 75 | 5 | 4 | 80 |
| ffb-server: server/ServerUrlProperty.java | 5 | 1 | 20 | 19 | 10 | 53 |
| ffb-server: server/TeamCache.java | 5 | 4 | 80 | 22 | 19 | 86 |
| ffb-server: server/TeamSetupCache.java | 3 | 1 | 33 | 11 | 8 | 73 |
| ffb-server: server/admin | 59 | 20 | 34 | 638 | 165 | 26 |
| ffb-server: server/commandline | 1 | 1 | 100 | 10 | 10 | 100 |
| ffb-server: server/db | 90 | 70 | 78 | 570 | 427 | 75 |
| ffb-server: server/factory | 8 | 6 | 75 | 18 | 9 | 50 |
| ffb-server: server/handler | 114 | 105 | 92 | 934 | 897 | 96 |
| ffb-server: server/inducements | 157 | 56 | 36 | 292 | 109 | 37 |
| ffb-server: server/injury | 150 | 123 | 82 | 653 | 575 | 88 |
| ffb-server: server/marking | 16 | 14 | 88 | 92 | 83 | 90 |
| ffb-server: server/mechanic | 84 | 61 | 73 | 661 | 399 | 60 |
| ffb-server: server/model | 24 | 20 | 83 | 73 | 60 | 82 |
| ffb-server: server/net | 89 | 40 | 45 | 302 | 136 | 45 |
| ffb-server: server/request | 35 | 32 | 91 | 331 | 314 | 95 |
| ffb-server: server/skillbehaviour | 242 | 81 | 33 | 2829 | 1849 | 65 |
| ffb-server: server/step | 2026 | 1530 | 76 | 22052 | 19077 | 87 |
| ffb-server: server/util | 81 | 37 | 46 | 875 | 405 | 46 |

Largest Java methods with no Rust fn of that name (top 60 of 2024):

| statements | Java method | Rust file |
|---:|---|---|
| 124 | `net/NetCommandId.createNetCommand` | `ffb-protocol/src/net_command_id.rs` |
| 90 | `server/step/bb2025/move/StepMoveDodge.dodge` | `ffb-engine/src/step/bb2025/move_/step_move_dodge.rs` |
| 81 | `server/FantasyFootballServer.run` | `ffb-engine/src/fantasy_football_server.rs` |
| 76 | `server/step/bb2020/move/StepMoveDodge.dodge` | `ffb-engine/src/step/bb2020/move_/step_move_dodge.rs` |
| 65 | `server/util/UtilServerPushback.findPushbackSquares` | `ffb-engine/src/util/util_server_pushback.rs` |
| 52 | `server/step/bb2016/move/StepEndSelecting.dispatchPlayerAction` | `ffb-engine/src/step/bb2016/move_/step_end_selecting.rs` |
| 51 | `util/pathfinding/PathFinderWithMultiJump.getShortestPath` | `ffb-model/src/util/pathfinding/path_finder_with_multi_jump.rs` |
| 50 | `server/skillbehaviour/bb2025/AnimalSavageryBehaviour.handleExecuteStepHook` | `ffb-engine/src/skill_behaviour/bb2025/animal_savagery_behaviour.rs` |
| 48 | `server/mechanic/bb2025/RollMechanic.useReRoll` | `ffb-engine/src/mechanic/bb2025/roll_mechanic.rs` |
| 47 | `util/pathfinding/PathFinderWithPassBlockSupport.getShortestPath` | `ffb-model/src/util/pathfinding/path_finder_with_pass_block_support.rs` |
| 46 | `server/skillbehaviour/bb2020/PilingOnBehaviour.handleExecuteStepHook` | `ffb-engine/src/skill_behaviour/bb2020/piling_on_behaviour.rs` |
| 46 | `server/skillbehaviour/bb2020/AnimalSavageryBehaviour.handleExecuteStepHook` | `ffb-engine/src/skill_behaviour/bb2025/animal_savagery_behaviour.rs` |
| 44 | `model/RosterPosition.addToXml` | `ffb-model/src/model/roster_position.rs` |
| 43 | `server/util/UtilServerStartGame.startGame` | `ffb-engine/src/util/util_server_start_game.rs` |
| 42 | `server/skillbehaviour/bb2016/PilingOnBehaviour.handleExecuteStepHook` | `ffb-engine/src/skill_behaviour/bb2016/piling_on_behaviour.rs` |
| 42 | `util/UtilActingPlayer.changeActingPlayer` | `ffb-model/src/util/util_acting_player.rs` |
| 39 | `server/skillbehaviour/bb2025/UnchannelledFuryBehaviour.handleExecuteStepHook` | `ffb-engine/src/skill_behaviour/bb2025/unchannelled_fury_behaviour.rs` |
| 39 | `server/skillbehaviour/bb2020/UnchannelledFuryBehaviour.handleExecuteStepHook` | `ffb-engine/src/skill_behaviour/bb2025/unchannelled_fury_behaviour.rs` |
| 39 | `server/admin/AdminServlet.handleLogfile` | `ffb-server/src/admin/admin_servlet.rs` |
| 38 | `server/skillbehaviour/bb2025/AnimalSavageryBehaviour.lashOut` | `ffb-engine/src/skill_behaviour/bb2025/animal_savagery_behaviour.rs` |
| 38 | `server/admin/AdminServlet.doGet` | `ffb-server/src/admin/admin_servlet.rs` |
| 37 | `server/step/bb2016/move/StepMoveDodge.dodge` | `ffb-engine/src/step/bb2016/move_/step_move_dodge.rs` |
| 37 | `server/admin/AdminServlet.handleStats` | `ffb-server/src/admin/admin_servlet.rs` |
| 36 | `server/step/bb2025/mutliblock/StepApothecaryMultiple.regenerationHandled` | `ffb-engine/src/step/bb2025/mutliblock/step_apothecary_multiple.rs` |
| 35 | `server/mechanic/bb2020/RollMechanic.useReRoll` | `ffb-engine/src/mechanic/bb2020/roll_mechanic.rs` |
| 35 | `server/mechanic/bb2016/RollMechanic.useReRoll` | `ffb-engine/src/mechanic/bb2016/roll_mechanic.rs` |
| 32 | `server/step/bb2025/start/StepBuyInducements.addStaff` | `ffb-engine/src/step/bb2025/start/step_buy_inducements.rs` |
| 31 | `server/skillbehaviour/bb2020/AnimalSavageryBehaviour.lashOut` | `ffb-engine/src/skill_behaviour/bb2025/animal_savagery_behaviour.rs` |
| 30 | `model/RosterPlayer.updatePosition` | `ffb-model/src/model/roster_player.rs` |
| 30 | `model/ActingPlayer.setPlayerId` | `ffb-model/src/model/acting_player.rs` |
| 29 | `server/step/bb2025/shared/StepTakeRoot.cancelPlayerAction` | `ffb-engine/src/step/bb2025/shared/step_take_root.rs` |
| 29 | `server/step/bb2025/StepEndTurn.getFaintingCount` | `ffb-engine/src/step/bb2025/step_end_turn.rs` |
| 29 | `server/step/bb2020/StepEndTurn.getFaintingCount` | `ffb-engine/src/step/bb2020/step_end_turn.rs` |
| 28 | `server/step/bb2020/shared/StepTakeRoot.cancelPlayerAction` | `ffb-engine/src/step/bb2020/shared/step_take_root.rs` |
| 28 | `server/skillbehaviour/bb2025/AnimalSavageryBehaviour.fallbackAction` | `ffb-engine/src/skill_behaviour/bb2025/animal_savagery_behaviour.rs` |
| 28 | `server/skillbehaviour/bb2020/AnimalSavageryBehaviour.fallbackAction` | `ffb-engine/src/skill_behaviour/bb2025/animal_savagery_behaviour.rs` |
| 28 | `server/admin/AdminServlet.handleCache` | `ffb-server/src/admin/admin_servlet.rs` |
| 28 | `model/RosterPlayer.addToXml` | `ffb-model/src/model/roster_player.rs` |
| 28 | `FieldCoordinate.move` | `ffb-model/src/model/field_coordinate.rs` |
| 27 | `server/util/UtilServerInjury.dropPlayer` | `ffb-engine/src/util/util_server_injury.rs` |
| 27 | `model/RosterPlayer.endXmlElement` | `ffb-model/src/model/roster_player.rs` |
| 26 | `server/step/bb2025/block/StepBlockRoll.handleInitialRollAndReRollWithExplicitSelection` | `ffb-engine/src/step/bb2025/block/step_block_roll.rs` |
| 26 | `server/skillbehaviour/bb2025/UnchannelledFuryBehaviour.cancelPlayerAction` | `ffb-engine/src/skill_behaviour/bb2025/unchannelled_fury_behaviour.rs` |
| 25 | `server/step/bb2025/kickoff/StepApplyKickoffResult.handleSolidDefense` | `ffb-engine/src/step/bb2025/kickoff/step_apply_kickoff_result.rs` |
| 25 | `server/step/bb2016/StepApplyKickoffResult.handleExtraReRoll` | `ffb-engine/src/step/bb2016/step_apply_kickoff_result.rs` |
| 25 | `server/step/AbstractStep.handleConcedeGame` | `ffb-engine/src/step/abstract_step.rs` |
| 25 | `server/admin/AdminListEntry.startXmlElement` | `ffb-server/src/admin/admin_list_entry.rs` |
| 25 | `model/PlayerResult.init` | `ffb-model/src/model/player_result.rs` |
| 24 | `server/skillbehaviour/bb2025/ReallyStupidBehaviour.cancelPlayerAction` | `ffb-engine/src/skill_behaviour/bb2025/really_stupid_behaviour.rs` |
| 24 | `server/skillbehaviour/bb2025/BoneHeadBehaviour.cancelPlayerAction` | `ffb-engine/src/skill_behaviour/bb2025/bone_head_behaviour.rs` |
| 24 | `server/mechanic/bb2025/StateMechanic.reportInjury` | `ffb-engine/src/mechanic/bb2025/state_mechanic.rs` |
| 23 | `server/util/UtilServerInjury.raisePlayer` | `ffb-engine/src/util/util_server_injury.rs` |
| 23 | `server/util/UtilServerInjury.handleInjury` | `ffb-engine/src/util/util_server_injury.rs` |
| 23 | `server/step/bb2020/StepApplyKickoffResult.handleSolidDefense` | `ffb-engine/src/step/bb2020/step_apply_kickoff_result.rs` |
| 23 | `model/Team.addToXml` | `ffb-model/src/model/team.rs` |
| 23 | `client/dialog/Dialog.addMenuPanel` | `ffb-client/src/client/dialog/dialog.rs` |
| 22 | `server/step/bb2025/block/StepInitBlocking.init` | `ffb-engine/src/step/bb2025/block/step_init_blocking.rs` |
| 22 | `server/step/bb2020/ttm/StepInitScatterPlayer.init` | `ffb-engine/src/step/bb2020/ttm/step_init_scatter_player.rs` |
| 22 | `server/step/bb2016/StepTakeRoot.cancelPlayerAction` | `ffb-engine/src/step/bb2016/step_take_root.rs` |
| 22 | `server/skillbehaviour/bb2020/UnchannelledFuryBehaviour.cancelPlayerAction` | `ffb-engine/src/skill_behaviour/bb2025/unchannelled_fury_behaviour.rs` |
