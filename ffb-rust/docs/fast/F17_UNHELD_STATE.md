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
| Player temporaries order | prayer/skill grants | Order matters where the engine iterates skills in order (free jump skills) | `convert.rs:1895-1897` jump_code (engine order code), `convert.rs:1330` temp_code returns None (refuse) for unknown temporaries | held-equivalent (already encoded/refused) |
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

## Not settled

- `docs/fast/state_gaps.tsv` and the recorder carry in `ffb-fast-bridge/src/reports.rs` were not
  cross-checked against this table.
- The Game field list was swept by name (`ffb-model/src/model/game.rs:22-315`); fields not in the task list
  (home/away_additional_assists, stalling, active_shadowers/leaders, kicking_swarmers, zapped_players,
  folded_blitz_target, last_defender_id) were not traced here.
- Temporaries order is covered only as far as jump_code/temp_code encode it; other ordered skill loops were
  not audited.
