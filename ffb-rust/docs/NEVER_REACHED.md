# Never reached (cert29 census)

UPSTREAM_BACKLOG U4.2. Every zero of `docs/CENSUS.md` (`python -I scripts/census.py cert29`, per-edition
denominators: the StepIds Java's StepFactory registers for the edition, Java's ReportFactory per edition,
the roll events tied to an edition's Java report or step, the DialogIds the Java server builds a
parameter for in the edition), classified. Ids Java does not register in an edition are listed in
CENSUS.md as "not in this edition" and are not zeros. Classes:

- **a** Java-proved unreachable in the suites' setup (file:line given).
- **f** fielded, but outside what the census can count (the source named).
- **b** reachable, not fielded; what would field it is named.
- **c** as b, and a Rust unit test from the Java class covers it (test named). The count of c per
  edition is the certificate's "unit test only" figure.
- **n** a Rust GameEvent kind with no emitter in ffb-engine; the Java mechanic is the report row named.

Carried forward from the cert24 census (2026-12-14) on 2026-12-15 (U4.1). What changed in the
evidence: the census now reads the per-game logs of the mirror, bias, cross and star suites
(`D:/ffb_star/*_cert27`, 8,700 green games) besides the skill and options suites, the Rust events
(the cert24 reader matched no event line, so roll events and engine prayers were all zeros), the
U6.2 dialog `decision` lines, the bb2020 300 and bb2016 92 tapes and the cert's own three-section
replay suite. cert27 ran no client-view suite, so the Rust step run counts are cert24's views; a step
the cert27 logs prove fielded (by its report or dialog) is class f.

Carried to the cert29 census on 2026-12-21 (R8.1 close-out; `census.py cert29` read what cert29's green
runs kept, nothing was played). The Rust step run counts are now cert29's own views (mirror x 3 scales,
star 4,012, and the 2,527 green cells of the stopped cross view). The zeros are the cert27 set but for:
now reached, bb2020 step QuickBite and bb2020 reports modifiedDodgeResultSuccessful and prayerWasted
(three c rows fewer); new zeros, bb2020 report throwAtStallingPlayer and bb2025 steps Pro,
InitLookIntoMyEyes, LookIntoMyEyes, each fielded in an earlier green run (class f, the run named). The
per-row counts quoted from cert27 below stay as that run's evidence.

## Counts

| Edition | column | zeros | a | f | b | c | n |
|---|---|---:|---:|---:|---:|---:|---:|
| bb2016 | step ids (of 120) | 9 | 3 | 6 | 0 | 0 | |
| bb2016 | report kinds (of 88) | 13 | 8 | | 0 | 5 | |
| bb2016 | roll events (of 34) | 5 | 2 | | 0 | 1 | 2 |
| bb2016 | dialogs (of 32) | 11 | 3 | 3 | 4 | 1 | |
| bb2016 | inducements on tapes (of 11) | 1 | 0 | 1 | 0 | 0 | |
| bb2016 | client commands on tapes (of 67) | 41 | 34 | | 7 | 0 | |
| bb2020 | step ids (of 174) | 14 | 5 | 6 | 0 | 3 | |
| bb2020 | report kinds (of 138) | 17 | 12 | 1 | 1 | 3 | |
| bb2020 | roll events (of 44) | 6 | 3 | | 0 | 1 | 2 |
| bb2020 | dialogs (of 45) | 14 | 1 | 3 | 10 | 0 | |
| bb2020 | inducements on tapes (of 20) | 4 | 1 | | 3 | 0 | |
| bb2020 | client commands on tapes (of 67) | 25 | 9 | | 16 | 0 | |
| bb2025 | step ids (of 178) | 15 | 4 | 10 | 0 | 1 | |
| bb2025 | report kinds (of 148) | 24 | 17 | | 2 | 5 | |
| bb2025 | roll events (of 46) | 6 | 3 | | 0 | 1 | 2 |
| bb2025 | dialogs (of 46) | 14 | 0 | 3 | 11 | 0 | |
| bb2025 | inducements on tapes (of 24) | 8 | 0 | | 8 | 0 | |
| bb2025 | client commands on tapes (of 67) | 27 | 6 | | 21 | 0 | |

