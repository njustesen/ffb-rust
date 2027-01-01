# F17: engine state the fast core does not hold

Read-only survey (no build, no run). Question per field: is it read by BB2025 rule code (newest server
revision) across an agent decision? Paths are under `crates/`; `convert` = `ffb-fast-bridge/src/convert.rs`.

| field | set at (file:line) | read across a decision? | fast-core equivalent (file:line, convert compares?) | verdict |
|---|---|---|---|---|
| Game.old_weather, skip_restore_weather | `ffb-engine/src/step/mixed/inducements/step_weather_mage.rs:198,200` (replace_weather); JSON load `ffb-engine/src/driver.rs:1539-1540` | No. BB2025 with WEATHER_MAGE_STAYS (`ffb-model/src/model/server_revision.rs:113`, on in newest) takes the direct-set branch (`step_weather_mage.rs:171-192`), so neither field is written; the restore in `step/bb2025/step_end_turn.rs:1159-1162` is gated off | none needed | report/model-only |
| Game.blitz_turn_state | only bb2020 `step/bb2020/.../step_blitz_turn.rs:59,88` | No. `step/bb2025/kickoff/step_blitz_turn.rs` sets nothing (60-66, test 148); the one bb2025 reader `step/bb2025/ttm/step_swoop.rs:446` is `if let Some` and always sees None | none | report/model-only |
| Game.pass_catcher_id | `step/bb2025/pass/step_pass.rs:249` | No. bb2025 step_end_passing uses its own step payload `catcher_id`; only reader is JSON save `driver.rs:1586` | step payload (held) | report/model-only |
| Game.pass_thrower_coordinate | `step/bb2025/pass/step_pass.rs:497`, `skill_behaviour/bb2025/pass_behaviour.rs:328` | No. Read only for the step animation `step/bb2025/pass/step_resolve_pass.rs:133` | none | report/model-only |
| Game.pass_deflection_successful | bb2020 only (`step_cloud_burster.rs:206`, `step_intercept.rs:427`) | No (bb2020 reader `step/bb2020/pass/step_end_passing.rs:192`) | none | report/model-only |
| Game.turnover | never written (init `ffb-model/src/model/game.rs:420`) | No. Read only by `ffb-parity/.../replay/decisions.rs:1279,1564` | none | report/model-only (constant false) |
| Game.waiting_for_opponent | `util/util_server_dialog.rs:19,30`, `skill_behaviour/bb2025/sidestep_behaviour.rs:177`, `step/bb2025/shared/step_place_ball.rs:197`, `step/bb2025/block/step_pushback.rs:574` | No. Readers are server/client plumbing (`server_start_game.rs:327`, client_state_factory, model_change_processor) | none | report/model-only |
| Game.dialog_set_count | `util/util_server_dialog.rs:17,28`, `step/bb2025/kickoff/step_dwarfen_wisdom.rs:158` | No. Read only by `model_change_diff.rs:688` (server) | none | report/model-only |
| PrayerState additional_catches_spp / additional_completion_spp | `inducements/bb2025/.../dazzling_catching_handler.rs:25`, `inducements/mixed/.../perfect_passing_handler.rs:6` | Yes, at `step/bb2025/pass/step_end_passing.rs:304,319-321`, but only to add PlayerResult catches/completions counters (SppMechanic) | none; `ffb-fast/src/steps/prayer.rs:10-12` documents them as not held | report/model-only |
| PrayerState additional_cas_spp, should_not_stall, stallers | bb2020 only (`necessary_violence_handler.rs:23`, `throw_a_rock_handler.rs:31`, `step_check_stalling.rs:162`) | No in BB2025: CheckStalling is never pushed (`step/bb2025/inducements/step_end_inducement.rs:126-140`, `generator/bb2025/end_player_action.rs` uses StallingPlayer); cas SPP read `injury.rs:556`, `injury_result.rs:224` only feeds a counter | none | report/model-only |
| TurnData.quick_snap_bonus | never set outside `ffb-model/src/model/turn_data.rs:50,90,141` | No | none | report/model-only |
| TurnData.lord_of_chaos_state | `turn_data.rs:48,89` only | No. The Lord of Chaos re-roll branch `step/util_server_re_roll.rs:1313` is skipped for Bb2025 | none | report/model-only |
| FieldModel.multi_block_targets / multi_block_target_coordinates | `ffb-model/src/model/field_model.rs:393-406` (add_multi_block_target; only the GUI command handler and a test call it) | Would be, by BB2025 rules: `util/server_util_block.rs:245-250` (additional assists), `ffb-mechanics/src/bb2025/skill_mechanic.rs:56,60`, `step/mixed/step_block_dodge.rs:167` | convert refuses the position when the coordinate set is non-empty (`convert.rs:561-565`); empty in agent/bridge play | held-equivalent (refused when set); no comparison to add |
| FieldModel.dice_decorations | `util/server_util_block.rs` update_dice_decorations, many bb2025 call sites (`step_end_blocking.rs:214...`) | No rule reader (client display; tests only) | none | report/model-only |
| FieldModel.track_numbers | swarming/followup (`step/bb2025/kickoff/step_swarming.rs:322`) | No rule reader (`step/bb2025/block/step_followup.rs:593` is a test) | none | report/model-only |
| FieldModel.range_ruler | `step/bb2025/pass/step_missed_pass.rs:365`; cleared `step_end_passing.rs:174`, `animal_savagery_behaviour.rs:526-553` | No rule reader | none | report/model-only |
| FieldModel.bloodspots | `injury.rs:568` | No (client only) | none | report/model-only |
| FieldModel.prayer_enhancements | prayer handlers | Read at `inducements/mixed/.../intensive_training_handler.rs:102-108` inside the same apply as the grant (`step/bb2025/.../step_prayer.rs:166`); the re-entry after the skill dialog uses the step payload `player_id` (`step_prayer.rs:196`) | `ffb-fast/src/steps/prayer.rs` payload PLAYER (FIELDS "playerId" line 81), loaded from step JSON | held-equivalent |
| FieldModel.card_effects / player_cards | bb2016 cards only | No (BB2025 has no cards) | none | report/model-only |
| Player.player_status | `step/phase/inducement/step_riotous_rookies.rs:144` (JOURNEYMAN) | No in BB2025: the only rule reader `is_journeyman` is `ffb-mechanics/src/bb2020/apothecary_mechanic.rs:38`; `ffb-mechanics/src/bb2025` never reads it | none | report/model-only |
| Player skill and temporaries order | roster load, prayer/skill grants | Order decides an outcome only in the free jump skill (`step_jump.rs:645-653`) and in first-value lookups; every other BB2025 loop is order-independent or catalogue-ordered (see "Skill order" below) | `convert.rs:1897-1905` jump_code (engine order code, checked `convert.rs:1069-1101`); values computed with the engine's own functions into PlayerData (`convert.rs:1788-1882`); `convert.rs:1330-1395` temp_code returns None (refuse) for unknown temporaries | held-equivalent (encoded, computed at convert, or refused) |
| PlayerResult counters (blocks, fouls, rushing, touchdowns, casualties, spp, mvp, send_to_box_*, serious_injury, ...) | `step_block_statistics.rs:82-86`, `step/bb2025/block/step_end_blocking.rs:722`, `step/bb2025/foul/step_init_fouling.rs:160-164`, `step/bb2025/move_/step_move.rs:153`, `step/bb2025/step_end_turn.rs:999`, `step/bb2025/end/step_mvp.rs:225-233`, `injury.rs:532-536`, `util_server_injury.rs:381,853-855`, ... | Only rule read: `step/bb2025/end/step_player_loss.rs:82-101` (serious_injury.is_dead), reached only on an illegal concession, which convert refuses (`end_unheld`, `convert.rs:842`; fast `ffb-fast/src/steps/end_game.rs:426-438` Unported). MVP eligibility (`step_mvp.rs:293-307`) reads player type and board only | fast mvp eligible mask `end_game.rs:244-256` | report/model-only |
| PlayerResult.has_used_secret_weapon | `step/bb2025/step_end_turn.rs:398-481,612,719,784` | Yes | Scalars::secret_weapon_used, `convert.rs:919`, compared | held (already compared) |
| TeamResult.stalled | `mechanic/.../stalling_extension.rs:180-182` | Read `step/bb2025/end/step_winnings.rs:37-38`, winnings report only | fast winnings `end_game.rs:362-381` reports stalled 0; recorder carry `stalledTeams` | report/model-only |
| TeamResult.raised_dead (count) | `util_server_injury.rs:832-833` | Only `== 0` is read (`mechanic/bb2025/injury_mechanic.rs:43,78`); the count only names the raised id | Scalars raised bool, `convert.rs:773`, compared | held-equivalent |
| TeamResult petty_cash_transferred/used, treasury_spent_on_inducements, dedicated_fans_modifier, winnings | `step/bb2025/start/step_buy_inducements.rs:685-725`, `step/mixed/.../step_dedicated_fans.rs:84`, `step_winnings.rs:51-52` | No. `util_inducement_sequence.rs` calculate_inducement_gold is called only from tests | Pregame holds petty cash and costs (`convert.rs:457-524`) | report/model-only |
| Team.treasury | written only by `step/game/start/util_inducement_catalog.rs:80` (test-only path) | Read `step/bb2025/start/step_buy_inducements.rs:265-288` | Pregame::treasury `convert.rs:516` | held-equivalent (constant in BB2025 play) |
| Team.bribes / master_chefs / prayers_to_nuffle / bloodweiser_kegs / riotous_rookies | `util_inducement_catalog.rs` (test-only) and agent/parity code | No. BB2025 rules read the InducementSet usages instead (`step/bb2025/step_end_turn.rs:270-293`, `step/bb2025/foul/step_bribes.rs`) | TurnData inducement sums `convert.rs:168-256, 344-379` | report/model-only |
| InducementSet.prayers | `step/bb2025/.../step_prayer.rs:155-157` | Read `prayer_handler_factory.rs:167-171` (deactivate_prayers_for_duration, from `step/bb2025/step_end_turn.rs:1181-1192,1247`), but every bb2025 prayer lasts UntilEndOfGame (`inducement/bb2025/prayer.rs:125-127`), so nothing deactivates | prayer bits in Scalars (`convert.rs:751-919`) | report/model-only (inert) |
| InducementSet star_player_position_ids | agent/action structs only | No | none | report/model-only |
| Game.dialog_parameter (item 13) | `util/util_server_dialog.rs` | Yes: `step/bb2025/mutliblock/step_apothecary_multiple.rs:276-279,314`; `util/offered_skill_service.rs:23-68` (used by bb2025 `step_jump.rs:800,811`, `step_move_dodge.rs:1185,1226`, `step_init_scatter_player.rs:132,236`, `step_swoop.rs:194`) | pastries offer: `ffb-fast/.../multi_block.rs:1307` PH_OFFER, loaded by `ffb-fast-bridge/src/runner.rs:3089-3100` (load_pastries_offer), compared by compare_view; offered skills re-derived from step payload (`jump.rs:937`, `init_scatter_player.rs:246,350`) | held-equivalent (dialog-derived; stale-dialog caveat, F17_2 §1.4.9) |

