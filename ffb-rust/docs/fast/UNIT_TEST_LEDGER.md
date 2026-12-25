# Unit-test ledger: engine tests and their ffb-fast counterparts (F14.3)

Date: 2026-12-24. Read from the fast-core tree `ffb-fast-wt/ffb-rust` (branch fast-core).
Rule (steps/mod.rs, rule 7): fast unit tests come from the cited engine file's own tests, for
the paths that are ported.

## How to read this ledger

Status of each engine test:

- **P** (PORTED): a fast test checks the same behaviour. Fast tests are consolidated: one fast
  test usually covers 2-5 engine tests and often cites them by name in its doc comment.
- **PARTIAL**: part of the behaviour is checked; the missing part is named.
- **a**: not ported, because the fast step or path is not ported. It hands back
  (`Flow::Unported` / `Recv::Unknown`), or the step kind is not wired (`rules::ported`).
- **b**: not ported, but the fast step and path are ported and no fast test checks this
  behaviour. These are real gaps: the tests to write now.
- **c**: not applicable to the fast design: JSON round trips, report and event text, dialog
  contents, GUI decorations (dice, track numbers, move squares, markings), engine hook-state and
  parameter plumbing the fast payload does not have, and assertions about BB2016/BB2020 only.
  A test whose only assertion is a decoration is c. A test where a decoration is cleared along
  the way keeps the status of its main assertion.
- **d**: covered only by the differential runner (fast vs machine). In the core scope no
  test has this class any more: the 15 generator tests of the TTM, Foul and ScatterPlayer
  sequences got shape tests on 2026-12-24. The randomized fast-path tests are listed with the
  fast-only tests.

How the matching was done:

- The behaviour of each engine test is its name. The names are sentences, so the name is the
  one-line statement.
- Matching used three things: the fast test names, the engine names cited in backticks in the
  fast doc comments (811 citations), and the Ported/Unported lists in each fast step's module
  doc. A sample of uncertain rows was checked against the fast test bodies.
- When a parameter matters only to an unported branch, its `set_parameter_*` test is class a.
- Rows are compact: under each engine file, the tests are grouped by status, and each group
  names the fast test(s) that cover it.

## Summary

**The direct answer, core scope (2,270 engine tests):**

| Status | Tests | Share |
|---|---|---|
| Ported (P) | 1,353 | 60 % |
| PARTIAL | 0 | |
| b: the step is ported, the test is missing | 0 | 0 % |
| a: the path is not ported yet | 472 | 21 % |
| c: not applicable to the fast design | 445 | 20 % |
| d: differential runner only | 0 | |

Of the 1,825 core tests that apply (all but c), 1,353 are ported (74 %). The 472 a rows wait for their path to be ported; no b row is left. The merge round (12-25, after the merge of fast-core into fast-core-ind: StepThrowARock and the ThrowARock generator wired, the Throw a Rock answer of the inducement window; the foul of Fouling Frenzy with the FOUL_FOR_SPP kind, Under Scrutiny, `sneakyGitBanToKo` and CHAINSAW_TURNOVER allAvBreaks) moved 14 rows: 7 of inducements from a to P (step_throw_a_rock.rs), 7 of generators (throw_a_rock.rs: 5 a to P, 2 a to c, the base-revision shape); outside the core, step_foul.rs's Fouling Frenzy tests got injury.rs `a_foul_rolls_with_its_assists_and_dirty_player` and `the_foul_for_spp_kind_packs`, action/foul/step_referee.rs referee.rs `ban_to_ko_looks_at_the_sneaky_gits_armour_dice` and `under_scrutiny_spots_a_broken_armour`, step_eject_player.rs eject_player.rs `ban_to_ko_knocks_a_sneaky_git_out`, step_foul.rs foul.rs `all_av_breaks_ends_the_turn_on_a_broken_armour`; injury.rs `the_inducement_rock_packs_in_the_mode_defender` and the bridge's ledger.rs `inducements_bought_and_used_are_itemised` have no engine test of their own. The 12-25 inducement round (the inducement window's answer, StepWizard with the fireball and the zap, StepWeatherMage, the fireball's injury, the Biased Referee) moved 5 rows from a to P: 3 in special (step_special_effect.rs, the fireball), 2 in inducements (step_init_inducement.rs); outside the core, mixed/step_wizard.rs got wizard.rs `the_prompt_and_the_cancel`, `lightning_and_a_team_without_a_wizard_change_nothing`, `the_fireball_hits_every_player_around_the_target`, `the_zap_hits_the_player_on_the_target`; mixed/inducements/step_weather_mage.rs weather_mage.rs `the_options_are_the_distinct_weathers_around_the_sum`, `the_mage_rolls_and_waits`, `the_answers`; injury_type_fireball.rs special_effect.rs `the_fireball_bonus_goes_on_the_armour_or_the_injury`; action/foul/step_referee.rs `opponent_biased_referee_rolls_for_an_unspotted_foul` referee.rs `the_biased_referees_of_the_opponent_roll`; the options foulBonus / foulBonusOutsideTacklezone of injury_type_foul.rs `foul_armour_roll` (no engine test) injury.rs `the_foul_bonus_options_add_one_to_the_armour`. (The merge of fast-core into fast-core-ind, 12-25: the rows of both sides kept; the totals recounted from the area rows.) The Solid Defence and Charge choices, the blitz turn, the keg and All You Can Eat (12-25 eighth run: ApplyKickoffResult's chosen players with the KICKOFF_CHOICE action, StepBlitzTurn, StepThrowKeg and StepEndThrowKeg with the ThrowKeg generator, the keg declaration and dispatch, StepAllYouCanEat and StepEndBomb's sent-off roll) moved 15 rows from a to P: 7 of kickoff (step_apply_kickoff_result.rs 2, step_blitz_turn.rs 5), 2 of shared (step_init_selecting.rs, step_end_selecting.rs), 6 of generators (throw_keg.rs); outside the core, mixed step_throw_keg.rs (throw_keg_steps.rs: no_acting_player_returns_next_step, acting_player_without_can_throw_keg_returns_next_step, set_parameter_target_player_id, set_parameter_rejects_unknown, beer_barrel_bash_marks_skill_used_and_rolls, successful_throw_publishes_drop_player_context, fumble_roll_1_hits_thrower_and_publishes_drop_player_context, failed_throw_with_no_reroll_returns_next_step, failed_throw_reroll_offer_stores_the_offered_source, decline_reroll_clears_re_roll_source; c json_round_trip_fields), step_end_throw_keg.rs (4 P, c json_round_trip_end_turn), step_all_you_can_eat.rs (bomb_steps.rs: no_thrower_returns_next, high_roll_succeeds_without_reroll_offer, low_roll_pushes_bribes_and_eject_player_sequences, an_accepted_re_roll_rolls_again_and_a_declined_one_ejects, reroll_offer_returns_continue_action_with_prompt; c the report and event tests) and step_end_bomb.rs all_you_can_eat_two_bomb_chain (`all_you_can_eat_throws_a_second_bomb`) got fast tests. The Zoat's gaze, Bullseye and Putrid Regurgitation (12-25 seventh run: StepAutoGazeZoat wired with its generator, the AUTO_GAZE_ZOAT declaration and dispatch; StepInitScatterPlayer's Bullseye reduction and re-roll questions with coordinateFrom / coordinateTo / reRolling in nine-bit squares; StepEndBlocking's Putrid Regurgitation question, both answers and PUTRID_REGURGITATION_MOVE; StepBlockRoll's added die of the target selection's `canAddBlockDie` skill) moved 26 rows from a to P: 13 of root steps (step_auto_gaze_zoat.rs), 6 of generators (auto_gaze_zoat.rs), 5 of ttm (step_init_scatter_player.rs), 2 of block (step_end_blocking.rs); block_roll.rs `the_target_selections_skill_adds_a_block_die` has no engine test of its own. Wisdom of the White Dwarf, Raiding Party and the blitz target's skill grant (12-25: StepWisdomOfTheWhiteDwarf and StepRaidingParty wired with the Raiding Party generator, the Wisdom grant's tables and `Acting::wisdom_target`, `cleanup_granted_skills_on_deselect`, the used skill of StepSelectBlitzTarget with the Frenzied Rush / Slashing Nails grant) moved 22 rows: 17 of root steps from a to P (wisdom 10, raiding party 5, select_blitz_target 2), 2 of root steps from c to P (wisdom's set_parameter_returns_false, raiding party's second cancel test, now behaviour checks), 3 of generators from a to P (raiding_party.rs). The tracked skill enhancements (12-25: the table's `Grant` with the table without the enhancement, `end_feeding::remove_tracked_effects` at StepEndFeeding and StepRemoveTargetSelectionState) and the blitz block question of StepInitSelecting (the `blitz_block_skill_pending` inference, the plain block on a declined skill, a selection that runs the step again) moved 3 rows from a to P: 2 of root steps (step_select_blitz_target.rs blitz_end_spends_frenzied_rush_and_removes_frenzy, blitz_end_without_acting_keeps_frenzied_rush), 1 of shared (step_init_selecting.rs gored_blitzer_second_pass_asks_for_the_blitz_block_choice). The injury modification of the block (12-25: `injury::handle_block_modified` / `block_with_modification`, the alternate result in `Scalars::modified`, StepHandleDropPlayerContext's skill-use question and both answers) moved 1 row of shared from a to P (step_handle_drop_player_context.rs an_attacker_side_modification_asks_the_attacker_from_the_switch_on); outside the core, the modification files (crushing_blow_modification.rs, av_or_inj_modification.rs, brutal_block / savage_mauling / bb2025 slayer_modification.rs, krump_and_smash) are cited by injury.rs `a_modification_gives_an_alternate_result_or_none`, which replaces `a_modification_that_gives_no_alternate_is_played`; injury.rs `the_block_armour_roll_agrees_with_the_plain_path`, drop_falling_players.rs `the_alternate_result_of_a_modification_is_held` and steady_footing.rs `a_kept_footing_drops_the_modified_injury_context` have no engine test of their own. The Quick Snap and High Kick placements, Secure the Ball, the MVP nominations of up to six players and the keg's injury (12-25: ApplyKickoffResult's PLACE_PLAYER, the SECURE_THE_BALL declaration through the general ActivatePlayer arm, the nominees in the MVP action's path, the KEG_HIT injury kind) moved 1 row of kickoff from a to P (step_apply_kickoff_result.rs quick_snap_move_pushes_trap_door_and_re_enters); outside the core, injury_type_keg_hit.rs got injury.rs `the_keg_hit_kind_packs`. Saboteur and Chomp (12-25: the Saboteur hook of StepDropFallingPlayers with the SABOTEUR / SABOTAGED injury kinds; StepChomp in full, the board's chomps with the ChompRemovalObserver, Trickster's release of the chomps, the CHOMP declaration) moved 21 rows from a to P: 14 in skill behaviours (saboteur_behaviour.rs), 5 in block (step_chomp.rs), 2 in shared (step_drop_falling_players.rs); outside the core, chomp_removal_observer.rs and field_model.rs `release_all_chomps_frees_both_directions` got board.rs tests, injury_type_saboteur.rs / injury_type_sabotaged.rs injury.rs tests. The bomb options and `allowBrawlerOnBothBlocks` became option bits and `swoopDistance` a scalar (12-25, no longer entry refusals): 3 rows moved, 2 a to P in special (step_init_bomb.rs no_catcher_reads_bomb_coordinate_from_field_model, step_special_effect.rs bomb_original_bombardier_is_same_as_player_and_option_disabled_suppresses_end_turn) and the b row of shared to P (step_catch_scatter_throw_in.rs, CATCH_WORKS_FOR_BOMBS); fast tests without an engine test of their own: block_roll.rs `allow_brawler_on_both_blocks_leaves_brawler_unmarked`, init_scatter_player.rs `a_set_swoop_distance_flies_that_far_without_a_die`, getting_even.rs `pro_alone_offers_the_re_roll_to_the_acting_player`, wrestle.rs `a_ball_and_chain_defender_takes_two_injuries`, move_dodge.rs `the_recorded_source_is_the_commands`, the bridge's `the_bomb_and_swoop_options_are_held`. The Hail Mary pass (12-25: StepHailMaryPass wired, the HMP declaration and dispatch, the Pass skill, team re-roll and Safe Pass rescues, the missed Hail Mary's scatter) moved 18 rows of step_hail_mary_pass.rs from a to P; StepGettingEven's command (any command runs the step again, a declined re-roll drops the source) moved handle_command_returns_next from c to P. The player on the ball picking up (PLAYER_ON_BALL_ID after Trickster, CLIENT_PICK_UP_CHOICE) got pick_up.rs `the_player_on_the_ball_picks_up`, and the team re-roll of a dump-off's interceptor (the 1121 rescue) pass_steps.rs `a_dump_off_interceptor_is_offered_the_team_re_roll`, both without an engine test of their own. (12-25: the summary rows had fallen 3 behind the area rows, 1,215 / 610; they follow the core total again.) The stalling penalty and Throw a Rock (12-25: `handle_staller`, `injury::handle_rock`, the rock outside the activation in Steady Footing) and the defender hit on the ground (12-25: the BlockProne / BlockStunned injury, `injury::handle_block_prone`) moved 9 rows of shared from a: 7 to P (stalling_extension.rs 3, step_stalling_player.rs 2, step_steady_footing.rs 1, step_drop_falling_players.rs 1), 2 to c (the stalled mark of the game result, not held). The re-roll dialog of a failed interception and of a failed catch with Catch now take a Pro player who is not the acting player (Pro is never listed for him): fast tests in pass_steps.rs `the_interception_question_its_answers_and_a_failed_roll` and catch_scatter_throw_in.rs, no engine test of their own. The punt (12-25: the four punt steps, the Punt generator, CATCH_PUNT, the PUNT declaration and dispatches) moved 38 rows from a to P: 30 in punt, 2 in move (step_stand_up.rs, step_end_moving.rs), 1 in shared (step_end_selecting.rs), 5 in generators. The bomb on a Ball & Chain player (12-25, `injury::handle_bomb`) got `a_ball_and_chain_player_hit_skips_the_armour_roll` from injury_type_bomb_with_modifier.rs `ball_and_chain_skips_the_armour_roll_from_the_switch_on` (outside the core). The Ball and Chain player placed prone and the pass's throw-in (12-25) moved 2 rows from a to P: 1 in block (step_breathe_fire.rs), 1 in pass (step_resolve_pass.rs). The dump-off and the interception terms (12-25: the offer, the DUMP_OFF pass, its interception and return; Cloud Burster against Very Long Legs; the Yoink candidate asked) moved 3 rows of pass from a to P (step_pass.rs 1, step_intercept.rs 2); outside the core, step/action/block/step_dump_off.rs got `the_answer_to_the_offer` and `the_end_of_the_dump_off_pass_restores_the_turn_mode` (6 engine names cited). The block family (12-24 night: Strip Ball, Watch Out!, `rightStuffCancelsTackle`, Grab in the dodge choice, the second chainsaw attack, the Ball & Chain move, block and injury) moved 4 rows of block from a to P: 3 in step_block_choice.rs, 1 in step_end_blocking.rs. Raising a dead player (12-24 evening) moved 2 rows of step_apothecary.rs from a to P. StepInitBlocking's wait and commands, the block-kind question and the Kick 'em / Putrid Regurgitation marks, and StepEndMoving's block defender, non-moving actions, dispatches and branch-5 tests (12-24) moved 20 rows from a to P: 6 in block, 14 in move. The chainsaw (12-24: StepBlockChainsaw's attack and kickback, StepFoulChainsaw, the chainsaw foul, the activation with and without a defender) moved 4 rows of step_block_chainsaw.rs from a to P. The DIVING_CATCH_CHOICE catcher choice (12-24) moved 3 rows of step_catch_scatter_throw_in.rs from a: 1 to P, 2 to c (they test the 3.2.0 DECLARE_DIVING_CATCH flow). The PickUp failures without a roll (no tackle zones, preventHoldBall / preventPickup) and the Drive Bonus accept on PickUp got fast tests with no engine counterpart. The foul of a victim with Iron Hard Skin and of a fouler or victim with a chainsaw (12-24) got fast tests from injury_type_foul.rs (outside the core: `iron_hard_skin_ignores_foul_assist_modifiers`, `dirty_player_adds_armor_modifier` / `dirty_player_adds_injury_modifier`, `non_chainsaw_foul_no_chainsaw_modifier`); the load of a waiting Bribes step (`bribes::load_waiting`) is a bridge path with fast tests only. The Swoop flight, the thrown player in the crowd, The Ballista's offer and the swooping player's Right Stuff re-roll (12-24) moved 14 rows from a to P: 10 in ttm, 4 in skill behaviours. Throw and Kick Team-Mate (12-24: the kick, Swoop's question and answer, the eaten team-mate) moved 10 rows from a to P: 9 in ttm, 1 in generators. The jump (12-24: the roll, the team re-roll, the fall) moved 14 rows of step_jump.rs from a to P. Brawler and Pro in the block roll, the Catch skill re-roll and the Pitch Invasion (12-24) moved 11 rows from a: 10 to P, 1 to b (recounted 12-24 from the area rows; the step/bb2025 and core subtotal rows had missed the earlier 20-row move). Hypnotic Gaze, Breathe Fire and Hit and Run (12-24) moved 20 rows from a to P: 16 in block, 4 in move. The bombs (12-24) moved 51 rows from a to P: 37 in special, 13 in pass, 1 in shared. The 82 b, 2 PARTIAL and 15 d rows were closed on 2026-12-24 (Part 4): 70 got a fast test and became P, 21 turned out to be on unported branches (a), 8 are pinned to an older server revision or another edition (c).

The core is the code the F14.3 item names: step/bb2025, step/generator/bb2025, skill_behaviour/bb2025.

**The whole workspace (18,008 tests, Part 2):**
- **9,007** are in scope for the BB2025 rules: the core plus the other bb2025 directories, the edition-shared engine, mechanics and model code, and the report classes.
- **9,001** are out of scope: BB2016/BB2020, client, server, protocol, parity, the fast bridge (73), agents, and ffb-fast's own 1,169 (both recounted 12-25 after the merge round: 1,166 run, 3 ignored; the bridge 70 run, 3 ignored).
- Outside the core, the in-scope groups were classified at group level only. About 617 tests of shared steps sit behind 48 ported fast step modules. About 399 tests of shared steps have no fast step (class a or c). (12-24: mixed/shared step_consume_parameter.rs, 6 tests, got `consume_parameter.rs`: P start_returns_next_step, consumes_registered_parameter, does_not_consume_unregistered_parameter (`consumes_the_injury_result_it_was_given`); c parameters_to_consume_itself_is_consumed, multiple_parameter_kinds_registered, json_round_trip_step_parameter_keys (key plumbing and JSON the fast payload does not have).) (12-25: mixed/shared step_animal_savagery.rs, behind the ported animal_savagery.rs: P use_skill_lash_out_sets_attack_opponent, use_skill_lash_out_adds_skill_use_report (the mark; the report is c), use_skill_not_used_does_not_add_report (`primal_savagery_asks_and_lashes_out_at_an_opponent`).) (12-25: step/util_server_re_roll.rs, the general named re-roll source of reroll.rs (`reroll::named`): P the_command_re_roll_source_wins_over_the_steps_and_is_taken, a_brilliant_coaching_source_re_rolls_nothing, display_named_skill_source_is_consumed, a_successful_mascot_re_rolls_and_spends_the_mascot, a_failed_mascot_trr_falls_back_to_the_team_re_roll, pro_trr_spends_the_team_re_roll_after_a_failed_pro_roll (reroll.rs tests of the same names or `a_name_that_is_no_source_re_rolls_nothing_and_a_named_skill_is_the_skill`, `the_mascot_rolls_and_a_failed_mascot_trr_falls_back_to_the_team_re_roll`).) The rest is shared helpers and data, mostly d or c.

Per area (core, step/bb2025 by directory):

| Area | Tests | P | PARTIAL | b | a | c | d |
|---|---|---|---|---|---|---|---|
| block | 233 | 152 | 0 | 0 | 37 | 44 | 0 |
| move | 272 | 193 | 0 | 0 | 41 | 38 | 0 |
| pass | 164 | 109 | 0 | 0 | 24 | 31 | 0 |
| ttm | 169 | 127 | 0 | 0 | 12 | 30 | 0 |
| kickoff | 113 | 67 | 0 | 0 | 20 | 26 | 0 |
| shared | 379 | 262 | 0 | 0 | 59 | 58 | 0 |
| special (bombs) | 53 | 42 | 0 | 0 | 3 | 8 | 0 |
| start | 51 | 25 | 0 | 0 | 17 | 9 | 0 |
| end | 44 | 6 | 0 | 0 | 26 | 12 | 0 |
| foul | 33 | 23 | 0 | 0 | 2 | 8 | 0 |
| inducements | 31 | 27 | 0 | 0 | 0 | 4 | 0 |
| punt | 39 | 30 | 0 | 0 | 0 | 9 | 0 |
| multiblock | 61 | 0 | 0 | 0 | 51 | 10 | 0 |
| command | 30 | 12 | 0 | 0 | 5 | 13 | 0 |
| root steps | 219 | 72 | 0 | 0 | 103 | 44 | 0 |
| **step/bb2025** | **1,891** | **1,147** | **0** | **0** | **400** | **344** | **0** |
| generators | 213 | 133 | 0 | 0 | 60 | 20 | 0 |
| skill behaviours | 166 | 73 | 0 | 0 | 12 | 81 | 0 |
| **Core total** | **2,270** | **1,353** | **0** | **0** | **472** | **445** | **0** |

Where the a rows sit: the unwired steps (root special-skill steps 103, multiblock 51, jump 13, Hit and Run 9), the absent generators (64), the Saboteur hook without a defender, Swoop and The Ballista behaviours (8), and the unported branches of ported steps (the rest).

Confidence of the matching: see the end of Part 4.

## Part 1: core scope, per engine file

### step/bb2025/block (233 tests: P 152, a 37, c 44)

**step_block_chainsaw.rs** (9: P 7, a 1, c 1). Fast: `block_chainsaw.rs`.
- P: not_using_chainsaw_returns_next_step, using_chainsaw_but_player_has_no_skill_returns_next_step, set_parameter_using_chainsaw_accepted (`a_block_that_is_no_chainsaw_attack_goes_on`); successful_hit_publishes_drop_player_context, successful_hit_clears_defender_selected_blitz_target (`a_successful_chainsaw_hits_the_defender`); failed_hit_publishes_steady_footing_context, the_kickback_needs_an_armour_break_only_before_the_switch (the switch on; `a_failed_chainsaw_kicks_back`).
- a (the "for SPP" type is not made; checked by `the_attacks_not_held_are_unported`): successful_hit_with_grants_spp_skill_uses_spp_injury_type.
- c: json_round_trip.

**step_block_choice.rs** (16: P 12, a 1, c 3). Fast: `block_choice.rs`.
- P (12-24, Strip Ball in `init_pushback`): strip_ball_pushing_carrier_knocks_ball_loose, strip_ball_cancelled_by_sure_hands_with_tacklezones, strip_ball_not_cancelled_when_carrier_has_no_tacklezones (`strip_ball_knocks_the_ball_loose`). Watch Out! and `rightStuffCancelsTackle` (no engine test): `an_unused_watch_out_dodges_a_stumble`, `defender_stumbles_against_dodge`.
- P: skull_result_sets_attacker_falling_and_next_step (`attacker_down_drops_the_attacker`); both_down_gotos_juggernaut_label (`both_down_goes_to_the_juggernaut_label`); pow_gotos_pushback_label, pushback_gotos_pushback_label (`the_three_pushing_results_start_the_pushback`); pow_pushback_defender_no_dodge_falls_and_goto_pushback, pow_pushback_defender_has_dodge_no_attacker_tackle_goes_to_dodge_label, pow_pushback_defender_has_dodge_attacker_has_tackle_goes_to_pushback (`defender_stumbles_against_dodge`); set_parameter_block_result_accepted, set_parameter_old_defender_state_accepted (`the_parameters_are_stored`).
- a (a step without a result is unported; checked by `the_unported_branches_change_nothing`): no_block_result_stays_cont.
- c (reports and events): pow_result_emits_report_block_choice, skull_result_emits_report_block_choice, tackle_cancels_dodge_emits_cancel_dodge_skill_use.

