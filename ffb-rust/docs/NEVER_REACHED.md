# Never reached (cert40h census, U8.1)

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

Carried to the cert40h census on 2026-12-22 (U8.1, the clean run on the head oracle: FFB_SERVER_REVISION=u14head,
upstream 45ff0dc89; `census.py cert40h --bc-set D:/ffb_bcset/cert40 --replay-suite D:/ffb_replay_suite/cert40`,
17:24, read-only). What changed in the evidence:

- **Oracle.** Every engine column is the head oracle's (views, star, cross, mirror, skill, options games); cert29
  certified 3.2.0. The census still takes its denominators from the 3.2.0 sources (`ffb-java/`: StepFactory
  registry, dialog sites, ReportFactory table, `data/prayers`), so an id the head renamed or replaced is a zero
  here (class a, the head line named) while the head's own id shows as "seen but not built" (bb2025
  `reRollModifierChoice` 28,709, `reRollForTargetsProperties` 1) or as an unlisted prayer (`BLESSING_OF_NUFFLE`).
- **Seeds.** cert29 played fresh seeds; cert40h plays the fixed seed set (`scripts/seed_map.py`, 12-21). A
  mechanic one cert29 game drew can be absent from the fixed set's game for the same cell.
- **Views.** `--views-cert` defaults to the cert itself when its five view roots exist, so the Rust step counts
  are cert40h's own views (head; star 4,012 and cross 4,012 complete, mirror x 3); cert29's were cert29's own
  (3.2.0; cross stopped at 2,527 cells).
- **Game suites.** The bias suite ran on 3.2.0 only (`bias_cert40`, `D:/ffb_scratch/cert40/cert40_chain.cmd`
  line 16), so the head census has no bias column; the cross suite's 4,012 green games were dropped by the
  census (it filtered every suite's verdict lines at 2 games per cell, the fixed set plays cross at 1; fixed in
  `census.py` after the run). A read-only scan of the green games of `cross_cert40h` and `bias_cert40` finds
  none of the zero report kinds, dialogs or roll events below, so neither gap changes a zero.
- **Tapes.** The BC set (1,000 bb2025 games) and the cert40 replay suite are read; they field the bb2025 client
  commands, inducements and prayers listed as reached below.

Reached at cert40h that were zeros at cert29: bb2020 report showStarReRollLost, report and roll event
lookIntoMyEyesRoll (1); bb2025 step Pro, report showStarReRollLost, dialog useApothecaries, inducements
mortuaryAssistant, plagueDoctor, prayers, client commands clientBlockOrReRollChoiceForTarget,
clientBuyInducements, clientPileDriver, clientPrayerSelection, clientPuntToCrowd, clientStartGame, clientSwoop,
clientSynchronousMultiBlock, clientUseMultiBlockDiceReRoll. bb2016 is unchanged.

New zeros at cert40h, each with its cause (the four causes the U8.1 review asked for: **head** = the head
oracle no longer reaches it or routes it otherwise; **source** = the evidence source changed; **draw** = a real
coverage loss of the fixed seed set; **census** = a denominator / script issue):

| edition | column | id | class | cause | reason |
|---|---|---|---|---|---|
| bb2020 | step | CatchOfTheDay | f | source | ran in two cert29 star-view games (gnome_vs_ogre rodney\|helmut, wood_elf_vs_halfling zolcath\|rodney); the cert40h views' games for those cells draw no Catch of the Day, but the cert40h engine suites report catchOfTheDay 5 / 5, whose only producer is bb2020/StepCatchOfTheDay.java:144 (head = 3.2.0, file identical) |
| bb2020 | step | QuickBite | f | draw | ran once in cert29's green star view (renegades_37730_vs_underworld guffle_pussmaw\|akhorne); no cert40h green game shows skillUse quickBite (star, cross, mirror, skill, options scanned). Head mixed/StepQuickBite.java is identical to 3.2.0's; Rust tests step/mixed/step_quick_bite.rs (16) |
| bb2020 | report | prayerWasted | c | draw | 2 / 2 in cert29's fresh-seed game suites (not its views, skill or options); the fixed set rolls 2,127 bb2020 prayers, none with nobody eligible (RandomSelectionPrayerHandler.java:23-24, DialogPrayerHandler.java:31-32, IntensiveTrainingHandler.java:42; same lines at head). Test inducements/mixed/prayers/intensive_training_handler.rs::a_player_with_nothing_to_learn_reports_the_prayer_wasted |
| bb2025 | steps | MultipleBlockFork, BlockRollMultiple, DauntlessMultiple, DoubleStrength, FoulAppearanceMultiple, DispatchDumpOff, ApothecaryMultiple | f | source | cert29's counts came from one star-view game (dwarf_vs_norse grim_ironjaw\|lord_borak); that cell's cert40h view game declares no Multiple Block. The skill suite fields it at head: dialog reRollBlockForTargetsProperties 16 (built only by bb2025/mutliblock/StepBlockRollMultiple.java:448 head, :446 at 3.2.0) and useApothecaries 1 (StepApothecaryMultiple.java:667 head, :366 at 3.2.0), in khemri_sk, nippon_sk and undead_sk games; the sequence is generator/bb2025/MultiBlock.java:32-41 and StepMultipleBlockFork.java:90-99 (head = 3.2.0, files identical); the census counts Rust steps from views only |
| bb2025 | step | Treacherous | f | draw | ran once in cert29's green star view (vampire_vs_goblin skrull_halfheight\|hakflem_skuttlespike); no cert40h green bb2025 game shows skillUse treacherous (bb2020 star games show 4). Head bb2025/StepTreacherous.java is identical to 3.2.0's (pushed from shared/StepInitSelecting.java:414, StepEndSelecting.java:404-407); Rust tests step/bb2025/step_treacherous.rs (16) |
| bb2025 | report | modifiedDodgeResultSuccessful | a | head | 3.2.0 bb2025/move/StepMoveDodge.java:463-553 adds it (6 sites); the head's StepMoveDodge has none: the modifier skill is chosen in the reRollModifierChoice dialog (:529-530) and reported as skillUse ADD_DODGE_MODIFIER / PASS_DODGE_WITHOUT_MODIFIERS (:543-546), upstream 0391fa3ec. Only bb2020/move/StepMoveDodge.java still adds it (:361-442) |
| bb2025 | report + roll event | teamCaptainRoll | a | head | 3.2.0 mechanic/bb2025/RollMechanic.java:411, :416-428, :435 roll Team Captain on every team re-roll; the head's useTeamReRoll (:411-418) has no Team Captain roll (upstream 5f36d8db7 "Remove re-roll saving from Team Captain"; head test RollMechanicTeamCaptainTest.java:113-115 asserts no TEAM_CAPTAIN_ROLL). cert29 had 1,734 |
| bb2025 | dialog | reRollForTargets | a | head | 3.2.0 builds it for both editions at skillbehaviour/mixed/AbstractStepModifierMultipleBlock.java:175; the head builds DialogReRollForTargetsPropertiesParameter for bb2025 (skillbehaviour/bb2025/AbstractStepModifierMultipleBlock.java:33, upstream 4f32a2865), seen once (reRollForTargetsProperties 1), and keeps reRollForTargets for bb2020 only (bb2020/AbstractStepModifierMultipleBlock.java:20; bb2020 reached 5) |
| bb2025 | dialog | opponentBlockSelectionProperties | c | draw | 2 in cert29, both one skill-suite game (bb2025 nippon_sk seed 1279555, fresh seed); the fixed nippon_sk seeds play Multiple Block but never leave the defender the die choice. Head bb2025/mutliblock/StepBlockRollMultiple.java:444 (3.2.0 :442), unchanged. Test bb2025/mutliblock/step_block_roll_multiple.rs::the_defender_picks_the_die_of_a_roll_that_is_not_the_attackers_choice (decideNextStep :317-325, createDefenderDialogParameter :441-443 at 3.2.0) |
| bb2025 | prayer | BLESSED_STATUE_OF_NUFFLE | f | census | rolled 6 times under the head's id BLESSING_OF_NUFFLE (head inducement/bb2025/Prayer.java:93, Prayers.java:15 roll 8; upstream 44a4a49ff "Fix blessing of nuffle"; 3.2.0 Prayer.java:93 is BLESSED_STATUE_OF_NUFFLE); the census denominator `data/prayers/bb2025_prayers.json` keeps the 3.2.0 id (U4.2) |