## Suspected state defects

None found. Every field is either never written in BB2025 newest, read only for reports, client display
or counters, read only on a path convert refuses, or already held in an equivalent form.

## Skill order

The engine keeps a player's skills in Vecs: `Player::all_skill_ids` (`ffb-model/src/model/player.rs:505-511`)
is starting_skills, then extra_skills, then temporary_skills, each in insertion order. `used_skills` is a
HashSet and is read for membership only. The fast core holds skills as bit sets (`ffb-fast/src/props.rs`,
`players.rs`), so its own loops run in SkillId order. The question per loop: can the engine's order change an
outcome (first match wins, prompt or dice order, order of reports that carry dice, break on the first find)?

Verdicts: **independent** = at most one BB2025 skill can match, or the result is a sum, count or any/all;
**catalogue** = the pick is min by (priority, SkillId), the order the fast core also uses; **convert** = the
order-dependent value is computed at conversion with the engine's own function and held; **no decision** =
the order reaches only text or a dialog no fast-core decision reads.

### Primitives in ffb-model

| loop (file:line) | what it picks | verdict |
|---|---|---|
| `player.rs:627-644` skill_id_with_property(_in) | first skill carrying a property | independent at every BB2025 call site listed below (one BB2025 holder per property, `ffb-model/src/enums/skill_id.rs:1148-1258` properties_for) |
| `player.rs:701-737` get_skill_int_value | value of the first skill with the property; the ROLL evaluator (Loner, Secret Weapon, Hypnotic Gaze, Blood Lust) takes the minimum of that skill's values | convert: Secret Weapon / Keen Player penalty and Loner are computed by this function into PlayerData (`convert.rs:1868-1878`) |
| `player.rs:743-751` get_skill_value_int | value of the first entry of a SkillId (starting, extra, temporary) | convert: Mighty Blow and Blood Lust (`convert.rs:1788-1882`); Dirty Player (`ffb-mechanics/src/modifiers/armor_modifier_factory.rs:297`, `injury_modifier_factory.rs:229`) has no value in BB2025 rosters; the category order is structural, not insertion order |
| `player.rs:259-280` stat_with_modifiers | clamp limit from the FIRST modifier of the stat | independent in BB2025: every limit is `stat_limit(rules, stat)` (`player.rs:288-306`; writers `model_change_processor.rs:582`, `player.rs:1060`, `step_apply_kickoff_result.rs:1148-1149`); stats are converted with modifiers (`convert.rs:1789-1795`) |
| `player.rs:570-574` mark_used_property | first skill with the property | independent: the only BB2025 caller is `step/bb2025/step_master_chef.rs:72` (Leader) |
| `player.rs:468-472` get_source | first temporary_properties source | independent: the only caller property (IGNORE_FIRST_ARMOUR_BREAK, `injury.rs:485`, `injury_result.rs:282`, `util_server_injury.rs:57`) is granted only by bb2016 cards; convert refuses a foreign temporary property (`convert.rs:1380`) |
| `player.rs:419-431` remove_prayer_skills, and remove_enhancements | first temporary_skills position with the SkillId | independent in reach: BB2025 removals (`declared_action_change.rs:67`, `step_init_selecting.rs:467`, `step_end_turn.rs:1208`, `step_place_carried_player.rs:314`, `step_select_blitz_target_end.rs:88`, `util_server_steps.rs:103,121,493-512`, `util_server_game.rs:304`, `util_player.rs:843,888`) never meet a valued duplicate: the Getting Even grant (`model_change_processor.rs:547-558`, `step_getting_even.rs:142`) is never removed, and Bad Habits' Loner "2" is removed only by the inert prayer deactivation (row 36); convert strips Getting Even by source (`convert.rs:1680-1684`) |
| has_unused_* / has_skill_property | any | independent |