Prayers: 0 zeros in bb2020 and bb2025 (rolled in the engine suites: bb2020 2,139 prayer rolls, bb2025
110; bb2016 has no prayer table). Stars: 0 zeros in every edition.

**Unit test only (c), for the certificate:** bb2016 7 (5 reports, 1 roll event, 1 dialog); bb2020 7
(3 steps, 3 reports, 1 roll event; cert27: 10); bb2025 7 (1 step, 5 reports, 1 roll event). Roll events repeat their
report's mechanic. (cert24: 23 / 32 / 32; most of the difference is evidence the cert24 census did not
read, and U4.3's cells.)

**Dialogs the decision log cannot see** (class f below): the start-game dialog is answered before the
logged loop (ParityRunner.java:524-525; every game shows it, GameCache.java:220), and a dialog shown
while INIT_SELECTING is the current step is not logged (ParityRunner.java:549), which hides the
kick-off return dialog (StepKickoffReturn.java:167 pushes the Select sequence) and the confirm-end-action
dialog of StepInitSelecting.

## bb2016

Steps (9):

| id | class | evidence / what fields it |
|---|---|---|
| NextStepAndRepeat | a | only pushers are bb2020/StepRaidingParty.java:231 and bb2025/StepRaidingParty.java:231 |
| ResetToMove | a | only pushers are generator/bb2020/Pass.java:66, ThrowTeamMate.java:64, generator/bb2025/Pass.java:53, ThrowTeamMate.java:50 |
| Swoop | a | generator/bb2016/ScatterPlayer.java:25-26 needs a thrown player with Swoop; not a bb2016 skill (user ruling 11-20), no bb2016 roster or star carries it |
| InitKickTeamMate, KickTeamMate, KickTeamMateDoubleRolled, EndKickTeamMate | f | the U4.3 squad `bb2016 ogre_ktm_sk` kicks: report kickTeamMateRoll 98 / 98 in cert27 (pushed by generator/bb2016/KickTeamMate.java:25-43); cert27 has no step counts (no views) |
| PlayCard | f | the bb2016 cards cell plays cards: report playCard 60 / 60 in cert27 (bb2016/StepInitInducement.java:143) |
| Wizard | f | report wizardUse 40 / 40 in cert27, and green bb2016 tapes cast it; bb2016/StepInitInducement.java:139 pushes it |

Seen in Rust but outside the registry: CheckStalling; Java pushes it by `new` in
bb2016/StepEndInducement.java:102 (the census adds such pushes to the denominator).

Reports (13):

| kind | class | evidence / what fields it |
|---|---|---|
| bombExplodesAfterCatch | a | only producer step/bb2020/special/StepInitBomb.java |
| gameOptions, nervesOfSteel | a | no `new` anywhere in ffb-server |
| fumbblResultUpload | a | FumbblRequestUploadResults runs only in the server's FUMBBL mode |
| timeoutEnforced | a | needs the wall-clock turn timer (UtilServerTimer :38) |
| swarmingPlayersRoll, swoopPlayer, weepingDaggerRoll | a | not bb2016 skills (user ruling 11-20); no bb2016 roster or star carries them |
| animosityRoll | c | step/action/pass/step_animosity.rs::animosity_roll_adds_report; a pass / hand-off across races on underworld or chaos_pact |
| defectingPlayers | c | bb2016/end/step_player_loss.rs::defecting_players_report_emitted_when_eligible_player_exists; post-match player loss (end state) |
| noPlayersToField | c | bb2016/step_setup.rs::no_away_players_emits_no_players_to_field_report; a team with no player to set up |
| passDeviate | c | bb2016/pass/step_missed_pass.rs::deviate_adds_pass_deviate_report; a missed pass that deviates |
| riotousRookies | c | step/phase/inducement/step_riotous_rookies.rs::each_rookie_rolls_a_gender; bought Riotous Rookies |