**Head denominators (U9.3), 2026-12-22.** The census can take its denominators from the head Java sources
(`python -I scripts/census.py cert40h --revision head`, head checkout `D:/ffb_scratch/u14_head`, upstream
45ff0dc89, read-only; output `D:/ffb_scratch/census_head/CENSUS_head.md` + `census_head.json`, 23:00; nothing
was played and `docs/CENSUS.md` is not regenerated until the next certificate). The evidence is cert40h's, with
the cross suite's green games now counted (the census.py fix after the U8.1 run), so some reached counts are
higher than in the paragraph above (bb2025 dialog reRollModifierChoice 39,508, reRollProperties 65,558). From
here on the Counts table, the unit-test-only line and the per-edition sections are on the head denominators;
`path:line` in the rows below marked "head" is under `D:/ffb_scratch/u14_head/ffb-server/src/main/java/com/fumbbl/ffb/server/`
(or `ffb-common/.../ffb/` for skills, reports and inducements). What the head denominators change:

- **Leave the zero list.** bb2025 prayer BLESSED_STATUE_OF_NUFFLE (the head's table lists BLESSING_OF_NUFFLE,
  rolled 6; bb2025 prayers 0 zeros of 16) and bb2025 dialog reRollForTargets (the head builds it for bb2020
  only, skillbehaviour/bb2020/AbstractStepModifierMultipleBlock.java:20; bb2020 reached 5). In bb2016
  reRollForTargets leaves the denominator too (3.2.0's site was the shared
  skillbehaviour/mixed/AbstractStepModifierMultipleBlock.java:175, class a since 12-22; the head has no bb2016
  site).
- **New zeros**, all upstream mechanics added after 3.2.0 that the Rust engine serves behind revision switches
  (`ffb-model/src/model/server_revision.rs`: SQUIG_RAGE, ILL_CARRY_YOU, DWARFEN_WISDOM, BRETONNIAN_PASTRIES,
  OPTIONAL_DODGE_MODIFIERS). Every one is ported and dispatched (`driver.rs` `make_step_for` builds StepSquigRage,
  StepEndSquigRage, StepIllCarryYou for bb2025); none is a parity gap, and no test below found a difference
  from the head Java (no engine change in U9.3).