### Property and SkillId finds in BB2025 steps

All `skill_id_with_property` call sites on the BB2025 dispatch are single-holder properties in BB2025
(independent): `step_block_roll.rs:333,480,658,668,717,729,798,928,963`; `step_end_blocking.rs:305,564,741,779`;
`step_trickster.rs:268,443`; `step_kickoff_scatter_roll.rs:213`; `step_hypnotic_gaze.rs:127,143`;
`step_jump.rs:389,596,939,1169`; `step_move.rs:110`; `step_move_dodge.rs:417,526` (canAddStrengthToDodge has no
BB2025 holder); `step_block_roll_multiple.rs:221`; `step_missed_pass.rs:289,301`; `step_pass.rs:300,334,691,881`
(dontDropFumbles: Safe Pass only in BB2025); `declared_action_change.rs:74`; `step_init_selecting.rs:452`;
`step_place_ball.rs:276`; `step_auto_gaze_zoat.rs:112`; `step_end_turn.rs:833`; `step_ill_carry_you.rs:134`;
`step_place_carried_player.rs:110,309`; `step_select_blitz_target.rs:322`; `step_treacherous.rs:163`;
`step_wisdom_of_the_white_dwarf.rs:135`; `ttm/step_init_scatter_player.rs:124`; `ttm/step_swoop.rs:279,356`;
`mixed/multiblock/step_double_strength.rs:134`; `mixed/special/step_end_bomb.rs:206`; skill behaviours
`bb2025/animal_savagery_behaviour.rs:197`, `bb2025/pass_behaviour.rs:48,83,258,468`, `bb2025/saboteur:142,217`,
`bb2025/throw_team_mate:300`, `mixed/dauntless:207`, `mixed/indomitable:60`; `util_server_re_roll.rs:1665,1802`
(Pro); `jump_modifier_selection_service.rs:134`.

