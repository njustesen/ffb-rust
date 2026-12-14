# Never reached (cert24 census)

UPSTREAM_BACKLOG U4.2. Every zero of `docs/CENSUS.md` (`python -I scripts/census.py cert24`, per-edition
denominators: the StepIds Java's StepFactory registers for the edition, Java's ReportFactory per edition,
the roll events tied to an edition's Java report or step), classified. Ids Java does not register in an
edition are listed in CENSUS.md as "not in this edition" and are not zeros. Classes:

- **a** Java-proved unreachable in the suites' setup (file:line given).
- **f** fielded, but outside what the census can count (the source named).
- **b** reachable, not fielded; what would field it is named (feeds U4.3).
- **c** as b, and a Rust unit test from the Java class covers it (test named). The count of c per
  edition is the certificate's "unit test only" figure.
- **n** a Rust GameEvent kind with no emitter in ffb-engine; the Java mechanic is the report row named.

Rerun the census on cert25 and carry this file forward.

## Counts

| Edition | column | zeros | a | f | b | c | n |
|---|---|---:|---:|---:|---:|---:|---:|
| bb2016 | step ids (of 120) | 9 | 3 | 1 | 0 | 5 | |
| bb2016 | report kinds (of 88) | 23 | 8 | | 1 | 14 | |
| bb2016 | roll events (of 34) | 7 | 2 | | 0 | 3 | 2 |
| bb2016 | inducements on tapes (of 11) | 1 | 0 | | 0 | 1 | |
| bb2016 | client commands on tapes (of 67) | 41 | 34 | | 7 | 0 | |
| bb2020 | step ids (of 174) | 15 | 5 | 0 | 0 | 10 | |
| bb2020 | report kinds (of 138) | 36 | 10 | | 8 | 18 | |
| bb2020 | roll events (of 44) | 9 | 2 | | 1 | 4 | 2 |
| bb2025 | step ids (of 178) | 12 | 4 | 4 | 0 | 4 | |
| bb2025 | report kinds (of 148) | 41 | 17 | | 2 | 22 | |
| bb2025 | roll events (of 46) | 9 | 3 | | 0 | 4 | 2 |
| bb2025 | inducements on tapes (of 21) | 5 | 0 | | 5 | 0 | |
| bb2025 | prayers (of 16) | 2 | 0 | | 0 | 2 | |
| bb2025 | client commands on tapes (of 67) | 25 | 6 | | 19 | 0 | |

Stars: 0 zeros in every edition (Jeremiah Kool, the cert24 zero, is hired by the skill suite's
`elf_sk`, `data/teams_skills/star_hires.json:3,15`; the census now counts skill-suite hires). Prayers
bb2020: 0 zeros. bb2016 has no prayer table.

**Unit test only (c), for the certificate:** bb2016 23 (5 steps, 14 reports, 3 roll events, 1
inducement); bb2020 32 (10 steps, 18 reports, 4 roll events); bb2025 32 (4 steps, 22 reports, 4 roll
events, 2 prayers). Roll events repeat their report's mechanic.

**Unmeasured (not classified):** dialogs, all editions (84 DialogId values; every cert24 decision log
has `dialog: None`, no per-prompt counter; U6.2's `decision` lines supply them from cert25 on);
bb2020 client commands and inducement kinds (no green bb2020 tapes, U3.2). Steps in the skill and
options suites are seen only as the Java stack at logged decisions, which is why the f rows exist.

**No engine-suite game bought an inducement** (every purchase report on disk has `nrOfInducements`
0). The harness buys under `--coverage-bias` when gold is left (ParityRunner.java:1775-1845,
COVERAGE_INDUCEMENTS :6623-6633); without it RandomStrategy.java:401-435 sends an empty purchase.
Most b/c rows below need such a cell.

## bb2016

Steps (9):

| id | class | evidence / what fields it |
|---|---|---|
| NextStepAndRepeat | a | only pushers are bb2020/StepRaidingParty.java:231 and bb2025/StepRaidingParty.java:231 |
| ResetToMove | a | only pushers are generator/bb2020/Pass.java:66, ThrowTeamMate.java:64, generator/bb2025/Pass.java:53, ThrowTeamMate.java:50 |
| Swoop | a | generator/bb2016/ScatterPlayer.java:25-26 needs a thrown player with Swoop; not a bb2016 skill (user ruling 11-20), no bb2016 roster or star carries it |
| InitKickTeamMate, KickTeamMate, KickTeamMateDoubleRolled, EndKickTeamMate | c | step/action/ktm/step_*kick_team_mate*.rs (9, 13, 8, 7 tests); pushed by generator/bb2016/KickTeamMate.java:25-43 for a Kick Team-Mate player; no bb2016 roster or star carries the skill (DEAD_STEP_INVENTORY B): field with a bb2016 squad that has it (data decision) |
| PlayCard | c | step/mixed/inducements/step_play_card.rs (17 tests); a bought card played (generator/mixed/Card.java via bb2016/StepInitInducement.java:143): an options cell with FFB_CARDS + FFB_BUY_CARDS and the bias (ParityRunner.java:2951-2969) |
| Wizard | f | green bb2016 tapes use the Wizard (clientWizardSpell 1, census "Used: wizard 2"); bb2016/StepInitInducement.java:139 pushes it; tapes keep no step counts |

Seen in Rust but outside the registry: CheckStalling 57,160 runs; Java pushes it by `new` in
bb2016/StepEndInducement.java:102 (the census now adds such pushes to the denominator).

Reports (23):

| kind | class | evidence / what fields it |
|---|---|---|
| bombExplodesAfterCatch | a | only producer step/bb2020/special/StepInitBomb.java |
| gameOptions, nervesOfSteel | a | no `new` anywhere in ffb-server |
| fumbblResultUpload | a | FumbblRequestUploadResults runs only in the server's FUMBBL mode |
| timeoutEnforced | a | needs the wall-clock turn timer (UtilServerTimer :38) |
| swarmingPlayersRoll, swoopPlayer, weepingDaggerRoll | a | not bb2016 skills (user ruling 11-20); no bb2016 roster or star carries them |
| kickTeamMateRoll | c | step_kick_team_mate.rs::successful_kick_adds_kick_team_mate_roll_report; as the KTM steps |
| animosityRoll | c | step/action/pass/step_animosity.rs::animosity_roll_adds_report; a pass / hand-off across races on underworld or chaos_pact |
| bribesRoll | c | bb2016/foul/step_bribes.rs::a_successful_bribe_keeps_the_fouler; bought Bribes, a fouler sent off |
| cardDeactivated | c | bb2016/step_end_turn.rs::drive_cards_are_deactivated_before_the_secret_weapon_ban; cards cell |
| cardEffectRoll | c | inducements/bb2016/cards/witch_brew_handler.rs::activate_roll_3_gives_sedative; cards cell |
| playCard | c | step_play_card.rs::turn_targeted_card_activates_immediately_and_reports; cards cell |
| defectingPlayers | c | bb2016/end/step_player_loss.rs::defecting_players_report_emitted_when_eligible_player_exists; post-match player loss (end state) |
| doubleHiredStarPlayer | c | bb2016/start/step_buy_inducements.rs::a_star_both_teams_hire_when_not_allowed_on_both_teams; allowStarOnBothTeams=false with one star bought by both |
| inducement | c | bb2016/step_apothecary.rs::a_failed_regeneration_offers_the_igor_and_its_answer_is_applied; a bought Igor used |
| masterChefRoll | c | mechanic/mixed/state_mechanic.rs::handle_chef_rolls_emits_event_per_roll; a bought Master Chef |
| noPlayersToField | c | bb2016/step_setup.rs::no_away_players_emits_no_players_to_field_report; a team with no player to set up |
| passDeviate | c | bb2016/pass/step_missed_pass.rs::deviate_adds_pass_deviate_report; a missed pass that deviates |
| riotousRookies | c | step/phase/inducement/step_riotous_rookies.rs::each_rookie_rolls_a_gender; bought Riotous Rookies |
| wizardUse | c | bb2016/step_wizard.rs::wizard_use_in_wizard_mode_adds_report; a bought Wizard cast |
| apothecaryChoice | b | the apothecary choosing between two injury results (Igor / regeneration + apothecary) |

Roll events (7): swarmingPlayersRoll, weepingDaggerRoll a (as the reports); animosityRoll, bribesRoll,
masterChefRoll c (as the reports); cardEffectRoll n (report cardEffectRoll, c); specialEffectRoll n
(Java's ReportSpecialEffectRoll is counted as spellEffectRoll, reached 1,121).

Inducements on tapes (1): card c (cards tests above; no bb2016 tape holds one).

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
- a, no bb2016 carrier (as the steps above): clientSwoop (mixed/ttm/StepSwoop.java:64), clientKickTeamMate
  (bb2016/move/StepInitSelecting.java:228).
- b, pregame: clientStartGame (game/start/StepInitStartGame.java:65), clientPettyCash
  (bb2016/start/StepPettyCash.java:57), clientBuyInducements (bb2016/start/StepBuyInducements.java:125),
  clientBuyCard (bb2016/start/StepBuyCards.java:86): every bb2016 tape starts at clientCoinChoice;
  fielded by tapes recorded from the game start.
- b, in play: clientBlitzMove (bb2016/move/StepInitMoving.java:139), clientTouchback
  (phase/kickoff/StepTouchback.java:64), clientIllegalProcedure (AbstractStep.java:110): not in the 92 replays.

## bb2020

Steps (15):

| id | class | evidence / what fields it |
|---|---|---|
| InitKickTeamMate, KickTeamMate, KickTeamMateDoubleRolled, EndKickTeamMate | a | only pusher generator/bb2016/KickTeamMate.java:25-43 (`@RulesCollection(BB2016)` :14); a bb2020 kick runs the TTM sequence (bb2020/move/StepInitMoving.java:222, bb2020/ttm/StepInitThrowTeamMate.java:171) |
| PlayCard | a | bb2020's card set is empty (ffb-common inducement/bb2020/Cards.java:11) |
| PileDriver, DropActingPlayer | c | step/mixed/foul/step_pile_driver.rs (6), step/mixed/step_drop_acting_player.rs (4); pushed by generator/mixed/PileDriver.java:25,38 from bb2020/block/StepEndBlocking.java:201; the squads khemri_sk, nippon_sk, slann_sk carry Pile Driver but both agents decline its dialog (R3.2e, ParityRunner.java:2330): field with an accepting agent rule |
| InitLookIntoMyEyes, LookIntoMyEyes | c | step/mixed/step_init_look_into_my_eyes.rs (5), step/bb2020/step_look_into_my_eyes.rs (16); Gloriel / Eldril are fielded (star suite 60 / 60 games) but the agents never declare the special: field with a bias rule that declares it |
| Prayers | c | step/bb2020/step_prayers.rs (20); pushed only by bb2020/start/StepBuyCardsAndInducements.java:677 when prayers are bought: a purchase cell |
| QuickBite | c | step/mixed/step_quick_bite.rs (16); an opponent catches next to Guffle Pussmaw (bb2020/shared/StepCatchScatterThrowIn.java:410); Guffle is fielded (70 star-suite + 10 skill-suite games): more seeds |
| ReportStabInjury | c | step/bb2020/multiblock/step_report_stab_injury.rs (7); bb2020 StepMultipleBlockFork.java:119 for a Stab target of a Multiple Block; no bb2020 player in the data has both (Horkon is bb2016-only): a squad with one |
| StallingPlayer | c | step/bb2020/step_stalling_player.rs (12); bb2020/StepEndTurn.java:621-634 for a staller still standing; the enableStallingCheck bb2020 cell (10 games) detected none: more seeds there |
| WeatherMage | c | step/mixed/inducements/step_weather_mage.rs (15); a bought Weather Mage: a purchase cell |
| Wizard | c | step/mixed/step_wizard.rs (15); a bought Wizard: a purchase cell |

Reports (36):

| kind | class | evidence / what fields it |
|---|---|---|
| biteSpectator | a | only producer step/bb2016/StepInitFeeding.java |
| pettyCash | a | only producer step/bb2016/start/StepPettyCash.java |
| safeThrowRoll | a | only producer step/bb2016/pass/StepSafeThrow.java |
| gameOptions, nervesOfSteel | a | no `new` anywhere in ffb-server |
| fumbblResultUpload, timeoutEnforced | a | FUMBBL mode only; wall-clock timer (UtilServerTimer :38) |
| cardDeactivated, cardEffectRoll, playCard | a | empty card set (inducement/bb2020/Cards.java:11) |
| biasedRef | c | step/action/foul/step_referee.rs::opponent_biased_referee_rolls_for_an_unspotted_foul; a bought Biased Referee |
| bribesRoll | c | bb2020/foul/step_bribes.rs::a_successful_bribe_keeps_the_fouler; bought Bribes |
| defectingPlayers | c | bb2020/end/step_player_loss.rs::defecting_players_report_added_when_eligible_player_exists; post-match player loss |
| doubleHiredStarPlayer | c | bb2020/start/step_buy_cards_and_inducements.rs::a_star_both_teams_hire_is_lost_to_both_when_not_allowed_on_both_teams; allowStarOnBothTeams=false, one star bought by both |
| kickoffSequenceActivationsCount | c | bb2020/shared/step_init_feeding.rs::blitz_turn_activation_adds_activations_count_report; a Blitz! / Quick Snap turn with an activation limit |
| kickoffSequenceActivationsExhausted | c | bb2020/step_apply_kickoff_result.rs::quick_snap_ends_when_active_players_exhausted_before_cap; the same turn run out |
| lookIntoMyEyesRoll | c | bb2020/step_look_into_my_eyes.rs::successful_roll_adds_look_into_my_eyes_roll_report_and_skill_use_report; as LookIntoMyEyes |
| masterChefRoll | c | mechanic/mixed/state_mechanic.rs::handle_chef_rolls_emits_event_per_roll; a bought Master Chef |
| modifiedDodgeResultSuccessful | c | bb2020/move_/step_move_dodge.rs::swift_as_the_breeze_is_offered_before_the_dodge_reroll_and_passes_the_dodge; Gretchen Wächter's Incorporeal saving a dodge (bb2020/move/StepMoveDodge.java:359-440), fielded 64 games |
| prayerAmount | c | bb2020/step_prayers.rs::tv_difference_emits_prayer_amount_report; prayers from a TV gap or a purchase |
| prayerWasted | c | inducements/mixed/prayers/intensive_training_handler.rs tests; a prayer with no target |
| riotousRookies | c | step/phase/inducement/step_riotous_rookies.rs::each_rookie_rolls_a_gender; bought Riotous Rookies |
| showStarReRoll | c | bb2020/step_end_turn.rs::star_of_the_show_is_offered_on_a_touchdown_and_grants_a_drive_reroll; a touchdown by Count Luthor (bb2020/StepEndTurn.java:511), fielded 80 games |
| showStarReRollLost | c | bb2020/step_end_turn.rs::one_drive_rerolls_are_taken_back_out_of_the_pool_at_end_of_drive; the same re-roll unused at drive end |
| throwAtStallingPlayer | c | bb2020/step_stalling_player.rs::failed_roll_adds_report; as StallingPlayer |
| weatherMageResult, weatherMageRoll | c | step/mixed/inducements/step_weather_mage.rs::handle_select_weather_adds_changed_report, ::execute_step_adds_weather_mage_roll_report; a bought Weather Mage |
| wizardUse | c | step/mixed/step_wizard.rs::wizard_use_in_wizard_mode_adds_report; a bought Wizard |
| apothecaryChoice | b | Igor / regeneration + apothecary choice |
| doubleHiredStaff | b | allowStaffOnBothTeams=false with the same staff bought by both |
| inducement | b | an inducement used in play (Igor, Mortuary Assistant, Plague Doctor) |
| modifiedPassResult | b | Skrull Halfheight's Strong Passing Game changing a pass result (bb2020/pass/StepPass.java:282), fielded 68 games |
| passBlock | b | a Pass Block player moving in the window (step/mixed/pass/StepPassBlock.java); squads carry it, not drawn |
| pilingOn | b | no bb2020 roster, star or squad carries Piling On: a squad with it |
| pumpUpTheCrowdReRollLost | b | a Pump Up the Crowd kick-off re-roll expiring at drive end |
| weepingDaggerRoll | b | no bb2020 roster, star or squad carries Weeping Dagger: a squad with it |

Roll events (9): cardEffectRoll a (empty card set); safeThrowRoll a (no bb2020 producer);
weepingDaggerRoll b; biasedRefRoll, bribesRoll, lookIntoMyEyesRoll, masterChefRoll c (as the reports;
biasedRefRoll also step_referee.rs::opponent_biased_referee_rolls_for_an_unspotted_foul);
balefulHexRoll n (report balefulHex reached 24); specialEffectRoll n (spellEffectRoll reached 2,292).

## bb2025

Steps (12):

| id | class | evidence / what fields it |
|---|---|---|
| InitKickTeamMate, KickTeamMate, KickTeamMateDoubleRolled, EndKickTeamMate | a | only pusher generator/bb2016/KickTeamMate.java:25-43; a bb2025 kick runs the TTM sequence (bb2025/move/StepInitMoving.java:228, bb2025/ttm/StepInitThrowTeamMate.java:172) |
| KickoffScatterRollAskAfter | f | generator/bb2025/Kickoff.java:39-40 pushes it at every kick-off when askForKickAfterRoll is on; the green options cell askForKickAfterRoll=true bb2025 (`D:/ffb_options/cert24/summary.txt:60`, 10 games) runs it; the options suite keeps no step counts |
| ThrowARock | f | green bb2025 tapes use Throw a Rock 5 times; bb2025/inducements/StepInitInducement.java:138-140 pushes it |
| WeatherMage | f | green bb2025 tapes use the Weather Mage once; StepInitInducement.java:135-136 |
| Wizard | f | green bb2025 tapes cast the Wizard (clientWizardSpell 7); StepInitInducement.java:131-133 |
| PileDriver, DropActingPlayer | c | as bb2020; squads black_orc_sk, ogre_sk, old_world_alliance_treeman_sk; bb2025/block/StepEndBlocking.java:209 |
| Prayer | c | step/bb2025/step_prayer.rs (7); pushed by bb2025/start/StepPrayers.java:120 only for bought or TV-gap prayers: a purchase cell |
| QuickBite | c | step/mixed/step_quick_bite.rs (16); bb2025/shared/StepCatchScatterThrowIn.java:413; Guffle Pusmaw fielded 108 star-suite + 20 skill-suite games |

Reports (41):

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
| biasedRef | c | step/action/foul/step_referee.rs::opponent_biased_referee_rolls_for_an_unspotted_foul; a bought Biased Referee |
| bribesRoll | c | bb2025/foul/step_bribes.rs::a_successful_bribe_keeps_the_fouler; bought Bribes |
| defectingPlayers | c | bb2025/end/step_player_loss.rs::defecting_players_report_added_when_eligible_player_exists |
| doubleHiredStaff | c | bb2025/start/step_buy_inducements.rs::infamous_staff_join_and_are_lost_to_both_when_hired_twice |
| doubleHiredStarPlayer | c | bb2025/start/step_buy_inducements.rs::a_star_both_teams_hire_is_lost_to_both_when_not_allowed_on_both_teams |
| inducement | c | bb2025/mutliblock/step_apothecary_multiple.rs::a_chosen_regeneration_is_re_rolled_with_the_inducement; an inducement used in play |
| kickoffSequenceActivationsCount | c | bb2025/kickoff/step_apply_kickoff_result.rs::quick_snap_move_pushes_trap_door_and_re_enters; a Blitz! / Quick Snap turn (bb2025/kickoff/StepApplyKickoffResult.java:617) |
| kickoffSequenceActivationsExhausted | c | bb2025/kickoff/step_apply_kickoff_result.rs::quick_snap_ends_when_active_players_exhausted_before_cap; the same turn run out (StepApplyKickoffResult.java:621-666) |
| mascotUsed | c | step/util_server_re_roll.rs::a_successful_mascot_re_rolls_and_spends_the_mascot; a bought Team Mascot |
| masterChefRoll | c | bb2025/start/step_master_chef.rs::chef_roll_emits_master_chef_roll_event_and_report; a bought Master Chef |
| prayerAmount | c | bb2025/start/step_prayers.rs::tv_gap_adds_prayer_amount_report |
| prayerEnd | c | factory/mixed/prayer_handler_factory.rs tests; a drive / half prayer ending |
| prayerRoll | c | bb2025/step_prayer.rs::first_run_reports_the_roll_with_team_name_and_side |
| prayerWasted | c | inducements/mixed/prayers/intensive_training_handler.rs tests |
| pumpUpTheCrowdReRollLost | c | bb2025/step_end_turn.rs::each_expiring_one_drive_re_roll_is_reported_in_java_s_order |
| riotousRookies | c | step/phase/inducement/step_riotous_rookies.rs::each_rookie_rolls_a_gender |
| skillWasted | c | bb2025/step_baleful_hex.rs::skill_wasted_report_on_end_player_action; a declared special with no target |
| throwAtPlayer | c | bb2025/inducements/step_throw_a_rock.rs::report_throw_at_player_added_on_eligible_target; the Throw a Rock kick-off result hitting a player |
| trapDoor | c | step/mixed/move_/step_trap_door.rs::trap_door_report_added_on_roll; a trapdoor pitch (Treacherous Trapdoor prayer) |
| weatherMageResult, weatherMageRoll | c | step_weather_mage.rs tests (as bb2020) |
| wizardUse | c | step/mixed/step_wizard.rs::wizard_use_in_wizard_mode_adds_report |
| apothecaryChoice | b | Igor / regeneration + apothecary choice |
| passBlock | b | a Pass Block player moving in the window |

Roll events (9): cardEffectRoll a (no cards); safeThrowRoll, weepingDaggerRoll a (no bb2025
producer); biasedRefRoll, bribesRoll, masterChefRoll, prayerRoll c (as the reports); balefulHexRoll n
(report balefulHex reached 31); specialEffectRoll n (spellEffectRoll reached 2,759).

Inducements on the green tapes (5): bugmansXXXXXX, extraTeamTraining, infamousStaff,
mortuaryAssistant, plagueDoctor b: a purchase cell (all but infamousStaff are in COVERAGE_INDUCEMENTS
:6623-6626; staff through coverageStaff).

Prayers (2): FAN_INTERACTION c (inducements/bb2025/prayers/fan_interaction_handler.rs, 4 tests);
BLESSED_STATUE_OF_NUFFLE c (inducements/bb2025/prayers/blessed_statue_of_nuffle_handler.rs, 4 tests). The
data id was upstream's later name `BLESSING_OF_NUFFLE` (44a4a49ff); fixed 12-14 to the 3.2.0 oracle's
BLESSED_STATUE_OF_NUFFLE (inducement/bb2025/Prayer.java:93), name kept as the FUMBBL tapes spell it. Only
census.py reads that file. No bb2025 engine game rolled a prayer: a purchase or TV-gap cell.

Client commands on the 119 green tapes (25):
- a, no Java handler: blitzTargetSelected, clientJourneymen.
- a, handled only by other editions' classes: clientPettyCash, clientBuyCard (bb2016),
  clientSelectCardToBuy, clientUseIgors (bb2020).
- b, handled in bb2025, not on the tapes: clientBlitzMove, clientUseReRollForTarget, clientKickTeamMate
  (bb2025/move/StepEndMoving.java:163; bb2025 clients kick with clientThrowTeamMate), clientSwoop,
  clientUseApothecaries, clientSetBlockTargetSelection, clientUnsetBlockTargetSelection,
  clientSynchronousMultiBlock, clientBlockOrReRollChoiceForTarget, clientPileDriver, clientUseChainsaw,
  clientUseFumblerooskie, clientPrayerSelection, clientUseTeamMatesWisdom, clientThrowKeg,
  clientKickOffResultChoice, clientUseMultiBlockDiceReRoll, clientPickUpChoice, clientPuntToCrowd.
  Fielded by more tapes (replay suite / BC set), not by the options suite.

## For U4.3

What would field the b and c rows, grouped:

1. **An inducement-purchase cell** (`--coverage-bias` with gold to spend, each edition): Wizard,
   WeatherMage, Prayers / Prayer, the reports bribesRoll, biasedRef, masterChefRoll, riotousRookies,
   wizardUse, weatherMageRoll / Result, mascotUsed, prayerAmount / Roll / End / Wasted, inducement,
   apothecaryChoice, the bb2025 tape inducements and prayers; with allowStarOnBothTeams /
   allowStaffOnBothTeams false: doubleHiredStarPlayer, doubleHiredStaff.
2. **A bb2016 cards cell** (FFB_CARDS + FFB_BUY_CARDS): PlayCard, playCard, cardDeactivated,
   cardEffectRoll, the card inducement.
3. **Agent rules under the bias**: accept Pile Driver (PileDriver, DropActingPlayer bb2020 / bb2025);
   declare Look Into My Eyes (bb2020); score with Count Luthor (showStarReRoll / Lost bb2020); pass with
   Skrull (modifiedPassResult bb2020); dodge with Gretchen (modifiedDodgeResultSuccessful bb2020);
   cross-race pass / hand-off (animosityRoll bb2016).
4. **Squad data** (a decision): a bb2016 Kick Team-Mate carrier (4 KTM steps, kickTeamMateRoll); a
   bb2020 Stab + Multiple Block player (ReportStabInjury); bb2020 Piling On and Weeping Dagger carriers.
5. **More seeds on fielded cells**: StallingPlayer / throwAtStallingPlayer (enableStallingCheck bb2020),
   QuickBite (Guffle), passBlock, kickoffSequenceActivations* (Blitz! / Quick Snap), pumpUpTheCrowdReRollLost
   bb2020, skillWasted, throwAtPlayer, trapDoor (bb2025), defectingPlayers, noPlayersToField and
   passDeviate (bb2016).
