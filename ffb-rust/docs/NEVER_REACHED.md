# Never-reached report kinds (cert20 census)

FINISH_BACKLOG R1.3: every report kind Java defines that the cert20 census (`docs/COVERAGE_CENSUS.md`,
frozen `20dc5c4be`, 8,684 games) never saw, per edition, classified. Checked against the cert21
census (12-09): every cert21 zero is listed; three kinds cert20 reached and cert21 did not are
added below, each with its test. Three layers:

1. **Not in the edition:** Java's ReportFactory registers no class for the id in that edition
   (`@RulesCollection`; Rust's generated `report_factory_table.rs`). Java cannot produce it there.
2. **No producer in the edition:** the class exists, but every `new ReportX(` in ffb-server sits in a
   class of another edition (or there is none at all). Java cannot produce it there.
3. **Reachable by code:** a producer runs in the edition; the owner is the backlog item that will
   field it, or the reason Java cannot reach it in a headless game.

## bb2016

**Not in bb2016 (75):** allYouCanEat, animalSavagery, balefulHex, biasedRef, blitzRoll, blockReRoll, breatheFire, briberyAndCorruptionReRoll, brilliantCoachingReRoll, cardsAndInducementsBought, catchOfTheDay, cheeringFans, chompRemoved, chompRoll, cloudBurster, dedicatedFans, dodgySnackRoll, doubleHiredStaff, event, fanFactor, freePettyCash, fumblerooskie, gettingEvenRoll, hitAndRun, indomitable, kickTeamMateFumble, kickoffDodgySnack, kickoffOfficiousRef, kickoffSequenceActivationsCount, kickoffSequenceActivationsExhausted, kickoffTimeout, lookIntoMyEyesRoll, mascotUsed, modifiedDodgeResultSuccessful, modifiedPassResult, officiousRefRoll, oldPro, pickMeUp, placedBallDirection, playerEvent, prayerAmount, prayerEnd, prayerRoll, prayerWasted, prayersAndInducementsBought, projectileVomit, pumpUpTheCrowdReRoll, pumpUpTheCrowdReRollLost, puntDirectionRoll, puntDistanceRoll, quickSnapRoll, raidingParty, saboteurRoll, selectBlitzTarget, selectGazeTarget, showStarReRoll, showStarReRollLost, skillUseOtherPlayer, skillWasted, solidDefenceRoll, stallerDetected, steadyFootingRoll, swoopDirectionRoll, swoopDistanceRoll, teamCaptainRoll, teamEvent, thenIStartedBlastin, throwAtPlayer, throwAtStallingPlayer, thrownKeg, trapDoor, twoForOne, weatherMageResult, weatherMageRoll, winnings

**No producer in bb2016 (3):**

- `bombExplodesAfterCatch`: step/bb2020/special/StepInitBomb.java ['bb2020']
- `gameOptions`: no `new` anywhere in ffb-server
- `nervesOfSteel`: no `new` anywhere in ffb-server

**Reachable by code in bb2016 (22):**

- `animosityRoll`: R3.7: bb2016 Animosity on a roster that fields mixed races (not in the bb2016 squads)
- `apothecaryChoice`: R3.2: the apothecary's choice between two injury results (Igor / regeneration + apothecary)
- `bribesRoll`: R3.4: bought Bribes, used at a sending-off (options suite, inducement cells)
- `cardDeactivated`: R3.5: bb2016 cards (FFB_CARDS harness switch, gated in R3.5; options suite)
- `cardEffectRoll`: R3.5: bb2016 Witch's Brew card (FFB_CARDS, options suite)
- `defectingPlayers`: R3.6e: post-match player loss / defections (end-game state, options suite)
- `doubleHiredStarPlayer`: R3.4f: allowStarOnBothTeams off with the same star on both sides (options suite cell)
- `fumbblResultUpload`: Java-unreachable headless: FumbblRequestUploadResults runs only in the server's FUMBBL mode (R5.6d)
- `inducement`: R3.4: an inducement used in play (Igor, Mortuary Assistant, Bribes; options suite)
- `leader`: R3.2: a Leader re-roll gained / lost with the leader on or off the pitch
- `masterChefRoll`: R3.4: a bought Master Chef (options suite)
- `noPlayersToField`: R7.3: a team left with no player to set up (unit test territory)
- `passDeviate`: R3.2: a missed pass deviating (the agents rarely throw where it happens); R7.3
- `penaltyShootout`: R3.6c: overtime with a tie (options suite: overtime cells; reached in the R3.6 gates)
- `pilingOn`: R3.7 / R3.8: Piling On (bb2016 amazon_sk in the options suite; no bb2020 roster)
- `playCard`: R3.5: bb2016 cards (FFB_CARDS, options suite)
- `riotousRookies`: R3.4: bought Riotous Rookies (options suite)
- `swarmingPlayersRoll`: R3.7: Swarming (user ruling 11-20: not a bb2016 skill; no bb2016 roster fields it)
- `swoopPlayer`: R3.7: Swoop (user ruling 11-20: not a bb2016 skill)
- `timeoutEnforced`: Java-unreachable headless: needs the wall-clock turn timer (UtilServerTimer :38; R3.6d)
- `weepingDaggerRoll`: R3.7: Weeping Dagger (bb2016 / bb2020 star; user ruling 11-20: not a bb2016 skill)
- `wizardUse`: R3.4: a bought Wizard cast (options suite)

## bb2020

**Not in bb2020 (24):** cardsBought, chompRemoved, chompRoll, dodgySnackRoll, fanFactorRoll, gettingEvenRoll, inducementsBought, kickoffDodgySnack, kickoffRiot, kickoffThrowARock, mascotUsed, noPlayersToField, prayersAndInducementsBought, puntDirectionRoll, puntDistanceRoll, saboteurRoll, spectators, steadyFootingRoll, swoopDirectionRoll, swoopDistanceRoll, teamCaptainRoll, teamEvent, throwAtPlayer, winningsRoll

**No producer in bb2020 (5):**

- `biteSpectator`: step/bb2016/StepInitFeeding.java ['bb2016']
- `gameOptions`: no `new` anywhere in ffb-server
- `nervesOfSteel`: no `new` anywhere in ffb-server
- `pettyCash`: step/bb2016/start/StepPettyCash.java ['bb2016']
- `safeThrowRoll`: step/bb2016/pass/StepSafeThrow.java ['bb2016']

**Reachable by code in bb2020 (31, + 1 from cert21):**

- `cloudBurster`: reached in cert20, not in cert21 (dice); tested (`step/bb2020/pass/step_cloud_burster.rs`, StepCloudBurster)
- `apothecaryChoice`: R3.2: the apothecary's choice between two injury results (Igor / regeneration + apothecary)
- `biasedRef`: R3.4: a bought Biased Referee seeing a Sneaky Git foul (options suite)
- `bribesRoll`: R3.4: bought Bribes, used at a sending-off (options suite, inducement cells)
- `cardDeactivated`: Java-unreachable: bb2020's card set is empty (inducement/bb2020/Cards.java)
- `cardEffectRoll`: Java-unreachable: bb2020's card set is empty (inducement/bb2020/Cards.java)
- `defectingPlayers`: R3.6e: post-match player loss / defections (end-game state, options suite)
- `doubleHiredStaff`: R3.4f: allowStaffOnBothTeams with the same staff hired twice (options suite cell)
- `doubleHiredStarPlayer`: R3.4f: allowStarOnBothTeams off with the same star on both sides (options suite cell)
- `fumbblResultUpload`: Java-unreachable headless: FumbblRequestUploadResults runs only in the server's FUMBBL mode (R5.6d)
- `fumblerooskie`: R3.2: Fumblerooski declared by a carrier (agent rule exists; no fielding squad drew it)
- `inducement`: R3.4: an inducement used in play (Igor, Mortuary Assistant, Bribes; options suite)
- `kickoffSequenceActivationsCount`: R3.3: activations counted in a Blitz! / Quick Snap kick-off turn
- `kickoffSequenceActivationsExhausted`: R3.3: a Blitz! / Quick Snap kick-off turn out of activations
- `leader`: R3.2: a Leader re-roll gained / lost with the leader on or off the pitch
- `lookIntoMyEyesRoll`: R3.7: a Look Into My Eyes star (Gloriel / Eldril) choosing the special; the agents decline it
- `masterChefRoll`: R3.4: a bought Master Chef (options suite)
- `modifiedDodgeResultSuccessful`: R3.7: a dodge saved by its modifying skill (StepMoveDodge :463-553: bb2020 Incorporeal's canAddStrengthToDodge, the only skill with it, or a modifier-ignoring skill); not drawn
- `passBlock`: R3.7: a Pass Block player moving in the window (skill squads field it; not drawn)
- `penaltyShootout`: R3.6c: overtime with a tie (options suite: overtime cells; reached in the R3.6 gates)
- `pilingOn`: R3.7 / R3.8: Piling On (bb2016 amazon_sk in the options suite; no bb2020 roster)
- `playCard`: Java-unreachable: bb2020's card set is empty (inducement/bb2020/Cards.java)
- `prayerAmount`: R3.4: Prayers to Nuffle bought or granted by a TV gap (options suite, inducement cash)
- `prayerWasted`: R3.4: a prayer with no effect (options suite, inducement cash)
- `pumpUpTheCrowdReRollLost`: R3.3: a Pump Up the Crowd kick-off re-roll expiring at drive end
- `riotousRookies`: R3.4: bought Riotous Rookies (options suite)
- `throwAtStallingPlayer`: R3.6: the stalling throw (enableStallingCheck options cell)
- `timeoutEnforced`: Java-unreachable headless: needs the wall-clock turn timer (UtilServerTimer :38; R3.6d)
- `weatherMageResult`: R3.4: a bought Weather Mage (options suite)
- `weatherMageRoll`: R3.4: a bought Weather Mage (options suite)
- `weepingDaggerRoll`: R3.7: Weeping Dagger (bb2016 / bb2020 star; user ruling 11-20: not a bb2016 skill)
- `wizardUse`: R3.4: a bought Wizard cast (options suite)

## bb2025

**Not in bb2025 (14):** cardsAndInducementsBought, cardsBought, fanFactorRoll, inducementsBought, kickoffOfficiousRef, kickoffRiot, kickoffThrowARock, noPlayersToField, officiousRefRoll, skillUseOtherPlayer, spectators, swoopDistanceRoll, twoForOne, winningsRoll

**No producer in bb2025 (13):**

- `biteSpectator`: step/bb2016/StepInitFeeding.java ['bb2016']
- `bombExplodesAfterCatch`: step/bb2020/special/StepInitBomb.java ['bb2020']
- `cardEffectRoll`: inducements/bb2016/cards/WitchBrewHandler.java ['bb2016']; inducements/bb2020/cards/WitchBrewHandler.java ['bb2020']
- `cloudBurster`: skillbehaviour/bb2020/CloudBursterBehaviour.java ['bb2020']
- `gameOptions`: no `new` anywhere in ffb-server
- `nervesOfSteel`: no `new` anywhere in ffb-server
- `passDeviate`: step/bb2016/pass/StepMissedPass.java ['bb2016']; step/bb2020/pass/StepMissedPass.java ['bb2020']; step/bb2020/ttm/StepInitScatterPlayer.java ['bb2020']
- `pettyCash`: step/bb2016/start/StepPettyCash.java ['bb2016']
- `pilingOn`: skillbehaviour/bb2016/PilingOnBehaviour.java ['bb2016']; skillbehaviour/bb2020/PilingOnBehaviour.java ['bb2020']
- `safeThrowRoll`: step/bb2016/pass/StepSafeThrow.java ['bb2016']
- `selectGazeTarget`: step/bb2020/gaze/StepSelectGazeTarget.java ['bb2020']
- `teamEvent`: no `new` anywhere in ffb-server
- `weepingDaggerRoll`: skillbehaviour/bb2016/PilingOnBehaviour.java ['bb2016']; skillbehaviour/bb2020/PilingOnBehaviour.java ['bb2020']

**Reachable by code in bb2025 (32, + 2 from cert21):**

- `pumpUpTheCrowdReRoll`: reached in cert20, not in cert21 (dice); tested (`step/util_server_injury.rs`, handlePumpUp)
- `pumpUpTheCrowdReRollLost`: reached in cert20, not in cert21 (dice); tested (`step/bb2025/step_end_turn.rs`, the drive's lost re-rolls)
- `apothecaryChoice`: R3.2: the apothecary's choice between two injury results (Igor / regeneration + apothecary)
- `biasedRef`: R3.4: a bought Biased Referee seeing a Sneaky Git foul (options suite)
- `bribesRoll`: R3.4: bought Bribes, used at a sending-off (options suite, inducement cells)
- `cardDeactivated`: Java-unreachable: bb2025 has no cards
- `defectingPlayers`: R3.6e: post-match player loss / defections (end-game state, options suite)
- `doubleHiredStaff`: R3.4f: allowStaffOnBothTeams with the same staff hired twice (options suite cell)
- `doubleHiredStarPlayer`: R3.4f: allowStarOnBothTeams off with the same star on both sides (options suite cell)
- `fumbblResultUpload`: Java-unreachable headless: FumbblRequestUploadResults runs only in the server's FUMBBL mode (R5.6d)
- `inducement`: R3.4: an inducement used in play (Igor, Mortuary Assistant, Bribes; options suite)
- `kickoffSequenceActivationsCount`: R3.3: activations counted in a Blitz! / Quick Snap kick-off turn
- `kickoffSequenceActivationsExhausted`: R3.3: a Blitz! / Quick Snap kick-off turn out of activations
- `lookIntoMyEyesRoll`: R3.7: a Look Into My Eyes star (Gloriel / Eldril) choosing the special; the agents decline it
- `mascotUsed`: R3.2: the Team Mascot re-roll source (bought mascot, options suite)
- `masterChefRoll`: R3.4: a bought Master Chef (options suite)
- `passBlock`: R3.7: a Pass Block player moving in the window (skill squads field it; not drawn)
- `penaltyShootout`: R3.6c: overtime with a tie (options suite: overtime cells; reached in the R3.6 gates)
- `playCard`: Java-unreachable: bb2025 has no cards
- `prayerAmount`: R3.4: Prayers to Nuffle bought or granted by a TV gap (options suite, inducement cash)
- `prayerEnd`: R3.4: a prayer lasting the drive / half ends (options suite)
- `prayerRoll`: R3.4: Prayers to Nuffle (options suite, inducement cash)
- `prayerWasted`: R3.4: a prayer with no effect (options suite, inducement cash)
- `riotousRookies`: R3.4: bought Riotous Rookies (options suite)
- `showStarReRoll`: R3.2: Star of the Show's drive re-roll (bb2025 star fielded in the star suite; not yet drawn)
- `showStarReRollLost`: R3.2: Star of the Show's drive re-roll expiring (with showStarReRoll)
- `skillWasted`: R3.7: a declared special that finds no target (Baleful Hex / Catch of the Day / Look Into My Eyes)
- `teamCaptainRoll`: R3.2: the Team Captain re-roll source (bb2025 roster special rule, options suite)
- `throwAtPlayer`: R3.3: the bb2025 Throw a Rock kick-off result hitting a player
- `timeoutEnforced`: Java-unreachable headless: needs the wall-clock turn timer (UtilServerTimer :38; R3.6d)
- `trapDoor`: R3.7: a trapdoor pitch (option / pitch special rule), no suite cell yet
- `weatherMageResult`: R3.4: a bought Weather Mage (options suite)
- `weatherMageRoll`: R3.4: a bought Weather Mage (options suite)
- `wizardUse`: R3.4: a bought Wizard cast (options suite)