The `all_skill_ids().find(..)` sites match one named skill or a single-holder property (independent):
`eye_gouge:51`; `sidestep:57-63` (Grab); `stand_firm:74` (Juggernaut); `util_block_sequence.rs:47`;
`step_block_roll.rs:182,202,949`; `step_end_blocking.rs:376,384,583,657,828`; `step_followup.rs:136,305`;
`step_hit_and_run.rs:126`; `step_go_for_it.rs:257`; `step_jump.rs:416,543,1061`; `step_move_dodge.rs:478,1396`;
`step_pick_up.rs:376`; `step_intercept.rs:163,703`; `step_catch_scatter_throw_in.rs:552`;
`step_init_feeding.rs:312`; `step_init_selecting.rs:393,1067,1479,1538`; `step_steady_footing.rs:259`;
`step_end_turn.rs:476`; `step_select_blitz_target.rs:401-407` (Frenzied Rush, then Slashing Nails: a fixed
property order in code, not skill order); `step_then_i_started_blastin.rs:32`; `ttm/step_always_hungry.rs:217`;
`ttm/step_right_stuff.rs:162`; `mixed/block/step_projectile_vomit.rs:60`; `mixed/multiblock/step_double_strength.rs:48`.

The get_unused_skill_with_property callers (`step_block_chainsaw.rs:144,154`, `step_breathe_fire.rs:186`,
`step_end_blocking.rs:289,399,439`, `step_hit_and_run.rs:173`, `step_init_blocking.rs:301,307`,
`step_jump.rs:312,468,824,891,969,1083`, `step_init_punt.rs:139`, `step_punt_direction.rs:113`,
`step_init_selecting.rs:389`, `step_init_bomb.rs:218`, `step_recheck_explode_skill.rs:111`,
`step_auto_gaze_zoat.rs:150`, `step_end_furious_outburst.rs:117`, `step_ill_carry_you.rs:85`,
`ttm/step_swoop.rs:350`, mixed `step_first_move_furious_outburst.rs:80`, `step_init_furious_outburst.rs:68`,
`step_quick_bite.rs:87,155`, `step_throw_keg.rs:66`) all look up single-holder properties: independent.