| edition | column | id | class | why the 4,012 star + cross + mirror + skill + options games at head never field it |
|---|---|---|---|---|
| bb2025 | steps + report | SquigRage, EndSquigRage; report squigRage | c | **No carrier in `data/`**: no roster, star, team or skill-squad file names Squig Rage or Squig Restraint (the skill classes exist only at head, skill/bb2025/SquigRage.java:19-29, SquigRestraint.java:18; the head checkout's own `ffb-server/rosters/*.xml` carry neither, FUMBBL serves the roster). **And the agents cannot trigger it**: the roll is its own declaration, PlayerAction.SQUIG_RAGE, which the head accepts only for a player that must roll and refuses every other action for him (bb2025/shared/StepInitSelecting.java:145, util/bb2025/SquigRageService.java:32-50); neither harness declares it (no SQUIG_RAGE in `ffb-ai/.../parity` or `strategy`; Rust `agent/random_agent.rs` maps it to Move, "only the GUI declares it"). Pushed only from bb2025/shared/StepEndSelecting.java:410-414 (generator/bb2025/SquigRage.java:22-31); the report only from bb2025/StepSquigRage.java:170, :193, :211. Fielding it needs a roster position with the trait plus a declaring policy in both agents |
| bb2025 | step | IllCarryYou | c | **The carrier's skill is dropped in `data/`**: Grak and Crumbleberry are fielded (star suite), but `data/star_players/bb2025.json` lists "I'll Carry You" under `dropped_skills` (`scripts/build_star_catalog.py` drops what the 3.2.0 oracle cannot resolve; the head resolves it, skill/bb2025/special/IllCarryYou.java:52-69), so neither player has canCarryPartner and UtilPlayer.findPickUpPartners (ffb-common util/UtilPlayer.java:746-749) is empty. **And the agents cannot trigger it**: the step is pushed only by a CLIENT_USE_SKILL for a canCarryPartner skill (bb2025/shared/StepInitSelecting.java:475-483, generator/bb2025/IllCarryYou.java:19), which neither harness sends. StepPlaceCarriedPlayer (same mechanic) runs in every EndPlayerAction and is reached (512,436). Fielding it needs the star catalog rebuilt against the head skill set plus a use-skill policy in both agents |
| bb2025 | report | bretonnianPastriesRoll | c | **Never bought**: the only producer is util/bb2025/KnockoutReserveService.java:124, behind an inducement with Usage.KNOCKOUT_RESERVE and uses left (:38-39). The type exists only at head (ffb-common inducement/bb2025/InducementCollection.java:110-112; INDUCEMENT_BRETONNIAN_PASTRIES_MAX defaults to 0, factory/GameOptionFactory.java:119-120, 5 in local games, util/UtilServerStartGame.java:325-327); `data/inducements/bb2025_inducements.json` has no such entry and the agents' purchase list COVERAGE_INDUCEMENTS (ParityRunner.java:6759-6769 at head, Rust `agent/random_agent.rs`) does not name it, so no team's inducement set ever holds one. Fielding it needs "bretonnianPastries" in both purchase lists and a use answer to the apothecary dialog |
| bb2025 | report | dwarfenWisdomRoll | c | **Never bought**: StepDwarfenWisdom runs at every kick-off (16,652 runs in the views) and passes at bb2025/kickoff/StepDwarfenWisdom.java:203-209 because no inducement has Usage.RESETUP_D3_PLAYERS; the report is :253. dwarfenWisdom has no cost option (INDUCEMENT_DUMMY, InducementCollection.java:147-149) and enters a set only when a bought josefBugman inducement (Usage.BUGMAN, :139-141) is replaced at bb2025/start/StepBuyInducements.java:659-665, :713-725; josefBugman is not in COVERAGE_INDUCEMENTS, and the Josef Bugman the purchase cells hire is the roster's Infamous Staff position (coverageStaff, ParityRunner.java:7036-7059; an infamousStaff inducement, Usage.STAFF), which is not replaced. Fielding it needs "josefBugman" in both purchase lists and a use answer to the kick-off dialog |
| bb2016, bb2020 | dialogs | reRollModifierChoice, reRollProperties | a | the census lists them for every edition because their sites are in `util/` (util/bb2025/ReRollModifierChoiceDialogParameterFactory.java:66, ReRollPropertiesDialogParameterFactory.java:19), but the two factories are instantiated only by classes annotated `@RulesCollection(BB2025)`: mechanic/bb2025/RollMechanic.java:252 (:61), skillbehaviour/bb2025/JumpUpBehaviour.java:77 (:33), step/bb2025/move/StepJump.java:535, StepMoveDodge.java:530, StepPickUp.java:347, pass/StepIntercept.java:364, shared/StepCatchScatterThrowIn.java:794, ttm/StepRightStuff.java:359. bb2016 and bb2020 ask with DialogReRollParameter (reRoll reached 46,703 / 92,303). Rust the same: `ask_for_re_roll_modifier_choice*` is called from `step/bb2025/` and the bb2025-gated jump-up only, and `step/util_server_re_roll.rs::pro_raises_the_offer_when_the_team_reroll_bank_is_spent` asserts the bb2016 / bb2020 dialog is ReRoll. In bb2025 both are reached (39,508 / 65,558) |
| bb2016, bb2020 | client command | clientReRollModifierChoice | a | handled only by bb2025 classes: step/bb2025/move/StepMoveDodge.java:191, StepJump.java:168, StepPickUp.java:150, action/select/StepJumpUp.java:101, pass/StepIntercept.java:128, shared/StepCatchScatterThrowIn.java:224, ttm/StepRightStuff.java:170 (the answer to a dialog those editions never build, row above) |
| bb2025 | client command | clientReRollModifierChoice | c | the answer that picks a modifier combination in the reRollModifierChoice dialog (handlers as the row above). The dialog is reached 39,508 times, but the harness "never picks a modifier combination" and answers with CLIENT_USE_RE_ROLL / CLIENT_USE_SKILL (ParityRunner.java:2299-2318 at head; Rust agents the same), and the tapes (FUMBBL replays, BC set) were recorded by clients older than the command (upstream 0391fa3ec). Test `step/bb2025/move_/step_move_dodge.rs::optional_dodge_modifiers::break_tackle_is_an_option_of_the_rescue_dialog_at_1121` |

Tests for the c rows (each from the head Java lines it cites; the U9.3 ones are new, the others date from the
U1.5 ports): `step/bb2025/step_squig_rage.rs` (11; U9.3: `the_squig_rage_report_names_each_outcome_as_java_does`,
`a_used_team_re_roll_rolls_again_and_a_declined_one_rages`,
`the_squig_rage_sequence_runs_both_steps_on_the_live_driver`), `step/bb2025/step_end_squig_rage.rs` (3),
`step/bb2025/shared/step_end_selecting.rs::dispatch_squig_rage_pushes_select_first_squig_rage_last` (U9.3),
`step/bb2025/step_ill_carry_you.rs` (7),
`step/bb2025/shared/step_init_selecting.rs::using_ill_carry_you_pushes_select_and_its_sequence_from_the_switch_on`
(U9.3), `util/knockout_reserve_service.rs::the_pastries_roll_report_carries_team_player_roll_and_success` (U9.3;
`step/bb2025/shared/step_apothecary.rs` and `mutliblock/step_apothecary_multiple.rs` reach the roll through
both apothecary steps), `step/bb2025/kickoff/step_dwarfen_wisdom.rs::the_wisdom_roll_report_and_dialog_carry_the_d3_and_the_allowed_amount`
(U9.3).

**Carried to the cert41h census (U9.5), 2026-12-23.** cert41 is the full re-run after the U9.1 engine fixes
(`python -I scripts/census.py cert41h --revision head --replay-suite D:/ffb_replay_suite/cert41`, read-only,
06:31, output `D:/ffb_scratch/cert41/census_cert41h.md` + `.json`; run before the BC set had finished, so
without its tapes). Compared with the cert40h head census above (`census_head.json`):

- **Denominators:** identical in every column and edition.
- **Engine-side zeros** (step ids, report kinds, roll events, dialogs, prayers, stars): the same sets, id for
  id, in all three editions. No new zero, none now reached. The Rust step run counts from the views are equal
  for every step of every edition (the fixed seed set, and the nine fixes of U9.1, five in `25fc9d1a5` and four
  in `19e13ea63`, are in paths no suite game reaches).
- **Counts:** no report or dialog count is lower. They are higher only by the bias suite, which cert41 ran on
  the head for the first time (a `game-bias` column: 174 / 240 / 246 games), so the counts quoted above from
  cert40h read at cert41h: bb2025 dialogs reRollModifierChoice 40,851 and reRollProperties 67,770; reRoll bb2016
  48,839, bb2020 95,540; bb2020 prayer rolls 2,643 (2,563 in `census_head.json`). Unchanged: bb2025 reRollForTargetsProperties 1, bb2020
  reRollForTargets 5, PlaceCarriedPlayer 512,436, DwarfenWisdom 16,652, bb2025 prayer rolls 110,
  BLESSING_OF_NUFFLE 6.
- **Tape columns:** bb2016 (client commands 42, inducements 1) and bb2020 (26, 4) unchanged. bb2025 with the
  BC set (1,000 / 1,000 green, done 12:53): client commands 19, inducements 5, the cert40h sets id for id.
  Without the BC tapes the 06:31 census showed 28 and 8: the 9 commands and 3 inducement kinds that only the BC
  set fields (clientBlockOrReRollChoiceForTarget, clientBuyInducements, clientPileDriver,
  clientPrayerSelection, clientPuntToCrowd, clientStartGame, clientSwoop, clientSynchronousMultiBlock,
  clientUseMultiBlockDiceReRoll; mortuaryAssistant, plagueDoctor, prayers). `docs/CENSUS.md` was regenerated
  with the BC set at 13:04 (`python -I scripts/census.py cert41h --revision head --bc-set cert41 --replay-suite
  D:/ffb_replay_suite/cert41 --out docs/CENSUS.md --json D:/ffb_scratch/cert41/census_cert41h.json`); its zero
  sets equal `census_head.json`'s in every column of every edition.

The classes, the Counts table and the unit-test-only figures below are therefore unchanged at cert41h.

## Counts

On the head denominators (zero counts from `D:/ffb_scratch/census_head/census_head.json`). The 3.2.0 denominators
gave: bb2016 dialogs 11 of 32, client commands 41 of 67; bb2020 dialogs 14 of 45, client commands 25 of 67;
bb2025 step ids 22 of 178, report kinds 25 of 148, dialogs 15 of 46, client commands 18 of 67, prayers 1 of 16;
the other rows are the same.

| Edition | column | zeros | a | f | b | c | n |
|---|---|---:|---:|---:|---:|---:|---:|
| bb2016 | step ids (of 120) | 9 | 3 | 6 | 0 | 0 | |
| bb2016 | report kinds (of 88) | 13 | 8 | | 0 | 5 | |
| bb2016 | roll events (of 34) | 5 | 2 | | 0 | 1 | 2 |
| bb2016 | dialogs (of 33) | 12 | 5 | 3 | 0 | 4 | |
| bb2016 | inducements on tapes (of 11) | 1 | 0 | 1 | 0 | 0 | |
| bb2016 | client commands on tapes (of 68) | 42 | 35 | | 7 | 0 | |
| bb2020 | step ids (of 174) | 16 | 5 | 10 | 0 | 1 | |
| bb2020 | report kinds (of 138) | 16 | 13 | 1 | 0 | 2 | |
| bb2020 | roll events (of 44) | 5 | 3 | | 0 | 0 | 2 |
| bb2020 | dialogs (of 47) | 16 | 3 | 3 | 0 | 10 | |
| bb2020 | inducements on tapes (of 20) | 4 | 1 | | 0 | 3 | |
| bb2020 | client commands on tapes (of 68) | 26 | 10 | | 16 | 0 | |
| bb2025 | step ids (of 185) | 25 | 4 | 17 | 0 | 4 | |
| bb2025 | report kinds (of 151) | 28 | 20 | | 0 | 8 | |
| bb2025 | roll events (of 46) | 7 | 4 | | 0 | 1 | 2 |
| bb2025 | dialogs (of 47) | 14 | 1 | 3 | 0 | 10 | |
| bb2025 | inducements on tapes (of 24) | 5 | 0 | | 0 | 5 | |
| bb2025 | client commands on tapes (of 68) | 19 | 6 | | 12 | 1 | |
| bb2025 | prayers (of 16) | 0 | 0 | 0 | 0 | 0 | |

Class b is 0 in every engine-side column; the b that remain are the tape columns' client commands (bb2016 7,
bb2020 16, bb2025 12; "Open b rows").