Roll events (5): swarmingPlayersRoll, weepingDaggerRoll a (as the reports); animosityRoll c (as the
report); cardEffectRoll n (report cardEffectRoll reached 10); specialEffectRoll n (Java's
ReportSpecialEffectRoll is counted as spellEffectRoll).

Dialogs (11):

| id | class | evidence / what fields it |
|---|---|---|
| selectSkill | a | only site inducements/mixed/prayers/IntensiveTrainingHandler.java:40, a prayer; bb2016 has no prayers |
| swarming, swarmingError | a | only sites skillbehaviour/bb2016/SwarmingBehaviour.java:64, :126; Swarming is not a bb2016 skill (user ruling 11-20) |
| startGame | f | every game; answered before the logged loop (ParityRunner.java:524-525) |
| kickoffReturn | f | StepKickoffReturn.java:167; KickoffReturn on the Java stack at 13 logged decisions (the return's own Select sequence); shown under INIT_SELECTING, not logged (ParityRunner.java:549) |
| concedeGame | f | AbstractStep.java:260 on a CLIENT_CONCEDE_GAME request; the agents never concede, the green tapes do (clientConcedeGame 2); tapes keep no dialog log |
| useIgor | c | bb2016/step_apothecary.rs::a_failed_regeneration_offers_the_igor_and_its_answer_is_applied; a bought Igor and a failed regeneration (bb2016/StepApothecary.java:252) |
| passBlock | b | a Pass Block player able to move in the pass window (bb2016/pass/StepPassBlock.java:270) |
| pettyCash | b | a team with 50k+ treasury and forceTreasuryToPettyCash off (bb2016/start/StepPettyCash.java:95-155); the suites' teams transfer without the dialog (report pettyCash 1,480) |
| reRollForTargets | b | a re-roll for a Multiple Block target (skillbehaviour/mixed/AbstractStepModifierMultipleBlock.java:175) |
| setupError | b | an illegal setup ended (mechanic/mixed/SetupMechanic.java:112); both agents place legal setups |

Inducements on tapes (1): card f (no bb2016 tape holds one; the cards cell buys and plays them,
playCard 60).

Client commands on the 92 tapes (41):
- a, no Java handler in any edition: blitzTargetSelected, clientJourneymen.
- a, handled only by classes bb2016 does not register: targetSelected, clientUseReRollForTarget,
  clientUseConsummateReRollForBlock, clientUseProReRollForBlock, clientConfirm, clientSelectCardToBuy,
  clientUseApothecaries, clientUseIgors, clientSetBlockTargetSelection, clientUnsetBlockTargetSelection,
  clientSynchronousMultiBlock, clientBlockOrReRollChoiceForTarget, clientPileDriver, clientUseChainsaw,
  clientUseBrawler, clientFieldCoordinate, clientUseFumblerooskie, clientPrayerSelection,
  clientUseTeamMatesWisdom, clientThrowKeg, clientSelectWeather, clientKickOffResultChoice,
  clientBloodlustAction, clientUseSingleBlockDieReRoll, clientUseMultiBlockDiceReRoll, clientPickUpChoice,
  clientKeywordSelection, clientUseHatred, clientPositionSelection, clientPuntToCrowd.
- a, no bb2016 carrier in the replays: clientSwoop (mixed/ttm/StepSwoop.java:64), clientKickTeamMate
  (bb2016/move/StepInitSelecting.java:228; the engine suites kick, see the KTM steps).
- b, pregame: clientStartGame (game/start/StepInitStartGame.java:65), clientPettyCash
  (bb2016/start/StepPettyCash.java:57), clientBuyInducements (bb2016/start/StepBuyInducements.java:125),
  clientBuyCard (bb2016/start/StepBuyCards.java:86): every bb2016 tape starts at clientCoinChoice;
  fielded by tapes recorded from the game start.
- b, in play: clientBlitzMove (bb2016/move/StepInitMoving.java:139), clientTouchback
  (phase/kickoff/StepTouchback.java:64), clientIllegalProcedure (AbstractStep.java:110): not in the 92 replays.

## bb2020

Steps (14):

| id | class | evidence / what fields it |
|---|---|---|
| InitKickTeamMate, KickTeamMate, KickTeamMateDoubleRolled, EndKickTeamMate | a | only pusher generator/bb2016/KickTeamMate.java:25-43 (`@RulesCollection(BB2016)` :14); a bb2020 kick runs the TTM sequence (bb2020/move/StepInitMoving.java:222, bb2020/ttm/StepInitThrowTeamMate.java:171) |
| PlayCard | a | bb2020's card set is empty (ffb-common inducement/bb2020/Cards.java:11) |
| Prayers | f | the U4.3 purchase / prayer cells: reports prayerAmount 10, prayerRoll 2,139 in cert27 (bb2020/start/StepBuyCardsAndInducements.java:677 pushes it) |
| WeatherMage | f | report weatherMageRoll 70 / 70 in cert27 |
| Wizard | f | report wizardUse 60 / 60 in cert27 |
| PileDriver, DropActingPlayer | f | the pileDriver cell: dialog pileDriver 14 in cert27 (generator/mixed/PileDriver.java:25,38 from bb2020/block/StepEndBlocking.java:201) |
| StallingPlayer | f | report throwAtStallingPlayer 1 in cert27's game suites, 0 in cert29's (bb2020/StepEndTurn.java:621-634) |
| InitLookIntoMyEyes, LookIntoMyEyes | c | step/mixed/step_init_look_into_my_eyes.rs (5), step/bb2020/step_look_into_my_eyes.rs (16); the U4.3 lookIntoMyEyes cell declares it, but Boa is never next to the carrier (report lookIntoMyEyesRoll 0) |
| ReportStabInjury | c | step/bb2020/multiblock/step_report_stab_injury.rs (7); bb2020 StepMultipleBlockFork.java:119 for a Stab target of a Multiple Block (squad dark_elf_stabmb_sk, U4.3) |

Reports (17):

| kind | class | evidence / what fields it |
|---|---|---|
| biteSpectator | a | only producer step/bb2016/StepInitFeeding.java |
| pettyCash | a | only producer step/bb2016/start/StepPettyCash.java |
| safeThrowRoll | a | only producer step/bb2016/pass/StepSafeThrow.java |
| gameOptions, nervesOfSteel | a | no `new` anywhere in ffb-server |
| fumbblResultUpload, timeoutEnforced | a | FUMBBL mode only; wall-clock timer (UtilServerTimer :38) |
| cardDeactivated, cardEffectRoll, playCard | a | empty card set (inducement/bb2020/Cards.java:11) |
| pilingOn | a | skillbehaviour/bb2020/PilingOnBehaviour.java: its `eligible()` is false (U4.3) |
| weepingDaggerRoll | a | Java-proved unreachable in bb2020 (U4.3 note) |
| defectingPlayers | c | bb2020/end/step_player_loss.rs::defecting_players_report_added_when_eligible_player_exists; post-match player loss |
| lookIntoMyEyesRoll | c | bb2020/step_look_into_my_eyes.rs::successful_roll_adds_look_into_my_eyes_roll_report_and_skill_use_report |
| showStarReRollLost | c | bb2020/step_end_turn.rs::one_drive_rerolls_are_taken_back_out_of_the_pool_at_end_of_drive; Count Luthor's re-roll unused at drive end |
| throwAtStallingPlayer | f | 1 in cert27's game suites, 0 in cert29's draw; a player stalling with the ball at turn end (bb2020/StepEndTurn.java:621-634) |
| passBlock | b | a Pass Block player moving in the window (step/mixed/pass/StepPassBlock.java) |

Roll events (6): cardEffectRoll a (empty card set); safeThrowRoll a (no bb2020 producer);
weepingDaggerRoll a (as the report); lookIntoMyEyesRoll c (as the report); balefulHexRoll n (report
balefulHex reached); specialEffectRoll n (spellEffectRoll reached).

Dialogs (14):

| id | class | evidence / what fields it |
|---|---|---|
| pilingOn | a | only site skillbehaviour/bb2020/PilingOnBehaviour.java:141, whose `eligible()` is false (as the report) |
| startGame | f | as bb2016 |
| kickoffReturn | f | KickoffReturn on the Java stack at 150 logged decisions; shown under INIT_SELECTING (as bb2016) |
| concedeGame | f | the green bb2020 tapes concede (clientConcedeGame 10); the agents never do |
| briberyAndCorruptionReRoll | b | a failed bribe with Bribery and Corruption bought (bb2020/foul/StepBribes.java:227, StepEndTurn.java:546) |
| confirmEndAction | b | ending an action with moves left under the client's confirm option (bb2020/StepSelectBlitzTarget.java:233, gaze/StepSelectGazeTarget.java:214); the StepInitSelecting site (:149) is not logged |
| invalidSolidDefence | b | an illegal Solid Defence re-setup (bb2020/StepApplyKickoffResult.java:326) |
| kickOffResult | b | a choice of kick-off result (bb2020/kickoff/StepKickoffResultRoll.java:92) |
| passBlock | b | as the report |
| setupError | b | as bb2016 |
| swarmingError | b | too many Swarming players placed (skillbehaviour/bb2020/SwarmingBehaviour.java:64); the agents place within the limit |
| useChainsaw | b | a Pile Driver by a Chainsaw player (step/mixed/foul/StepPileDriver.java:106) |
| useMortuaryAssistant, useMortuaryAssistants | b | a bought Mortuary Assistant and a dead player (bb2020/StepApothecary.java:267, multiblock/StepApothecaryMultiple.java:344) |

Inducements on the bb2020 tapes (4): card a (empty card set, inducement/bb2020/Cards.java:11);
mortuaryAssistant, plagueDoctor, prayers b (no green bb2020 tape holds one; prayers are rolled in the
engine suites, the other two are in COVERAGE_INDUCEMENTS).

Client commands on the 300 bb2020 tapes (25):
- a, no Java handler: blitzTargetSelected, clientJourneymen.
- a, handled only by other editions' classes: clientPettyCash, clientBuyCard (bb2016); clientPickUpChoice,
  clientKeywordSelection, clientUseHatred, clientPositionSelection, clientPuntToCrowd (bb2025).
- b, pregame (FUMBBL tapes start after it): clientStartGame (game/start/StepInitStartGame.java:65),
  clientBuyInducements, clientSelectCardToBuy (bb2020/start/StepBuyCardsAndInducements.java:128-134).
- b, handled in bb2020, not in the 300 replays: clientBlitzMove (bb2020/move/StepInitMoving.java:146),
  clientUseReRollForTarget (mixed/multiblock/StepDauntlessMultiple.java:77), clientKickTeamMate
  (bb2020/move/StepEndMoving.java:134), clientSwoop (mixed/ttm/StepSwoop.java:64), clientUseApothecaries,
  clientUseIgors (bb2020/multiblock/StepApothecaryMultiple.java:124, :166), clientBlockOrReRollChoiceForTarget
  (bb2020/multiblock/StepBlockRollMultiple.java:120), clientUseChainsaw (mixed/foul/StepPileDriver.java:79),
  clientPrayerSelection (bb2020/StepPrayer.java:70), clientUseTeamMatesWisdom
  (bb2020/shared/StepInitSelecting.java:390), clientThrowKeg (:395), clientKickOffResultChoice
  (bb2020/kickoff/StepKickoffResultRoll.java:58), clientUseMultiBlockDiceReRoll (bb2020/block/StepBlockRoll.java:125).

## bb2025

Steps (15):

| id | class | evidence / what fields it |
|---|---|---|
| InitKickTeamMate, KickTeamMate, KickTeamMateDoubleRolled, EndKickTeamMate | a | only pusher generator/bb2016/KickTeamMate.java:25-43; a bb2025 kick runs the TTM sequence (bb2025/move/StepInitMoving.java:228, bb2025/ttm/StepInitThrowTeamMate.java:172) |
| KickoffScatterRollAskAfter | f | generator/bb2025/Kickoff.java:39-40 pushes it at every kick-off when askForKickAfterRoll is on; the green options cell askForKickAfterRoll=true bb2025 runs it; the options suite keeps no step counts |
| ThrowARock | f | green bb2025 tapes use Throw a Rock; bb2025/inducements/StepInitInducement.java:138-140 pushes it |
| WeatherMage | f | report weatherMageRoll 60 / 60 in cert27; StepInitInducement.java:135-136 |
| Wizard | f | report wizardUse 60 / 60 in cert27; StepInitInducement.java:131-133 |
| Prayer | f | report prayerRoll 110 / 110 in cert27 (bb2025/start/StepPrayers.java:120) |
| PileDriver, DropActingPlayer | f | the pileDriver cell: dialog pileDriver 6 in cert27 (bb2025/block/StepEndBlocking.java:209) |
| Pro, InitLookIntoMyEyes, LookIntoMyEyes | f | each ran once in cert24's green client views (the cert27 census's step counts), none in cert29's views (the cross view stopped at 1,013 of 1,640 bb2025 cells); the U4.3 lookIntoMyEyes cell declares Look Into My Eyes |
| QuickBite | c | step/mixed/step_quick_bite.rs (16); bb2025/shared/StepCatchScatterThrowIn.java:413; Guffle Pusmaw fielded |