### Loops where order could matter

| loop (file:line) | what it picks | verdict |
|---|---|---|
| `step/bb2025/move_/step_jump.rs:645-653` mark_jumped, and `step_jump.rs:725` (first unused of Swift / Bounding Leap) | the first unused canLeap skill (Leap or Pogo) is marked used | convert: jump_code over all_skill_ids (`convert.rs:1897-1905`), position checked at `convert.rs:1069-1101` |
| `step/abstract_step_with_re_roll.rs:144-175` find_skill_reroll_source_in, `:205-226` find_player_reroll_source; `step_intercept.rs:407-414`; `util_server_re_roll.rs:843-853` show_skill_re_roll_dialog | the re-roll source | catalogue: min_by_key((priority, SkillId)) |
| `step/bb2025/block/step_block_roll.rs:477-479, 539-543, 696-699` source_for; `step_catch_scatter_throw_in.rs:553`; `step_move_ball_and_chain.rs:481-483` | the first unused skill with a re-roll action (reroll_sources_for) | independent: these finds ask only for block actions, CATCH (Catch alone in BB2025; Monstrous Mouth has no BB2025 source) and DIRECTION (Whirling Dervish alone, `skill_id.rs:1809,1821`). Among them only SINGLE_BLOCK_DIE and SINGLE_DIE have several BB2025 sources, all star specials, at most one per player (`skill_id.rs:1806-1911`); SINGLE_DIE_PER_ACTIVATION (Pro), SINGLE_BOTH_DOWN (Brawler), MULTI_BLOCK_DICE (Savage Blow) have one source each. PASS (Pass 1, The Ballista 2) goes through the catalogue-ordered finds above |
| `step_block_roll.rs:940-953` | marks the skill whose class name is the source | independent (one name) |
| `util_server_re_roll.rs:503-505, 610-612, 678-680, 793-795, 919-922` | first unused CAN_REROLL_SINGLE_DIE_ONCE_PER_PERIOD | independent: holders Halfling Luck and Thinking Man's Troll, star specials, one per player |
| `util_server_re_roll.rs:320, 671, 958, 1846-1869` | skill by name | independent |
| `injury/modification/mod.rs:74-93` unused_injury_modification | the first unused skill with an injury modification valid for the injury type | independent in BB2025 play: the candidates (Old Pro, Crushing Blow, Savage Mauling, Ram/Dwarven Scourge, Master Assassin, Slayer, Toxin Connoisseur, Krump and Smash, Lone Fouler, Dwarfen Grit; `mod.rs:29-69`) are star or special skills; no BB2025 star carries two of them (`data/star_players/bb2025.json`: Old Pro at :1407 only; Dwarfen Grit is a dropped skill, :1661), and Dwarfen Grit resolves only from its switch |
| `util/optional_roll_modifier_service.rs:37-60` | optional modifiers / available skills | independent: only Consummate Professional registers one (`:29-33`); the list is de-duplicated by name and summed (`:62-68`) |
| `util/dodge_modifier_selection_service.rs:50-73, 93-136, 239-260`; `util/agility_modifier_selection_service.rs:22-64, 75`; `ffb-model/src/model/modifier_choice_option.rs:18-21`; `util/jump_modifier_selection_service.rs:43-51, 64-121, 159-229` | modifier sums, optional-modifier subsets, option labels | sums, counts and subsets are independent (options stable-sorted by size, cost, label); the label text joins skill names in skill order and the 5-skill cap (`agility_modifier_selection_service.rs:75`) needs more than five optional-modifier skills. No decision: the fast action RE_ROLL_MODIFIER_CHOICE names a SkillId (`ffb-fast/src/rules.rs:272-276`) and only Jump takes it (`steps/mod.rs:781`, `steps/jump.rs:995-1003`); MoveDodge's modifier-choice answer is unported (`steps/move_dodge.rs:49`) |
| `inducements/mixed/prayers/intensive_training_handler.rs:127-148` | skills offered | independent: SkillFactory order, then sorted by display name (`:146`) |
| `step/util_server_steps.rs:105-125` cleanup_granted_skills_on_deselect | iterates skills_granted_by (HashMap) | independent: each entry is removed by its own source; no dice or report |
| `step/bb2025/shared/declared_action_change.rs:66-68` | iterates the target-selection used skills (HashSet) | independent: removal by source per skill |
| `step/bb2025/end/step_player_loss.rs:88-101`; `step_apply_kickoff_result.rs:1865-1867` | advancement counts; stat-mod sums | independent |
| `skill_behaviour/registry.rs:336-351` apply_player_modifiers_from_behaviours | stat increases at load | independent (sums); stats are converted |