Prayers: 0 zeros in bb2020 (2,127 prayer rolls in the engine suites) and, on the head's table, in bb2025
(110 prayer rolls, BLESSING_OF_NUFFLE 6); bb2016 has no prayer table. Stars: 0 zeros in every edition.

**Unit test only (c), for the certificate (head denominators):** bb2016 10 (5 reports, 1 roll event,
4 dialogs); bb2020 16 (1 step, 2 reports, 10 dialogs, 3 inducement kinds; cert29: 7); bb2025 29 (4 steps,
8 reports, 1 roll event, 10 dialogs, 5 inducement kinds, 1 client command; briberyAndCorruptionReRoll is class a
at the head). On the 3.2.0 denominators: 10 / 16 / 22; the 7 more in bb2025 are the head's Squig Rage, I'll Carry
You, Bretonnian Pastries, Dwarfen Wisdom and modifier-choice ids (U9.3). Before the 12-22 unit tests of the open
b rows: 7 / 3 / 8 (3.2.0 denominators). Roll events repeat their report's mechanic. (cert24: 23 / 32 / 32; most
of the difference is evidence the cert24 census did not read, and U4.3's cells.)

**Head-only ids** (reached; in the head denominators, absent from the 3.2.0 ones): bb2025 dialogs
reRollModifierChoice 39,508 (the head's dodge-modifier / re-roll choice; 28,709 before the cross suite was
counted) and reRollForTargetsProperties 1; bb2025 prayer BLESSING_OF_NUFFLE 6; bb2025 steps PlaceCarriedPlayer
512,436 and DwarfenWisdom 16,652 runs in the views.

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

Dialogs (12; head denominators, U9.3: reRollForTargets, an a row on the 3.2.0 denominators, has no bb2016 site
at head, see below the table):