Reports (24):

| kind | class | evidence / what fields it |
|---|---|---|
| biteSpectator, pettyCash, safeThrowRoll | a | only producers are bb2016 steps (StepInitFeeding, StepPettyCash, StepSafeThrow) |
| bombExplodesAfterCatch | a | only producer step/bb2020/special/StepInitBomb.java |
| cardEffectRoll | a | only producers inducements/bb2016 and bb2020 WitchBrewHandler |
| cloudBurster | a | only producer skillbehaviour/bb2020/CloudBursterBehaviour.java |
| passDeviate | a | only producers bb2016 / bb2020 StepMissedPass, bb2020 StepInitScatterPlayer |
| pilingOn, weepingDaggerRoll | a | only producers skillbehaviour/bb2016 and bb2020 PilingOnBehaviour |
| selectGazeTarget | a | only producer step/bb2020/gaze/StepSelectGazeTarget.java |
| gameOptions, nervesOfSteel, teamEvent | a | no `new` anywhere in ffb-server |
| fumbblResultUpload, timeoutEnforced | a | FUMBBL mode only; wall-clock timer |
| cardDeactivated, playCard | a | bb2025 has no cards |
| defectingPlayers | c | bb2025/end/step_player_loss.rs::defecting_players_report_added_when_eligible_player_exists |
| lookIntoMyEyesRoll | c | bb2025/step_look_into_my_eyes.rs::successful_roll_adds_look_into_my_eyes_roll_report_and_skill_use_report; Boa never next to the carrier (U4.3) |
| prayerEnd | c | factory/mixed/prayer_handler_factory.rs tests; a drive / half prayer ending |
| prayerWasted | c | inducements/mixed/prayers/intensive_training_handler.rs tests |
| skillWasted | c | bb2025/step_baleful_hex.rs::skill_wasted_report_on_end_player_action; a declared special with no target |
| passBlock | b | a Pass Block player moving in the window |
| showStarReRollLost | b | Count Luthor's Star of the Show re-roll unused at drive end (bb2025/StepEndTurn, ReportShowStarReRollsLost in step_end_turn.rs:223); no Rust test names it |