### Hook dispatch (not a skill loop, noted for completeness)

`skill_behaviour/dispatch.rs:43-78` collects step hooks from a std HashMap (`registry.rs:12`) and sorts by
priority only; ties run in HashMap order and the first hook returning true stops. BB2025 ties: Pushback
(Monstrous Mouth 1, `monstrous_mouth_behaviour.rs:20`; Take Root 1, `take_root_behaviour.rs:44`; both end the
push for a chomped, rooted defender, only the strip-ball text differs), already handled at
`ffb-fast/src/steps/pushback.rs:727-753` (test `:1640-1672`); Throw Team-Mate (Bullseye 2 and TTM 2: Bullseye's
execute hook is the default false); Hail Mary Pass (pass 0 and The Ballista 0: The Ballista's execute hooks
return false, `the_ballista_behaviour.rs:54-61,98-105`). No outcome depends on the tie beyond the known text.

**Result: no SUSPECTED DEFECT.** The only insertion-order outcome on the BB2025 dispatch is the free jump
skill, encoded by jump_code; the order-dependent values are computed at convert; everything else is
independent or catalogue-ordered.

## Cross-check against state_gaps.tsv and model_view_needs.tsv

Question per row: is the engine value read by a BB2025 RULE across a decision, not only by a report?

### state_gaps.tsv