| id | class | evidence / what fields it |
|---|---|---|
| reRollModifierChoice, reRollProperties | a | head: built only by util/bb2025/ReRollModifierChoiceDialogParameterFactory.java:66 and ReRollPropertiesDialogParameterFactory.java:19, which only `@RulesCollection(BB2025)` classes instantiate (mechanic/bb2025/RollMechanic.java:252, skillbehaviour/bb2025/JumpUpBehaviour.java:77, six step/bb2025 classes; the U9.3 table above); bb2016 asks with DialogReRollParameter (reRoll 46,703) |
| selectSkill | a | only site inducements/mixed/prayers/IntensiveTrainingHandler.java:40, a prayer; bb2016 has no prayers |
| swarming, swarmingError | a | only sites skillbehaviour/bb2016/SwarmingBehaviour.java:64, :126; Swarming is not a bb2016 skill (user ruling 11-20) |
| startGame | f | every game; answered before the logged loop (ParityRunner.java:524-525) |
| kickoffReturn | f | StepKickoffReturn.java:167; KickoffReturn on the Java stack at 25 logged decisions in cert40h (cert27: 13) (the return's own Select sequence); shown under INIT_SELECTING, not logged (ParityRunner.java:549) |
| concedeGame | f | AbstractStep.java:260 on a CLIENT_CONCEDE_GAME request; the agents never concede, the green tapes do (clientConcedeGame 2); tapes keep no dialog log |
| useIgor | c | bb2016/step_apothecary.rs::a_failed_regeneration_offers_the_igor_and_its_answer_is_applied; a bought Igor and a failed regeneration (bb2016/StepApothecary.java:252) |
| passBlock | c | bb2016/pass/step_pass_block.rs::an_available_blocker_shows_the_pass_block_dialog (and ::a_blocker_out_of_reach_reports_no_pass_block_and_shows_no_dialog); a Pass Block player able to move in the pass window (bb2016/pass/StepPassBlock.java:234-275, dialog :270) |
| pettyCash | c | bb2016/start/step_petty_cash.rs::both_teams_with_treasury_are_asked_in_turn_and_their_answers_are_reported (and ::the_higher_valued_away_team_is_asked_first); a team with 50k+ treasury and forceTreasuryToPettyCash off (bb2016/start/StepPettyCash.java:57-68, :95-159); the suites' teams transfer without the dialog (report pettyCash 1,480) |
| setupError | c | mechanic/mixed/setup_mechanic.rs::an_illegal_setup_shows_the_setup_error_dialog_with_each_message, ::the_too_few_players_messages_and_the_swarming_line (mechanic/mixed/SetupMechanic.java:74-116, dialog :112) and bb2016/step_setup.rs::an_illegal_setup_shows_the_setup_error_dialog_and_asks_again (bb2016/StepSetup.java:107-157); an illegal setup ended, both agents place legal setups |

Not in the head's bb2016 denominator (so not one of the 12): reRollForTargets. On the 3.2.0 denominators it is
a zero of class a (12-22): the only site is skillbehaviour/mixed/AbstractStepModifierMultipleBlock.java:175, and
its only subclasses are mixed/DauntlessBehaviour.java (`@RulesCollection` BB2020 + BB2025, :39-40) and the
bb2020 / bb2025 FoulAppearanceBehaviour; the step they modify, mixed/multiblock/StepDauntlessMultiple, is
registered for BB2020 + BB2025 only. No bb2016 class builds it; the head has no bb2016 site at all.

Inducements on tapes (1): card f (no bb2016 tape holds one; the cards cell buys and plays them,
playCard 60).

Client commands on the 92 tapes (42; head denominators):
- a, no Java handler in any edition: blitzTargetSelected, clientJourneymen.
- a, handled only by classes bb2016 does not register: clientReRollModifierChoice (head: seven step/bb2025
  classes, the U9.3 table above), targetSelected, clientUseReRollForTarget,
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

Steps (16):

| id | class | evidence / what fields it |
|---|---|---|
| InitKickTeamMate, KickTeamMate, KickTeamMateDoubleRolled, EndKickTeamMate | a | only pusher generator/bb2016/KickTeamMate.java:25-43 (`@RulesCollection(BB2016)` :14); a bb2020 kick runs the TTM sequence (bb2020/move/StepInitMoving.java:222, bb2020/ttm/StepInitThrowTeamMate.java:171) |
| PlayCard | a | bb2020's card set is empty (ffb-common inducement/bb2020/Cards.java:11) |
| Prayers | f | the U4.3 purchase / prayer cells: reports prayerAmount 10, prayerRoll 2,127 in cert40h (bb2020/start/StepBuyCardsAndInducements.java:677 pushes it) |
| WeatherMage | f | report weatherMageRoll 70 / 70 in cert40h |
| Wizard | f | report wizardUse 60 / 60 in cert40h |
| PileDriver, DropActingPlayer | f | the pileDriver cell: dialog pileDriver 15 in cert40h (generator/mixed/PileDriver.java:25,38 from bb2020/block/StepEndBlocking.java:201) |
| StallingPlayer | f | report throwAtStallingPlayer 1 in cert27's game suites, 0 in cert29's and cert40h's (bb2020/StepEndTurn.java:621-634) |
| InitLookIntoMyEyes, LookIntoMyEyes | f | report lookIntoMyEyesRoll 1 / 1 in cert40h's engine suites, produced only by bb2020/StepLookIntoMyEyes.java:137 (no view game ran it); tests step/mixed/step_init_look_into_my_eyes.rs (5), step/bb2020/step_look_into_my_eyes.rs (16) |
| CatchOfTheDay | f | report catchOfTheDay 5 / 5 in cert40h's engine suites; only producer bb2020/StepCatchOfTheDay.java:144. cert29 counted it in two star-view games, cert40h's view games for those cells draw none |
| QuickBite | f | ran once in cert29's green star view (renegades_37730_vs_underworld guffle_pussmaw\|akhorne_the_squirrel); none in cert40h's green games (fixed seed set). Head mixed/StepQuickBite.java = 3.2.0's; tests step/mixed/step_quick_bite.rs (16); pushed from bb2020/shared/StepCatchScatterThrowIn.java:447 |
| ReportStabInjury | c | step/bb2020/multiblock/step_report_stab_injury.rs (7); bb2020 StepMultipleBlockFork.java:119 for a Stab target of a Multiple Block (squad dark_elf_stabmb_sk, U4.3) |

Reports (16):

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
| prayerWasted | c | inducements/mixed/prayers/intensive_training_handler.rs::a_player_with_nothing_to_learn_reports_the_prayer_wasted; a prayer with nobody eligible (RandomSelectionPrayerHandler.java:23-24, DialogPrayerHandler.java:31-32, IntensiveTrainingHandler.java:42). Reached 2 / 2 in cert29's fresh-seed game suites; the fixed seed set's 2,127 bb2020 prayer rolls draw none |
| throwAtStallingPlayer | f | 1 in cert27's game suites, 0 in cert29's and cert40h's draws; a player stalling with the ball at turn end (bb2020/StepEndTurn.java:621-634) |
| passBlock | a | mixed/pass/StepPassBlock.java:224-227 adds ReportPassBlock only when `findPassBlockers(.., true)` is empty while `findPassBlockers(.., false)` (:142-146) is not; ffb-common mechanics/mixed/OnTheBallMechanic.java:19-28 ignores `pCheckCanReach`, so the two sets are the same and the report is never added |

Roll events (5): cardEffectRoll a (empty card set); safeThrowRoll a (no bb2020 producer);
weepingDaggerRoll a (as the report); balefulHexRoll n (report balefulHex reached); specialEffectRoll n
(spellEffectRoll reached).

Dialogs (16; head denominators):

| id | class | evidence / what fields it |
|---|---|---|
| reRollModifierChoice, reRollProperties | a | head: as bb2016 (util/bb2025 factories, instantiated only by `@RulesCollection(BB2025)` classes); bb2020 asks with DialogReRollParameter (reRoll 92,303) |
| pilingOn | a | only site skillbehaviour/bb2020/PilingOnBehaviour.java:141, whose `eligible()` is false (as the report) |
| startGame | f | as bb2016 |
| kickoffReturn | f | KickoffReturn on the Java stack at 91 logged decisions in cert40h (cert27: 150); shown under INIT_SELECTING (as bb2016) |
| concedeGame | f | the green bb2020 tapes concede (clientConcedeGame 10); the agents never do |
| briberyAndCorruptionReRoll | c | bb2020/foul/step_bribes.rs::a_natural_one_saved_by_a_biased_ref_asks_for_the_bribery_and_corruption_re_roll (bb2020/foul/StepBribes.java:149-163, :207-242, dialog :227) and bb2020/step_end_turn.rs::a_natural_one_saved_by_a_biased_ref_asks_for_the_bribery_and_corruption_re_roll (bb2020/StepEndTurn.java:178-190, :533-547, :806-841); an argue-the-call 1 that a Biased Referee keeps from a ban, with Bribery and Corruption left |
| confirmEndAction | c | bb2020/step_select_blitz_target.rs::deselecting_an_acted_blitzer_asks_to_confirm_first (bb2020/StepSelectBlitzTarget.java:173-176, :231-237) and bb2020/gaze/step_select_gaze_target.rs::deselecting_an_acted_gazer_asks_to_confirm_first (gaze/StepSelectGazeTarget.java:159-160, :213-218); the acting player deselected after he has acted; the StepInitSelecting site (:149) is not logged |
| invalidSolidDefence | c | bb2020/step_apply_kickoff_result.rs::more_moved_players_than_allowed_show_the_invalid_solid_defence_dialog (bb2020/StepApplyKickoffResult.java:277-296, :324-328); more players moved in a Solid Defence than rolled |
| kickOffResult | c | bb2020/kickoff/step_kickoff_result_roll.rs::the_overtime_kick_off_result_dialog_and_both_answers (bb2020/kickoff/StepKickoffResultRoll.java:58-62, :72, :79-101); overtime with a kick-off result the coach chooses |
| passBlock | c | mixed/pass/step_pass_block.rs::an_on_the_ball_player_shows_the_pass_block_dialog_in_bb2020_and_bb2025 (step/mixed/pass/StepPassBlock.java:224-267, dialog :262); an On the Ball player able to move in the pass window |
| setupError | c | mechanic/mixed/setup_mechanic.rs (as bb2016) and bb2020/kickoff/step_setup.rs::an_illegal_setup_shows_the_setup_error_dialog_and_asks_again (bb2020/kickoff/StepSetup.java:99-145) |
| swarmingError | c | skill_behaviour/bb2020/swarming_behaviour.rs::more_swarmers_than_allowed_show_the_swarming_error_dialog (skillbehaviour/bb2020/SwarmingBehaviour.java:49-69, :131-148, dialog :64); the agents place within the limit |
| useChainsaw | c | mixed/foul/step_pile_driver.rs::a_chainsaw_player_is_asked_and_both_answers_leave_the_step (step/mixed/foul/StepPileDriver.java:76-125, dialog :106); a Pile Driver by a Chainsaw player |
| useMortuaryAssistant, useMortuaryAssistants | c | bb2020/step_apothecary.rs::the_mortuary_assistant_and_plague_doctor_question_and_both_answers (bb2020/StepApothecary.java:133-144, :235-270, dialog :267) and bb2020/multiblock/step_apothecary_multiple.rs::failed_regenerations_are_put_to_the_mortuary_assistant, ::a_selected_casualty_re_rolls_its_regeneration_with_the_inducement (multiblock/StepApothecaryMultiple.java:344); a bought Mortuary Assistant and a failed Regeneration |

Inducements on the bb2020 tapes (4): card a (empty card set, inducement/bb2020/Cards.java:11);
mortuaryAssistant, plagueDoctor, prayers c (no green bb2020 tape holds one; prayers are rolled in the
engine suites, the other two are in COVERAGE_INDUCEMENTS): mortuaryAssistant and plagueDoctor by
bb2020/step_apothecary.rs::the_mortuary_assistant_and_plague_doctor_question_and_both_answers and
::a_plague_apothecary_spends_the_plague_doctor_inducement (bb2020/StepApothecary.java:237-252, :285-292);
prayers by bb2020/start/step_buy_cards_and_inducements.rs::tv_is_published_only_with_the_prayers_sequence
(bb2020/start/StepBuyCardsAndInducements.java:677).

Client commands on the 300 bb2020 tapes (26; head denominators):
- a, no Java handler: blitzTargetSelected, clientJourneymen.
- a, handled only by other editions' classes: clientPettyCash, clientBuyCard (bb2016); clientPickUpChoice,
  clientKeywordSelection, clientUseHatred, clientPositionSelection, clientPuntToCrowd,
  clientReRollModifierChoice (bb2025; head, the U9.3 table above).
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

Steps (25; head denominators, of 185):

| id | class | evidence / what fields it |
|---|---|---|
| SquigRage, EndSquigRage | c | head only (U9.3). No roster, star or squad in `data/` carries Squig Rage, and neither agent declares PlayerAction.SQUIG_RAGE (head bb2025/shared/StepInitSelecting.java:145 takes no other action from such a player); pushed from bb2025/shared/StepEndSelecting.java:410-414. Tests step/bb2025/step_squig_rage.rs (11, with `the_squig_rage_sequence_runs_both_steps_on_the_live_driver`), step_end_squig_rage.rs (3), shared/step_end_selecting.rs::dispatch_squig_rage_pushes_select_first_squig_rage_last |
| IllCarryYou | c | head only (U9.3). Grak and Crumbleberry are fielded without the skill (`data/star_players/bb2025.json` `dropped_skills`: "I'll Carry You"), and neither agent sends the CLIENT_USE_SKILL that pushes it (head bb2025/shared/StepInitSelecting.java:475-483). Tests step/bb2025/step_ill_carry_you.rs (7), shared/step_init_selecting.rs::using_ill_carry_you_pushes_select_and_its_sequence_from_the_switch_on |
| InitKickTeamMate, KickTeamMate, KickTeamMateDoubleRolled, EndKickTeamMate | a | only pusher generator/bb2016/KickTeamMate.java:25-43; a bb2025 kick runs the TTM sequence (bb2025/move/StepInitMoving.java:228, bb2025/ttm/StepInitThrowTeamMate.java:172) |
| KickoffScatterRollAskAfter | f | generator/bb2025/Kickoff.java:39-40 pushes it at every kick-off when askForKickAfterRoll is on; the green options cell askForKickAfterRoll=true bb2025 runs it; the options suite keeps no step counts |
| ThrowARock | f | green bb2025 tapes use Throw a Rock (throwARock used 65); bb2025/inducements/StepInitInducement.java:138-140 pushes it |
| WeatherMage | f | report weatherMageRoll 60 / 60 in cert40h; StepInitInducement.java:135-136 |
| Wizard | f | report wizardUse 60 / 60 in cert40h; StepInitInducement.java:131-133 |
| Prayer | f | report prayerRoll 110 / 110 in cert40h (bb2025/start/StepPrayers.java:120) |
| PileDriver, DropActingPlayer | f | the pileDriver cell: dialog pileDriver 13 in cert40h (bb2025/block/StepEndBlocking.java:209) |
| InitLookIntoMyEyes, LookIntoMyEyes | f | each ran once in cert24's green client views (the cert27 census's step counts), none in cert29's or cert40h's views; the U4.3 lookIntoMyEyes cell declares Look Into My Eyes |
| MultipleBlockFork, BlockRollMultiple, DauntlessMultiple, DoubleStrength, FoulAppearanceMultiple, DispatchDumpOff, ApothecaryMultiple | f | the cert40h skill suite plays Multiple Block at head: dialog reRollBlockForTargetsProperties 16 (only site bb2025/mutliblock/StepBlockRollMultiple.java:448 head, :446 at 3.2.0) and useApothecaries 1 (StepApothecaryMultiple.java:667 head, :366 at 3.2.0) in khemri_sk, nippon_sk and undead_sk games; the sequence generator/bb2025/MultiBlock.java:32-41 + StepMultipleBlockFork.java:90-99 (identical at head and 3.2.0) runs all seven before that dialog. cert29's counts were one star-view game (dwarf_vs_norse grim_ironjaw\|lord_borak_the_despoiler); the census counts Rust steps from the views only |
| Treacherous | f | ran once in cert29's green star view (vampire_vs_goblin skrull_halfheight\|hakflem_skuttlespike); no cert40h green bb2025 game shows skillUse treacherous. Head bb2025/StepTreacherous.java = 3.2.0's (pushed from shared/StepInitSelecting.java:414, StepEndSelecting.java:404-407); tests step/bb2025/step_treacherous.rs (16) |
| QuickBite | c | step/mixed/step_quick_bite.rs (16); bb2025/shared/StepCatchScatterThrowIn.java:413; Guffle Pusmaw fielded |