Roll events (6): cardEffectRoll a (no cards); safeThrowRoll, weepingDaggerRoll a (no bb2025 producer);
lookIntoMyEyesRoll c (as the report); balefulHexRoll n (report balefulHex reached); specialEffectRoll n
(spellEffectRoll reached).

Dialogs (14):

| id | class | evidence / what fields it |
|---|---|---|
| startGame | f | as bb2016 |
| kickoffReturn | f | KickoffReturn on the Java stack at 163 logged decisions; shown under INIT_SELECTING |
| concedeGame | f | the green bb2025 tapes concede (clientConcedeGame 41); the agents never do |
| briberyAndCorruptionReRoll | b | a failed bribe with Bribery and Corruption bought (bb2025/foul/StepBribes.java:227, StepEndTurn.java:564) |
| confirmEndAction | b | bb2025/StepSelectBlitzTarget.java:225 (StepInitSelecting :153 is not logged) |
| invalidSolidDefence | b | bb2025/kickoff/StepApplyKickoffResult.java:370 |
| kickOffResult | b | bb2025/kickoff/StepKickoffResultRoll.java:92 |
| kickSkill | b | a Kick player when the kick-off scatter is asked after the roll (bb2025/kickoff/StepKickoffScatterRollAskAfter.java:132) |
| passBlock | b | as the report |
| reRollRegenerationMultiple, useApothecaries | b | two casualties of one Multiple Block (bb2025/mutliblock/StepApothecaryMultiple.java:366, :684) |
| setupError | b | an illegal setup (mechanic/bb2025/SetupMechanic.java:122) |
| swarmingError | b | too many Swarming players (bb2025/kickoff/StepSwarming.java:118) |
| useChainsaw | b | a Pile Driver by a Chainsaw player (step/mixed/foul/StepPileDriver.java:106) |