**step_block_roll.rs** (51: P 34, a 9, c 8). Fast: `block_roll.rs`.
- P (Brawler and Pro, 12-24): brawler_finds_both_down_die_and_rerolls_it, brawler_no_both_down_leaves_die_index_unchanged, brawler_finds_first_both_down_when_multiple, bb2025_brawler_rerolls_the_both_down_and_reports_it, a_gui_brawler_re_roll_rerolls_the_both_down_only (`brawler_re_rolls_the_first_both_down`); pro_rerolls_single_die_at_die_index, pro_block_reroll_rolls_for_pro_and_marks_it_used (`pro_re_rolls_the_die_at_the_index`).
- P: start_rolls_correct_number_of_dice, start_defaults_to_one_die_when_nr_of_dice_is_zero, additional_assist_adds_a_block_die, successful_dauntless_matches_defender_strength_for_die_count (`the_dice_count_follows_the_strengths`, `assists_count_as_in_the_engine`); horns_adds_a_block_die_on_a_blitz_but_not_a_block (`a_blitz_counts_horns`); start_negative_nr_of_dice_treated_as_absolute_value (`dice_against_are_rolled_too`); rolled_dice_values_in_range_1_to_6 (also dice.rs); start_with_no_result_stays_cont, block_result_set_publishes_parameters_and_next_step, published_block_result_value_matches, published_nr_of_dice_value_matches, block_choice_command_sets_dice_index_and_block_result, block_choice_skull_mapped_correctly, block_choice_both_down_mapped_correctly, block_choice_pow_pushback_mapped_correctly, home_additional_assists_cleared_when_result_published, away_additional_assists_cleared_when_result_published, a_spent_cheering_fans_assist_clears_the_turn_data_mirror_from_the_switch_on (`the_roll_waits_and_the_choice_publishes`); trr_reroll_produces_fresh_set_of_dice, block_offers_the_team_reroll_before_the_die_choice, declining_keeps_the_same_dice_and_asks_for_the_die, accepting_spends_the_reroll_and_rolls_again, accepting_with_loner_rolls_for_it (`the_team_re_roll_rolls_the_dice_again`); block_asks_nothing_when_the_bank_is_empty, block_offers_nothing_during_a_kickoff_turn_mode (reroll.rs `the_team_re_roll_is_offered_while_it_is_open`); successful_dauntless_parameter_accepted, double_target_strength_parameter_accepted (`the_two_parameters_are_consumed`).
- a (closed 12-24): a_prone_working_in_tandem_partner_does_not_mark_the_defender. A block with a Working in Tandem player is outside the fast block class (`block_class.rs`: Working in Tandem registers a block re-roll source), so the step is not reached.
- a (the other skill re-rolls are unported): hatred_finds_skull_die_and_rerolls_it, hatred_no_skull_leaves_roll_unchanged, thinking_mans_troll_rerolls_one_block_die, savage_blow_rerolls_selected_dice_positions, savage_blow_empty_dice_indexes_does_fresh_roll, a_named_pro_composition_is_the_block_re_roll_source_from_the_switch_on, skill_half_answer_uses_explicit_die_skills, block_skill_reroll_rule.
- c: the_block_roll_clears_the_dice_decorations, block_dice_read_the_block_test_rolls (test-roll plumbing), roll_emits_report_block, roll_emits_report_block_roll, a_rerolled_block_reports_rerolled_in_its_coverage_event, the_block_dialog_lists_team_re_roll_properties_explicitly_from_the_switch_on, explicit_die_options_follow_the_java_dialog, bb2025_skill_half_lists_brawler_on_a_both_down_and_pro_always (dialog contents).

**step_breathe_fire.rs** (13: P 8, a 1, c 4). Fast: `breathe_fire.rs` (ported 12-24).
- P: not_using_breathe_fire_returns_next_step, set_parameter_goto_on_end_accepted (`a_block_that_breathes_no_fire_goes_on`); evaluate_roll_6_is_knock_down, evaluate_roll_1_is_failure, evaluate_effective_roll_below_4_is_no_effect, evaluate_effective_roll_4_or_more_is_prone (`the_roll_is_evaluated`, also `a_knock_down_hits_the_defender`, `a_failure_hits_the_breather`); no_effect_result_gotos_goto_on_end (`no_effect_and_prone`). The re-roll offer: `the_re_roll_offer_is_answered`; the injury: injury.rs `the_breathe_fire_injury`.
- P (Ball and Chain, 12-25): prone_result_on_ball_and_chain_defender_rolls_injury (injury.rs `a_dropped_ball_and_chain_player_takes_his_own_injury`, a niggling one too since 12-25: bb2025 has no niggling injury modifier).
- a: grants_spp_property_resolved_via_util_cards (the "for SPP" injury type is not made: `handle_breathe_fire` refuses it).
- c: json_round_trip, report_breathe_fire_successful_is_only_knock_down, report_breathe_fire_minimum_roll_strong_vs_normal, the_re_roll_dialog_carries_the_breathe_fire_messages.

**step_chomp.rs** (9: P 8, c 1). Fast: `chomp.rs` (ported in full 12-25).
- P: not_using_chomp_returns_next_step, using_chomp_but_no_skill_returns_next_step, set_parameter_using_chomp_accepted, set_parameter_goto_label_on_end_accepted, a_stood_up_blitzer_chomps_from_the_switch_on (`a_block_that_is_no_chomp_goes_on`); chomp_roll_success_minimum_roll_is_3 (`a_successful_chomp_pins_the_defender`, `a_failed_chomp_is_offered_a_re_roll`); chomp_roll_re_rolled_flag_set_when_re_rolled_action_is_chomp, decline_reroll_clears_re_roll_source (`a_failed_chomp_is_offered_a_re_roll`). The set's room: `a_chomp_without_room_is_unported` (no engine test).
- c: json_round_trip.