Pro is reached in cert40h (2 runs, star view; cert29's zero row is dropped).

Reports (28; head denominators, of 151):

| kind | class | evidence / what fields it |
|---|---|---|
| squigRage | c | head only (U9.3); only producer bb2025/StepSquigRage.java:170, :193, :211 (as the steps). step/bb2025/step_squig_rage.rs::the_squig_rage_report_names_each_outcome_as_java_does |
| bretonnianPastriesRoll | c | head only (U9.3); only producer util/bb2025/KnockoutReserveService.java:124, a bought Bretonnian Pastries used on a knocked-out player; not in `data/inducements` nor in the agents' purchase list (ParityRunner.java:6759-6769). util/knockout_reserve_service.rs::the_pastries_roll_report_carries_team_player_roll_and_success |
| dwarfenWisdomRoll | c | head only (U9.3); only producer bb2025/kickoff/StepDwarfenWisdom.java:253, a Dwarfen Wisdom inducement, which only a bought josefBugman inducement yields (bb2025/start/StepBuyInducements.java:659-665); not in the agents' purchase list. step/bb2025/kickoff/step_dwarfen_wisdom.rs::the_wisdom_roll_report_and_dialog_carry_the_d3_and_the_allowed_amount |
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
| modifiedDodgeResultSuccessful | a | head: the head's bb2025/move/StepMoveDodge.java adds no such report (3.2.0 adds it at :463-553); the modifier skill is picked in the reRollModifierChoice dialog (:529-530) and reported as skillUse ADD_DODGE_MODIFIER / PASS_DODGE_WITHOUT_MODIFIERS (:543-546), upstream 0391fa3ec. cert29: 5 / 5 |
| teamCaptainRoll | a | head: the head's mechanic/bb2025/RollMechanic.java useTeamReRoll (:411-418) rolls no Team Captain (3.2.0 :411, :416-428, :435); upstream 5f36d8db7 "Remove re-roll saving from Team Captain", head test RollMechanicTeamCaptainTest.java:113-115. cert29: 1,734 / 1,734 |
| defectingPlayers | c | bb2025/end/step_player_loss.rs::defecting_players_report_added_when_eligible_player_exists |
| lookIntoMyEyesRoll | c | bb2025/step_look_into_my_eyes.rs::successful_roll_adds_look_into_my_eyes_roll_report_and_skill_use_report; Boa never next to the carrier (U4.3) |
| prayerEnd | c | factory/mixed/prayer_handler_factory.rs tests; a drive / half prayer ending |
| prayerWasted | c | inducements/mixed/prayers/intensive_training_handler.rs tests |
| skillWasted | c | bb2025/step_baleful_hex.rs::skill_wasted_report_on_end_player_action; a declared special with no target |
| passBlock | a | as bb2020: mixed/pass/StepPassBlock.java:224-227 with OnTheBallMechanic.java:19-28 (both blocker sets are the same) |

showStarReRollLost is reached in cert40h (1 / 1; cert29's b row is dropped).

Roll events (7): cardEffectRoll a (no cards); safeThrowRoll, weepingDaggerRoll a (no bb2025 producer);
teamCaptainRoll a (head, as the report); lookIntoMyEyesRoll c (as the report); balefulHexRoll n (report
balefulHex reached); specialEffectRoll n (spellEffectRoll reached).

Dialogs (14; head denominators, of 47: a 1, f 3, c 10). reRollForTargets is not in the head's bb2025 denominator
(an a row on the 3.2.0 denominators, where bb2025 has 15 zeros: a 2, f 3, c 10): the head builds DialogReRollForTargetsPropertiesParameter for bb2025
(skillbehaviour/bb2025/AbstractStepModifierMultipleBlock.java:33, upstream 4f32a2865; reached as
reRollForTargetsProperties 1) and reRollForTargets for bb2020 only
(skillbehaviour/bb2020/AbstractStepModifierMultipleBlock.java:20); 3.2.0 built it for both at
skillbehaviour/mixed/AbstractStepModifierMultipleBlock.java:175 (cert29: 1).

| id | class | evidence / what fields it |
|---|---|---|
| startGame | f | as bb2016 |
| kickoffReturn | f | KickoffReturn on the Java stack at 93 logged decisions in cert40h (cert27: 163); shown under INIT_SELECTING |
| concedeGame | f | the green bb2025 tapes concede (clientConcedeGame 41); the agents never do |
| briberyAndCorruptionReRoll | a | head: neither bb2025 site can build it at the head (D:/ffb_scratch/u14_head, read 12-22). bb2025/StepEndTurn.java: the dialog (:566) needs `playerIdsNaturalOnes` non-empty (:554), and its only `add` (:834) sits in the else of `if (canBeReRolled && coachBanned) … else if (coachBanned)` (:828-836) under `if (canBeReRolled)`; canBeReRolled needs `roll == 1` (:825-826) and coachBanned is `isCoachBanned(roll)` on the natural roll (:817; DiceInterpreter.java:234-236 `roll < 2`), so a re-rollable 1 always takes :828-829 (`reRollArgue`, the re-roll used at once) and :834 is dead. bb2025/foul/StepBribes.java: the dialog (:227) is the `else if (couldReRoll)` of `if (couldReRoll && coachBanned)` (:223-226); couldReRoll needs `roll == 1` (:221) and coachBanned is `isCoachBanned(roll)` (:218), so :224-225 always re-roll. Upstream 5f95b1d62 (Rust switch ARGUE_THE_CALL_NATURAL_BAN; bb2025/step_end_turn.rs::a_natural_one_bans_the_coach_despite_a_biased_referee_from_the_switch_on). At 3.2.0 StepEndTurn.java:821 banned on the modified roll and a Biased Referee kept a natural 1 from a ban, which showed the dialog (:564): that path keeps its unit test, bb2025/step_end_turn.rs::a_natural_one_saved_by_a_biased_ref_asks_for_the_bribery_and_corruption_re_roll. bb2020 stays c: the head's bb2020 classes still ban on the modified roll (bb2020/StepEndTurn.java:820, bb2020/foul/StepBribes.java:218) |
| confirmEndAction | c | bb2025/step_select_blitz_target.rs::deselecting_an_acted_blitzer_asks_to_confirm_first (bb2025/StepSelectBlitzTarget.java:165-168, :223-229) (StepInitSelecting :153 is not logged) |
| invalidSolidDefence | c | bb2025/kickoff/step_apply_kickoff_result.rs::a_moved_player_that_was_not_chosen_shows_the_invalid_solid_defence_dialog (bb2025/kickoff/StepApplyKickoffResult.java:286-297, :365-376) |
| kickOffResult | c | bb2025/kickoff/step_kickoff_result_roll.rs::the_overtime_kick_off_result_dialog_and_both_answers (bb2025/kickoff/StepKickoffResultRoll.java:58, :72, :88-99) |
| kickSkill | c | bb2025/kickoff/step_kickoff_scatter_roll_ask_after.rs::a_kick_player_is_asked_after_the_roll_and_both_answers_place_the_ball (bb2025/kickoff/StepKickoffScatterRollAskAfter.java:88-103, :115-181, dialog :132); a Kick player when the kick-off scatter is asked after the roll |
| passBlock | c | mixed/pass/step_pass_block.rs::an_on_the_ball_player_shows_the_pass_block_dialog_in_bb2020_and_bb2025 (step/mixed/pass/StepPassBlock.java:224-267, dialog :262) |
| opponentBlockSelectionProperties | c | bb2025/mutliblock/step_block_roll_multiple.rs::the_defender_picks_the_die_of_a_roll_that_is_not_the_attackers_choice; a Multiple Block whose defender picks the die (bb2025/mutliblock/StepBlockRollMultiple.java:444 head, :442 at 3.2.0; unchanged). cert29's 2 were one skill-suite game on a fresh seed (bb2025 nippon_sk s1279555); the fixed nippon_sk seeds play Multiple Block but never hand the defender the choice |
| reRollRegenerationMultiple | c | bb2025/mutliblock/step_apothecary_multiple.rs::several_failed_regenerations_are_asked_together, ::a_chosen_regeneration_is_re_rolled_with_the_inducement, ::a_mascot_re_rolls_a_multi_block_regeneration_from_the_switch_on; a failed regeneration of a Multiple Block casualty (bb2025/mutliblock/StepApothecaryMultiple.java:684 at 3.2.0, :964-969 head); useApothecaries is reached in cert40h (1) |
| setupError | c | mechanic/bb2025/setup_mechanic.rs::an_illegal_setup_shows_the_setup_error_dialog_with_each_message, ::the_too_few_players_messages_and_a_fixed_setup (mechanic/bb2025/SetupMechanic.java:73-126, dialog :122) and bb2025/kickoff/step_setup.rs::an_illegal_setup_shows_the_setup_error_dialog_and_asks_again (bb2025/kickoff/StepSetup.java:65-109) |
| swarmingError | c | bb2025/kickoff/step_swarming.rs::more_swarmers_than_rolled_show_the_swarming_error_dialog (bb2025/kickoff/StepSwarming.java:79-82, :100-122, :177-197, dialog :118) |
| useChainsaw | c | mixed/foul/step_pile_driver.rs::a_chainsaw_player_is_asked_and_both_answers_leave_the_step (step/mixed/foul/StepPileDriver.java:76-125, dialog :106) |

Inducements on the green tapes (5): bretonnianPastries, bugmansXXXXXX, dwarfenWisdom, infamousStaff,
josefBugman c: no green bb2025 tape holds one (the pregame purchase cells buy through COVERAGE_INDUCEMENTS /
coverageStaff; their reports name no kind). Tests: bretonnianPastries
bb2025/shared/step_apothecary.rs::used_pastries_on_a_two_put_the_player_in_reserves (and
util/knockout_reserve_service.rs); bugmansXXXXXX
bb2025/step_end_turn.rs::bugmans_xxxxxx_re_rolls_a_natural_one_ko_recovery_once,
::bugmans_xxxxxx_adds_to_ko_recovery_from_the_switch_on; dwarfenWisdom
bb2025/kickoff/step_dwarfen_wisdom.rs::the_re_setup_reactivates_locked_players_only_from_its_switch;
infamousStaff bb2025/start/step_buy_inducements.rs::infamous_staff_join_and_are_lost_to_both_when_hired_twice;
josefBugman bb2025/start/step_buy_inducements.rs::a_bought_josef_bugman_is_replaced_from_the_dwarfen_wisdom_switch_on. mortuaryAssistant, plagueDoctor and prayers are reached in
cert40h (the BC set's tapes start at the pregame).

Prayers (0; head denominators): the head's table lists roll 8 as BLESSING_OF_NUFFLE (head
inducement/bb2025/Prayer.java:93, Prayers.java:15; upstream 44a4a49ff), rolled 6 times in cert40h. On the 3.2.0
denominators (`data/prayers/bb2025_prayers.json`, Prayer.java:93 at 3.2.0) its old id BLESSED_STATUE_OF_NUFFLE
was the one zero (class f).

Client commands on the green tapes (19; head denominators):
- c, handled in bb2025, answered otherwise by the agents and newer than the tapes: clientReRollModifierChoice
  (head bb2025/move/StepMoveDodge.java:191 and six more step/bb2025 classes, the U9.3 table above); test
  step/bb2025/move_/step_move_dodge.rs::optional_dodge_modifiers::break_tackle_is_an_option_of_the_rescue_dialog_at_1121.
- a, no Java handler: blitzTargetSelected, clientJourneymen.
- a, handled only by other editions' classes: clientPettyCash, clientBuyCard (bb2016),
  clientSelectCardToBuy, clientUseIgors (bb2020).
- b, handled in bb2025, not on the tapes: clientBlitzMove, clientUseReRollForTarget, clientKickTeamMate
  (bb2025/move/StepEndMoving.java:163; bb2025 clients kick with clientThrowTeamMate),
  clientUseApothecaries, clientSetBlockTargetSelection, clientUnsetBlockTargetSelection, clientUseChainsaw,
  clientUseFumblerooskie, clientUseTeamMatesWisdom, clientThrowKeg, clientKickOffResultChoice,
  clientPickUpChoice.
- Reached in cert40h (BC set and cert40 replay suite): clientStartGame, clientBuyInducements, clientSwoop,
  clientSynchronousMultiBlock, clientBlockOrReRollChoiceForTarget, clientPileDriver, clientPrayerSelection,
  clientUseMultiBlockDiceReRoll, clientPuntToCrowd.

## Open b rows

Still b: the client commands of the tape columns only (bb2016 7, bb2020 16, bb2025 12). They count a net
command id on recorded tapes; the decoding is crates/ffb-server, and the engine path behind each is
tested with its step. More tapes field them.

Closed on 2026-12-22 with Rust unit tests from the Java classes (class c, the test named in each row):
the passBlock dialog (all editions), the setup / swarming error dialogs, pettyCash (bb2016), the Bribery
and Corruption re-roll, kick-off-result, invalid Solid Defence, confirm-end-action and kick-skill dialogs,
the Multiple Block regeneration dialog, Mortuary Assistant, Chainsaw Pile Driver and the tape-only
inducement kinds. Three rows became class a on the Java evidence: the passBlock report (bb2020, bb2025)
and bb2016's reRollForTargets dialog (on the 3.2.0 denominators; the head's bb2016 denominator does not hold
it). The bb2025 defender's die choice of a Multiple Block
(opponentBlockSelectionProperties, a fixed-seed-set loss at cert40h) is c since its unit test (12-22).

Head mechanics that are c only because the suites' setup cannot field them (U9.3, 12-22; each needs a data or
agent change in BOTH harnesses, then a re-certification): Squig Rage (a roster position with the trait, and
agents that declare the SQUIG_RAGE roll), I'll Carry You (the star catalog rebuilt against the head skill set
so Grak and Crumbleberry keep the skill, and agents that send its use-skill), Bretonnian Pastries and Josef
Bugman / Dwarfen Wisdom (both names in the agents' purchase lists, with their dialog answers), and a modifier
pick in the reRollModifierChoice dialog (clientReRollModifierChoice).