Inducements on the green tapes (8): bretonnianPastries, bugmansXXXXXX, dwarfenWisdom, infamousStaff,
josefBugman, mortuaryAssistant, plagueDoctor, prayers b: no green bb2025 tape holds one (the pregame
purchase cells buy through COVERAGE_INDUCEMENTS / coverageStaff; their reports name no kind).

Client commands on the green tapes (27):
- a, no Java handler: blitzTargetSelected, clientJourneymen.
- a, handled only by other editions' classes: clientPettyCash, clientBuyCard (bb2016),
  clientSelectCardToBuy, clientUseIgors (bb2020).
- b, pregame (FUMBBL tapes start after it): clientStartGame, clientBuyInducements.
- b, handled in bb2025, not on the tapes: clientBlitzMove, clientUseReRollForTarget, clientKickTeamMate
  (bb2025/move/StepEndMoving.java:163; bb2025 clients kick with clientThrowTeamMate), clientSwoop,
  clientUseApothecaries, clientSetBlockTargetSelection, clientUnsetBlockTargetSelection,
  clientSynchronousMultiBlock, clientBlockOrReRollChoiceForTarget, clientPileDriver, clientUseChainsaw,
  clientUseFumblerooskie, clientPrayerSelection, clientUseTeamMatesWisdom, clientThrowKeg,
  clientKickOffResultChoice, clientUseMultiBlockDiceReRoll, clientPickUpChoice, clientPuntToCrowd.

## Open b rows

Left as reached-but-not-fielded at the suites' fixed sizes (U4.3 added the cells that could field the
cert24 list): passBlock (all editions), the setup / swarming error dialogs (both agents play legal
setups), pettyCash (bb2016 treasury), the Bribery and Corruption re-roll and kick-off-result choice
dialogs, the Multiple Block apothecary dialogs, Mortuary Assistant, Chainsaw Pile Driver,
showStarReRollLost (bb2025), the tape-only inducement kinds and client commands (more tapes).