**step_end_blocking.rs** (33: P 23, a 5, c 5). Fast: `end_blocking.rs`.
- P (12-25, Putrid Regurgitation's question, both answers and the move-on action): putrid_regurgitation_used_pushes_the_block_and_starts_it (`putrid_regurgitation_is_asked_used_and_declined`), a_blitzer_with_a_spent_putrid_regurgitation_moves_on_as_blitz_move (`a_blitzer_with_putrid_regurgitation_moves_on`).
- P (12-24, the second chainsaw attack): maximum_carnage_needs_the_skill_unused (`maximum_carnage_attacks_again`). The Ball & Chain move and the Watch Out! mark (no engine test): `a_ball_and_chain_move_goes_on`, `a_regular_block_spends_watch_out`.
- P (12-24): use_skill_hit_and_run_flag_set_then_overridden_by_execute (`hit_and_run_is_asked_and_declined`: the used answer pushes the HitAndRun step over this one).
- P: default_state_pushes_end_player_action_sequence, normal_path_no_special_skills_pushes_end_player_action, no_putrid_regurgitation_skill_auto_declines_and_proceeds, pile_driver_disabled_when_no_knocked_down_players (`a_plain_block_ends_the_action`); end_turn_clears_defender_and_pushes_end_player_action, end_turn_sequence_carries_end_turn_flag, end_player_action_clears_defender_and_pushes_sequence, an_ended_block_leaves_the_defender_blocked_until_deselection (`the_early_end_keeps_the_block_states`); remove_player_block_states_resets_blocked_to_standing, remove_player_block_states_defender_prone_restored, remove_player_block_states_non_blocked_player_unchanged (`the_block_states_are_taken_back`); no_hit_and_run_skill_auto_declines_and_proceeds (`hit_and_run_is_asked_and_declined`); set_parameter_all_bool_flags_accepted, set_parameter_old_defender_state_accepted, set_parameter_unrecognised_returns_false, set_parameter_injury_result_adds_defender_to_knocked_down, set_parameter_injury_result_no_defender_id_accepted, check_forgo_propagates_to_end_feeding (`the_parameters_are_consumed_as_in_the_engine`).
- P (closed 12-24): check_touchdown_sets_end_turn (`a_plain_block_ends_the_action`).
- 12-25 (Hit and Run's knocked-down list, no engine test of its own): up to six players held in the first three words, filtered after the block states are taken back (`hit_and_run_is_asked_and_declined`, `the_parameters_are_consumed_as_in_the_engine`).
- 12-25 (the chomp end, no engine test of its own): a CHOMP action ends like a block, no Watch Out! mark, a chomping blitzer moves on (`a_chomp_ends_the_action_and_a_chomping_blitzer_moves_on`).
- a: a_vomit_blitz_moves_on_only_before_the_switch, set_parameter_target_player_id_adds_to_multi_block_list (`Recv::Unknown`), select_player_non_empty_sets_target_and_triggers_pile_driver_check, select_player_empty_id_disables_pile_driver, pile_driver_true_pushes_pile_driver_sequence_and_returns_early.
- c: use_skill_without_matching_property_adds_no_report, use_skill_without_matching_property_report_count_is_zero, use_skill_add_block_die_without_target_selection_state_adds_no_report, a_frenzy_blitz_with_an_unused_add_block_die_skill_decorates_the_second_block, a_blitzer_moving_on_decorates_without_the_old_target_selection (dice decorations).

**step_followup.rs** (12: P 7, a 2, c 3). Fast: `followup.rs`.
- P: seed21_taunt_defender_emits_skill_use_prompt_then_forces_followup (`taunt_is_asked_and_forces_the_follow_up`); no_followup_choice_with_no_defender_stays_cont (`without_a_choice_the_step_waits`); followup_true_moves_attacker_to_defender_position, answering_the_followup_dialog_republishes_the_choice (`following_up_moves_the_attacker`); followup_false_publishes_coordinate_from_zero (`staying_publishes_no_square`); set_parameter_defender_position_accepted (`the_parameters_are_stored`).
- P (closed 12-24): a_distracted_defender_gets_no_taunt_dialog_from_the_switch_on (`a_falling_distracted_defender_gets_no_taunt_question`).
- a: vicious_vines_forces_no_followup, multiple_block_forces_no_followup.
- c: a_blitz_follow_up_leaves_a_track_number_on_the_square_left (track numbers), fend_no_tacklezone_emits_no_tacklezone_report, fend_no_tacklezone_emits_exactly_one_report.

**step_hit_and_run.rs** (12: P 9, c 3). Fast: `hit_and_run.rs` (ported 12-24).
- P: no_hit_and_run_skill_returns_next_step, end_turn_with_skill_returns_next_step, set_parameter_end_turn_accepted, set_parameter_end_player_action_accepted, a_chomped_attacker_may_hit_and_run_in_bb2020_but_not_bb2025 (`no_skill_or_the_end_goes_on`); eligible_squares_populate_move_squares_and_set_hit_and_run_mode, find_squares_excludes_square_adjacent_to_prone_opponent (`the_step_waits_with_the_free_squares`); hit_and_run_command_sets_coordinate, selecting_coordinate_moves_player_and_clears_hit_and_run_mode (`the_chosen_square_moves_the_player`; CLIENT_END_TURN: `the_end_of_the_turn_in_the_wait`).
- c: eligible_squares_adds_report_skill_use_move_square, selecting_coordinate_adds_report_hit_and_run, json_round_trip_matches_java_keys.

**step_init_blocking.rs** (29: P 22, a 5, c 2). Fast: `init_blocking.rs`.
- P (12-24, the wait and its commands, the block-kind question, the skill marks): a_deselect_ends_the_player_action, a_putrid_re_block_waits_and_the_deselect_ends_the_action (`the_wait_takes_the_block_the_deselect_and_the_end_of_the_turn`); ask_for_block_kind_sets_turn_mode_and_cont, ask_for_block_kind_prompts_and_a_plain_block_restores_the_turn_mode, select_block_kind_turn_mode_restored_before_execution (`the_block_kind_question_waits_and_the_answer_restores_the_turn_mode`); vomit_skill_marked_used_for_putrid_block_action (`kick_em_and_putrid_regurgitation_mark_their_skill_used`).
- P: no_defender_id_with_adjacent_target_stays_cont, init_blocking_sets_the_game_defender_over_a_stale_one, full_defender_flow_publishes_old_state_and_position, defender_state_set_to_blocked_after_init, publish_defender_true_publishes_block_defender_id, publish_defender_false_does_not_publish_block_defender_id, vomit_skill_not_marked_used_for_plain_block_action, using_flags_published_correctly (`a_block_with_a_defender_marks_him_blocked_and_publishes`); end_turn_publishes_end_turn_and_gotos_label, end_player_action_gotos_label (`the_end_of_the_turn_or_the_action_goes_to_the_label`); no_defender_plain_block_deselects_ends_player_action, no_defender_blitz_ends_the_turn (`a_block_without_a_defender_ends_the_action_when_nobody_can_be_blocked`); blitz_move_transitions_to_blitz, blitz_move_to_blitz_clears_the_move_squares (`a_blitz_move_becomes_a_blitz`); set_parameter_block_defender_id_accepted, set_parameter_using_flags_accepted (`the_parameters_are_stored`).
- a (the Stab, block-kind and acting-player commands are not mapped to the fast core; multi block): block_action_with_multi_block_same_defender_ignores_override, stab_action_sets_using_stab, a_block_command_carries_all_five_block_kind_flags, an_acting_player_command_changes_the_action, turn_action_limit_skips_a_used_action_switch.
- c: block_command_validator_refuses_a_self_block (server command validation), json_round_trip_matches_java_keys.

**step_pushback.rs** (27: P 17, c 10). Fast: `pushback.rs`.
- P: push_onto_a_moving_ball_publishes_scatter_ball_and_pushed_on_ball (`the_ball_is_pushed_along_or_scattered`); no_starting_square_stays_cont, starting_square_with_free_adjacent_stays_cont (`a_free_square_waits_for_the_coach`); push_to_command_with_empty_target_square_publishes_defender_pushed, starting_pushback_square_cleared_after_do_push, the_first_push_moves_the_last_arrival_on_a_shared_square (`the_push_moves_the_defender_and_publishes`, board.rs `on_a_shared_square_the_last_arrival_answers`); push_to_command_drains_pushback_stack, chain_pushback_pushes_the_occupant_not_the_original_defender (`a_chain_push_of_one_more_player`); crowd_push_removes_defender_and_publishes_defender_pushed, crowd_push_with_ball_at_defender_publishes_throw_in, crowd_push_drains_chain_pushback_stack_and_adds_report, chain_crowd_push_removes_the_occupant_not_the_original_defender, an_own_player_pushed_into_the_crowd_ends_the_turn_from_the_switch_on (`a_push_into_the_crowd`); side_step_clears_starting_square_and_adds_pushback_report (`side_step_is_asked_and_answered`); set_parameter_old_defender_state_accepted, set_parameter_starting_pushback_square_accepted, set_parameter_unrecognised_returns_false (`the_parameters_are_stored`).
- P (12-25, the whole chain held in fast): push_to_command_drains_pushback_stack, crowd_push_drains_chain_pushback_stack_and_adds_report and chain_crowd_push_removes_the_occupant_not_the_original_defender also in `a_chain_of_three_pushes_and_a_chain_into_the_crowd`; stand_firm/sidestep behaviour for a chain-pushed player (`the_hooks_run_for_a_chain_pushed_player`); the two-entry answer map (`an_answer_map_holds_two_players`, packing test of `CHAIN` and the answer word).
- c: chain_pushback_prompt_names_the_occupant_not_the_original_defender (prompt), a_gui_pushback_moves_the_player_it_names (GUI), do_push_clears_pushback_squares_in_field_model, starting_square_populates_field_model_pushback_squares, the_squares_are_on_the_field_while_stand_firm_is_asked (field-model squares are not held), without_side_step_no_pushback_report_added, hook_state_new_has_correct_defaults, hook_state_carries_side_stepping_map, hook_state_carries_standing_firm_map, hook_state_carries_grabbing (engine hook state).

**step_trickster.rs** (21: P 16, a 2, c 3). Fast: `trickster.rs`.
- P: no_defender_skips_trickster (`no_defender_with_tackle_zones_is_the_next_step`); using_trickster_false_returns_next_step (`the_stored_answers_decide`); set_parameter_using_flags_not_consumed, trigger_and_target_are_init_parameters (`the_parameters_are_stored`); hypnotic_gaze_trigger_needs_an_attempted_gaze (`the_gaze_trigger_needs_a_gaze_attempt`); skill_use_dialog_emits_skill_use_prompt (`the_offer_waits_for_the_answer`); trickster_move_choice_emits_trickster_move_prompt, trickster_move_to_ineligible_square_ignored (`used_the_step_waits_for_the_square`); chosen_trickster_square_moves_the_defender_and_hands_the_turn_back, trickster_move_to_eligible_square_accepted (`the_chosen_square_moves_the_defender`); end_turn_command_calls_leave_and_returns_next_step, leave_clears_move_squares (`the_end_of_the_turn_leaves`); landing_on_the_loose_ball_asks_the_defender_to_pick_up, outside_a_block_the_pick_up_steps_are_pushed (`landing_on_the_loose_ball_asks_to_pick_up`); star_player_rule_moves_the_target_and_restores_move_squares (`the_star_player_rule_restores_the_move_squares`); trickster_releases_all_chomps_from_the_switch_on (`a_chomped_old_defender_state_is_released`).
- a: blocked_for_trickster_squares_excluded_from_eligibles, replace_multi_block_target_coord_works (both sets are filled only by the GUI server's multiple-block command; the bridge refuses a position where either is non-empty).
- c: json_round_trip, the_trickster_move_redraws_the_dice_decorations, trigger_and_target_in_the_json_from_the_switch_on.

**trickster_trigger.rs** (1: c 1). c: names_round_trip.

### step/bb2025/move_ (272 tests: P 193, a 41, c 38; 12-25: the header follows the area table)

**step_stand_up.rs** (20: P 18, c 2). Fast: `stand_up.rs`.
- P: not_standing_up_returns_next_step_immediately, already_moved_returns_next_step_immediately, rolled_success_clears_standing_up_but_free_stand_up_does_not, a_stood_up_player_stays_moving_for_the_rest_of_the_activation (all cited); failure_goes_to_failure_label_with_end_player_action, failure_preserves_other_player_state_flags, failed_stand_up_blitz_sets_blitz_used, failed_stand_up_pass_sets_pass_used, failed_stand_up_throw_team_mate_sets_ttm_used (`a_failed_stand_up_without_a_re_roll_ends_the_action`, citing `handle_failed_stand_up`); failure_with_trr_offers_reroll_prompt, accept_reroll_then_success_returns_next_step, decline_reroll_goes_to_failure_label, declined_stand_up_reroll_does_not_consume_the_action (`the_team_re_roll_is_offered_and_answered`); set_parameter_goto_label_on_failure_accepted (`the_failure_label_is_stored`).
- P (closed 12-24): a_rolled_stand_up_commits_the_target_selection (`a_rolled_stand_up_commits_the_target_selection`); pinned_and_successful_goes_to_label_without_end_player_action (`a_rolled_stand_up_succeeds_on_four`); pinned_and_failed_roll_still_offers_reroll (`a_pinned_player_whose_roll_fails_is_offered_the_re_roll`).
- P (12-25): failed_stand_up_punt_sets_punt_used (`a_failed_stand_up_without_a_re_roll_ends_the_action`).
- c: roll_emits_stand_up_roll_report, failed_roll_still_emits_stand_up_roll_report.

**step_shadowing.rs** (17: P 13, a 1, c 3). Fast: `shadowing.rs`.
- P: coordinate_from_parameter_accepted, no_shadowers_sets_using_shadowing_false, using_shadowing_false_returns_next_step (`no_coordinate_from_returns_next`, `the_answer_nobody_goes_on_without_a_roll`); using_diving_tackle_disables_shadowing, kickoff_return_disables_shadowing, jumped_parameter_sets_using_shadowing_false, jumped_disables_shadowing (`diving_tackle_a_kickoff_return_a_jump_and_the_thrower_skip_the_search`); shadower_with_shadowing_skill_triggers_player_choice_prompt (`a_shadower_with_movement_left_is_asked_for`); select_player_sets_defender_id, min_roll_is_4_fixed, add_shadower_called_when_roll_succeeds (`a_successful_roll_moves_the_shadower_to_the_square_left`, `a_failed_roll_leaves_the_shadower`); shadowing_count_filter_excludes_exhausted_shadower, shadowing_count_filter_keeps_eligible_shadower (`a_shadower_that_cannot_move_does_not_count`).
- a: decline_reroll_clears_source (`what_is_unported`).
- c: unrecognised_parameter_returns_false (parameter plumbing), a_shadowing_move_redraws_the_dice_decorations, shadowing_roll_emits_tentacles_shadowing_roll_report.

**step_pick_up.rs** (23: P 18, a 2, c 3). Fast: `pick_up.rs`.
- P: ignore_returns_next_step, optional_pick_up_declined_returns_next_step (`ignore_and_an_optional_pick_up_not_attempted_skip_the_roll`); pick_up_choice_command_sets_attempt_pick_up, set_parameter_skip_sets_ignore, set_parameter_followup_choice_false_sets_ignore (`the_parameters_set_ignore_as_the_engine_does`); failure_without_reroll_goes_to_label, failure_publishes_end_turn_and_catch_mode, optional_pick_up_failure_returns_next_step_not_goto_label (`a_failure_without_a_re_roll_publishes_the_failed_pick_up`); success_sets_ball_not_moving (`another_action_rolls_against_the_base_agility`); failure_with_trr_offers_reroll_prompt, accept_reroll_then_success_returns_next_step, decline_reroll_goes_to_failure_label (`the_team_re_roll_is_offered_and_answered`); secure_the_ball_sets_flag_from_player_action, secure_the_ball_not_set_without_secure_action, secure_the_ball_success_publishes_end_player_action (`secure_the_ball_publishes_the_end_of_the_action`, `secure_the_ball_rolls_against_two_plus_the_modifiers`); secure_the_ball_with_sure_hands_and_no_team_re_roll_asks_nothing, secure_the_ball_ignores_sure_hands_from_the_switch_on (`secure_the_ball_ignores_sure_hands`); sure_hands_re_rolls_by_itself_without_a_modifier_option (`sure_hands_re_rolls_by_itself`).
- a (the modifier-choice dialog is unported): a_failed_pick_up_is_asked_in_the_modifier_choice_dialog_from_the_switch_on, consummate_professional_rescues_the_kept_die.
- c: success_emits_pickup_roll_report, failure_emits_pickup_roll_report, the_rescue_state_round_trips_in_json.

**step_move_dodge.rs** (41: P 28, a 3, c 10). Fast: `move_dodge.rs`.
- P: success_on_roll_two_or_above_returns_next_step, not_dodging_returns_next_step_immediately (`not_dodging_draws_nothing`, `a_dodge_into_the_open_needs_the_agility`); failure_on_roll_one_goes_to_failure_label, failure_publishes_drop_dodge_injury_type_not_fall_down, stand_firm_no_drop_option_disabled_still_goes_to_failure_label (`a_failed_dodge_without_a_re_roll_falls`); failure_with_trr_offers_reroll_prompt, accept_reroll_then_success_returns_next_step, decline_reroll_goes_to_failure_label (`the_team_re_roll_is_offered_and_answered`); arm_bar_answer_rerolls_the_dodge_with_a_fresh_die (`the_arm_bar_answer_without_a_re_rolled_action_rolls_a_fresh_die`); arm_bar_candidates_route_injury_type (injury.rs `a_dodge_fall_next_to_an_arm_bar_player`); tackle_opponent_cancels_dodge_skill_reroll, tackle_cancelled_dodge_reroll_is_not_re_offered_with_an_empty_bank (`tackle_cancels_the_dodge_skill`); dodge_skill_re_roll_is_used_when_no_option_exists (`the_dodge_skill_re_rolls_without_asking`); swift_as_the_breeze_is_offered_before_the_dodge_reroll_and_passes_the_dodge, incorporeal_is_offered_before_the_dodge_reroll_and_passes_the_dodge (`the_modifier_ignoring_skill_raises_the_choice_before_the_dodge_skill_re_rolls`); break_tackle_is_an_option_of_the_rescue_dialog_at_1121, break_tackle_that_saved_the_dodge_is_consumed, break_tackle_that_cannot_save_the_dodge_reports_would_not_help (`break_tackle_raises_the_modifier_choice_when_it_would_save_the_roll`); diving_tackle_what_if_minimum_is_clamped_once_for_ag1, diving_tackle_what_if_still_offers_the_reroll_when_the_clamp_does_not_bind, diving_tackle_look_ahead_offers_the_re_roll_and_a_decline_keeps_the_success (`a_diving_tackler_that_could_flip_the_roll_offers_the_re_roll`); fresh_dodge_die_is_published_as_dodge_roll, preset_dodge_roll_is_not_republished (`the_retry_keeps_the_die_and_adds_two`, `a_decided_false_evaluates_the_kept_die`); set_parameter_dodge_roll_accepted (`parameters_the_payload_cannot_hold_are_unknown_when_set`).
- P (closed 12-24): the_arm_bar_answer_fails_the_dodge_from_the_switch_on, was PARTIAL (`the_arm_bar_answer_after_a_re_rolled_dodge_falls`); a_failed_loner_roll_on_the_diving_tackle_re_roll_keeps_the_dodge_from_the_switch_on (`a_diving_tackler_that_could_flip_the_roll_offers_the_re_roll`); break_tackle_not_needed_is_not_consumed (`break_tackle_not_needed_is_not_consumed`); success_publishes_re_roll_used_false (`a_success_publishes_re_roll_used_false`).
- a (closed 12-24): dodge_skill_answer_to_the_diving_tackle_offer_spends_the_skill, a_choice_that_was_not_offered_is_refused (an answer the fast step does not hold is `Flow::Unported`).
- c (closed 12-24, pinned to the base or 0909 revision; at 1121 Break Tackle is an option of the rescue dialog and the payload has no Break Tackle state): break_tackle_is_not_spent_before_the_diving_tackle_re_roll, break_tackle_answers_a_diving_tackle_threat_without_being_marked_used, break_tackle_does_not_answer_a_diving_tackle_threat_from_the_switch_on, success_publishes_using_break_tackle_state.
- a: stand_firm_no_drop_option_returns_next_step_on_failure (the option is not held).
- c: declined_diving_tackle_reroll_does_not_report_the_dodge_twice, no_null_skill_dodge_report_from_the_switch_on, diving_tackle_re_roll_dialog_carries_java_s_message, success_emits_dodge_roll_report, failure_emits_dodge_roll_report, break_tackle_applies_by_itself_at_base (an older revision; the fast engine plays the newest).

**step_move.rs** (12: P 10, c 2). Fast: `move_.rs` (all cited).
- P: no_acting_player_returns_next_step, moves_player_to_coordinate_to, publishes_player_entering_square, increments_current_move_by_one_for_non_jumping, increments_current_move_by_two_for_jumping, rooted_player_does_not_move, ball_moves_with_carrier, no_coordinate_to_returns_next_step, extra_gfi_once_skill_used_adds_skill_use_report, extra_gfi_once_not_triggered_within_free_rushes.
- c: rushing_stat_updated_when_ball_moves_with_player_home_playing, rushing_stat_not_updated_when_not_carrying_ball (statistics that no rule reads are not held).

**step_jump.rs** (33: P 17, a 13, c 3). Fast: `jump.rs`. The roll, the success, the team re-roll and the fall are ported; Bounding Leap, Diving Tackle, the rescue options and the free-skill question are unported.
- P: not_jumping_returns_next_step, jumping_but_cannot_still_jump_returns_next_step (`not_jumping_or_unable_to_jump_is_next`); set_parameter_move_start_accepted, set_parameter_goto_label_on_failure_accepted (`set_parameter_move_start_and_failure_label_accepted`); success_clears_jumping_flag, success_publishes_jumped_true, no_tackle_zones_roll_equals_agility_succeeds, high_agility_lowers_minimum_roll (`a_success_clears_jumping_and_publishes_jumped`); tackle_zone_at_destination_increases_minimum_roll (`a_tackle_zone_raises_the_minimum`); failure_goes_to_failure_label, failure_roll_2_below_ag3_goes_to_label, failure_roll_gt_1_publishes_coordinate_from, failure_publishes_steady_footing_context_drop_jump (`a_failure_without_a_re_roll_falls`); failure_roll_1_no_coordinate_from (`a_roll_of_one_goes_back_to_the_move_start`); failure_with_trr_offers_reroll_prompt, decline_reroll_goes_to_failure_label, accept_reroll_with_success_returns_next_step (`the_team_re_roll_is_offered_and_answered`).
- a: bounding_leap_ignores_modifiers_and_is_spent, bounding_leap_failure_rerolls_without_a_dialog, undeclared_bounding_leap_is_not_a_reroll, diving_tackle_can_stop_a_leap, an_after_roll_skill_keeps_the_failed_leap_waiting_without_re_rolls, consummate_professional_rescues_a_failed_jump, a_declined_rescue_fails_the_jump, the_team_re_roll_is_offered_and_rolls_again, swift_as_the_breeze_is_a_modifier_option, diving_tackle_is_always_asked, an_undeclared_diving_tackle_counts_in_the_rescue_options, a_free_jump_skill_is_asked_when_a_stalling_roll_is_at_stake, a_declined_free_skill_fails_the_jump.
- c: success_adds_jump_roll_report, failure_adds_jump_roll_report, the_1121_state_round_trips_in_json.

**step_init_moving.rs** (43: P 25, a 13, c 5). Fast: `init_moving.rs`.
- P: blood_lusts_first_delivered_path_is_discarded_and_takes_no_square, blood_lusts_second_delivered_path_is_walked (`the_blood_lust_debt_discards_the_path`); a_square_pop_marks_took_square, move_stack_pops_first_coord_and_publishes_coordinate_to, handle_command_move_sets_move_stack_and_executes (`a_path_pops_its_first_square_and_publishes_the_step`); blitz_move_command_publishes_start_and_keeps_a_held_stack (`a_held_move_stack_is_popped_at_start`, `a_first_blitz_square_uses_up_the_blitz`); end_turn_goes_to_label_with_end_turn_and_check_forgo, handle_command_end_turn_goes_to_label (`end_turn_goes_to_the_end_label`); end_player_action_goes_to_label_with_end_player_action (`start_ends_on_the_stored_flags`); deselect_before_any_square_unmarks_the_standup_move (`the_deselect_ends_the_action_and_undoes_an_unused_stand_up`); empty_move_stack_returns_continue (`an_empty_move_stack_waits_for_the_path`); set_parameter_end_turn_accepted (`the_parameters_are_stored`); gaze_victim_causes_next_step_and_sets_gaze_action (`a_gaze_victim_turns_the_action_into_a_gaze`); handle_command_pass_on_pass_move_dispatches_pass (`a_pass_of_a_pass_move_player_is_dispatched`); a_square_beyond_the_rush_limit_ends_the_move_from_the_switch_on (`a_target_without_a_move_square_ends_the_move`); move_to_dodge_square_sets_dodging_flag, move_to_gfi_square_sets_goes_for_it_flag, move_to_unknown_square_clears_dodging_and_goes_for_it (`the_move_square_sets_dodging_and_going_for_it`); trim_unsafe_move_stack_ends_the_move_on_an_emptied_path (`the_path_is_trimmed_before_a_rush`); a_move_publishes_the_square_it_started_from.
- P (closed 12-24): a_pinned_players_first_move_ends_the_activation (`a_rooted_mover_ends_its_action_on_the_first_path`); a_pinned_player_that_has_already_moved_is_not_guarded (`a_rooted_mover_that_has_moved_is_not_guarded`); blood_lust_blitzer_is_offered_its_move_not_auto_dispatched, blood_lust_blitzer_is_offered_its_move_after_the_block, blood_lust_move_already_under_way_is_offered_the_rest_of_its_move (`a_blood_lust_player_is_offered_its_move`).
- a (`other_commands_are_unported`; a jump is unported): a_first_command_that_is_not_a_move_still_settles_the_discard, handle_command_block_on_blitz_move_dispatches_blitz, handle_command_block_not_dispatched_when_already_blocked, handle_command_foul_on_foul_move_dispatches_foul, handle_command_hail_mary_pass_sets_the_pass_coordinate_and_thrower, handle_command_gaze_sets_victim_and_executes, dodge_square_not_set_when_jumping, declare_jump_sets_jumping_and_keeps_the_declared_action, an_acting_player_command_changes_the_action_and_the_jump_flag, an_acting_player_command_with_punt_dispatches_the_punt, an_acting_player_command_with_putrid_regurgitation_blitz_clears_the_target_selection, use_fumblerooskie_adds_report_and_sets_pending_when_moving_and_carrying_ball, use_fumblerooskie_is_noop_without_ball.
- c: a_gui_move_carries_its_ball_and_chain_re_roll_setting (a string the payload does not hold), base_a_move_path_is_taken_whole (an older revision), use_skill_non_block_die_does_not_add_report, use_skill_false_does_not_add_report, json_round_trip_matches_java_keys.

**step_hypnotic_gaze.rs** (11: P 9, c 2). Fast: `hypnotic_gaze.rs` (the gaze roll and its re-rolls ported 12-24).
- P: non_gaze_action_returns_next_step, no_action_returns_next_step, gaze_no_defender_returns_next_step (`no_gaze_clears_the_defender_and_goes_on`); gaze_with_defender_clears_defender_and_goes_to_end_label, a_cancelled_gaze_rolls_nothing (`a_gaze_without_a_usable_skill_ends_the_action`); successful_gaze_sets_defender_confused, gaze_marks_hypnotic_gaze_skill_used (`a_successful_gaze_confuses_the_defender`); mesmerising_dance_re_rolls_the_gaze_without_a_team_re_roll (`mesmerising_dance_re_rolls_the_gaze`; the team re-roll: `a_failed_gaze_and_its_re_roll`); set_parameter_goto_label_on_end_accepted (`the_end_label_is_stored`).
- c: bb2020_gaze_minimum_counts_tacklezones (BB2020), gaze_adds_hypnotic_gaze_roll_report.

**step_go_for_it.rs** (21: P 15, a 4, c 2). Fast: `go_for_it.rs`.
- P: success_on_roll_two_or_above_returns_next_step (`a_rush_rolls_once_in_the_first_step_only`); failure_on_roll_one_goes_to_failure_label, failure_publishes_end_turn, failure_without_reroll_goes_to_label, blizzard_weather_raises_minimum_roll (`a_failed_rush_without_a_re_roll_falls`); ball_and_chain_gfi_skips_gfi_check (`a_ball_and_chain_player_rolls_in_the_second_step`); set_parameter_goto_label_on_failure_accepted (`the_move_start_is_stored_with_zero_for_none`); failure_with_trr_offers_reroll_prompt, accept_reroll_then_success_returns_next_step, decline_reroll_goes_to_failure_label (`the_team_re_roll_is_offered_and_answered`); jumping_with_extra_move_on_success_triggers_second_gfi_repeat, second_gfi_success_does_not_repeat (`a_jump_past_the_ma_rolls_twice`); blitz_action_sets_blitz_used_and_increments_current_move (`the_block_of_a_blitz_counts_a_square_and_uses_the_blitz`); blitz_action_already_rerolled_does_not_set_blitz_used_again (`an_answered_blitz_rush_does_not_count_the_square_again`).
- P (closed 12-24): moles_under_the_pitch_raises_the_rush_minimum (`moles_under_the_pitch_raises_the_rush_minimum`).
- a (the fall of a jumper and the modifier-ignoring skill dialog are unported): jumping_fail_moves_player_to_move_start, jumping_fail_at_ma_plus_one_still_moves_player_back, always_lands_skill_prevents_moving_player_back_on_gfi_failure, swift_as_the_breeze_passes_a_rush_failed_on_modifiers.
- c: success_emits_go_for_it_roll_report, failure_emits_go_for_it_roll_report.

**step_fall_down.rs** (10: P 8, a 1, c 1). Fast: `fall_down.rs`.
- P: the_fall_is_a_drop_player_context_from_the_switch_on, publishes_injury_result, publishes_end_turn_for_gfi_drop (`a_fall_rolls_and_publishes_the_drop_player_context`); start_returns_next_step, no_end_turn_when_pass_block (cited); set_parameter_injury_type_name_accepted, set_parameter_coordinate_from_accepted (`set_parameter_coordinate_from_accepted`).
- P (closed 12-24): falling_carrier_is_eligible_for_safe_pair_of_hands (`a_falling_carrier_is_eligible_for_safe_pair_of_hands`).
- a (closed 12-24): seed27_ball_and_chain_crowd_push_no_turnover_and_rolls_bc_injury (a Ball & Chain player is unported).
- c: unrecognised_parameter_returns_false.

**step_end_moving.rs** (41: P 32, a 4, c 5). Fast: `end_moving.rs`.
- P (12-24, branch 2, branch 3, every dispatch, the tests of branch 5): block_defender_id_pushes_block_sequence, set_parameter_block_defender_id_accepted, block_defender_without_option_does_not_set_defender_id, block_defender_with_option_enabled_but_player_lacks_alt_skill_does_not_set_defender_id (`a_block_defender_is_blocked`); block_action_when_not_moving_pushes_block_sequence, foul_action_when_not_moving_pushes_foul_sequence, pass_action_when_not_moving_pushes_pass_sequence (`a_non_moving_action_pushes_its_own_sequence`); handle_command_block_dispatches_player_action, handle_command_foul_dispatches_player_action, foul_command_passes_its_target_to_init_fouling, the_blitz_block_takes_the_command_defender_over_a_stale_game_defender (`a_dispatched_pass_or_hand_over_pushes_the_pass_sequence`, through the published dispatch and defender); hand_over_move_with_can_hand_over_pushes_move_sequence, hand_over_move_without_can_hand_over_falls_through_to_end_player_action, kick_team_mate_move_ignores_blitz_used_flag (`with_no_move_left_the_action_s_own_test_decides`).
- P: start_returns_next_step, a_stale_defender_is_cleared_from_the_switch_on, end_turn_pushes_end_player_action_sequence, end_player_action_pushes_end_player_action_sequence (`end_player_action_pushes_the_end_sequence_and_clears_the_defender`); move_stack_pushes_move_sequence (`a_held_path_pushes_the_next_move_sequence`); blitz_move_action_with_stack_pushes_blitz_move_sequence, adjacent_target_blitz_move_pushes_blitz_move_sequence (`a_blitz_move_goes_on_with_the_blitz_move_sequence`); set_parameter_end_turn_accepted, set_parameter_feeding_allowed_accepted, set_parameter_move_stack_accepted, set_parameter_dispatch_player_action_accepted, feeding_allowed_defaults_to_true_when_not_set (`parameters_are_consumed_as_the_engine_does`, `feeding_allowed_goes_into_the_end_of_the_action`); handle_command_pass_dispatches_player_action, handle_command_hand_off_dispatches_player_action (`a_dispatched_pass_or_hand_over_pushes_the_pass_sequence`); handle_command_no_dispatch_action_falls_through (`no_move_left_ends_the_action`); secure_the_ball_failed_triggers_end_turn, secure_the_ball_succeeded_does_not_trigger_end_turn (`a_failed_secure_the_ball_ends_the_turn`).
- P (12-25): punt_action_when_not_moving_pushes_punt_sequence (`a_non_moving_action_pushes_its_own_sequence`).
- a (a chainsaw flag and a thrown player are not held; no command reaches the step): a_chainsaw_foul_passes_the_flag_to_init_fouling, handle_command_throw_team_mate_dispatches_player_action, handle_command_kick_team_mate_dispatches_player_action, handle_command_use_skill_non_block_die_falls_through_to_execute_step.
- c: unrecognised_parameter_returns_false, secure_the_ball_failed_adds_player_event_report, no_player_event_report_when_secure_the_ball_succeeds, bb2020_block_sequences_have_no_pick_up_before_the_block_dice, a_bb2020_pass_move_sequence_contains_the_cloud_burster_hook (BB2020).

### step/bb2025/pass (164 tests: P 109, a 24, c 31)

Fast: `pass_steps.rs` (modules pass, hail_mary_pass, missed_pass, intercept, resolve_pass, hand_over) and `end_passing.rs`. The pass state travels as PASS_ACCURATE / CATCHER_ID. Reports, events, statistics and the range ruler are not held.

**step_resolve_pass.rs** (14: P 11, c 3).
- P: accurate_pass_to_a_catcher_without_tackle_zones_is_a_missed_pass, accurate_pass_with_catcher_publishes_catch_accurate_pass, accurate_pass_falls_back_to_player_at_pass_coordinate_when_catcher_id_missing, missed_pass_publishes_catch_missed_pass_mode, accurate_pass_no_catcher_publishes_empty_square_mode (`the_pass_is_resolved_into_a_catch_mode`); intercepted_pass_moves_ball_to_interceptor (end_passing.rs `an_intercepted_pass_ends_the_turn_with_the_ball_on_the_interceptor`).
- P (closed 12-24): a_stale_interceptor_id_without_a_success_flag_does_not_move_the_ball (`the_pass_is_resolved_into_a_catch_mode`).
- P (bombs, 12-24): an_inaccurate_bomb_lands_as_a_missed_bomb_from_the_switch_on, accurate_bomb_with_catcher_publishes_catch_accurate_bomb, missed_bomb_out_of_bounds_clears_bomb_coordinate_and_publishes_bomb_out_of_bounds (pass_steps.rs resolve_pass bomb test).
- P (the throw-in, 12-25): missed_pass_out_of_bounds_publishes_throw_in_not_catch_missed_pass (`the_pass_is_resolved_into_a_catch_mode`).
- c: a_bb2020_deflection_publishes_the_deflected_mode_and_bb2025_does_not, a_bb2020_easy_intercept_is_a_catch_not_a_deflection (BB2020), the_pass_animation_carries_type_squares_and_interceptor.

**step_hail_mary_pass.rs** (29: P 18, a 7, c 4). Fast: `pass_steps.rs` hail_mary_pass (wired 12-25).
- P: roll_5_or_higher_routes_to_next_step_for_pa2_thrower, accurate_roll_result_stored_as_inaccurate, pass_fumble_false_for_inaccurate_roll, minimum_roll_is_computed_from_thrower_passing_stat_as_a_long_bomb (`a_hail_mary_lands_on_the_target`); modified_result_of_one_or_less_is_a_fumble, roll_1_fumble_goto_failure_publishes_pass_fumble_true, no_reroll_available_falls_through_to_goto_failure_unchanged (`a_fumbled_hail_mary_bounces_from_the_thrower`); fumbled_hmp_prompts_for_the_pass_skill_reroll, accepted_pass_skill_reroll_rolls_again, declined_pass_skill_reroll_stands_on_the_fumble, the_ballista_use_skill_true_sets_pass_rerolled_action_and_source, the_ballista_use_skill_false_clears_source (`a_fumbled_hail_mary_offers_the_pass_skill`); fumbled_roll_offers_a_team_reroll_when_available, accepting_the_offered_reroll_consumes_it_and_forces_a_second_roll, declined_reroll_spends_nothing_and_keeps_the_roll (`a_fumbled_hail_mary_offers_the_team_re_roll`); roll_1_with_safe_pass_is_saved_fumble_goto_label, saved_fumble_offers_the_pass_reroll_then_asks_safe_pass (`a_saved_hail_mary_fumble_asks_about_safe_pass`); set_parameter_goto_label_accepted (`the_hail_mary_parameters_and_the_unported_throwers`).
- a (a thrower with a strength-adding pass skill, USING_MODIFYING_SKILL and The Ballista's own re-roll use are unported; the rest not yet given a fast test): a_modified_one_hail_mary_deviates_from_the_switch_on, a_hail_mary_sets_the_ball_moving_before_the_pass_skill_dialog, roll_cached_not_re_rolled, minimum_roll_set_to_4_on_first_execute, the_ballista_reroll_actually_consumes_the_skill_and_forces_a_second_roll, modifying_skill_use_unaffected_by_ballista_wiring, strong_passing_game_adds_strength_to_a_hail_mary_roll.
- c: a_rerolled_hmp_fumble_reports_both_rolls, accurate_roll_emits_pass_roll_report, every_rolled_hmp_die_emits_a_pass_roll_event, fumble_roll_emits_pass_roll_report.

**step_missed_pass.rs** (19: P 12, a 3, c 4). Fast: `a_missed_pass_scatters_three_squares`.
- P: bb2025_ignores_wildly_inaccurate_and_uses_the_scatter_loop, start_returns_next_step, accumulates_at_most_three_scatter_rolls, initialises_coordinate_start_from_pass_coordinate, sets_ball_coordinate_to_last_valid, sets_ball_moving_true, clears_move_squares_at_end, direction_for_roll_maps_all_eight_values, publishes_nothing_even_when_the_ball_goes_out_of_bounds, pass_coordinate_set_to_last_valid.
- P (bombs, 12-24): bomb_sets_bomb_coordinate_not_ball, hail_mary_bomb_sets_bomb_coordinate (`a_missed_bomb_scatters_the_bomb`).
- a (the Blast It dialog is unported): handle_command_use_skill_true_sets_do_roll_and_re_rolling, handle_command_use_skill_false_keeps_direction, handle_command_never_use_sets_using_blast_it_false.
- c: json_round_trip, the_scatter_report_has_its_event, sets_range_ruler_with_thrower_id, no_range_ruler_without_thrower_id (the range ruler is not held).

**step_end_passing.rs** (31: P 19, a 6, c 6). Fast: `end_passing.rs`.
- P: set_parameter_interceptor_id_accepted, set_parameter_pass_accurate_accepted, set_parameter_revert_end_turn_sets_end_turn_false, set_parameter_pass_fumble, set_parameter_dont_drop_fumble, set_parameter_passing_distance, set_parameter_catcher_id (`the_unported_branches_and_the_parameters`); ball_ending_with_thrower_opponent_is_a_turnover, pass_fumble_and_thrower_is_acting_forces_end_player_action (`a_lost_ball_ends_the_turn`); end_turn_true_pushes_end_player_action_sequence, end_player_action_true_pushes_end_player_action_sequence, start_returns_next_step (`a_caught_pass_ends_the_action`); quick_pass_accurate_allows_move_continuation (`a_running_pass_moves_on`).
- P (closed 12-24): bloodlust_not_suffering_does_not_reset_has_passed (`a_blood_lust_action_without_blood_lust_keeps_has_passed`).
- P (bombs, 12-24): bomb_turn_pushes_bomb_sequence, bomb_turn_uses_interceptor_id_when_set, bomb_turn_publishes_bomb_out_of_bounds_when_set, end_player_action_with_throw_bomb_pushes_end_player_action, end_player_action_with_hail_mary_bomb_pushes_end_player_action (`a_bomb_turn_pushes_the_bomb_sequence`).
- a (a blood-lust action and a ball snatcher are unported; the bomb-out parameter has no test of its own): set_parameter_bomb_out_of_bounds, set_parameter_player_id_is_ball_snatcher, set_parameter_bloodlust_action, bloodlust_move_restores_the_move_squares, bloodlust_action_pushes_move_sequence_and_resets_has_passed, bloodlust_suffering_without_feeding_forces_end_player_action_path.
- c (statistics, SPP and the range ruler are not held): clears_range_ruler_on_start, accurate_pass_awards_completion_spp, accurate_pass_not_held_awards_nothing, prayer_spp_grants_extra_spp_and_increments_counter, passing_yards_calculated_on_accurate_pass, interception_increments_player_result.

**step_hand_over.rs** (7: P 5, c 2). Fast: `a_hand_over_puts_the_ball_on_the_adjacent_catcher`.
- P: no_catcher_still_returns_next_step (cited), adjacent_catcher_publishes_catch_hand_off_mode, non_adjacent_catcher_does_not_publish_hand_off_mode, sets_ball_moving_and_clears_pass_coordinate.
- P (closed 12-24): publishes_end_player_action_when_no_move_skill (`a_hand_over_puts_the_ball_on_the_adjacent_catcher`).
- c: adjacent_catcher_adds_hand_over_report, non_adjacent_catcher_does_not_add_hand_over_report.

**step_pass.rs** (36: P 28, a 2, c 6).
- P (the dump-off, 12-25): a_dump_off_re_roll_never_resolves_the_blockers_pass_skill_at_head (`a_failed_dump_off_is_offered_nothing`).
- P: a_saved_fumble_always_jumps_to_the_saved_fumble_label, saved_fumble_asks_the_thrower_about_safe_pass, declining_safe_pass_is_a_real_fumble, using_safe_pass_saves_the_fumble_and_marks_the_acting_players_skill (`a_saved_fumble_asks_about_safe_pass`); a_used_pass_reroll_is_spent_and_a_later_reentry_does_not_roll_again (`a_used_pass_re_roll_is_spent`); fumble_offers_the_pass_skill_rather_than_spending_it, accepting_the_pass_skill_spends_it_and_declining_does_not, the_pass_skill_is_offered_only_once_per_step (`a_failed_pass_offers_the_pass_skill_once`); the_failed_pass_re_roll_is_asked_for_the_thrower_at_every_revision, inaccurate_with_trr_offers_reroll_prompt, decline_pass_reroll_goes_to_missed_label (`a_failed_pass_is_offered_the_team_re_roll_once`, `a_failed_pass_without_a_re_roll_stands`); roll_4_accurate_goes_to_end_label, accurate_pass_places_ball_at_pass_coordinate, pass_result_param_published_on_accurate (`an_accurate_pass_goes_to_the_interception`); fumble_pa_zero_publishes_pass_fumble_true, roll_1_publishes_pass_fumble_true, fumble_places_ball_at_thrower_coordinate, fumbled_pass_still_publishes_scatter_ball, pass_result_param_published_on_fumble (`the_pass_without_a_roll_and_the_unported_throwers`, `the_pass_step_keeps_its_result_in_the_pass_state`); pa_3_quick_pass_roll_3_is_accurate, pa_3_quick_pass_roll_2_is_inaccurate (passing.rs evaluate); set_parameter_catcher_id_accepted, set_parameter_goto_label_on_missed_pass_accepted, set_parameter_goto_label_on_saved_fumble_accepted (labels given by the generator).
- a: no_thrower_stays_put_matching_java_implicit_continue_default (the waiting step), strong_passing_game_is_offered_and_adds_strength_to_the_same_roll.
- P (bombs, 12-24): bomb_action_sets_bomb_moving, original_bombardier_is_recorded_except_in_bb2016, fumbled_bomb_does_not_publish_scatter_ball (`a_bomb_moves_the_bomb`).
- c: bb2016_out_of_range_pass_keeps_ball_and_does_not_scatter (BB2016), forced_fumble_roll_goes_to_next_step, forced_accurate_roll_goes_to_end_label, forced_inaccurate_roll_goes_to_missed_label (forced test rolls), accurate_pass_emits_report_pass_roll, fumble_emits_report_pass_roll.

**step_intercept.rs** (28: P 16, a 6, c 6).
- P (12-25): a_bb2025_cloud_burster_thrower_has_no_interceptors_but_a_bb2020_one_does (the bb2025 half), dump_off_interceptors_are_the_throwers_opponents (`who_may_intercept_cloud_burster_and_a_dump_off`). The Yoink candidate is now asked (`the_interception_question_its_answers_and_a_failed_roll`); yoink_is_offered_used_once_and_marked_used stays a: the answer that names the skill has no bridge action.
- P: no_possible_interceptors_goes_to_failure (`a_pass_nobody_can_intercept_goes_to_the_failure_label`); select_player_marks_interceptor_chosen, decline_interception_goes_to_failure, interception_dialog_switches_to_interception_mode, find_interceptors_finds_corridor_player, successful_interception_publishes_interceptor_id, intercept_method_returns_true_for_high_roll, a_successful_bb2020_interception_deflects_while_bb2025_catches (BB2025 half) (`the_interception_question_its_answers_and_a_failed_roll`); intercept_roll_minimum_is_agility_based (`the_interception_modifiers`); set_parameter_goto_label_accepted, set_parameter_pass_result_accepted.
- P (closed 12-24): a_new_pass_clears_the_interceptor_chosen_flag (`the_pass_step_keeps_its_result_in_the_pass_state`); interceptor_chosen_but_not_in_game_goes_to_failure (`the_interception_question_its_answers_and_a_failed_roll`); a_player_who_cannot_catch_is_not_an_interceptor (`a_player_who_cannot_catch_is_not_an_interceptor`).
- c (closed 12-24): a_natural_six_intercepts_even_when_the_target_is_unreachable (a BB2016 rule).
- a: no_thrower_goes_to_failure, hail_mary_pass_skips_interception, hail_mary_bomb_skips_interception, yoink_is_offered_used_once_and_marked_used, failed_interception_offers_the_interceptors_single_die_reroll, consummate_professional_rescues_the_kept_interception_die.
- c: a_re_pushed_step_re_asks_for_the_interceptor_only_in_bb2016, a_failed_interception_clears_deflection_successful_in_bb2020_only, intercept_attempt_emits_interception_roll_report, intercept_failure_emits_interception_roll_report, the_rescue_state_round_trips_in_json.

### step/bb2025/ttm (169 tests: P 127, a 12, c 30)

**step_always_hungry.rs** (19: P 15, c 4). Fast: `always_hungry.rs` (12 engine names cited).
- P: no_thrown_player_returns_next_step, set_thrown_player_id_accepted, set_is_kicked_player_accepted, no_always_hungry_skill_returns_next_step, successful_always_hungry_roll_returns_next_step, failed_roll_no_trr_goes_straight_to_escape, failed_roll_with_trr_offers_always_hungry_reroll, decline_always_hungry_reroll_falls_to_escape, successful_escape_publishes_pass_result_fumble, failed_escape_with_trr_offers_escape_reroll, decline_escape_reroll_gotos_failure, ttm_used_set_on_always_hungry_path, ktm_used_set_when_is_kicked, new_stores_labels, always_hungry_consumes_pass_used_under_bb2020_and_ttm_used_under_bb2025 (the BB2025 half).
- c: failed_roll_falling_through_to_escape_keeps_both_events, always_hungry_roll_report_added_on_success, escape_roll_report_added_when_escape_happens, json_round_trip_matches_java_keys.

**step_throw_team_mate.rs** (29: P 20, a 4, c 5). Fast: `throw_team_mate.rs`.
- P: set_parameter_thrown_player_id, set_parameter_thrown_player_has_ball, set_parameter_pass_result, set_parameter_kicked (`the_parameters_are_stored_and_pass`); no_thrower_returns_next, ttm_used_set_on_non_kicked_throw, successful_throw_does_not_push_scatter_sequence (`an_accurate_throw_publishes_its_result`); declined_reroll_keeps_rerolled_action_and_does_not_reroll, an_inaccurate_throw_is_offered_a_re_roll, already_rerolled_no_source_goes_to_next (`an_inaccurate_throw_is_offered_a_re_roll_once`); evaluate_ttm_pass_bottom_rung_differs_by_edition (BB2025 half), evaluate_ttm_pass_bb2025_roll_1_fumble, evaluate_ttm_pass_bb2025_roll_6_complete, evaluate_ttm_pass_bb2025_low_result_fumble_not_wildly_inaccurate, evaluate_ttm_pass_bb2025_inaccurate, evaluate_ttm_pass_bb2025_no_passing_stat_fumble (`the_throw_is_evaluated_as_the_engine_does`, passing.rs `a_team_mate_is_thrown_a_quick_or_a_short_pass`); passing_with_modifiers_used_for_pass_evaluation_not_raw_passing (`the_modifiers_and_a_missing_passing_stat_count`).
- P (closed 12-24): a_superb_throw_asks_no_bullseye_from_the_switch_on (`a_superb_throw_asks_no_bullseye`).
- P (closed 12-24): ktm_used_set_on_kicked_throw (`a_kick_uses_the_kick_of_the_turn_and_re_rolls_kick_team_mate`).
- P (12-24): the_ballista_is_offered_on_a_failed_throw_from_the_switch_on (`an_unused_ballista_raises_the_offer`; the drive bonus accept: `a_drive_bonus_accept_spends_the_drive_bonus`).
- a (The Ballista's own answer, `UseSkillReRoll`, is not a fast action): the_ballista_use_skill_true_sets_kick_team_mate_when_kicked, the_ballista_use_skill_true_sets_throw_team_mate_when_not_kicked, the_ballista_use_skill_false_clears_source_but_keeps_action, bullseye_use_skill_true_unaffected_by_ballista_wiring.
- c: unknown_parameter_rejected, bb2020_throw_spends_the_pass_not_the_ttm_flag (BB2020), successful_throw_emits_throw_team_mate_roll_report, failed_throw_emits_throw_team_mate_roll_report, json_round_trip_matches_java_keys.

**step_init_throw_team_mate.rs** (14: P 10, a 1, c 3). Fast: `init_throw_team_mate.rs`.
- P: start_no_player_waits, end_turn_command_goes_to_label, end_turn_command_publishes_check_forgo (cited); end_player_action_goes_to_label, a_deselect_ends_the_player_action (`the_end_of_the_turn_or_the_action_goes_to_the_label`); the_gui_command_gives_the_thrown_player_then_the_square, throw_team_mate_command_stores_player_id, throw_team_mate_command_stores_target_when_player_known (`a_command_names_the_thrown_player`, `the_thrown_player_is_picked_up`); target_out_of_range_waits_instead_of_advancing, target_in_range_advances_to_next_step (`the_target_square_is_tested_for_range`).
- c (closed 12-24): ttm_duplicate_guard_skips_a_picked_up_player. A fast THROW_TEAM_MATE action after the pick is always the target square; a second command naming the player is not a fast action (the engine's ThrowTeamMateCommand form is not held).
- a: a_redeclared_throw_re_picks_through_change_player_action (ChangePlayerAction is unported).
- c: base_a_duplicate_thrown_player_command_picks_up_again (an older revision), json_round_trip_matches_java_keys.

**step_end_scatter_player.rs** (12: P 11, c 1). Fast: `end_scatter_player.rs` (6 engine names cited).
- P: start_returns_next_step, with_all_fields_pushes_scatter_player_sequence, without_all_fields_returns_next_no_push, set_thrown_player_coordinate_accepted, set_is_kicked_player_accepted, set_old_defender_state_accepted, set_kicked_player_id_accepted_same_as_thrown, set_kicked_player_has_ball_accepted_same_as_thrown, set_kicked_player_state_accepted_same_as_thrown, set_kicked_player_coordinate_accepted_same_as_thrown, kicked_player_id_flow_pushes_scatter_player_sequence (`without_a_coordinate_the_scatter_is_over`, `a_player_with_a_coordinate_scatters_on`, `three_parameters_are_consumed`).
- c: json_round_trip_matches_java_keys.

**step_right_stuff.rs** (21: P 14, a 2, c 5). Fast: `right_stuff.rs`.
- P: start_returns_next_step, missing_player_returns_next_step, falling_player_publishes_end_turn_and_returns_next_step, a_ballless_falling_player_ends_the_turn_only_from_the_switch_on (`no_player_or_a_fallen_one_goes_on`); set_thrown_player_has_ball, a_landing_player_publishes_its_restored_state (`the_ball_at_the_landing`); set_drop_thrown_player, stunned_old_state_auto_fails_landing_without_rolling, auto_fail_landing_is_bb2025_only (`some_landings_fail_without_a_roll`); minimum_roll_uses_agility_with_modifiers_not_raw_agility (`a_landing_roll_against_the_agility`); a_failed_landing_is_a_drop_player_context_from_the_switch_on (`a_failed_landing_publishes_the_drop_context`); use_reroll_decline_clears_source (`a_failed_landing_is_offered_the_team_re_roll_once`).
- P (closed 12-24): failed_landing_ignores_the_throwers_single_die_reroll (`a_failed_landing_ignores_the_throwers_single_die_re_roll`).
- P (12-24): set_using_swoop (`a_swooping_player_re_rolls_with_swoop`).
- a: use_skill_command_sets_reroll_fields, consummate_professional_rescues_the_kept_landing_die.
- c: kicked_flag_is_an_init_parameter_only (parameter plumbing), right_stuff_roll_report_added_on_normal_roll, right_stuff_roll_report_present_when_roll_happens, json_round_trip_matches_java_keys, the_rescue_state_round_trips_in_json.

**step_dispatch_scatter_player.rs** (15: P 11, a 1, c 3). Fast: `dispatch_scatter_player.rs`.
- P: is_kicked_player_reaches_init_scatter_only_in_bb2025, fumble_kicked_returns_next_step, the_bb2025_scatter_sequence_never_carries_a_deviate, accurate_pass_pushes_scatter_player_sequence, hypnotized_not_confused_thrown_player_is_still_distracted, fumble_non_kicked_pushes_scatter_player_sequence_no_throw_scatter, set_pass_result_accepted, set_using_bullseye_accepted, default_pass_result_is_fumble, the_pass_result_goes_on_to_the_scatter_from_the_switch_on.
- P (closed 12-24): standing_undistracted_swoop_player_scatters_single_direction (`a_swooping_player_gets_the_swoop_step`).
- a: bullseye_accurate_pass_no_throw_scatter.
- c: fumble_kicked_player_adds_kick_team_mate_fumble_report, non_kicked_fumble_does_not_add_kick_team_mate_fumble_report, json_round_trip_matches_java_keys.

**step_end_throw_team_mate.rs** (10: P 9, c 1). Fast: `end_throw_team_mate.rs`.
- P: default_start_pushes_end_player_action_sequence, start_clears_pass_coordinate_and_ids, restores_thrown_player_to_old_state_on_end_player_action, restores_thrown_player_to_thrown_state_when_not_ending_action, ball_coordinate_set_when_thrown_player_has_ball, set_parameter_end_turn_accepted, set_parameter_check_forgo_accepted, set_parameter_thrown_player_has_ball_accepted, set_parameter_unknown_rejected.
- c: json_round_trip_matches_java_keys.

**step_swoop.rs** (13: P 12, a 0, c 1). Fast: `swoop.rs` (the question, the answer, the take-off, the square and the direction roll).
- P (closed 12-24): start_no_player_returns_next_step, start_with_player_but_no_swoop_decision_waits (`the_question_waits`); seed3_swoop_wait_emits_skill_use_prompt_and_decline_advances, swoop_answer_is_taken_once_and_only_for_the_offered_skill, use_skill_false_stores_decision, use_skill_false_publishes_using_swoop_false (`a_declined_swoop_goes_on`); swoop_or_bullseye_is_one_choice_from_the_switch_on (`the_bullseye_answer_is_no_swoop`).
- P (12-24): using_swoop_true_with_no_coord_to_publishes_using_swoop_true, a_landing_swoop_retires_the_thrower_standing_and_inactive (`a_swoop_takes_off_and_waits_for_the_square`; the retirement itself is acting.rs's); bb2025_swoop_waits_for_target_then_rolls_direction (`a_swoop_takes_off_and_waits_for_the_square`, `the_direction_is_rolled_against_the_square`); set_coordinate_from_accepted, set_coordinate_to_accepted (`the_squares_are_stored_and_an_away_square_is_transformed`).
- c: json_round_trip_matches_java_keys.

**step_init_scatter_player.rs** (36: P 25, a 4, c 7). Fast: `init_scatter_player.rs`.
- P (12-25, Bullseye on a throw scatter: the reduction and re-roll questions, coordinateFrom / coordinateTo / reRolling in nine-bit squares): a_superb_throw_scatters_twice_with_bullseye_from_the_switch_on (`a_superb_throw_scatters_twice_with_bullseye`), a_declined_reduction_scatters_three_times_from_the_switch_on (`a_declined_reduction_scatters_three_times`), a_re_rolled_scatter_is_replaced_and_not_offered_again_from_the_switch_on (`a_re_rolled_scatter_is_replaced_and_not_offered_again`), a_subpar_throw_with_bullseye_scatters_three_times_from_the_switch_on, a_bullseye_choice_from_swoop_is_not_asked_again_from_the_switch_on (`a_subpar_throw_or_a_decided_reduction_offers_the_re_rolls_only`). The off-pitch offer and the reduction without Bullseye: `a_roll_off_the_pitch_is_offered_and_a_choice_without_bullseye_scatters_twice`; the packing: `the_scatter_squares_fit_nine_bits`, the bridge's loader test (no engine test of their own).
- P: no_thrown_player_returns_next_step, scatter_in_bounds_places_player_and_publishes_id, picked_up_changes_to_in_the_air_when_not_swooping, hit_player_injury_is_deferred_not_applied_inline, landing_on_hit_player_publishes_steady_footing_context_and_drop_thrown, the_landed_upon_player_is_a_drop_player_context_from_the_switch_on, kicked_player_aliases_work, set_using_swoop_accepted, set_old_defender_state_accepted, without_bullseye_the_throw_scatter_is_unchanged_by_the_switch (all cited); handle_landing_publishes_using_swoop, handle_landing_publishes_old_defender_state_when_set, publishes_is_kicked_player, set_using_bullseye_accepted (`the_parameters_are_stored`); landing_on_own_team_defers_end_turn_via_command_not_direct_publish, hitting_opponent_without_spp_skills_publishes_sfc_without_end_turn, bb2025_landing_on_a_player_still_publishes_a_steady_footing_context (`landing_on_a_player_publishes_his_drop_context`).
- P (12-24): set_direction_accepted, swoop_scatter_returns_scatter_result, swoop_distance_die_is_edition_specific (the BB2025 D6) (`a_swoop_flies_the_rolled_distance`, `a_swoop_off_the_pitch_goes_to_the_crowd`, `the_swoop_distance_is_offered_the_team_re_roll`). The crowd (`TtmToCrowdHandler`, mixed/ttm) is ported too: `a_scatter_off_the_pitch_goes_to_the_crowd`.
- a (the legacy Bullseye landing, a set `swoopDistance` option, and star-player-point hits are unported): bullseye_lands_at_pass_coordinate, swoop_scatter_uses_fixed_distance_when_option_set, lethal_spp_and_violent_spp_conditions_run_without_panic, lethal_flight_counts_only_for_a_player_thrown_while_standing.
- c: steady_footing_context_deferred_commands_count_for_own_team_hit, steady_footing_context_deferred_commands_count_for_opponent_hit (engine deferred-command objects), player_event_report_added_when_landing_on_another_player, swoop_scatter_adds_swoop_player_report, json_round_trip_matches_java_keys, the_bullseye_re_roll_dialog_names_the_scatter_and_the_thrown_players_square, using_bullseye_lands_on_the_target_only_before_the_switch (an older revision).

### step/bb2025/kickoff (113 tests: P 67, a 20, c 26; 12-25: the header follows the area table)

Fast: `kickoff.rs` (modules dwarfen_wisdom, swarming, master_chef, init_kickoff, kickoff, scatter_roll, kickoff_return, result_roll, apply_kickoff_result, blitz_turn, animation, touchback, end_kickoff) and `setup.rs`.

**step_dwarfen_wisdom.rs** (6: P 1, a 4, c 1).
- P: without_a_dwarfen_wisdom_inducement_the_step_passes (`dwarfen_wisdom_without_the_inducement_goes_on`).
- a (such an inducement is unported): a_declined_dialog_leaves_and_restores_the_playing_team, the_re_setup_reactivates_locked_players_only_from_its_switch, moving_an_unchosen_player_keeps_the_re_setup_waiting, an_end_turn_outside_the_re_setup_is_ignored_from_the_validator_switch.
- c: json_round_trips.

**step_apply_kickoff_result.rs** (31: P 23, a 3, c 5).
- P (the Solid Defence and Charge choices, 12-25 eighth run): charge_asks_the_coach_and_deactivates_the_unchosen (`charge_deactivates_the_unchosen`), solid_defence_stays_active_when_setup_invalid (`solid_defence_chosen_players_set_up_again`). The KICKOFF_CHOICE action (52) carries the chosen players; a placement of an eligible player who was not chosen, or more players chosen than allowed, stays `Flow::Unported`.
- P (the Quick Snap and High Kick placements, 12-25): quick_snap_move_pushes_trap_door_and_re_enters, quick_snap_ends_when_active_players_exhausted_before_cap (`a_quick_snap_move_pushes_the_trap_door_and_comes_back`; the High Kick move: `the_events_with_a_prompt_go_on_only_when_nothing_is_asked`). A Quick Snap placement onto the player's own or an occupied square, and a placement in the Solid Defence mode, stay `Flow::Unported`.
- P (the Pitch Invasion, 12-24): pitch_invasion_returns_next_step (`pitch_invasion_stuns_random_standing_players_of_the_lower_team`).
- P: start_without_kickoff_result_waits, set_parameter_kickoff_result, set_parameter_goto_labels (`the_events_with_a_prompt_go_on_only_when_nothing_is_asked`); timeout_increments_turn_on_early_turn, timeout_decrements_turn_on_late_turn, get_the_ref_returns_next_step, get_the_ref_creates_bribe_when_none_exist, get_the_ref_increments_existing_bribes (`get_the_ref_and_time_out`); brilliant_coaching_grants_reroll_to_higher_total, brilliant_coaching_tie_follows_the_edition, cheering_fans_result_returns_next_step, cheering_fans_mirror_the_assist_into_turn_data_from_the_switch_on (`brilliant_coaching_and_cheering_fans`); weather_change_sets_weather_field (`weather_change_rolls_the_weather_and_the_gust`); dodgy_snack_returns_next_step, dodgy_snack_applies_ma_av_penalty_on_non_one_roll, dodgy_snack_rolls_both_players_then_both_snacks_and_benches_on_one (`dodgy_snack_benches_or_feeds_a_random_player_of_the_lower_team`); high_kick_skips_when_receiving_team_fully_pinned, quick_snap_ends_when_active_players_exhausted_before_cap (`the_events_with_a_prompt_go_on_only_when_nothing_is_asked`); solid_defence_empty_choice_leaves (`solid_defence_with_nobody_chosen_leaves`).
- a: a_pitch_invasion_discards_scatter_parameters_and_bb2025_drops_the_chain_injury, a_pitch_invasion_pushes_an_apothecary_step_per_stunned_player_from_the_switch_on (both stun a Ball & Chain player, whose injury roll is unported; the pushes for a plain player are checked by `pitch_invasion_stuns_random_standing_players_of_the_lower_team`), high_kick_waits_for_receiving_team.
- c: officious_ref_stun_rolls_the_ball_and_chain_injury, brilliant_coaching_coach_ban_penalty_is_bb2020_only, non_bb2025_result_goto_end_label (other editions), each_kickoff_result_sets_its_animation, dodgy_snack_updates_the_markings_from_the_switches_on (markings).

**step_blitz_turn.rs** (8: P 5, a 2, c 1). Ported 12-25 (eighth run).
- P: bb2025_blitz_turn_rolls_nothing, first_entry_sets_blitz_mode, second_entry_restores_kickoff_mode, start_returns_next_step, first_entry_pushes_itself_back_under_the_select_sequence (`the_blitz_turn_pins_starts_and_comes_back`).
- a: handle_command_returns_next_step, set_parameter_returns_false (the step never waits; no fast test names them).
- c: bb2020_blitz_turn_rolls_the_activation_limit_d3.

**step_kickoff.rs** (8: P 7, c 1). Fast: `the_kick_square_is_published_and_the_leader_re_roll_granted` (cites 4 names).
- P: start_without_coordinate_returns_cont, start_without_coordinate_sets_kickoff_turn_mode, kick_ball_action_home_team_stores_coordinate_as_is, kick_ball_action_away_team_transforms_coordinate, kickoff_with_coordinate_set_returns_next_step, kickoff_with_coordinate_updates_player_state_dependent_properties, kickoff_with_coordinate_pushes_two_inducement_sequences.
- c: json_round_trip.

**step_kickoff_result_roll.rs** (11: P 4, a 3, c 4). Fast: `the_result_roll_publishes_the_total`.
- P: start_returns_next_step, start_publishes_kickoff_result_parameter, kickoff_result_stored_after_roll, kickoff_table_all_rolls.
- a (closed 12-24): pre_set_result_reused_without_re_roll (a pre-set result comes only from the overtime dialog, which is unported).
- a (overtime is unported): overtime_blitz_option_maps_to_charge_result, overtime_choice_asks_the_coach.
- c: bb2020_and_bb2025_kickoff_tables_differ_only_on_rolls_10_and_11, json_round_trip, report_kickoff_result_added_to_report_list, report_kickoff_result_matches_rolled_result.

**step_kickoff_scatter_roll.rs** (11: P 7, a 1, c 3). Fast: `the_scatter_roll_places_the_ball` (cites 5 names).
- P: start_without_coordinate_returns_cont, start_with_coordinate_returns_next_step, set_parameter_accepts_kickoff_start_coordinate, publishes_touchback_and_kicking_coordinate, ball_placed_on_field_after_scatter, touchback_when_ball_lands_in_wrong_half, kick_skill_player_preferred_over_earlier_non_kick_player_in_same_bounds.
- a: kick_skill_player_waits_for_choice (a kicker who can reduce the distance is unported).
- c: json_round_trip, adds_kickoff_scatter_report, adds_event_report_on_touchback.

**step_init_kickoff.rs** (8: P 4, c 4).
- P: start_game_mode_transitions_to_setup_and_calls_start_half (end_turn.rs `the_start_of_the_game_starts_the_first_half`).
- P (closed 12-24): start_returns_next_step_and_pushes_two_inducement_sequences, non_start_game_mode_unchanged, start_game_mode_does_not_recompute_single_use_rerolls (kickoff.rs `init_kickoff_pushes_two_inducement_sequences`).
- c: handle_command_returns_next_step, set_parameter_returns_false (plumbing of a step without parameters), start_game_mode_adds_start_half_report, non_start_game_mode_does_not_add_start_half_report.

**step_kickoff_scatter_roll_ask_after.rs** (11: a 7, c 4). StepKickoffScatterRollAskAfter is not wired.
- a: start_without_start_coordinate_returns_cont, start_with_coordinate_returns_next_step, publishes_kicking_coord_and_touchback, a_touchback_sets_the_ball_out_of_bounds, ball_on_field_after_scatter, kick_skill_player_waits_for_choice, use_skill_action_sets_kick_choice.
- c: the_scatter_report_has_its_event, report_kickoff_scatter_added_on_start, no_kickoff_scatter_report_without_start_coordinate, json_round_trip_matches_java_keys.

**step_setup.rs** (9: P 8, c 1). Fast: `setup.rs` (all 8 cited).
- P: start_with_no_players_auto_advances, confirm_setup_action_returns_next_step, confirm_setup_flips_home_playing, place_player_action_returns_cont_without_advancing, first_offense_setup_sets_setup_offense_flag, first_offense_setup_pushes_two_inducement_sequences, a_team_captain_in_reserves_fails_the_setup, subsequent_offense_setup_no_sequence_push.
- c: json_round_trip.

**step_swarming.rs** (10: P 8, c 2). Fast: `swarming_goes_on_without_swarmers`, `a_swarming_team_places_its_linemen`.
- P: non_lineman_reserve_does_not_trigger_swarming, swarming_waits_for_placements_and_leaves_on_end_turn, start_no_swarming_reserves_returns_next_step, swarming_team_kicking_is_home_when_home_playing, swarming_team_receiving_is_away_when_home_playing, swarming_roll_sets_rolled_amount.
- P (closed 12-24): handle_receiving_team_parameter_accepted, handle_receiving_team_false_by_default (`swarming_takes_the_receiving_team_flag`).
- c: unknown_parameter_returns_false, swarming_roll_adds_report.

### step/bb2025/shared (379 tests: P 262, a 59, c 58; 12-25: the header follows the area table again, after the tracked enhancement port; it had kept the older 255 / b 1 / 65)

**declared_action_change.rs** (4: P 1, a 3). A helper.
- P: acted_apart_from_roll_follows_the_switch (`has_acted_apart_from_roll` is cited in select_blitz_target.rs).
- a (Squig Rage and a withdrawn declaration are unported): a_rolled_squig_may_withdraw_until_he_acts, withdraw_restores_the_activation, return_to_action_selection_pushes_a_new_select.

**step_drop_falling_players.rs** (17: P 13, a 1, c 3). Fast: `drop_falling_players.rs`.
- P (12-25, the Saboteur hook): saboteur_defender_bypasses_steady_footing (`a_successful_defender_sabotages_the_attacker`), saboteur_hook_actually_runs_and_flips_defender_falling (`a_successful_attacker_sabotages_the_defender`).
- P (12-25, the defender hit on the ground and the BlockProne / BlockStunned injury): defender_hit_on_ground_upgraded_to_falling (`a_defender_hit_on_the_ground_gets_the_block_prone_injury`; the packing: `the_block_prone_kinds_pack`).
- P: start_no_players_returns_next, no_players_falling_no_parameters_published (`a_block_without_a_fall_goes_on`); defender_falling_publishes_steady_footing_context (`a_falling_defender_gets_the_block_injury`); a_falling_attacker_is_a_drop_player_context_from_the_switch_on, attacker_falling_publishes_steady_footing_context_and_end_turn (`a_falling_attacker_ends_the_turn`); old_defender_state_parameter_accepted (`the_parameters_are_stored`).
- P (closed 12-24): a_stripped_ball_leaves_no_safe_pair_of_hands_from_the_switch_on (`a_falling_defender_gets_the_block_injury`); a_falling_players_rooted_bit_stays_on_the_field (`a_falling_players_rooted_bit_stays_on_the_field`); a_failed_block_on_a_chainsaw_player_gets_no_chainsaw_modifier_from_the_switch_on (`a_failed_block_on_a_chainsaw_player_gets_no_chainsaw_modifier`, the 1121 side); a_falling_player_off_the_field_gets_no_block_injury (`a_falling_player_off_the_field_gets_no_block_injury`).
- c (closed 12-24): bb2025_piling_on_never_offered_even_with_skill_present (Piling On is not a bb2025 skill of the fast set; the step never asks).
- a: ball_and_chain_violent_innovator_hits_for_spp.
- c: unknown_parameter_rejected, bb2025_falling_attacker_defers_drop_command (an engine deferred-command object).

**step_catch_scatter_throw_in.rs** (32: P 21, a 3, c 8). Fast: `catch_scatter_throw_in.rs`.
- P (the DIVING_CATCH_CHOICE catcher choice, 12-24): a_diving_catch_on_the_kick_off_is_one_catcher_choice_from_the_switch_on (`a_kick_off_diving_catch_is_one_catcher_choice`; also `a_diving_catcher_next_to_the_ball_opens_the_choice`, `the_acting_team_declines_then_the_other_team_is_asked`, `the_list_of_divers_is_made_once`).
- c (12-24, pinned to the 3.2.0 DECLARE_DIVING_CATCH flow, server revision base): diving_catch_phase_progression_via_select_player, diving_catch_both_teams_declare_acting_team_controls.
- P (the Catch skill re-roll, 12-24): may_use_the_catch_re_roll_automatically_by_mode (`a_failed_catch_with_the_catch_skill_re_rolls`).
- P (12-25, the option CATCH_WORKS_FOR_BOMBS held): failed_bomb_catch_by_a_catch_skill_player_offers_no_team_reroll (`a_failed_bomb_catch_re_rolls_only_with_catch_works_for_bombs`, both option values).
- P: start_without_mode_returns_next, mode_parameter_accepted, throw_in_coordinate_parameter_accepted (`without_a_mode_the_step_goes_on`, `the_parameters_are_stored_and_consumed_as_in_the_engine`); scatter_ball_no_ball_returns_next, scatter_ball_in_play_loops_until_terminal, a_bounce_out_of_the_field_publishes_ball_out_of_bounds_from_the_switch_on, throw_in_no_coordinate_becomes_scatter_ball, catch_ball_no_catcher_returns_next, terminal_publishes_catcher_id (`a_bounce_onto_an_empty_square_ends_the_step`, `a_bounce_off_the_pitch_is_a_throw_in`, `a_thrown_in_ball_is_a_loose_ball`, `the_end_names_the_player_under_the_ball`); catch_ball_with_standing_player_emits_catch_roll, failed_catch_transitions_to_scatter_ball, a_missed_pass_is_caught_in_its_own_mode_from_the_switch_on (`a_catch_rests_the_ball_on_the_catcher`, `a_failed_catch_bounces`, `the_catch_modifiers_follow_the_factory`); accepting_a_catch_reroll_does_not_itself_spend_from_the_bank, consumed_catch_reroll_rolls_a_fresh_die_not_the_stale_failed_roll, a_loose_ball_catch_re_roll_is_asked_from_the_switch_on (`a_failed_catch_offers_the_team_re_roll`); failed_deflection_conversion_transitions_to_three_square_scatter (`a_three_square_scatter_is_three_rolls_and_a_bounce`).
- P (closed 12-24): spiked_ball_option_disabled_no_push (`a_failed_catch_bounces`).
- 12-25 (no engine test of its own): Pro on a catcher without Catch (`re_roll_offer` → `pro_offer`) is offered, and a named Pro accept is spent (`a_failed_catch_offers_the_team_re_roll`).
- P (bombs, 12-24): a_missed_bomb_is_caught_without_the_scatter_modifier (`a_bomb_is_caught_or_left_where_it_lies`).
- a (Blast It, Consummate Professional and the other modes are unported): spiked_ball_option_enabled_with_player_pushes_sequences, blast_it_makes_the_scatter_catch_one_easier, consummate_professional_rescues_the_kept_catch_die.
- c: scatter_ball_emits_scatter_ball_event, throw_in_with_coordinate_emits_throw_in_event, catch_ball_adds_catch_roll_report, bounce_ball_adds_scatter_ball_report, the_step_carries_javas_next_action_across_runs (JSON), the_rescue_state_round_trips_in_json.

**step_end_feeding.rs** (11: P 10, c 1). Fast: `end_feeding.rs` (all cited).
- P: default_pushes_select_sequence, end_turn_regular_pushes_inducement_and_pick_me_up, end_turn_regular_forwards_check_forgo_to_opponent_inducement_sequence, end_turn_outside_pass_block_clears_the_acting_player, end_turn_pass_block_pushes_end_turn_sequence, kickoff_return_with_end_player_action_publishes_end_player_action, set_parameter_end_turn_accepted, set_parameter_check_forgo_accepted, set_parameter_end_player_action_accepted, clears_defender_id_on_execute.
- c: json_round_trip_matches_java_keys.

**step_apothecary.rs** (53: P 30, a 15, c 8). Fast: `apothecary.rs`.
- P (12-25, the accepted regeneration re-roll): accepted_regen_reroll_spends_trr_and_rolls_fresh (`regeneration_getting_even_raising_and_pump_up_are_not_held`: the team re-roll, or the source the command named, then a fresh regeneration roll).
- P (closed 12-24, raising a dead player): a_bb2025_rip_raises_a_lineman_onto_the_other_team_but_bb2020_does_not (`a_rip_raises_a_lineman_onto_the_other_team`; the bb2020 half is c-like, the fast core is BB2025 only), a_bb2025_raise_with_two_positions_asks_once_and_raises_once (`a_raise_with_two_positions_asks_once_and_raises_once`); the gates of `InjuryMechanic::can_raise_dead` / `can_raise_infected_players_in` got `the_raise_gates`.
- P: start_without_injury_result_returns_next, no_apothecary_status_returns_next, do_not_use_apothecary_status_returns_next (`without_an_injury_result_the_step_goes_on`, `without_an_apothecary_the_player_goes_to_his_box`); apothecary_mode_parameter_accepted, injury_result_accepted_when_modes_match, injury_result_rejected_when_modes_differ (`a_result_is_taken_by_the_step_of_its_mode`); defender_poisoned_parameter_accepted_in_defender_mode, attacker_poisoned_parameter_accepted_in_attacker_mode (`the_poisoned_flags_are_stored`); new_sets_show_report_true, using_piling_on_false_clears_show_report_in_defender_mode, using_piling_on_true_does_not_clear_show_report (`no_piling_on_hides_the_defender_report`); do_request_status_shows_prompt_and_continues, use_apothecary_command_false_sets_do_not_use, a_request_without_apothecaries_is_declined_from_the_switch_on (`a_request_waits_and_a_refusal_applies_the_result`, `a_request_without_an_apothecary_left_counts_as_declined`); use_apothecary_command_true_triggers_roll, roll_apothecary_ko_sets_stunned, roll_apothecary_badly_hurt_sets_reserve, roll_apothecary_decrements_defender_team_apothecaries, handle_apothecary_choice_badly_hurt_sets_reserve, apothecary_choice_action_badly_hurt_cures_to_reserve (`a_used_apothecary_heals_a_knock_out_and_a_badly_hurt`); handle_apothecary_choice_serious_injury_preserved (`a_used_apothecary_rolls_a_serious_injury_again`); use_apothecary_command_keeps_the_coachs_apothecary_type (`the_apothecary_type_of_the_answer`); declined_regen_reroll_spends_nothing (`regeneration_getting_even_raising_and_pump_up_are_not_held`); a_defender_who_already_hates_the_attackers_keyword_gets_no_getting_even, serious_injury_with_hated_attacker_pushes_getting_even, several_getting_even_keywords_ask_the_defenders_coach (`getting_even_pushes_its_step_or_asks_for_the_keyword`).
- P (closed 12-24): a_disabled_getting_even_option_pushes_nothing_from_the_switch_on (`getting_even_pushes_its_step_or_asks_for_the_keyword`, the no-option case).
- a (closed 12-24): eaten_player_can_use_apo_false_skips_regeneration_roll (regeneration and an eaten player are not held); use_apothecary_command_wrong_player_ignored, apothecary_choice_for_another_player_is_ignored, apothecary_choice_action_no_injury_result_noop (an answer for another player, or without a result, is `Flow::Unported`).
- a (the other regeneration re-roll sources, the pastries, unheld keywords and several-keyword answers are unported): a_failed_regeneration_offers_the_regeneration_inducement, a_mascot_answer_does_not_re_roll_regeneration, a_mascot_answer_re_rolls_regeneration_from_the_switch_on, thinking_mans_troll_re_rolls_regeneration_from_the_switch_on, a_knock_out_without_apothecary_is_offered_the_pastries_from_the_switch_on, used_pastries_on_a_two_put_the_player_in_reserves, a_failed_pastries_roll_offers_them_again_while_any_are_left, declining_the_pastries_alone_applies_the_knock_out, a_request_without_apothecaries_offers_the_pastries_alone, a_hatred_value_naming_several_keywords_removes_each, getting_even_keeps_custom_keywords_from_the_switch_on.
- c: the_apothecary_dialog_carries_the_pastries_for_a_knock_out_from_the_switch_on, do_request_after_the_pre_regeneration_report_carries_both_injury_events, apothecary_choice_action_serious_injury_name_parsed, apothecary_choice_takes_the_java_serious_injury_name (name strings), roll_apothecary_serious_injury_emits_apothecary_roll_event, roll_apothecary_ko_emits_apothecary_choice_event, do_not_use_apothecary_adds_apothecary_roll_report, roll_apothecary_serious_injury_adds_apothecary_roll_report.

**step_forgone_stalling.rs** (10: P 7, c 3). Fast: `forgone_stalling.rs` (5 cited).
- P: start_returns_next_default, set_parameter_check_forgo_accepted, set_parameter_other_rejected, not_regular_turn_mode_skips, check_forgo_false_skips, option_disabled_skips, no_ball_carrier_skips_without_panic.
- c: no_player_event_report_when_skipped, no_player_event_report_when_option_disabled, json_round_trip_matches_java_keys.

**step_init_activation.rs** (5: P 5). Fast: `init_activation.rs`.
- P: start_returns_next, no_acting_player_still_returns_next, set_parameter_returns_false, clears_confused_on_acting_player, records_old_state_in_target_selection_state.

**step_handle_drop_player_context.rs** (17: P 8, a 4, c 5). Fast: `handle_drop_player_context.rs`.
- P: no_context_returns_next, set_parameter_drop_player_context_accepted, publishes_injury_result, drops_player_when_not_already_dropped, does_not_drop_when_already_dropped, publishes_end_turn_when_flagged, no_drop_when_armour_break_required_but_not_broken.
- P (12-25, the injury modification question of the block's contexts): an_attacker_side_modification_asks_the_attacker_from_the_switch_on (`a_modified_injury_context_asks_and_the_used_skill_plays_the_alternate`, with `a_declined_modification_plays_the_original_result`).
- a (closed 12-24): goto_label_when_set (a context with a label is `Recv::Unknown`); dropping_a_ball_and_chain_player_on_the_ball_publishes_scatter_ball (a Ball & Chain player is unported).
- a (12-25): modified_injury_context_offers_skill_use_then_pushes_pro_and_swaps (the question and the swap of a skill without Pro are in `a_modified_injury_context_asks_and_the_used_skill_plays_the_alternate`; the use of Old Pro pushes a PRO sequence, StepPro is unported); a_dwarfen_grit_re_roll_asks_the_defenders_coach_from_the_switch_on (Dwarfen Grit is refused at the injury).
- c: json_round_trip, use_skill_command_adds_skill_use_report, use_skill_false_command_also_adds_skill_use_report, victim_state_key_uses_defender_not_acting_player (an engine key), a_handled_context_updates_the_move_squares (move squares are field-model decoration).

**stalling_extension.rs** (9: P 6, a 1, c 2). Fast: select.rs `the_guards_of_the_engine_tests`, stalling_player.rs `handle_staller`.
- P: is_considered_stalling_false_without_ball, is_considered_stalling_false_when_adjacent_opponent_with_tz, carrier_already_in_the_endzone_is_not_stalling.
- P (12-25, the stalling penalty and Throw a Rock): handle_staller_after_turn_6_no_roll_needed (`a_staller_after_turn_six_rolls_nothing`); a_connecting_rock_carries_an_injury_result, a_connecting_rock_is_a_drop_player_context_from_the_switch_on (`a_connecting_rock_publishes_the_drop_player_context`; a miss: `a_rock_below_the_turn_number_misses`).
- c (12-25): handle_staller_marks_home_team_stalled, handle_staller_marks_away_team_stalled (the stalled mark lives in the game result, which the fast core does not hold).
- a (Squig Rage is unported): squig_rage_carrier_is_not_stalling_from_the_switch_on.

**step_blood_lust.rs** (25: P 22, c 3). Fast: `blood_lust.rs`.
- P: failed_blood_lust_owes_no_discard_for_a_gaze, a_failure_before_any_square_owes_the_move_stack_discard, a_failure_after_a_square_owes_nothing, a_changed_action_owes_no_move_stack_discard (cite `owe_move_stack_discard`); negatraits_disabled_skips_roll, no_blood_lust_skill_returns_next, blood_lust_is_rolled_once_per_activation_not_once_per_game (`without_the_skill_or_an_acting_player_nothing_happens`, `turn_modes_without_negative_traits_skip_the_roll`, `a_skill_used_this_activation_is_not_rolled_again`); successful_roll_returns_next_no_suffering (`the_roll_succeeds_on_the_skills_value`); failed_roll_move_action_direct_failure, goto_label_on_failure_used, bb2025_failed_bloodlust_on_blitz_move_asks_nothing (`a_failed_roll_without_a_dialog_goes_to_the_failure_label`); failed_roll_block_action_shows_dialog, bloodlust_dialog_yes_publishes_alternate_action, bloodlust_dialog_no_proceeds_to_action, get_alternate_action_pass_becomes_pass_move, get_alternate_action_foul_becomes_foul_move, get_alternate_action_default_becomes_move, bb2025_failed_bloodlust_on_block_still_prompts (`the_action_change_dialog_is_answered_with_the_kept_action`); failed_roll_with_trr_offers_reroll_before_dialog (`the_team_re_roll_is_offered_and_answered`); set_parameter_goto_label_on_failure, set_parameter_blood_lust_action (`the_label_and_the_action_are_stored`).
- P (closed 12-24): the_blood_lust_roll_commits_the_target_selection (`the_blood_lust_roll_commits_the_target_selection`).
- c: every_blood_lust_roll_is_reported, bb2016_failure_cancels_the_declared_block_without_the_conversion_dialog (BB2016), bb2020_failed_bloodlust_on_blitz_move_asks_through_its_own_class (BB2020).

**step_getting_even.rs** (13: P 9, c 4). Fast: `getting_even.rs`.
- P: stars_mercenaries_and_staff_do_not_roll_from_the_switch_on (`a_star_does_not_roll`), start_returns_next, set_parameter_player_id_accepted (`the_parameters_fill_the_payload`), failed_roll_with_trr_available_offers_reroll_instead_of_next_step, declining_reroll_after_offer_finishes_step, accepting_reroll_consumes_trr_and_completes, failed_roll_without_trr_returns_next_step, getting_even_reroll_follows_the_acting_team, handle_command_returns_next (12-25: any other command runs the step again with the recorded source) (`a_failed_roll_offers_the_team_re_roll`, `a_failed_roll_without_an_offer_goes_on`).
- c: json_round_trip, start_adds_getting_even_roll_report, keyword_is_included_in_report, re_roll_dialog_names_getting_even.

**step_end_selecting.rs** (28: P 25, a 3). Fast: `end_selecting.rs` (most cited).
- P (12-25 eighth run): dispatch_player_action_throw_keg_pushes_throw_keg_sequence (`the_keg_pushes_its_sequence_with_the_target`; the target is held in bits 1-7 of the END_TURN word).
- P: start_returns_next, end_turn_true_pushes_end_player_action_sequence, end_player_action_true_pushes_sequence, ending_the_action_clears_the_multi_block_targets, check_forgo_propagated_to_end_player_action_sequence, dispatch_player_action_block_pushes_block_sequence, dispatch_player_action_pass_pushes_pass_sequence, dispatch_player_action_move_pushes_move_sequence, dispatch_player_action_foul_pushes_foul_sequence, dispatch_player_action_blitz_pushes_the_blitz_block_sequence_only, dispatch_player_action_stand_up_pushes_end_player_action, dispatch_player_action_stand_up_blitz_sets_blitz_used, dispatch_player_action_remove_confusion_sets_has_moved, dispatch_player_action_blitz_select_pushes_select_blitz_target, dispatch_player_action_blitz_move_pushes_blitz_move_sequence, set_parameter_block_defender_id, a_failed_blood_lust_discarding_a_delivered_stack_settles_the_debt, set_parameter_move_stack, set_parameter_check_forgo, set_parameter_dispatch_player_action, set_parameter_using_stab, set_parameter_block_targets.
- P (closed 12-24): a_failed_blood_lust_with_no_delivered_stack_keeps_the_debt (`an_emptied_move_stack_settles_the_blood_lust_debt`, which cites it with a_failed_blood_lust_discarding_a_delivered_stack_settles_the_debt; the discard is `in_game`, 12-24).
- P (12-25): dispatch_player_action_punt_pushes_punt_sequence (`a_dispatched_punt_pushes_the_punt_sequence`).
- a (`every_other_dispatch_is_unported`): dispatch_treacherous_pushes_select_first_special_last, dispatch_player_action_treacherous_pushes_two_sequences, dispatch_player_action_furious_outburst_pushes_sequence.

**step_take_root.rs** (19: P 13, c 6). Fast: `take_root.rs`.
- P: prone_take_root_rolls_in_bb2016_but_not_bb2025 (BB2025 half), take_root_rolls_once_per_activation, no_acting_player_returns_next, kickoff_return_skips_roll, set_parameter_old_player_state_accepted, player_with_take_root_rolls_and_returns_next, already_rooted_skips_roll, did_not_start_standing_skips_roll, cancel_action_roots_player, cancel_action_blitz_move_to_blitz, cancel_action_pass_move_to_pass, always_returns_next_step_action.
- P (closed 12-24): the_take_root_roll_commits_the_target_selection (`the_take_root_roll_commits_the_target_selection`).
- c: cancel_action_rebuilds_the_move_squares (field-model decoration), json_round_trip, set_parameter_returns_false_for_unknown, bb2016_cancel_leaves_the_thrower_alone_and_clears_going_for_it, bb2016_recovers_tacklezones_before_the_roll (BB2016), rolling_adds_confusion_roll_report.

**step_stalling_player.rs** (12: P 9, c 3). Fast: `stalling_player.rs` (cited).
- P: start_returns_next, set_parameter_returns_false, null_player_resets_stalling_and_returns_next, option_disabled_resets_stalling_and_returns_next, no_stalling_flag_returns_next_without_penalty, got_rid_of_ball_resets_without_penalty, prone_player_skips_penalty_even_when_stalling.
- P (12-25, `handle_staller`): an_unset_stalling_option_is_on, stalling_detected_with_ball_applies_penalty (`a_staller_after_turn_six_rolls_nothing`, `a_connecting_rock_publishes_the_drop_player_context`: the staller is handled, the flag reset, the next step; the stalled mark itself lives in the game result, which is not held).
- c: got_rid_adds_player_event_report, a_scorer_who_was_not_stalling_gets_no_report_from_the_switch_on, no_stalling_no_got_rid_does_not_add_player_event_report.

**step_place_ball.rs** (10: P 7, c 3). Fast: `place_ball.rs`.
- P: start_returns_next, publishes_dropped_ball_carrier, set_parameter_dropped_ball_carrier_sets_player_id, opponent_carrier_dialog_flips_home_playing_and_decline_restores, set_parameter_catch_scatter_mode_accepted.
- P (12-25, the square selection): accepted_safe_pair_of_hands_places_the_ball_on_the_chosen_square, safe_pair_of_hands_restores_the_mode_it_replaced_even_with_no_last_mode (`the_skill_used_places_the_ball`; the squares: `square_words_pack_one_box`). A step loaded past the offer is `Flow::Unported` (the hidden team-turn flag lives in `Entry::phase`).
- c: an_upstream_catch_mode_is_unknown_to_an_older_loading_revision, handle_command_use_skill_adds_skill_use_report, handle_command_no_skill_no_report.

**step_init_selecting.rs** (70: P 40, a 26, c 4). 12-25 eighth run: throw_keg_activation_without_target_deselects moved from a to P (`the_keg_is_dispatched_with_its_target_or_given_up`, which also checks the folded keg declaration with its target). 12-25: gored_blitzer_second_pass_asks_for_the_blitz_block_choice moved from a to P (`a_block_die_skill_on_the_second_pass_asks_for_the_block`; the use of the skill, which adds the die, stays a). Fast: `init_selecting.rs` (src root), `select.rs`, rules.rs `init_selecting_stores_its_parameters`.
- P: an_inactive_or_opposing_player_cannot_be_activated (`a_player_who_cannot_be_selected_is_skipped`); prone_move_with_no_move_targets_deselects_instead_of_running_the_activation_block, a_prone_player_activated_for_a_move_is_left_moving_not_standing, prone_move_activation_sets_current_move_to_stand_up_cost (select.rs, citing `has_only_standing_up_move` and `apply_moving_activation_updates`); start_returns_cont, the_acted_gate_retires_a_player_who_has_acted, the_acted_gate_continues_an_unacted_move (the start gate); set_parameter_end_turn_accepted, set_parameter_end_player_action_accepted (rules.rs); hand_over_command_dispatches_hand_over_to_the_catcher_square, a_folded_ball_action_keeps_the_defender_and_publishes_its_target (`a_pass_with_the_receiver_is_dispatched`); client_move_dispatches_move_and_keeps_the_declared_pass_move (`a_pass_move_is_dispatched_without_a_target`; 12-25: Secure the Ball dispatches itself the same way, the general ActivatePlayer arm, which publishes no target); blitz_declaration_dispatches_blitz_select_not_a_folded_end_turn, a_blitz_declaration_keeps_the_defender, activate_prone_player_blitz_dispatches_blitz_select_and_gotos, activate_standing_player_blitz_force_gotos (`a_blitz_declaration_dispatches_the_target_selection`); end_turn_returns_goto_label_with_end_turn_param, end_player_action_returns_goto_label, a_plain_deselect_ends_the_action; deselecting_an_uncommitted_blitz_gives_the_blitz_back (`the_deselect_hands_an_unused_blitz_back`); a_folded_move_parks_until_its_path, a_parked_move_deselected_dispatches_nothing, a_plain_move_declaration_keeps_the_defender, a_parked_declaration_dispatches_move_on_the_move_command; a_folded_block_publishes_its_defender_and_sets_none, activate_player_block_sets_force_goto_on_dispatch, a_force_dispatch_declaration_dispatches_at_once (`a_block_with_its_defender_is_dispatched_at_once`); hand_over_activation_without_receiver_deselects (`a_throw_without_a_target_is_given_up`); blitz_second_pass_waits_for_the_block, client_block_dispatches_blitz_with_a_selection_and_block_without, the_blitz_dispatch_takes_the_folded_target_once, blitz_move_command_dispatches_blitz_move_with_start_and_stack (`the_block_of_a_blitz_dispatches_the_blitz`); a_parked_throw_team_mate_move_takes_the_throw_command (`a_throw_team_mate_with_the_team_mate_is_dispatched`); check_for_staller_raises_the_flag_for_a_lone_carrier, a_gaze_without_a_victim_still_reports_the_staller, a_throw_team_mate_without_a_team_mate_resets_stalling (`a_gaze_without_a_victim_is_declared_and_given_up`, select.rs).
- P (closed 12-24): the_blitz_block_settles_the_blood_lust_move_stack_debt (`the_blitz_block_settles_the_blood_lust_move_stack_debt`); activate_prone_player_blitz_no_target_suppresses_standup (`a_prone_acting_player_declaring_a_blitz_does_not_stand_up`).
- a (closed 12-24): a_chomped_gazer_declaring_move_ends_the_action (a pinned gazer's MOVE is `Flow::Unported`); a_throw_team_mate_command_without_a_thrown_player_still_dispatches (the ThrowTeamMateCommand is unported).
- a ("every other command and dispatch reports itself unported"): the_interrupted_player_cannot_be_selected_in_a_pass_block_from_the_switch_on, use_skill_with_stab_property_dispatches_treacherous, an_enforced_timeout_ends_the_turn, deselecting_a_committed_blitz_asks_to_confirm, remove_confusion_dispatches_nothing, a_bridged_skill_declaration_keeps_the_defender, a_jump_declared_at_a_parked_move_keeps_it_parked, throw_bomb_activation_without_target_deselects, gored_use_skill_adds_the_die_and_dispatches_blitz, gored_on_a_three_dice_block_records_nothing, gored_rule_uses_the_skill_on_a_one_die_blitz, use_skill_hail_mary_adds_report, kick_em_block_declaration_dispatches_a_chainsaw_block, kick_em_blitz_declaration_force_dispatches_kick_em_blitz, a_hail_mary_bomb_declaration_waits_for_the_pass_and_dispatches_itself, a_keg_declared_alone_waits_for_the_throw_keg_command, the_move_after_foul_continuation_keeps_an_unfouled_player_acting, a_declaration_after_an_enforced_timeout_ends_the_turn, a_parked_declaration_takes_a_special_skill, team_mates_wisdom_dispatches_from_a_parked_declaration, a_parked_foul_takes_the_foul_command_once_per_turn, a_parked_gaze_takes_the_gaze_command, a_parked_block_carries_the_block_kind_flags, shot_to_nothing_declaration_is_pass_move_plus_use_skill.
- c: start_emits_activate_player_prompt (prompt), a_gui_declaration_keeps_the_game_defender, a_gui_declaration_parks_without_dispatching (GUI), pac_to_player_action_all_variants (enum mapping).

**step_init_feeding.rs** (18: P 10, a 3, c 5). Fast: `init_feeding.rs` (cited).
- P: set_parameter_feeding_allowed, set_parameter_end_turn, no_acting_player_goes_to_label, not_blood_lusting_goes_to_label, already_fed_goes_to_label, feeding_not_allowed_bites_spectator_and_ends_turn, feeding_marks_has_fed_and_nothing_else, bite_spectator_sets_confused, knocked_out_vampire_gets_no_failed_to_bite_event, the_feed_offer_clears_the_defender.
- a (closed 12-24): feed_on_player_clears_blood_lust_and_publishes_injury, feeding_victim_service_refuses_a_victim_not_offered (naming a victim is unported).
- a: biting_an_opponent_marks_tasty_morsel_on_the_acting_player (`a_player_who_bites_opponents_is_unported`).
- c: failed_to_bite_adds_player_event_report, player_event_not_added_when_feeding_succeeds, failed_feed_boxes_the_vampire_in_bb2016_and_only_confuses_it_later (BB2016), base_a_feed_choice_takes_any_team_mate (an older revision), json_round_trip_matches_java_keys.

**step_steady_footing.rs** (26: P 26). Fast: `steady_footing.rs` (many cited).
- P: no_context_returns_next_step, context_no_player_id_goes_to_failure_label, success_on_roll_six_returns_next_step, failure_on_low_roll_goes_to_failure_label, failed_roll_offers_no_reroll_to_a_non_acting_team_faller, skip_true_fails_immediately, no_skill_fails, undecided_use_skill_raises_a_skill_use_prompt_and_rolls_nothing, declined_offer_answer_fails_the_step, use_skill_false_fails, success_publishes_end_turn_false_for_active_player, success_with_a_label_publishes_end_turn_false_for_the_acting_team_only, a_player_already_down_gets_no_steady_footing_from_the_switch_on, success_clears_the_catch_mode_for_a_ball_carrier_unless_the_ball_was_knocked_loose, set_parameter_old_defender_state_requires_defender_mode, set_parameter_old_defender_state_rejected_without_mode, set_parameter_player_id_accepted, set_parameter_steady_footing_context_accepted, set_parameter_steady_footing_context_rejected_wrong_mode, fail_publishes_drop_player_context, success_with_goto_label_returns_goto_label, attacker_mode_corrects_falling_to_moving_on_success, steady_footing_only_in_the_players_own_activation_from_the_switch_on.
- P (closed 12-24): from_the_switch_revert_end_turn_false_keeps_the_turnover (`revert_end_turn_false_keeps_the_turnover`); seed48_injury_type_name_context_resolves_acting_player_and_rolls (`the_roll_is_asked_for_and_made`).
- P (12-25): the_stalling_rock_bypasses_steady_footing_from_the_switch_on (`the_stalling_rock_bypasses_steady_footing`).

### step/bb2025/special (53 tests: P 42, a 3, c 8)

The bomb chain is wired (12-24): `steps/bomb_steps.rs` (InitBomb, RecheckExplodeSkill, ResolveBomb, EndBomb) and `steps/special_effect.rs` (the bomb and, 12-25, the fireball; lightning and zap are unported).

**step_special_effect.rs** (20: P 15, a 2, c 3). Fast: `special_effect.rs`.
- P (12-25, the bomb options are option bits): bomb_original_bombardier_is_same_as_player_and_option_disabled_suppresses_end_turn (`the_bomb_options_suppress_the_turnover`).
- P: no_player_returns_next_step, unknown_player_id_returns_next_step (`without_a_player_the_step_goes_on`); set_parameter_player_id, set_parameter_roll_for_effect, set_parameter_goto_label, set_parameter_special_effect_key (`the_other_effects_are_unported`); fireball_and_bomb_are_drop_player_contexts_from_the_switch_on (the bomb half), bomb_steady_footing_context_carries_drop_player_from_bomb_command, roll_for_effect_failure_goes_to_label, bomb_uses_bomb_with_modifier_injury_type (`the_bomb_hits_on_four_or_more`); from_the_switch_the_bomb_turnover_moves_into_the_drop_command (`the_drop_of_a_standing_bomb_team_player_causes_the_turnover`).
- P (12-25 inducement round, the fireball): fireball_steady_footing_context_carries_drop_player_command, no_roll_fireball_publishes_steady_footing_context, fireball_does_not_publish_end_turn (`the_fireball_hits_on_four_or_more_without_a_turnover`; the fireball's injury `the_fireball_bonus_goes_on_the_armour_or_the_injury`, from injury_type_fireball.rs outside the core).
- a (lightning is unported; the newest revision casts no lightning, WIZARD_NO_LIGHTNING): no_roll_lightning_does_not_publish_injury_result, lightning_on_own_team_player_publishes_end_turn.
- c: no_roll_lightning_emits_spell_effect_roll_report, roll_failure_still_emits_spell_effect_roll_report, json_round_trip_matches_java_keys.

**step_init_bomb.rs** (18: P 15, c 3). Fast: `bomb_steps.rs` init_bomb.
- P: no_catcher_returns_next_step, no_catcher_publishes_catcher_id_null, bomb_used_is_set_in_bb2020_and_bb2025_but_never_in_bb2016, bomb_out_clears_field_model_bomb_coordinate, dont_drop_fumble_prevents_bomb_out (`without_a_catcher_the_bomb_comes_down`); pass_fumble_clears_catcher_returns_next_step, bomb_out_of_bounds_clears_catcher, catcher_without_explode_skill_auto_skips_to_label, catcher_present_publishes_catcher_id (`a_catcher_goes_to_the_label_unless_the_bomb_is_lost`); already_used_explode_skill_skips_dialog, use_skill_for_unrelated_skill_does_not_set_explode_skill_used, catcher_with_explode_skill_used_routes_to_label (`kaboom_asks_whether_the_bomb_explodes`); a_bomb_caught_on_the_bounce_publishes_the_catch_mode_and_no_skip, from_the_recheck_switch_a_bounce_onto_a_player_publishes_skip_false (`a_bomb_on_an_empty_square_bounces`).
- P (12-25, `bombBouncesOnEmptySquares` held): no_catcher_reads_bomb_coordinate_from_field_model (the bounce pinned off; `without_the_bounce_option_the_bomb_rests_and_the_recheck_does_not_ask`).
- c: null_bomb_coordinate_adds_bomb_out_of_bounds_report, catcher_set_no_bomb_out_does_not_add_bomb_out_report, json_round_trip_matches_java_keys.

**step_resolve_bomb.rs** (9: P 7, a 1, c 1). Fast: `bomb_steps.rs` resolve_bomb.
- P: no_bomb_coordinate_returns_next_step_no_push, bomb_with_catcher_returns_next_no_explosion, bomb_explodes_clears_bomb_state, bomb_with_no_players_publishes_bomb_exploded, bomb_with_adjacent_player_pushes_special_effect_sequence, affected_players_are_pushed_in_java_coordinate_order, player_at_bomb_square_gets_no_roll_for_effect (`the_bomb_explodes`).
- a (no fast test of its own): set_catcher_id_accepted.
- c: json_round_trip_matches_java_keys.

**step_recheck_explode_skill.rs** (6: P 5, c 1). Fast: `bomb_steps.rs` recheck_explode_skill.
- P (`the_recheck_asks_again_after_the_bounce`): skip_by_default_passes_the_catcher_through, not_skipped_with_kaboom_asks_the_thrower, using_kaboom_clears_the_catcher_and_marks_the_skill, without_an_explode_skill_the_catcher_is_kept, an_unrelated_skill_command_is_unhandled.
- c: json_round_trip.

### step/bb2025/start (51 tests: P 25, a 17, c 9)

**step_prayers.rs** (12: P 7, a 1, c 4). Fast: `prayers.rs`.
- P: prayer_options_are_read_under_their_real_keys, equal_tv_no_prayers_returns_next_step, tv_gap_awards_prayers_to_underdog, a_zero_prayer_cost_grants_nothing_from_its_switch_on (cited), prayers_capped_by_available_rolls (`prayers_are_counted_as_the_engine_counts_them`); set_parameter_tv_home_accepted, set_parameter_prayers_bought_away_accepted (`the_parameters_are_stored`).
- a: prayer_rolls_are_unique_within_sequence (any prayer is unported).
- c: the_hard_coded_roll_8_lives_between_its_two_commits (a revision window), tv_gap_adds_prayer_amount_report, equal_tv_no_prayer_amount_report, json_round_trip_matches_java_keys.

**step_master_chef.rs** (10: P 9, c 1). Fast: kickoff.rs `master_chef_registers_the_leaders_on_the_first_drive`, `master_chef_steals_re_rolls`.
- P: start_returns_next_step, no_chefs_does_not_change_rerolls, guard_skips_when_not_first_turn_of_half, guard_skips_when_half_ge_3, away_rerolls_cannot_go_below_zero, first_turn_of_half_requires_both_teams_at_turn_zero_not_either, first_turn_of_half_registers_both_teams_leaders, from_the_switch_unused_leaders_are_marked_used_and_only_on_pitch_ones_register, later_turn_registers_no_leader.
- c: chef_roll_emits_master_chef_roll_event_and_report.

**step_buy_inducements.rs** (29: P 9, a 16, c 4). Fast: `buy_inducements.rs` (only BUY_NOTHING is ported).
- P: empty_hire_lists_behave_as_before, overdog_is_asked_first_from_its_treasury, underdog_is_asked_second_with_petty_cash_plus_capped_treasury, underdog_spending_disallowed_adds_no_treasury (`the_available_gold_is_the_engines`, `the_first_answer_asks_the_other_team`); both_sides_submitting_advances_to_next_step, leave_step_publishes_prayers_bought_parameters, leave_step_pushes_the_opening_kickoff_with_the_coin_toss, leave_step_pushes_kickoff_inducements_riotous_and_prayers_sequences, bribery_and_corruption_special_rule_grants_inducement_on_leave_step (`the_second_answer_leaves_the_step`).
- a (closed 12-24): overdog_with_no_gold_is_still_shown_its_dialog (`start` is unported).
- a (a purchase and `start` are unported): a_bought_josef_bugman_is_replaced_from_the_dwarfen_wisdom_switch_on, initial_phase_is_init, inducements_disabled_skips_to_next_step, equal_tv_no_treasury_spending_skips_to_next_step, hiring_one_star_player, hiring_a_mercenary_without_an_extra_skill, hiring_mercenaries_with_an_extra_skill, mercenary_positions_without_a_skill_array_hire_nobody, hiring_beyond_the_available_gold_is_rejected, a_star_both_teams_hire_is_lost_to_both_when_not_allowed_on_both_teams, infamous_staff_join_and_are_lost_to_both_when_hired_twice, a_star_both_teams_hire_plays_for_both_when_allowed, purchase_tracks_used_gold_and_leaves_the_treasury_alone, prayers_purchase_tracked_separately_from_inducement_set, prayers_purchase_value_is_taken_as_sent.
- c: set_parameter_returns_false, prompt_offers_the_roster_stars_and_mercenaries, prompt_lists_prayers_separately_from_available (dialog contents), each_answer_is_reported_in_answer_order.

### step/bb2025/end (44 tests: P 6, a 26, c 12)

Fast: `end_game.rs`. The end-game steps are ported for their flow and dice; the game result (winnings, awards, fan modifiers) is not held. Every step is unported after a concession, for a finished game, or in admin mode.

**step_winnings.rs** (8: a 3, c 5).
- a (concessions): illegal_home_concession_gives_all_attendance_to_away, illegal_away_concession_gives_all_attendance_to_home, legal_concession_splits_attendance_normally.
- c (the game result is not held): normal_game_splits_attendance_evenly, stalled_team_loses_score_bonus, odd_attendance_truncates_correctly, report_winnings_added_with_correct_values, report_winnings_values_match_game_result.

**step_player_loss.rs** (14: P 1, a 10, c 3).
- P (closed 12-24): no_concession_returns_next_immediately (end_game.rs `player_loss_without_a_concession_goes_on`).
- a (concessions): legal_concession_skips_player_loss, a_gained_hatred_counts_as_an_advancement_only_before_the_switch, team_captain_and_its_pro_are_not_advancements_by_the_mechanic, player_with_2_extra_skills_never_defects, player_with_3_extra_skills_gets_defection_roll, away_concession_rolls_away_players_only, a_three_defects_and_a_four_stays, when_both_conceded_the_away_team_rolls, a_dead_player_does_not_roll, count_advancements_ignores_position_skills_and_discounts_can_save_re_rolls.
- c: defecting_players_report_added_when_eligible_player_exists, a_json_player_s_position_skills_come_from_the_team_roster, no_report_when_no_eligible_players.

**step_mvp.rs** (11: P 2, a 6, c 3).
- P: mvp_nominations_option_defers_to_dialog_when_multiple_eligible, mvp_nominations_resolves_after_select_player_command (`mvp_asks_home_then_away_and_rolls_among_the_nominated`; 12-25: the nominees travel in the action's path, up to MVP_NOMINATIONS = 6, `mvp_rolls_among_six_nominees`).
- a (closed 12-24): star_and_mercenary_excluded_from_eligibility (a team with no eligible player is unported).
- a (`mvp_is_unported_outside_the_plain_nomination`, concessions, admin mode): normal_game_assigns_one_mvp_per_team, illegal_home_concession_gives_away_extra_mvp, illegal_away_concession_gives_home_extra_mvp, mvp_nominations_ignored_in_admin_mode, illegal_concession_gives_the_other_team_an_extra_mvp.
- c: mvp_counts_initialised_from_zero_on_first_call (a result not held), report_most_valuable_players_added_to_report_list, report_contains_home_and_away_mvp_ids.

**step_init_end_game.rs** (11: P 3, a 7, c 1).
- P: normal_game_sets_end_game_mode, set_parameter_goto_label, set_parameter_admin_mode (`init_end_game_sets_the_mode`, all cited).
- a: finished_game_goes_to_label, home_concession_sets_home_score_to_zero, home_concession_raises_away_score_to_at_least_2, away_concession_adjusts_scores_correctly, a_concession_clears_the_conceding_players_spp_only_from_the_switch_on, a_concession_publishes_the_touchdowns_to_assign_only_from_the_switch_on, admin_mode_is_applied_to_game.
- c: json_round_trip_matches_java_keys.

### step/bb2025/foul (33 tests: P 23, a 2, c 8)

**step_bribes.rs** (9: P 8, c 1). Fast: `bribes.rs`.
- P: no_acting_player_returns_next (`without_a_fouler_the_step_goes_on`), start_asks_the_coach_to_argue_and_waits, coach_banned_skips_the_argue_and_ejects (`the_argue_is_not_asked_without_the_option_a_coach_or_a_standing_fouler`), arguing_rolls_and_ends_the_step (`a_six_wins_the_argue`), declining_to_argue_ejects_without_a_roll (`a_declined_argue_without_bribes_goes_to_the_ejection`), failed_argue_offers_the_bribe_and_declining_ejects (`a_one_bans_the_coach_and_a_bribe_is_asked`), a_successful_bribe_keeps_the_fouler (`a_failed_bribe_asks_again_while_one_is_left`), seed7_foul_ejection_bribery_reroll_of_natural_one (`bribery_and_corruption_friends_and_a_biased_referee`).
- c: an_unrelated_command_keeps_the_dialog_waiting (plumbing).

**step_end_fouling.rs** (13: P 9, a 1, c 3). Fast: `end_fouling.rs`.
- P: the_fouled_defender_is_cleared_from_the_switch_on, default_start_pushes_end_player_action_sequence, end_turn_true_pushes_end_player_action_with_end_turn (`the_defender_is_cleared_and_the_action_ends`); can_move_after_foul_with_sneaky_git_pushes_select, bb2025_sneaky_git_does_not_move_after_the_foul, move_after_foul_marks_the_select_continuation (`a_quick_foul_goes_on_moving`).
- P (closed 12-24): set_parameter_end_turn, set_parameter_check_forgo, set_parameter_end_player_action (`the_defender_is_cleared_and_the_action_ends`, which sets and reads the three keys).
- a: set_parameter_bloodlust_action (`a_blood_lust_action_is_unported`).
- c: no_reports_emitted_on_default_path, no_reports_emitted_on_end_turn_path, json_round_trip.

**step_init_fouling.rs** (11: P 6, a 1, c 4). Fast: `init_fouling.rs` (all cited).
- P: end_turn_goto_label, a_deselect_ends_the_player_action, no_acting_player_waits, no_foul_defender_waits_for_the_foul_command, valid_foul_publishes_defender_id, the_foul_sets_the_games_defender.
- a: foul_command_sets_defender_and_resolves (the `Foul` command is unported).
- c: valid_foul_increments_foul_count (a statistic), no_reports_emitted_on_valid_foul, no_reports_emitted_on_end_turn, json_round_trip_matches_java_keys.

### step/bb2025/inducements (31 tests: P 27, c 4)

**step_throw_a_rock.rs** (10: P 7, c 3). Fast: `throw_a_rock.rs` (12-25 merge round).
- P: no_eligible_players_returns_next, set_parameter_home_team_accepted (`without_a_standing_opponent_nothing_happens`); home_team_targets_away_players, away_team_targets_home_players, successful_hit_publishes_steady_footing_context (from STEADY_FOOTING_OWN_ACTIVATION on: DROP_PLAYER_CONTEXT), missed_rock_does_not_publish_context (`the_rock_hits_the_first_shuffled_opponent_on_4_or_more`); handle_command_returns_next (the step never waits: `start` always leaves).
- c: report_throw_at_player_added_on_eligible_target, no_report_when_no_eligible_players, json_round_trip_matches_java_keys.

**step_end_inducement.rs** (12: P 11, c 1). Fast: `end_inducement.rs`.
- P: no_phase_returns_next_immediately, end_of_own_turn_sets_regular_mode, end_of_opponent_turn_sets_regular_mode, no_end_phase_pushes_inducement_sequence, end_turn_pushes_end_turn_sequence, end_of_opponent_turn_with_end_phase_flips_home_playing_and_pushes_end_turn, start_of_own_turn_with_end_phase_pushes_select_sequence, start_of_own_turn_pushes_check_stalling_before_select_except_in_bb2025 (the BB2025 half), set_parameter_home_team_accepted, set_parameter_inducement_phase_accepted, set_parameter_check_forgo_accepted.
- c: json_round_trip.

**step_init_inducement.rs** (9: P 9). Fast: `init_inducement.rs`.
- P: start_returns_next_and_publishes_phase, publishes_home_team_flag, publishes_end_inducement_phase_true, default_with_set_parameter_publishes_correctly (`a_phase_without_a_window_leaves_at_once`, `a_window_that_offers_nothing_runs_to_the_end`); set_parameter_inducement_phase_accepted, set_parameter_home_team_accepted (`the_parameters_are_stored`).
- P (closed 12-24): a_used_up_wizard_is_not_offered (`a_window_that_offers_nothing_runs_to_the_end`, which cites it).
- P (12-25 inducement round, the window waits and routes the answer): a_weather_mage_is_offered_at_the_start_of_the_turn_and_routes_to_the_mage_step, handle_command_sets_end_inducement_phase (`a_window_that_offers_something_waits`, `the_answer_routes_the_chosen_type`).

### step/bb2025/punt (39 tests: P 30, c 9)

Fast: `steps/punt_steps.rs` (12-25), one module per step.
- step_init_punt.rs (10: P 8, c 2). P: end_turn_goto_label, a_deselect_ends_the_player_action (`the_end_of_the_turn_and_the_deselect_go_to_the_label`); wrong_player_action_goto_end, punt_action_without_punt_skill_goes_to_label (`no_punt_goes_to_the_label`); punt_action_interior_waits_for_coord, with_coord_publishes_coordinate_to_and_from (`the_punter_waits_for_the_square_and_takes_it`); boundary_punter_is_asked_to_punt_to_the_crowd, punt_to_crowd_publishes_touchback (`a_boundary_punter_is_asked_and_may_punt_into_the_crowd`). c: json_round_trip_matches_java_keys, seed16_punt_wait_emits_punt_target_prompt_with_orthogonal_squares (a prompt; its squares are checked by `the_punter_waits_for_the_square_and_takes_it`).
- step_punt_direction.rs (12: P 9, c 3). P: direction_rolled_and_published_on_pitch, an_in_bounds_direction_clears_out_of_bounds_from_the_switch_on, execute_step_marks_punt_used_on_turn_data, execute_step_marks_punt_skill_used, set_parameter_stores_coordinates (`the_direction_is_rolled_and_published`); out_of_bounds_flag_goto_label, set_parameter_touchback_sets_out_of_bounds, missing_coord_from_returns_next (`the_crowd_throws_in_and_no_square_is_the_next_step`); a_kick_answer_re_rolls_the_direction_with_kick_not_the_team_re_roll (`a_kick_answer_re_rolls_with_kick`). c: out_of_bounds_flag_adds_punt_direction_report, on_pitch_roll_adds_punt_direction_report, json_round_trip_matches_java_keys.
- step_punt_distance.rs (10: P 7, c 3). P: a_kick_answer_re_rolls_the_distance_with_kick_not_the_team_re_roll (`a_kick_answer_re_rolls_with_kick`); on_pitch_publishes_catch_punt, an_on_pitch_landing_clears_out_of_bounds_from_the_switch_on, set_parameter_stores_fields, find_last_on_pitch_stops_at_boundary, missing_direction_returns_next, missing_coord_from_returns_next (`the_distance_lands_the_ball_or_throws_it_in`). c: report_punt_distance_added_on_valid_step, no_punt_distance_report_without_direction, json_round_trip_matches_java_keys.
- step_end_punt.rs (7: P 6, c 1). P: default_start_pushes_end_player_action_sequence, set_parameter_catcher_id, set_parameter_end_turn, ball_out_of_bounds_ends_the_turn, set_parameter_player_id, handle_command_returns_next_step (`the_end_of_the_punt_pushes_end_player_action`). c: json_round_trip_matches_java_keys.

### step/bb2025/mutliblock (61 tests: a 51, c 10)

Multiple Block is not wired (the multi_block generator is absent).
- step_multiple_block_fork.rs (6): a 5; c json_round_trip_matches_java_keys.
- step_block_roll_multiple.rs (22): a 18; c brawler_reroll_adds_block_and_block_re_roll_reports, hatred_reroll_adds_block_and_block_roll_reports, the_dialog_lists_brilliant_coaching_on_each_roll_at_base, json_round_trip_matches_java_keys.
- step_apothecary_multiple.rs (33): a 28; c the_apothecary_choice_takes_the_java_serious_injury_name, bb2025_reports_each_injury_pre_and_post_regeneration, the_apothecary_offer_carries_the_pastries_for_a_knock_out (dialog contents), set_parameter_unknown_returns_false, json_round_trip_matches_java_keys.

### step/bb2025/command (30 tests: P 12, a 5, c 13)

Deferred command objects. ffb-fast runs their effect inline in the step that would queue them, so a behaviour counts as ported when the step's fast test checks the same effect. `id_returns_*`, `execute_returns_empty_*` and `publishes_exactly_*` tests are c.
- right_stuff_command.rs (4): P with_ball_publishes_end_turn, without_ball_no_end_turn, always_clears_thrown_player_coordinate (right_stuff.rs `a_failed_landing_publishes_the_drop_context`, `the_ball_at_the_landing`); c id_returns_right_stuff_variant.
- hit_player_turn_over_command.rs (4): P publishes_end_turn_true, end_turn_value_is_true (the turnover of a dropped acting player, fall_down.rs / handle_drop_player_context.rs); c publishes_exactly_one_param, id_returns_hit_player_variant.
- animal_savagery_control_command.rs (4): P publishes_use_alternate_label_and_thrown_player_coord, thrown_player_coordinate_is_none (animal_savagery.rs `the_one_team_mate_is_lashed_out_at`, `the_target_coordinate_becomes_the_catcher`, and since 12-25 the deferred command itself in `a_team_mate_with_the_ball_ends_the_turn_through_the_commands`, run by steady_footing.rs from `Sfc::DropSavageryControl`); c publishes_exactly_two_params, id_returns_correct_variant.
- animal_savagery_cancel_action_command.rs (4): P blitz_action_sets_blitz_used, pass_action_sets_pass_used, clears_pass_coordinate (animal_savagery.rs `a_failed_roll_with_no_target_cancels_the_action`); c returns_empty_params.
- standing_up_command.rs (4): P clears_standing_up_flag (stand_up.rs; the lash-out's deferred copy in animal_savagery.rs `a_team_mate_with_the_ball_ends_the_turn_through_the_commands`), noop_when_already_not_standing_up (closed 12-24, stand_up.rs `a_player_that_is_not_standing_up_goes_on`); c id_returns_stand_up_variant, execute_returns_empty_params.
- drop_player_command.rs (4): c execute_returns_empty_stub, execute_with_sph_false_still_returns_empty_stub, stores_player_id_and_apothecary_mode, a_ball_and_chain_drop_still_redoes_the_move_squares (move squares).
- drop_player_from_bomb_command.rs (6): P from_the_switch_a_downed_acting_team_player_raises_the_turnover, restores_active_flag_for_non_bombardier_prone_or_stunned_player, does_not_restore_active_flag_for_original_bombardier (steady_footing.rs `the_bomb_drops_its_victim`, 12-24); a suppress_end_turn_removes_end_turn_param (the option is refused off its default), stores_all_fields (no fast test of its own); c execute_returns_empty_stub.

### step/bb2025 root files (219 tests: P 72, a 103, c 44)

EndTurn, PlaceCarriedPlayer, SelectBlitzTarget and (12-25) WisdomOfTheWhiteDwarf, RaidingParty and AutoGazeZoat are wired. The other 11 root steps are special-skill steps whose generators are absent; all their behavioural tests are class a.

| File | Tests | P | b | a | c (reports, JSON, other editions) |
|---|---|---|---|---|---|
| step_baleful_hex.rs | 15 | 0 | 0 | 12 | 3 |
| step_auto_gaze_zoat.rs | 16 | 13 | 0 | 0 | 3 |
| step_catch_of_the_day.rs | 13 | 0 | 0 | 10 | 3 |
| step_black_ink.rs | 13 | 0 | 0 | 9 | 4 (incl. confusing_target_recomputes_move_squares) |
| step_end_furious_outburst.rs | 9 | 0 | 0 | 8 | 1 |
| step_end_squig_rage.rs | 3 | 0 | 0 | 2 | 1 |
| step_ill_carry_you.rs | 7 | 0 | 0 | 6 | 1 |
| step_look_into_my_eyes.rs | 15 | 0 | 0 | 12 | 3 |
| step_raiding_party.rs | 7 | 6 | 0 | 0 | 1 |
| step_prayer.rs | 7 | 0 | 0 | 4 | 3 (incl. each_edition_builds_its_own_step_prayer) |
| step_then_i_started_blastin.rs | 11 | 0 | 0 | 7 | 4 (incl. an_upstream_old_turn_mode_is_unknown_to_an_older_loading_revision) |
| step_squig_rage.rs | 8 | 0 | 0 | 7 | 1 |
| step_wisdom_of_the_white_dwarf.rs | 13 | 11 | 0 | 0 | 2 |
| step_treacherous.rs | 16 | 0 | 0 | 13 | 3 |
| step_place_carried_player.rs | 7 | 1 | 0 | 5 | 1 |
| step_select_blitz_target.rs | 17 | 13 | 0 | 3 | 1 |
| step_end_turn.rs | 42 | 28 | 0 | 5 | 9 |

**step_place_carried_player.rs.** Fast `place_carried_player.rs` holds only the empty case and the wait.
- P: ineligible_square_keeps_waiting (`another_command_keeps_waiting`).
- a: several_free_squares_ask_for_one, chosen_square_places_partner_with_ball, inactive_carrier_that_has_not_acted_undoes_the_pick_up, single_free_square_places_directly, scatter_orders_pushes_and_publishes.
- c: json_round_trip.

**step_select_blitz_target.rs.** Fast: `select_blitz_target.rs`, `select_blitz_target_end.rs`.
- P: start_returns_next_step, distant_standing_opponent_prompts_with_no_candidates (`with_an_opponent_to_blitz_the_step_waits`); no_blockable_opponent_anywhere_skips (`with_nobody_to_blitz_the_selection_is_skipped`); handle_select_player_stores_id, selecting_a_blitz_target_sets_no_defender (`an_opponent_becomes_the_target`); end_turn_pushes_end_player_action_sequence, end_player_action_pushes_sequence, handle_end_turn_sets_flags (`the_end_of_the_turn_ends_the_action`, `the_acting_player_cancels_the_selection`); set_parameter_wiring (`the_parameters_are_stored`).
- P (12-25, the tracked enhancement port): blitz_end_spends_frenzied_rush_and_removes_frenzy, blitz_end_without_acting_keeps_frenzied_rush (end_feeding.rs `the_acting_players_tracked_enhancement_is_removed`: the end of the action switches to the table without the enhancement and marks the skill used when the player has acted).
- P (12-25, the grant): frenzied_rush_is_offered_then_grants_frenzy_on_select, slashing_nails_grants_claws_on_select (`a_used_skill_is_kept_and_granted_at_the_selection`: the used skill is kept while the step waits, goes into the target selection and grants the tracked enhancement's table).
- a: a_special_skill_pushes_its_sequence_over_this_step, team_mates_wisdom_pushes_its_step_over_this_step, deselecting_an_acted_blitzer_asks_to_confirm_first.
- c: select_opponent_adds_select_blitz_target_report.

**step_wisdom_of_the_white_dwarf.rs.** Fast: `wisdom_of_the_white_dwarf.rs` (12-25), the grant's tables in `players.rs` (`Grants::wisdom`, `grant_wisdom` / `unwisdom`), its ledger in `Acting::wisdom_target`, its removal in acting.rs `cleanup_granted_skills_on_deselect` and end_turn.rs.
- P: no_acting_player_returns_next_step, no_teammates_in_range_returns_next_step, stunned_teammate_is_not_eligible, set_parameter_returns_false (`nobody_to_grant_to_goes_on`); single_teammate_single_gainable_skill_grants_skill_immediately, granting_skill_is_marked_used_and_recorded_on_both_players, prone_teammate_is_eligible (`one_team_mate_and_one_skill_are_taken_at_once`); target_already_has_all_grantable_skills_returns_next_step_without_granting (`a_team_mate_with_every_skill_gets_nothing`); multiple_eligible_teammates_prompts_player_choice, select_player_command_resolves_and_grants_skill, select_skill_command_grants_chosen_skill_without_duplicate_skill_use_report (`the_choices_are_waited_for`).
- c: adds_skill_use_and_player_event_reports, json_round_trip_matches_java_keys.

**step_auto_gaze_zoat.rs.** Fast: `auto_gaze_zoat.rs` (12-25), seqs.rs `auto_gaze_zoat`, the AUTO_GAZE_ZOAT declaration (init_selecting.rs) and dispatch (end_selecting.rs `the_zoat_gaze_pushes_its_sequence_over_the_select_sequence`).
- P: start_returns_next_step_when_no_gaze_skill, no_eligible_opponents_returns_next_step (`without_the_skill_or_a_target_it_goes_on`); handle_command_end_turn_returns_next_step, end_turn_with_gaze_skill_goes_to_label_on_failure (`the_end_goes_to_the_failure_label`); with_gaze_skill_and_eligible_opponent_shows_player_choice_dialog, player_chosen_sets_confused_state_and_marks_skill_used (`the_choice_confuses_the_target`); handle_command_decline_player_returns_next_step, decline_reports_skill_use_false_and_restores_old_state, decline_after_moving_keeps_the_current_state (`the_empty_choice_restores_the_old_state_unless_he_acted`); a_trickster_target_may_move_before_the_zoat_gaze_from_the_switch_on (`a_trickster_target_moves_first`; the TRICKSTER step with a target is unported in `trickster.rs`); set_parameter_end_turn, set_parameter_goto_label_on_failure, set_parameter_end_player_action (`the_parameters_are_stored`).
- c: report_skill_use_not_added_by_no_skill (reports), trickster_handled_in_the_json_from_the_switch_on, json_round_trip_matches_java_keys.

**step_raiding_party.rs.** Fast: `raiding_party.rs` (12-25), seqs.rs `raiding_party`.
- P: no_skill_returns_next_step, with_skill_returns_next_step_stub (`without_the_skill_it_goes_on`); end_turn_goes_to_label, set_parameter_wiring (`the_end_goes_to_the_failure_label`); cancel_selection_adds_skill_use_false_report, cancel_selection_skill_use_is_false (`two_team_mates_wait_for_the_choice`: the empty choice resets and goes on; the report is not held).
- c: json_round_trip_matches_java_keys.

**step_end_turn.rs.** Fast: `end_turn.rs` (20 tests; the doc lists the engine step's order point by point).
- P: a_half_one_turn_eight_touchdown_is_not_the_end_of_the_game, the_kickoff_is_pushed_once_before_the_argue_the_call_dialogs, the_end_of_the_game_pushes_end_game_in_the_tail, one_drive_rerolls_are_taken_back_out_of_the_pool_at_end_of_drive, one_drive_rerolls_clear_without_subtracting_on_the_half_one_transition, secret_weapon_argue_bans_on_failure_and_keeps_on_success, a_natural_one_bans_the_coach_despite_a_biased_referee_from_the_switch_on, bugmans_xxxxxx_adds_to_ko_recovery_from_the_switch_on, end_of_game_secret_weapon_ban_roll_still_consumes_dice, seed2_bribery_and_corruption_rerolls_natural_one_argue, blitz_mode_publishes_end_turn_and_returns_next_step, regular_turn_flips_home_playing_and_increments_turn_nr, end_of_half_transitions_to_setup, touchdown_resets_once_per_drive_skills, touchdown_on_the_last_turn_of_half_one_resets_once_per_drive_through_start_half, sweltering_heat_faints_random_players_at_half_end, touchdown_increments_home_score_and_transitions_to_setup, touchdown_increments_away_score, additional_assist_not_cleared_before_team_plays_a_turn, additional_assist_cleared_at_real_turn_end, kickoff_mode_transitions_to_regular_and_flips_team, start_turn_resets_both_turn_data, start_turn_clears_acting_player_defender_and_thrower_state, check_end_of_half_requires_both_teams_at_8, bb2016_argues_once_per_team_bb2025_argues_every_secret_weapon (the BB2025 half).
- P (closed 12-24): dodgy_snack_enhancement_cleared_at_end_of_drive (`the_dodgy_snack_is_cleared_at_the_end_of_the_drive`); touchdown_on_the_last_turn_of_the_game_keeps_once_per_drive_marks (`a_touchdown_that_ends_the_game_keeps_the_once_per_drive_marks`); additional_assist_cleared_at_real_turn_end_even_without_turn_started (`the_additional_assist_is_cleared_without_a_started_turn`). Sample check 12-24: a_half_one_turn_eight_touchdown_is_not_the_end_of_the_game had no exact fast counterpart; it now has `a_half_one_turn_eight_touchdown_starts_the_second_half`.
- c (closed 12-24): bugmans_xxxxxx_re_rolls_a_natural_one_ko_recovery_once (pinned to the base revision; at 1121 the re-roll of ones is gone).
- a: a_confirm_leaves_the_bribery_and_corruption_question_open (a command that does not answer the open gate), star_of_the_show_is_granted_after_the_new_half_starts, star_of_the_show_is_offered_on_a_touchdown_and_grants_a_drive_reroll, a_zapped_player_gets_his_original_player_back_at_the_half_end, a_sudden_death_touchdown_clears_the_ball_and_ends_the_game (overtime).
- c: each_expiring_one_drive_re_roll_is_reported_in_java_s_order, the_turn_end_report_writes_the_whole_unzapped_player, a_touchdown_sends_the_touchdown_sound_apart_from_the_steps_sound, a_regular_turn_end_asks_for_the_fumbbl_gamestate_update, removing_dodgy_snack_updates_the_markings_from_the_switch_on (UI markings), bb2016_recovers_knockouts_before_the_secret_weapon_argue, casualty_secret_weapon_is_argued_and_banned_only_in_bb2016, set_parameter_returns_false.

### step/generator/bb2025 (213 tests: P 128, a 67, c 18)

Fast builds sequences in `seqs.rs`. Its shape tests compare each sequence with the engine's, step by step: `the_kickoff_sequence_has_the_engines_shape`, `the_pass_sequence_has_the_engines_shape`, `the_block_sequence_has_the_engines_shape`, `the_select_sequence_has_the_engines_shape`, `the_activation_block_has_the_engines_shape`, `the_move_sequence_has_the_engines_shape`, `the_select_blitz_target_sequence_has_the_engines_shape`, `the_blitz_move_sequence_has_the_engines_shape`, `the_blitz_block_sequence_has_the_engines_shape`, `the_end_sequences_have_the_engines_shape`, and since 12-24 `the_throw_team_mate_sequence_has_the_engines_shape`, `the_foul_sequence_has_the_engines_shape`, `the_scatter_player_sequence_has_the_engines_shape`. An engine generator test about the steps, labels, order, count or parameters of one of those sequences is P.

| Generator | Tests | P | a | c | d | Note |
|---|---|---|---|---|---|---|
| blitz_block.rs | 18 | 14 | 0 | 4 | 0 | c: the four bb2020 tests |
| block.rs | 12 | 9 | 0 | 3 | 0 | c: followup_pick_up_is_bb2020_only, a_bb2020_game_gets_the_bb2020_generator, bb2020_ball_and_chain_go_for_it_fails_to_next |
| blitz_move.rs | 10 | 10 | 0 | 0 | 0 | |
| move_.rs | 13 | 12 | 0 | 1 | 0 | c: bb2020_move_omits_... |
| select.rs | 9 | 8 | 0 | 1 | 0 | c: bb2016_rules_build_the_bb2016_select_sequence |
| select_blitz_target.rs | 6 | 4 | 0 | 2 | 0 | c: bb2020_select_rolls_..., build_sequence_returns_vec |
| activation_sequence_builder.rs | 6 | 5 | 0 | 1 | 0 | c: bb2020_activation_omits_steady_footing_... |
| pass.rs | 7 | 6 | 0 | 1 | 0 | c: pass_splices_the_intercept_hook_of_the_games_own_edition |
| kickoff.rs | 5 | 5 | 0 | 0 | 0 | |
| end_player_action.rs | 9 | 7 | 1 | 1 | 0 | a: ill_carry_you_prepends_place_carried_player; c: bb2020_... |
| end_turn.rs | 6 | 5 | 0 | 1 | 0 | c: build_sequence_returns_vec |
| end_game.rs | 7 | 7 | 0 | 0 | 0 | |
| throw_team_mate.rs | 8 | 7 | 0 | 1 | 0 | P (closed 12-24): `the_throw_team_mate_sequence_has_the_engines_shape`; the engine's 25 steps (base revision) are 26 at 1121, DWARFEN_GRIT adds HANDLE_DROP_PLAYER_CONTEXT |
| foul.rs | 5 | 4 | 0 | 1 | 0 | P (closed 12-24): `the_foul_sequence_has_the_engines_shape` |
| scatter_player.rs | 6 | 5 | 1 | 0 | 0 | P (closed 12-24): `the_scatter_player_sequence_has_the_engines_shape` (the engine's 8 steps are 9 at 1121); scatter_player_with_swoop_has_9_steps (`the_scatter_player_sequence_with_swoop_starts_with_swoop`, 10 at 1121) |
| punt.rs | 5 | 5 | 0 | 0 | 0 | P (12-25): punt_has_18_steps_with_activation, punt_ends_with_end_punt_labelled_end, punt_catch_scatter_is_labelled_scatter_ball, punt_starts_with_init_punt, punt_has_punt_direction_and_punt_distance (`the_punt_sequence_has_its_shape`; seqs.rs `every_generator_patches_to_what_it_builds_whole` checks the template) |
| raiding_party.rs | 4 | 3 | 1 | 0 | 0 | P (12-25): raiding_party_last_step_labelled_end, activation_sub_sequence_precedes_raiding_party, failure_label_wired (`the_raiding_party_sequence_has_the_engines_shape`); a: success_label_wired (StepEndSelecting gives none; a success label is unported in the step) |
| auto_gaze_zoat.rs | 6 | 6 | 0 | 0 | 0 | P (12-25): auto_gaze_zoat_last_step_labelled_end, activation_sub_sequence_precedes_auto_gaze_zoat, failure_label_passed_as_goto_label_on_failure, old_player_state_added_when_some, old_player_state_absent_when_none, build_sequence_is_nonempty (`the_auto_gaze_zoat_sequence_has_the_engines_shape`) |
| throw_keg.rs | 6 | 6 | 0 | 0 | 0 | P (12-25 eighth run): throw_keg_has_19_steps_with_activation, throw_keg_ends_with_end_throw_keg_labelled_end, throw_keg_step_follows_activation_sub_sequence, player_id_param_wired_when_provided, no_player_id_produces_empty_throw_keg_params, contains_apothecary_step (`the_throw_keg_sequence_has_the_engines_shape`) |
| throw_a_rock.rs | 7 | 5 | 0 | 2 | 0 | P (12-25 merge round): the_single_injury_switch_drops_apothecary_and_throw_in, throw_a_rock_starts_with_throw_a_rock, home_team_param_passed_to_first_step, away_team_param_passed_to_first_step, the_rock_sequence_has_no_steady_footing_from_the_switch_on (`throw_a_rock.rs` `the_sequence`, init_inducement.rs `the_answer_routes_the_chosen_type`); c: throw_a_rock_has_6_steps, contains_catch_scatter_throw_in_as_last (the base-revision shape; fast builds the head shape only) |
| baleful_hex, black_ink, bomb, carried_player_scatter, catch_of_the_day, furious_outburst, ill_carry_you, look_into_my_eyes, multi_block, special_effect, squig_rage, start_game, then_i_started_blastin, treacherous (14 files) | 58 | 0 | 58 | 0 | 0 | the generator is absent from fast |

The 15 former d rows are P since 12-24 (the three shape tests above).

### skill_behaviour/bb2025 (166 tests: P 73, a 12, c 81)

The engine runs skills as hooks on steps. ffb-fast writes the same rule inline in the step. Tests of the hook mechanism are c: `register_into_*`, `step_modifier_applies_to_*`, `*_does_not_apply_to_wrong_step`, `*_priority_is_*`, `each_edition_registers_*`, `hook_state_*`, `*_returns_false` on a no-op hook. A behaviour test is P when the fast step test checks the same rule.

| File | Tests | P | b | a | c | Fast counterpart / note |
|---|---|---|---|---|---|---|
| stand_firm_behaviour.rs | 12 | 7 | 0 | 0 | 5 | pushback.rs (the offer, accept, decline, no tackle zone); c incl. stand_firm_accepted_adds_avoid_push_report |
| sidestep_behaviour.rs | 16 | 11 | 0 | 0 | 5 | pushback.rs; c incl. side_step_with_no_tacklezone_adds_report |
| grab_behaviour.rs | 10 | 6 | 0 | 0 | 4 | pushback.rs |
| take_root_behaviour.rs | 9 | 6 | 0 | 0 | 3 | take_root.rs |
| bone_head_behaviour.rs | 6 | 3 | 0 | 0 | 3 | bone_head.rs; P (closed 12-24): declined_reroll_marks_the_target_selection_failed (`a_declined_re_roll_marks_the_target_selection_failed`) |
| really_stupid_behaviour.rs | 7 | 4 | 0 | 0 | 3 | really_stupid.rs; P (closed 12-24): a_lone_ttm_move_thrower_rolls_without_good_conditions (`throwing_or_kicking_a_team_mate_is_two_plus`), a_distracted_team_mate_gives_no_help_from_the_switch_on (`who_does_not_help`) |
| eye_gouge_behaviour.rs | 6 | 3 | 0 | 0 | 3 | pushback / block steps |
| monstrous_mouth_behaviour.rs | 6 | 2 | 0 | 1 | 3 | pushback.rs `a_rooted_or_chomped_defender_is_not_pushed`; a: chomped_defender_with_ball_prevents_strip_and_reports (strip ball unported) |
| blood_lust_behaviour.rs | 4 | 3 | 0 | 0 | 1 | blood_lust.rs, end_selecting.rs `owe_move_stack_discard` |
| catch_behaviour.rs | 5 | 2 | 0 | 0 | 3 | catch_scatter_throw_in.rs; P (12-24): catcher_with_catch_grants_reroll (`a_failed_catch_with_the_catch_skill_re_rolls`) |
| sneaky_git_behaviour.rs | 14 | 3 | 0 | 1 | 10 | eject_player.rs / referee.rs (ban, argue, armour doubles); a: threw_two_bombs_reason_when_original_bombardier; c: ban reasons, box turn and half |
| foul_appearance_behaviour.rs | 3 | 2 | 0 | 0 | 1 | foul_appearance.rs; P (closed 12-24): a_failed_foul_appearance_reverts_the_stand_up_only_before_the_switch_in_bb2025 (`a_failed_foul_appearance_keeps_the_stand_up`, the 1121 side) |
| dump_off_behaviour.rs | 3 | 1 | 0 | 0 | 2 | `a_dump_off_pass_block_offers_no_dump_off` cited |
| animal_savagery_behaviour.rs | 2 | 1 | 0 | 0 | 1 | animal_savagery.rs (the standing-up savage) |
| tentacles_behaviour.rs | 3 | 1 | 0 | 0 | 2 | tentacles.rs; c incl. a_held_bb2020_mover_keeps_its_action_at_head |
| saboteur_behaviour.rs | 19 | 14 | 0 | 1 | 4 | drop_falling_players.rs (12-25): the five Saboteur tests cite all 14 (`a_casualty_is_rolled`, `a_falling_saboteur_is_asked_in_a_block_action`, `a_declined_saboteur_falls_as_usual`, `a_successful_attacker_sabotages_the_defender`, `a_successful_defender_sabotages_the_attacker`, `a_failed_yes_is_rolled_again_and_another_skill_asks_again`); a: returns_false_when_no_defender (a fall without a defender is unported); c: the registration tests and hook_state_default_all_false_none |
| swoop_behaviour.rs | 13 | 4 | 0 | 2 | 7 | swoop.rs `swoop`; P (12-24): normal_path_sets_swoop_direction_and_publishes_next_step, normal_path_clears_move_squares_before_adding, coordinate_from_is_set_from_field_model (`the_direction_is_rolled_against_the_square`), reroll_declined_branch_publishes_direction_and_next_step (`the_direction_roll_is_offered_the_team_re_roll`); a: no_op_when_using_swoop_is_false, no_op_when_player_lacks_ttm_scatters_property (the hook sets no outcome and the engine waits; fast hands back) |
| the_ballista_behaviour.rs | 14 | 0 | 0 | 5 | 9 | The Ballista is unported |
| bullseye_behaviour.rs | 1 | 0 | 0 | 1 | 0 | the Bullseye answer is unported |
| pass_behaviour.rs | 2 | 0 | 0 | 1 | 1 | the Pass skill re-roll |
| bombardier, diving_tackle, juggernaut, animosity, shadowing, stab, throw_team_mate, unchannelled_fury, wrestle (9 files) | 11 | 0 | 0 | 0 | 11 | registration tests only |

## Part 2: the whole workspace, in scope and out of scope

The workspace has **17,660** `#[test]` functions:

| Crate | Tests |
|---|---|
| ffb-engine | 9,025 |
| ffb-model | 3,109 |
| ffb-client | 1,539 |
| ffb-mechanics | 1,200 |
| ffb-protocol | 902 |
| ffb-fast | 842 |
| ffb-server | 840 |
| ffb-parity | 151 |
| ffb-fast-bridge | 52 |

Most of them are not BB2025 engine-rule tests. The figure of 16,000+ counts every crate and all three editions.

Counts are `rg -c "#\[test\]"` per directory. Groups B to E are classified at group level, not test by test (see the notes).

| Group | Tests | Scope | Status against ffb-fast |
|---|---|---|---|
| **A. Core** (Part 1): step/bb2025, step/generator/bb2025, skill_behaviour/bb2025 | 2,270 | in | per test: P 1,353, a 472, c 445 (12-25 merge round) |
| **B. Other bb2025 directories** | 629 | in | not mapped per test (note B) |
| **C. Edition-shared engine code** the BB2025 steps run through | 2,873 | in | not mapped per test (note C) |
| **D. Edition-shared ffb-mechanics** | 840 | in | not mapped per test (note D) |
| **E. Edition-shared ffb-model**: data model, skills, rosters, JSON | 2,034 | in (data) | not mapped per test (note E) |
| **F. Report classes** (ffb-model report, other than bb2025) | 361 | in, all class c | rule 2: reports are not carried |
| **Subtotal, in scope for BB2025 rules** | **9,007** | | |
| G. BB2016 and BB2020 engine code: step/bb2016 1,130, step/bb2020 1,508, generators 236, skill behaviours 180, inducements 186, injury modification 11, mechanics 35 | 3,286 | out | other editions |
| H. ffb-mechanics bb2016 (135) and bb2020 (113) | 248 | out | other editions |
| I. ffb-model bb2016 and bb2020 (model 14, skills 375) | 389 | out | other editions |
| J. Engine agent 142, legal_actions 80, marking 91, java_defects 10, server and replay files 81 | 404 | out | agents, UI, server |
| K. ffb-client | 1,539 | out | |
| L. ffb-server | 840 | out | |
| M. ffb-protocol | 902 | out | |
| N. ffb-parity | 151 | out | the differential harness itself |
| O. ffb-fast-bridge | 73 | out | the fast bridge itself (lib tests, recounted 12-25 after the merge round: 70 run, 3 ignored; 2 source checks besides) |
| P. ffb-fast | 1,169 | (the fast engine's own tests, Part 3; recounted 12-25 after the merge round: 1,166 run, 3 ignored) | |
| **Subtotal, out of scope** | **9,001** | | |
| **Total** | **18,008** | | |

Note B (629): engine inducements/bb2025 92, mechanic/bb2025 63, injury modification bb2025 34, factory bb2025 3; ffb-mechanics bb2025 112 (agility, pass, jump, TTM, throw-in, injury, game, skill, SPP, apothecary mechanics and the bb2025 modifier collections); ffb-model bb2025 280 (skill definitions 251, model 5, kickoff 8, inducement 9, factory 7) and report bb2025 45. ffb-fast covers the rules these tests pin down through its own `rules.rs`, `moves.rs`, `passing.rs`, `injury.rs` and `reroll.rs`, and through the step tests. Skill definitions, SPP and inducement purchase mechanics are mostly c (not held) or a (the inducement purchase is unported).

Note C (2,873): step/mixed, step/action, step/phase and step/game 1,016; step root files (driver, util_server_*, abstract_step_with_re_roll, goto/next-step plumbing) about 233; shared generators 51; shared skill behaviours 80; shared inducements 130; injury types and shared injury modification 510; shared mechanics 145; util 461; model 53; shared factory 52; action 15; rule-level root files 127 (dice_interpreter, injury, injury_result, drop_player_context, card_deck, active_effects, action_status).
- 47 fast step modules port a mixed, action, phase or game step: animal_savagery, block_ball_and_chain, block_dodge, block_statistics, bone_head, both_down, coin_choice, dauntless, diving_tackle, drop_diving_tackler, dump_off, eject_player, penalty_shootout, dedicated_fans, end_game, foul, foul_appearance, foul_chainsaw, horns, init_passing, juggernaut, jump_up, kickoff_return, kickoff_animation, touchback, end_kickoff, move_ball_and_chain, pick_me_up, projectile_vomit, really_stupid, receive_choice, referee, remove_target_selection_state, reset_fumblerooskie, riotous_rookies, select_blitz_target_end, set_defender, stab, tentacles, trap_door, unchannelled_fury, wrestle, bombardier, animosity, pass_block, dispatch_passing and hand_over.
- pass_block (`mixed/pass/step_pass_block.rs`, 13 tests: P 11, c 2) is ported in full: P no_thrower_returns_next, bomb_turn_mode_skips_pass_block, hand_over_skips_pass_block, regular_pass_without_blockers_is_a_plain_next_step, set_parameter_goto_label, fresh_instance_does_not_consume_end_turn (`the_pass_block_step_passes_when_nobody_is_on_the_ball`); available_blocker_opens_pass_block_window (`an_available_blocker_opens_the_window`); end_turn_restores_state_and_returns_control_to_thrower, the_thrower_s_old_state_survives_the_window_only_from_the_switch_on, the_last_pass_blocker_s_move_squares_go_from_the_switch_on (`the_end_of_the_window_restores_the_states_and_the_thrower`); a_dump_off_opens_the_pass_block_of_the_active_team_from_the_switch_on (`a_dump_off_opens_the_window_of_the_active_team`); c no_report_when_no_pass_blockers_at_all, no_pass_block_report_when_no_thrower (reports); the fast-only `an_ended_action_selects_the_next_blocker` covers the re-entry loop.
- block_ball_and_chain (`mixed/block/step_block_ball_and_chain.rs`, 5 tests) is ported in full: P without_moves_randomly_returns_next, no_acting_player_returns_next (`only_a_ball_and_chain_attacker_starts_the_pushback`), set_parameter_end_turn, set_parameter_old_defender_state, set_parameter_goto_label_on_pushback (`the_parameters_are_stored`); the two pushback branches have fast-only tests (`a_failed_rush_falls_and_starts_the_pushback`, `a_prone_defender_is_hit_on_the_ground`).
- move_ball_and_chain (`mixed/move_/step_move_ball_and_chain.rs`, 18 tests: P 8, a 8, c 2): P interpret_throw_in_direction_matches_java_d6_table, scatter_one_square_directions (`the_scatter_follows_the_throw_in_table`), no_coords_returns_next, ordinary_mover_without_ball_and_chain_is_skipped (`a_ball_and_chain_player_scatters_only_with_both_coordinates`), in_bounds_scatter_produces_coordinate_to_param, the_scatter_square_becomes_a_move_square (`an_empty_square_publishes_the_coordinate`), set_parameter_coordinate_to_sets_both (`the_parameters_are_stored`), whirling_dervish_reroll_needs_a_setting_from_the_switch_on (no setting is held, so no re-roll is asked: the step never waits); a off_pitch_scatter_keeps_its_scatter_event (`a_scatter_off_the_pitch_is_unported`), a_ball_and_chain_player_into_the_crowd_ends_the_turn_from_the_switch_on (the crowd push fall is unported), accepting_reroll_offer_consumes_trr_and_rerolls, the_team_re_roll_dialog_carries_the_ball_and_chain_menu_property, declining_reroll_offer_clears_source_and_does_not_consume_trr, trr_reroll_not_offered_when_option_disabled, whirling_dervish_reroll_offered_even_with_option_disabled (a re-roll setting answers `Recv::Unknown`), is_in_bounds_edge_cases (`Coord::is_on_pitch`); c scatter_player_report_added_on_roll, no_scatter_player_report_when_no_coords (reports).
- The engine files behind them hold about **611** tests. The fast modules hold about **197** tests, which cite the engine names in the same way as in Part 1.
- The other **~405** tests in step/mixed, action, phase and game have no fast step at all, so they are class a or c. Examples: multi-block mixed steps 63, Kick Team-Mate 37, Wizard / Weather Mage / Play Card 50, Throw Keg 16, Furious Outburst 25, Quick Bite 16, Pro 9, End Bomb 16, Swoop 10, Pile Driver 6, All You Can Eat 9, start-of-game steps 51.
- The other **1,857** tests of group C are not in step files. They cover the step root code, injury, util, the shared mechanics, generators, behaviours and inducements, the model and the factory. Fast re-expresses that code in `injury.rs` (25 tests), `reroll.rs` (11; since 12-25 `pro_alone_and_the_special_turn_modes_are_unknown` follows `pro_offer` and cites ffb-mechanics bb2025 skill_mechanic.rs `eligible_for_pro_counts_a_used_non_negative_skill_of_a_stood_up_player`), `moves.rs` (3), `passing.rs` (1) and `rules.rs` (3), and the differential runner checks it end to end. These 1,857 tests were not mapped one by one. Most are class d, or class c (JSON, report, server plumbing).

Note D, injuries (12-25): bb2025 injury_modifiers.rs `no_niggling_modifiers` is cited by injury.rs `the_breathe_fire_injury`, the foul and Ball and Chain tests (a niggling injury counts on the casualty roll only); modification_aware_injury_type_server.rs `a_broken_armour_offers_the_defenders_dwarfen_grit_from_the_switch_on` / `the_drop_and_effect_injuries_offer_dwarfen_grit_from_the_switch_on` and dwarfen_grit_modification.rs `only_a_rolled_broken_armour_is_re_rolled` by `a_dodge_fall_next_to_an_arm_bar_player` (Grit offered on a broken armour only, not once used, an attacker's filtered out), which also covers injury_type_drop_jump.rs `armour_roll` / `injury_roll` (the Arm Bar) and the dodger's own chainsaw in `standard_armour_roll`. util_server_injury.rs `handle_injury` (Ball & Chain: the armour broken before a type that places a failed armour prone, stun to KO, no apothecary) for the falls and the TTM hit (injury.rs `a_knock_out_with_an_apothecary_asks_and_a_changed_defender_is_not_held`) and the vomit (projectile_vomit.rs `a_ball_and_chain_defender_is_vomited_on`; the vomit rolls the armour).

Note D, injury modifications (12-25, second pass): injury.rs `unused_modification` re-expresses `Player.getUnusedInjuryModification` with each modification's `valid_types` (`modification_for_skill`, bb2025) and the attacker-side `.filter(!applies_to_defender)` of `modification_aware_handle_injury`; `armour_may_fire` / `injury_may_fire` re-express the gates of `modify_armour` / `modify_injury`. A modification that gives no alternate context is played natively; one that may give one is refused (the coach's choice in `StepHandleDropPlayerContext` is not held). Cited: modification/mod.rs `unused_injury_modification_finds_old_pro_for_chainsaw`; crushing_blow_modification.rs `valid_type_is_block`, `try_armour_false_when_broken_without_mb`, `try_armour_false_when_not_broken_but_no_active_player`; savage_mauling_modification.rs `valid_types`; bb2025 slayer_modification.rs `valid_type_is_block` (and the Big Guy keyword gate); bb2025 toxin_connoisseur_modification.rs `valid_types`; bb2025 master_assassin_modification.rs `valid_types_slice_contains_only_stab`; old_pro_modification.rs `valid_types_include_block_foul_chainsaw`; bb2025 krump_and_smash and reroll_armour `try_armour` (a broken armour is not re-rolled). bb2025 state_mechanic.rs `update_leader_available_to_none_no_leader_on_field` and `update_leader_registered_leader_on_pitch_grants_re_roll` are cited by `a_knocked_out_leader_takes_the_leader_re_roll_with_him` (`InjuryResult::apply_to` then `update_player_state_dependent_properties`).

Note D, `StateMechanic::start_half` (12-25): reset_inducements_resets_conditional_reroll_uses and reset_inducements_resets_away_team_too are cited by end_turn.rs `the_start_of_the_game_starts_the_first_half` and `the_unported_branches_report_themselves` (the mascot's use comes back at each half up to the second).

Note D (840): modifier factories and collections, the injury, block, agility, pass, path-probability and SPP mechanics. The roll modifiers the fast steps use are compared with the engine factories in the step tests (e.g. `the_catch_modifiers_follow_the_factory`), so most of these are d. SPP and statistics are c.

Note E (2,034): the edition-shared ffb-model (enums, field model, team and roster, skill registry, inducement types, JSON). ffb-fast keeps its own packed position (`state.rs`, `pstate.rs`, `board.rs`) and loads the engine's game through the bridge, so these are c (JSON, data plumbing) or d (the loaded position is compared every step by the differential runner).

## Part 3: fast-only tests (1,103 in ffb-fast, recounted 12-25 by `#[test]` per file, after the tracked enhancement port)

| Group | Tests | What they check |
|---|---|---|
| Randomized fast-vs-machine | 9 | `fastpath.rs`: random positions through the fast path against the full machine, incl. `explore_block_chain` |
| Block classes | 5 | `block_class.rs`: the search's block-outcome tables |
| Machine and infrastructure | 71 | machine 20, board 12, stack 10, pstate 5, dice 5, geom 4, state 4, interest 4, players 4 (12-25: `a_granted_table_leads_to_the_table_without_the_enhancement`), seq 2, acting 1 |
| Shared rule helpers | 78 | injury 31 (12-25: `the_keg_hit_kind_packs`, the KEG_HIT kind of injury_type_keg_hit.rs; second pass: `the_unused_modification_is_looked_up_by_type` and `a_modification_that_gives_no_alternate_is_played`, see Note D, injury modifications; after the injury modification port the latter is `a_modification_gives_an_alternate_result_or_none`, with `the_block_armour_roll_agrees_with_the_plain_path`; `a_knock_out_next_to_a_leader_is_not_held` became `a_knocked_out_leader_takes_the_leader_re_roll_with_him`), init_selecting (src root) 20, reroll 15, select 5, rules 3, moves 3, passing 1. Many cite engine util tests (Part 2, note C) |
| Sequence builders | 17 | `seqs.rs`: engine-shape tests (the P rows of the generators) and 3 fast-path patch tests (`every_generator_patches_to_what_it_builds_whole`, `the_public_generators_push_the_whole_build`, `a_generator_that_does_not_fit_its_template_is_built_whole`) |
| Step tests | 923 | in `steps/` (12-25, tracked enhancement port: +2, end_feeding.rs `the_acting_players_tracked_enhancement_is_removed`, remove_target_selection_state.rs `without_retain_the_tracked_enhancement_goes`; end_turn.rs `the_state_packs` now covers the star players' sets and `the_penalty_roll_and_the_bribes` a star weapon; init_selecting's blitz-block test was replaced, count unchanged. Earlier 12-25: +4 with the injury modification question, handle_drop_player_context.rs 2, drop_falling_players.rs 1, steady_footing.rs 1). Of them, ~106 are layout and guard tests: `the_parameters_are_stored`, `the_state_packs`, `the_state_round_trips_*`, `*_unported_*`. The first kind doubles as the counterpart of the engine `set_parameter_*` tests. The rest are behaviour tests: the counterparts of the P rows in Parts 1 and 2 |

Extra behaviour beyond the engine's own tests: the `*_unported_*` guards, about 60, check that an unported branch hands back without changing the position. The engine has no such test, because it has no unported branches.

## Part 4: the (b) gaps and how they were closed (82, plus 2 PARTIAL and 15 d)

These were the behaviours of ported fast paths that no fast test checked. All were closed on 2026-12-24 (branch fast-core-search). Each engine test was read against the fast step; the outcome of every row is in its Part 1 file entry, marked "closed 12-24":

| Outcome | Rows | |
|---|---|---|
| P, a fast test written or found (doc comment `/// engine: <file>::<test>`) | 54 b + 1 PARTIAL + 15 d = 70 | 33 new fast test functions; 8 existing tests got the citation; the rest were found in existing tests |
| a, the path turned out to be unported (`Flow::Unported` / `Recv::Unknown`) | 20 b + 1 PARTIAL = 21 | |
| c, pinned to an older server revision or another edition | 8 b | |

Per area (b rows): block P 2 / a 2; move P 13 / a 3 / c 4; pass P 6 / c 1; ttm P 2 / c 1; kickoff P 5 / a 1; shared P 13 / a 12 / c 1; start, end, foul, inducements, command P 6 / a 2; root steps P 3 / c 1; skill behaviours P 4. No fast test revealed a bug in ffb-fast.

The original list, for reference:

**block (4)**
- block_roll: a_prone_working_in_tandem_partner_does_not_mark_the_defender
- end_blocking: check_touchdown_sets_end_turn
- followup: a_distracted_defender_gets_no_taunt_dialog_from_the_switch_on
- init_blocking: a_deselect_ends_the_player_action

**move_ (20, plus 1 PARTIAL)**
- stand_up (3): a_rolled_stand_up_commits_the_target_selection, pinned_and_successful_goes_to_label_without_end_player_action, pinned_and_failed_roll_still_offers_reroll
- move_dodge (9): the Diving Tackle and Break Tackle answers. a_failed_loner_roll_on_the_diving_tackle_re_roll..., break_tackle_is_not_spent_before_the_diving_tackle_re_roll, break_tackle_answers_a_diving_tackle_threat_without_being_marked_used, break_tackle_does_not_answer_a_diving_tackle_threat_from_the_switch_on, break_tackle_not_needed_is_not_consumed, dodge_skill_answer_to_the_diving_tackle_offer_spends_the_skill, success_publishes_re_roll_used_false, success_publishes_using_break_tackle_state, a_choice_that_was_not_offered_is_refused
- move_dodge, PARTIAL: the_arm_bar_answer_fails_the_dodge_from_the_switch_on
- init_moving (5): a_pinned_players_first_move_ends_the_activation, a_pinned_player_that_has_already_moved_is_not_guarded, blood_lust_blitzer_is_offered_its_move_not_auto_dispatched, blood_lust_blitzer_is_offered_its_move_after_the_block, blood_lust_move_already_under_way_is_offered_the_rest_of_its_move
- go_for_it (1): moles_under_the_pitch_raises_the_rush_minimum
- fall_down (2): falling_carrier_is_eligible_for_safe_pair_of_hands, seed27_ball_and_chain_crowd_push_no_turnover_and_rolls_bc_injury

**pass (7)**
- resolve_pass: a_stale_interceptor_id_without_a_success_flag_does_not_move_the_ball
- end_passing: bloodlust_not_suffering_does_not_reset_has_passed
- hand_over: publishes_end_player_action_when_no_move_skill
- intercept (4): a_new_pass_clears_the_interceptor_chosen_flag, interceptor_chosen_but_not_in_game_goes_to_failure, a_natural_six_intercepts_even_when_the_target_is_unreachable, a_player_who_cannot_catch_is_not_an_interceptor

**ttm (3)**
- throw_team_mate: a_superb_throw_asks_no_bullseye_from_the_switch_on
- init_throw_team_mate: ttm_duplicate_guard_skips_a_picked_up_player
- right_stuff: failed_landing_ignores_the_throwers_single_die_reroll

**kickoff (6, plus 1 PARTIAL)**
- kickoff_result_roll: pre_set_result_reused_without_re_roll
- init_kickoff (3, no fast test of its own): start_returns_next_step_and_pushes_two_inducement_sequences, non_start_game_mode_unchanged, start_game_mode_does_not_recompute_single_use_rerolls
- swarming (2): handle_receiving_team_parameter_accepted, handle_receiving_team_false_by_default
- apply_kickoff_result, PARTIAL: charge_asks_the_coach_and_deactivates_the_unchosen

**shared (26)**
- drop_falling_players (6): a_stripped_ball_leaves_no_safe_pair_of_hands_from_the_switch_on, defender_hit_on_ground_upgraded_to_falling, a_falling_players_rooted_bit_stays_on_the_field, a_failed_block_on_a_chainsaw_player_gets_no_chainsaw_modifier_from_the_switch_on, a_falling_player_off_the_field_gets_no_block_injury, bb2025_piling_on_never_offered_even_with_skill_present
- apothecary (5): eaten_player_can_use_apo_false_skips_regeneration_roll, use_apothecary_command_wrong_player_ignored, a_disabled_getting_even_option_pushes_nothing_from_the_switch_on, apothecary_choice_for_another_player_is_ignored, apothecary_choice_action_no_injury_result_noop
- init_selecting (4): the_blitz_block_settles_the_blood_lust_move_stack_debt, activate_prone_player_blitz_no_target_suppresses_standup, a_chomped_gazer_declaring_move_ends_the_action, a_throw_team_mate_command_without_a_thrown_player_still_dispatches
- handle_drop_player_context (2): goto_label_when_set, dropping_a_ball_and_chain_player_on_the_ball_publishes_scatter_ball
- init_feeding (2): feed_on_player_clears_blood_lust_and_publishes_injury, feeding_victim_service_refuses_a_victim_not_offered
- steady_footing (2): from_the_switch_revert_end_turn_false_keeps_the_turnover, seed48_injury_type_name_context_resolves_acting_player_and_rolls
- catch_scatter_throw_in: spiked_ball_option_disabled_no_push
- blood_lust: the_blood_lust_roll_commits_the_target_selection
- end_selecting: a_failed_blood_lust_with_no_delivered_stack_keeps_the_debt
- take_root: the_take_root_roll_commits_the_target_selection
- stalling_player: an_unset_stalling_option_is_on

**start, end, foul, inducements, command (8)**
- buy_inducements: overdog_with_no_gold_is_still_shown_its_dialog
- player_loss: no_concession_returns_next_immediately
- mvp: star_and_mercenary_excluded_from_eligibility
- end_fouling (3): set_parameter_end_turn, set_parameter_check_forgo, set_parameter_end_player_action
- init_inducement: a_used_up_wizard_is_not_offered
- standing_up_command: noop_when_already_not_standing_up

**root steps (4), all in end_turn**
- bugmans_xxxxxx_re_rolls_a_natural_one_ko_recovery_once, dodgy_snack_enhancement_cleared_at_end_of_drive, touchdown_on_the_last_turn_of_the_game_keeps_once_per_drive_marks, additional_assist_cleared_at_real_turn_end_even_without_turn_started

**skill behaviours (4)**
- bone_head: declined_reroll_marks_the_target_selection_failed
- really_stupid: a_lone_ttm_move_thrower_rolls_without_good_conditions, a_distracted_team_mate_gives_no_help_from_the_switch_on
- foul_appearance: a_failed_foul_appearance_reverts_the_stand_up_only_before_the_switch_in_bb2025

**The d-to-P gap (closed 12-24):** `the_throw_team_mate_sequence_has_the_engines_shape`, `the_foul_sequence_has_the_engines_shape`, `the_scatter_player_sequence_has_the_engines_shape` (15 generator tests).

**Recurring themes in the gaps:**
- "commits the target selection" (stand_up, blood_lust, take_root).
- Pinned players in init_moving and stand_up.
- Blood Lust move-stack debts (init_moving, init_selecting, end_selecting).
- Answers that name a player not offered (apothecary, move_dodge).
- Edge cases of drop_falling_players.

## Confidence of the matching

- **Counts: exact.** Every count is `rg -c "#\[test\]"` and adds up per file, per directory and per crate (17,660).
- **a and c: high.** They follow mechanically from the fast module docs (Unported lists, `rules::ported`) and from the name: json, report, bb2016/bb2020, prompt, registration.
- **P against b: medium.** The match is by name, citations and module docs, not by reading every fast test body. Estimated error: about ±5 % of the P rows, i.e. some P rows may really be b (a fast test covers the step but not this exact assertion), and a few b rows may be covered inside a larger fast test.

Sample check of 20 P rows (2026-12-24), both test bodies read:

| Engine test | Fast test | Finding |
|---|---|---|
| step_block_roll.rs declining_keeps_the_same_dice_and_asks_for_the_die | `the_roll_waits_and_the_choice_publishes` | weak: the decline was checked with an empty bank only. New test `a_decline_with_a_team_re_roll_keeps_the_dice_and_the_bank` |
| step_end_moving.rs set_parameter_dispatch_player_action_accepted | `a_dispatched_pass_or_hand_over_pushes_the_pass_sequence` | P (12-24: every action is held, BLOCK included; `parameters_are_consumed_as_the_engine_does`); citation added |
| step_end_turn.rs a_half_one_turn_eight_touchdown_is_not_the_end_of_the_game | `a_touchdown_ends_the_drive` (turn 2) | not covered: no fast test scored on turn 8 of half 1. New test `a_half_one_turn_eight_touchdown_starts_the_second_half` |
| monstrous_mouth_behaviour.rs chomped_defender_forces_push | `a_rooted_or_chomped_defender_is_not_pushed` | P (square cleared, DEFENDER_PUSHED published); citation added |
| step_init_inducement.rs a_used_up_wizard_is_not_offered (was b) | `a_window_that_offers_nothing_runs_to_the_end` | P, the test already cites it |
| step_shadowing.rs min_roll_is_4_fixed, add_shadower_called_when_roll_succeeds, shadowing_count_filter_excludes_exhausted_shadower, shadowing_count_filter_keeps_eligible_shadower | `a_successful_roll_moves_the_shadower_to_the_square_left`, `a_failed_roll_leaves_the_shadower`, `a_shadower_with_movement_left_is_asked_for` | P (4 rows) |
| animal_savagery_cancel_action_command.rs blitz_action_sets_blitz_used, pass_action_sets_pass_used, clears_pass_coordinate | `a_failed_roll_with_no_target_cancels_the_action` | P (3 rows) |
| step_pushback.rs crowd_push_removes_defender_and_publishes_defender_pushed, crowd_push_with_ball_at_defender_publishes_throw_in, an_own_player_pushed_into_the_crowd_ends_the_turn_from_the_switch_on | `a_push_into_the_crowd` | P (3 rows) |
| step_trickster.rs no_defender_skips_trickster, hypnotic_gaze_trigger_needs_an_attempted_gaze | `no_defender_with_tackle_zones_is_the_next_step`, `the_gaze_trigger_needs_a_gaze_attempt` | P (2 rows) |
| step_init_blocking.rs publish_defender_true_publishes_block_defender_id, publish_defender_false_does_not_publish_block_defender_id | `a_block_with_a_defender_marks_him_blocked_and_publishes` | P (2 rows) |
| step_init_blocking.rs vomit_skill_not_marked_used_for_plain_block_action | `a_block_with_a_defender_marks_him_blocked_and_publishes` | not asserted. New test `a_plain_block_does_not_mark_putrid_regurgitation_used` |

Result: 17 of 20 confirmed, 3 were weak or missing and now have a fast test; the 19 P rows stay P, and the one b row (the used-up wizard) is counted with the closed b rows of Part 4. This fits the ±5 % estimate above at the upper end (3 of 20 is 15 % in the sample of the rows flagged uncertain).