| row | rule read across a decision? | fast-core equivalent | verdict / F17 table |
|---|---|---|---|
| koBonusSplit | The rule reads only the sum: `step/bb2025/step_end_turn.rs:269-273, 288-295, 300` (keg value plus Bugman's value into is_recovering_from_knockout); the split goes only into the KnockoutRecovery report | TurnData ko_recovery_bonus = KNOCKOUT_RECOVERY + ADD_TO_KO_RECOVERY (`convert.rs:250-254`), compared with TurnData | held-equivalent; report split carried in RecCarry::bugmans. Agrees with row 35 (TurnData inducement sums) |
| blockChoiceDice | The block dice are read by the rule in BlockRoll / the multiple block, where the fast core holds them; only the BlockChoice report repeats them | block roll in the BlockRoll / multi-block payload | report-only; RecCarry::choice_dice. New to the F17 table: held where the rule reads them |
| injuryContexts | The rule reads the injury result (apothecary, Old Pro and Pro questions, casualty outcome), not the dice or modifier names after the roll | Injury (27 bits) and Scalars::modified | report-only; RecCarry::injuries. New to the F17 table |
| missedPassRolls | The rule reads only the count: `step/bb2025/pass/step_missed_pass.rs:170,193,249` (roll_list.len() < 3); the values are read only for the report and the ScatterBall event (`:346,351`) | missed-pass payload rolls count | held-equivalent; RecCarry::scatter_rolls. New to the F17 table |
| inducementsBought | No: the rule reads the InducementSet usages (row 35), the counts only feed PrayersAndInducementsBought | TurnData rule words (`convert.rs:168-256`) | report-only; RecCarry::bought. Agrees with rows 33/35 |
| stalledTeams | Read only by `step/bb2025/end/step_winnings.rs:37-38` (winnings report) | none; RecCarry::stalled | report-only. Same as row 31 |
| oldProDice | The rule reads the alternate result (successful PRO swaps to it); the die values are report text | Scalars::modified | report-only; RecCarry::old_pro. New to the F17 table |
| chompOrder | Rule reads use the chomp set (who is chomped by whom); the order only orders ReportChompRemoved | Board::chomps (sorted set), compared at `convert.rs:2116-2117`, refused over capacity `convert.rs:616` | held-equivalent; RecCarry::chomps. New to the F17 table |

### model_view_needs.tsv

All seven rows are fixed per-game roster or team data read only for report text; the fast records name the
slot, team or count and the model view supplies the text. None is read by a BB2025 rule across a decision
except as noted.

| row | rule read? | verdict / F17 table |
|---|---|---|
| unzapPlayers | No (the Player JSON is written whole into the report; the rule restores the player, whose slot the fast core holds) | report-only (roster data) |
| customKeywordSpelling | No: the rule compares keywords by key; the fast core holds the key (trimmed, lower case) | report-only |
| coachName | No | report-only |
| raisePositionName | No: the rule reads which position (fixed per roster); the fast core holds the raised slot and Nurgle's Rot | report-only; agrees with row 32 |
| teamName | No | report-only |
| hireName | No: the rule removes the double-hired star or staff; the fast records hold the removal | report-only; agrees with row 35 |
| dedicatedFans | The rule compares each roll with Team::dedicated_fans (fixed per game); the fast core holds the rolls and the winner, so the modifiers are report text | held-equivalent (winner held); agrees with row 33 |

No row is a SUSPECTED DEFECT. Every state_gaps row is carried for reports by RecCarry, and every
model_view_needs row is fixed roster data the model view already has.

## Not settled

- Closed: the state_gaps.tsv and model_view_needs.tsv cross-check (section above). The recorder carry in
  `ffb-fast-bridge/src/reports.rs` was read only as far as each tsv row names its RecCarry field.
- Closed: skill order (section "Skill order"). Not audited: the agent-side loops (`legal_actions`, agent
  code), which are not rules, and `marking/marker_generator.rs:29-40` (client markers).
- Closed (01-01, read in convert.rs): the Game fields outside the task list are all held, each read
  by `position_of` into the position: folded_blitz_target :589 (compared :2095), active_shadowers
  :621-624 (a count per player), last_defender_id :646, stalling :650, home/away_additional_assists
  :651-652, kicking_swarmers :774, active_leaders :784, zapped_players :1198-1242 (refused above
  ZAP_HELD; a drive end with zaps not held is flagged :859).
- Found by certificate m39 (t_bncrush), not by this survey: `stalledTeams` was carried in RecCarry but
  dropped at every re-entry of the fast game; fixed by seeding the carry from the engine's
  `throwAtStallingPlayer` reports before the entry (runner.rs, `reports::stalled_teams`). The other
  RecCarry fields are reviewed in CERTIFICATION.md (m39).
