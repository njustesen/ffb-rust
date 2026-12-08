# FFB Java to Rust 1:1 Translation Tracker

<!-- Generated from the Java sources and the Rust tree. Regenerate: python -I scripts/gen_translation_tracker.py -->

Every Java class in ffb-common, ffb-server and ffb-client-logic (`ffb-java/ffb/`) against the Rust file
that holds its port, located on disk. A row can only say `~`/`✓` when that file exists.

## Legend

- `○` no Rust file found
- `~` Rust file exists (not marked done by hand)
- `✓` Rust file exists and was marked 1:1 by hand (kept across regenerations)
- `—` not translated by design: Java's JSON plumbing (`ffb/json/`, serde replaces it), or
  "replaced by" a named Rust item that does the class's job (`REPLACED_BY` in the generator)
- A `○` row may name the backlog item that owns it in the Driver column
- **Driver** (step files only): `live` = dispatched by `step/driver.rs`; `dead twin` = an edition copy
  the engine never runs (the driver serves that edition from a shared step)

Not listed, not translated by design: `ffb-ai` (MCTS, simulation, strategy; user decision 2026-12-02,
its parity harness stays Java), `ffb-client` (the Swing GUI, which runs unchanged on the Rust server),
`ffb-tools`, `ffb-resources`. A row says a file exists, not that it is complete or connected: see
`docs/FINISH_BACKLOG.md` §R4 (dead twins, stubs) and §R5 (server features not yet connected).

## Summary

| Metric | Count |
|--------|-------|
| Rust file found, done (✓) | 2099 |
| Rust file found (~) | 439 |
| No Rust file (○) | 137 |
| Not translated (—) | 274 |
| Step files: live / dead twin | 351 / 0 |

---

## Module: ffb-common

### bb2016/ (1 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `bb2016/SeriousInjury.java` | `ffb-model` | `src/bb2016/serious_injury.rs` | ✓ |  |

### bb2020/ (2 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `bb2020/InjuryDescription.java` | `ffb-model` | `src/bb2020/injury_description.rs` | ✓ |  |
| `bb2020/SeriousInjury.java` | `ffb-model` | `src/bb2020/serious_injury.rs` | ✓ |  |

### bb2025/ (1 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `bb2025/SeriousInjury.java` | `ffb-model` | `src/bb2025/serious_injury.rs` | ✓ |  |

### dialog/ (70 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `dialog/DialogApothecaryChoiceParameter.java` | `ffb-model` | `src/dialog/dialog_apothecary_choice_parameter.rs` | ✓ |  |
| `dialog/DialogArgueTheCallParameter.java` | `ffb-model` | `src/dialog/dialog_argue_the_call_parameter.rs` | ✓ |  |
| `dialog/DialogBlockRollParameter.java` | `ffb-model` | `src/dialog/dialog_block_roll_parameter.rs` | ✓ |  |
| `dialog/DialogBlockRollPartialReRollParameter.java` | `ffb-model` | `src/dialog/dialog_block_roll_partial_re_roll_parameter.rs` | ✓ |  |
| `dialog/DialogBlockRollPropertiesParameter.java` | `ffb-model` | `src/dialog/dialog_block_roll_properties_parameter.rs` | ✓ |  |
| `dialog/DialogBloodlustActionParameter.java` | `ffb-model` | `src/dialog/dialog_bloodlust_action_parameter.rs` | ✓ |  |
| `dialog/DialogBriberyAndCorruptionParameter.java` | `ffb-model` | `src/dialog/dialog_bribery_and_corruption_parameter.rs` | ✓ |  |
| `dialog/DialogBribesParameter.java` | `ffb-model` | `src/dialog/dialog_bribes_parameter.rs` | ✓ |  |
| `dialog/DialogBuyCardsAndInducementsParameter.java` | `ffb-model` | `src/dialog/dialog_buy_cards_and_inducements_parameter.rs` | ✓ |  |
| `dialog/DialogBuyCardsParameter.java` | `ffb-model` | `src/dialog/dialog_buy_cards_parameter.rs` | ✓ |  |
| `dialog/DialogBuyInducementsParameter.java` | `ffb-model` | `src/dialog/dialog_buy_inducements_parameter.rs` | ✓ |  |
| `dialog/DialogBuyPrayersAndInducementsParameter.java` | `ffb-model` | `src/dialog/dialog_buy_prayers_and_inducements_parameter.rs` | ✓ |  |
| `dialog/DialogCoinChoiceParameter.java` | `ffb-model` | `src/dialog/dialog_coin_choice_parameter.rs` | ✓ |  |
| `dialog/DialogConcedeGameParameter.java` | `ffb-model` | `src/dialog/dialog_concede_game_parameter.rs` | ✓ |  |
| `dialog/DialogConfirmEndActionParameter.java` | `ffb-model` | `src/dialog/dialog_confirm_end_action_parameter.rs` | ✓ |  |
| `dialog/DialogDefenderActionParameter.java` | `ffb-model` | `src/dialog/dialog_defender_action_parameter.rs` | ✓ |  |
| `dialog/DialogFollowupChoiceParameter.java` | `ffb-model` | `src/dialog/dialog_followup_choice_parameter.rs` | ✓ |  |
| `dialog/DialogGameStatisticsParameter.java` | `ffb-model` | `src/dialog/dialog_game_statistics_parameter.rs` | ✓ |  |
| `dialog/DialogId.java` | `ffb-model` | `src/dialog/dialog_id.rs` | ✓ |  |
| `dialog/DialogInformationOkayParameter.java` | `ffb-model` | `src/dialog/dialog_information_okay_parameter.rs` | ✓ |  |
| `dialog/DialogInterceptionParameter.java` | `ffb-model` | `src/dialog/dialog_interception_parameter.rs` | ✓ |  |
| `dialog/DialogInvalidSolidDefenceParameter.java` | `ffb-model` | `src/dialog/dialog_invalid_solid_defence_parameter.rs` | ✓ |  |
| `dialog/DialogJoinParameter.java` | `ffb-model` | `src/dialog/dialog_join_parameter.rs` | ✓ |  |
| `dialog/DialogJourneymenParameter.java` | `ffb-model` | `src/dialog/dialog_journeymen_parameter.rs` | ✓ |  |
| `dialog/DialogKickOffResultParameter.java` | `ffb-model` | `src/dialog/dialog_kick_off_result_parameter.rs` | ✓ |  |
| `dialog/DialogKickoffReturnParameter.java` | `ffb-model` | `src/dialog/dialog_kickoff_return_parameter.rs` | ✓ |  |
| `dialog/DialogKickSkillParameter.java` | `ffb-model` | `src/dialog/dialog_kick_skill_parameter.rs` | ✓ |  |
| `dialog/DialogOpponentBlockSelectionParameter.java` | `ffb-model` | `src/dialog/dialog_opponent_block_selection_parameter.rs` | ✓ |  |
| `dialog/DialogOpponentBlockSelectionPropertiesParameter.java` | `ffb-model` | `src/dialog/dialog_opponent_block_selection_properties_parameter.rs` | ✓ |  |
| `dialog/DialogParameterFactory.java` | `ffb-model` | `src/dialog/dialog_parameter_factory.rs` | ✓ |  |
| `dialog/DialogPassBlockParameter.java` | `ffb-model` | `src/dialog/dialog_pass_block_parameter.rs` | ✓ |  |
| `dialog/DialogPenaltyShootoutParameter.java` | `ffb-model` | `src/dialog/dialog_penalty_shootout_parameter.rs` | ✓ |  |
| `dialog/DialogPettyCashParameter.java` | `ffb-model` | `src/dialog/dialog_petty_cash_parameter.rs` | ✓ |  |
| `dialog/DialogPickUpChoiceParameter.java` | `ffb-model` | `src/dialog/dialog_pick_up_choice_parameter.rs` | ✓ |  |
| `dialog/DialogPileDriverParameter.java` | `ffb-model` | `src/dialog/dialog_pile_driver_parameter.rs` | ✓ |  |
| `dialog/DialogPilingOnParameter.java` | `ffb-model` | `src/dialog/dialog_piling_on_parameter.rs` | ✓ |  |
| `dialog/DialogPlayerChoiceParameter.java` | `ffb-model` | `src/dialog/dialog_player_choice_parameter.rs` | ✓ |  |
| `dialog/DialogPuntToCrowdParameter.java` | `ffb-model` | `src/dialog/dialog_punt_to_crowd_parameter.rs` | ✓ |  |
| `dialog/DialogReceiveChoiceParameter.java` | `ffb-model` | `src/dialog/dialog_receive_choice_parameter.rs` | ✓ |  |
| `dialog/DialogReRollBlockForTargetsParameter.java` | `ffb-model` | `src/dialog/dialog_re_roll_block_for_targets_parameter.rs` | ✓ |  |
| `dialog/DialogReRollBlockForTargetsPropertiesParameter.java` | `ffb-model` | `src/dialog/dialog_re_roll_block_for_targets_properties_parameter.rs` | ✓ |  |
| `dialog/DialogReRollForTargetsParameter.java` | `ffb-model` | `src/dialog/dialog_re_roll_for_targets_parameter.rs` | ✓ |  |
| `dialog/DialogReRollParameter.java` | `ffb-model` | `src/dialog/dialog_re_roll_parameter.rs` | ✓ |  |
| `dialog/DialogReRollPropertiesParameter.java` | `ffb-model` | `src/dialog/dialog_re_roll_properties_parameter.rs` | ✓ |  |
| `dialog/DialogReRollRegenerationMultipleParameter.java` | `ffb-model` | `src/dialog/dialog_re_roll_regeneration_multiple_parameter.rs` | ✓ |  |
| `dialog/DialogSelectBlitzTargetParameter.java` | `ffb-model` | `src/dialog/dialog_select_blitz_target_parameter.rs` | ✓ |  |
| `dialog/DialogSelectGazeTargetParameter.java` | `ffb-model` | `src/dialog/dialog_select_gaze_target_parameter.rs` | ✓ |  |
| `dialog/DialogSelectKeywordParameter.java` | `ffb-model` | `src/dialog/dialog_select_keyword_parameter.rs` | ✓ |  |
| `dialog/DialogSelectPositionParameter.java` | `ffb-model` | `src/dialog/dialog_select_position_parameter.rs` | ✓ |  |
| `dialog/DialogSelectSkillParameter.java` | `ffb-model` | `src/dialog/dialog_select_skill_parameter.rs` | ✓ |  |
| `dialog/DialogSelectWeatherParameter.java` | `ffb-model` | `src/dialog/dialog_select_weather_parameter.rs` | ✓ |  |
| `dialog/DialogSetupErrorParameter.java` | `ffb-model` | `src/dialog/dialog_setup_error_parameter.rs` | ✓ |  |
| `dialog/DialogSkillUseParameter.java` | `ffb-model` | `src/dialog/dialog_skill_use_parameter.rs` | ✓ |  |
| `dialog/DialogStartGameParameter.java` | `ffb-model` | `src/dialog/dialog_start_game_parameter.rs` | ✓ |  |
| `dialog/DialogSwarmingErrorParameter.java` | `ffb-model` | `src/dialog/dialog_swarming_error_parameter.rs` | ✓ |  |
| `dialog/DialogSwarmingPlayersParameter.java` | `ffb-model` | `src/dialog/dialog_swarming_players_parameter.rs` | ✓ |  |
| `dialog/DialogTeamSetupParameter.java` | `ffb-model` | `src/dialog/dialog_team_setup_parameter.rs` | ✓ |  |
| `dialog/DialogTouchbackParameter.java` | `ffb-model` | `src/dialog/dialog_touchback_parameter.rs` | ✓ |  |
| `dialog/DialogUseApothecariesParameter.java` | `ffb-model` | `src/dialog/dialog_use_apothecaries_parameter.rs` | ✓ |  |
| `dialog/DialogUseApothecaryParameter.java` | `ffb-model` | `src/dialog/dialog_use_apothecary_parameter.rs` | ✓ |  |
| `dialog/DialogUseChainsawParameter.java` | `ffb-model` | `src/dialog/dialog_use_chainsaw_parameter.rs` | ✓ |  |
| `dialog/DialogUseIgorParameter.java` | `ffb-model` | `src/dialog/dialog_use_igor_parameter.rs` | ✓ |  |
| `dialog/DialogUseIgorsParameter.java` | `ffb-model` | `src/dialog/dialog_use_igors_parameter.rs` | ✓ |  |
| `dialog/DialogUseInducementParameter.java` | `ffb-model` | `src/dialog/dialog_use_inducement_parameter.rs` | ✓ |  |
| `dialog/DialogUseMortuaryAssistantParameter.java` | `ffb-model` | `src/dialog/dialog_use_mortuary_assistant_parameter.rs` | ✓ |  |
| `dialog/DialogUseMortuaryAssistantsParameter.java` | `ffb-model` | `src/dialog/dialog_use_mortuary_assistants_parameter.rs` | ✓ |  |
| `dialog/DialogWinningsReRollParameter.java` | `ffb-model` | `src/dialog/dialog_winnings_re_roll_parameter.rs` | ✓ |  |
| `dialog/DialogWithoutParameter.java` | `ffb-model` | `src/dialog/dialog_without_parameter.rs` | ✓ |  |
| `dialog/DialogWizardSpellParameter.java` | `ffb-model` | `src/dialog/dialog_wizard_spell_parameter.rs` | ✓ |  |
| `dialog/UtilDialogParameter.java` | `ffb-model` | `src/dialog/util_dialog_parameter.rs` | ✓ |  |

### factory/ (69 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `factory/AnimationTypeFactory.java` | `—` | `replaced by AnimationType::for_name (ffb-model model/animation_type.rs)` | — |  |
| `factory/ApothecaryModeFactory.java` | `—` | `replaced by ApothecaryMode::from_name (ffb-model enums/apothecary.rs)` | — |  |
| `factory/ApothecaryStatusFactory.java` | `—` | `replaced by ApothecaryStatus::from_name (ffb-model enums/apothecary.rs)` | — |  |
| `factory/ArmorModifierFactory.java` | `ffb-mechanics` | `src/modifiers/armor_modifier_factory.rs` | ✓ |  |
| `factory/ArmorModifiers.java` | `ffb-mechanics` | `src/modifiers/armor_modifiers.rs` | ✓ |  |
| `factory/BlockResultFactory.java` | `ffb-model` | `src/factory/block_result_factory.rs` | ✓ |  |
| `factory/CardEffectFactory.java` | `—` | `replaced by CardEffect::from_name (ffb-model enums/card.rs)` | — |  |
| `factory/CardFactory.java` | `ffb-model` | `src/factory/card_factory.rs` | ✓ |  |
| `factory/CardTypeFactory.java` | `ffb-model` | `src/factory/card_type_factory.rs` | ✓ |  |
| `factory/CatchModifierFactory.java` | `ffb-mechanics` | `src/modifiers/catch_modifier_factory.rs` | ✓ |  |
| `factory/CatchScatterThrowInModeFactory.java` | `—` | `replaced by CatchScatterThrowInMode::for_name (ffb-model model/catch_scatter_throw_in_mode.rs)` | — |  |
| `factory/ClientModeFactory.java` | `ffb-model` | `src/factory/client_mode_factory.rs` | ✓ |  |
| `factory/ClientStateIdFactory.java` | `—` | `replaced by ClientStateId::from_name (ffb-model enums/client.rs)` | — |  |
| `factory/ConcedeGameStatusFactory.java` | `—` | `replaced by ConcedeGameStatus::from_name (ffb-model model/concede_game_status.rs)` | — |  |
| `factory/DialogIdFactory.java` | `—` | `replaced by DialogId::for_name (ffb-model dialog/dialog_id.rs)` | — |  |
| `factory/DirectionFactory.java` | `—` | `replaced by Direction::from_name (ffb-model enums/direction.rs)` | — |  |
| `factory/DodgeModifierFactory.java` | `ffb-mechanics` | `src/modifiers/dodge_modifier_factory.rs` | ✓ |  |
| `factory/FoulAssistArmorModifier.java` | `ffb-mechanics` | `src/modifiers/foul_assist_armor_modifier.rs` | ✓ |  |
| `factory/GameOptionFactory.java` | `ffb-model` | `src/factory/game_option_factory.rs` | ✓ |  |
| `factory/GameOptionIdFactory.java` | `ffb-model` | `src/factory/game_option_id_factory.rs` | ✓ |  |
| `factory/GameStatusFactory.java` | `—` | `replaced by GameStatus::from_name (ffb-model enums/game.rs)` | — |  |
| `factory/GazeModifierFactory.java` | `ffb-model` | `src/factory/gaze_modifier_factory.rs` | ○ | R5.1: no name lookup for gaze modifiers |
| `factory/GenerifiedModifierFactory.java` | `ffb-model` | `src/factory/generified_modifier_factory.rs` | ○ | R5.1: base of the modifier factories, no Rust counterpart |
| `factory/IFactorySource.java` | `ffb-model` | `src/factory/i_factory_source.rs` | ✓ |  |
| `factory/ILoggingFacade.java` | `ffb-model` | `src/factory/i_logging_facade.rs` | ✓ |  |
| `factory/INamedObjectFactory.java` | `ffb-model` | `src/factory/i_named_object_factory.rs` | ✓ |  |
| `factory/InducementPhaseFactory.java` | `ffb-model` | `src/factory/inducement_phase_factory.rs` | ○ | R5.1: no InducementPhase name lookup |
| `factory/InducementTypeFactory.java` | `ffb-model` | `src/factory/inducement_type_factory.rs` | ✓ |  |
| `factory/InjuryModifierFactory.java` | `ffb-mechanics` | `src/modifiers/injury_modifier_factory.rs` | ✓ |  |
| `factory/InjuryModifiers.java` | `ffb-mechanics` | `src/modifiers/injury_modifiers.rs` | ✓ |  |
| `factory/InjuryTypeFactory.java` | `ffb-model` | `src/factory/injury_type_factory.rs` | ○ | R5.1: no InjuryType name lookup |
| `factory/InterceptionModifierFactory.java` | `ffb-mechanics` | `src/modifiers/interception_modifier_factory.rs` | ✓ |  |
| `factory/IRollModifierFactory.java` | `ffb-model` | `src/factory/i_roll_modifier_factory.rs` | ✓ |  |
| `factory/JumpModifierFactory.java` | `ffb-mechanics` | `src/modifiers/jump_modifier_factory.rs` | ✓ |  |
| `factory/JumpUpModifierFactory.java` | `ffb-mechanics` | `src/modifiers/jump_up_modifier_factory.rs` | ~ |  |
| `factory/KickoffResultFactory.java` | `—` | `replaced by KickoffResult::from_name (ffb-model enums/kickoff_result.rs)` | — |  |
| `factory/LeaderStateFactory.java` | `—` | `replaced by LeaderState::for_name (ffb-model model/leader_state.rs)` | — |  |
| `factory/MechanicsFactory.java` | `—` | `replaced by mechanic::game_mechanic_for / roll_mechanic_for (ffb-engine mechanic/mod.rs)` | — |  |
| `factory/ModelChangeDataTypeFactory.java` | `—` | `replaced by ModelChangeDataType::for_name (ffb-model enums/model_change.rs)` | — |  |
| `factory/ModelChangeIdFactory.java` | `—` | `replaced by ModelChangeId::for_name (ffb-model enums/model_change.rs)` | — |  |
| `factory/PassingDistanceFactory.java` | `—` | `replaced by PassingDistance::from_name (ffb-model enums/pass.rs)` | — |  |
| `factory/PassModifierFactory.java` | `ffb-mechanics` | `src/modifiers/pass_modifier_factory.rs` | ✓ |  |
| `factory/PassResultFactory.java` | `ffb-model` | `src/factory/pass_result_factory.rs` | ○ | R5.1: no PassResult name lookup |
| `factory/PickupModifierFactory.java` | `ffb-mechanics` | `src/modifiers/pickup_modifier_factory.rs` | ✓ |  |
| `factory/PlayerActionFactory.java` | `—` | `replaced by PlayerAction::from_name (ffb-model enums/player.rs)` | — |  |
| `factory/PlayerChoiceModeFactory.java` | `—` | `replaced by PlayerChoiceMode::for_name (ffb-model model/player_choice_mode.rs)` | — |  |
| `factory/PlayerGenderFactory.java` | `ffb-model` | `src/factory/player_gender_factory.rs` | ✓ |  |
| `factory/PlayerTypeFactory.java` | `ffb-model` | `src/factory/player_type_factory.rs` | ✓ |  |
| `factory/PrayerFactory.java` | `ffb-model` | `src/factory/prayer_factory.rs` | ✓ |  |
| `factory/PushbackModeFactory.java` | `—` | `replaced by PushbackMode::for_name (ffb-model model/pushback_mode.rs)` | — |  |
| `factory/ReportFactory.java` | `ffb-model` | `src/report/report_factory.rs` | ~ |  |
| `factory/ReportIdFactory.java` | `—` | `replaced by ReportId::for_name (ffb-model report/report_id.rs)` | — |  |
| `factory/ReRolledActionFactory.java` | `ffb-model` | `src/factory/re_rolled_action_factory.rs` | ○ | R5.1: ReRolledAction is built from its name (ReRolledAction::new) |
| `factory/ReRollPropertyFactory.java` | `—` | `replaced by ReRollProperty::from_name (ffb-model enums/reroll.rs)` | — |  |
| `factory/ReRollSourceFactory.java` | `ffb-model` | `src/factory/re_roll_source_factory.rs` | ✓ |  |
| `factory/RightStuffModifierFactory.java` | `ffb-mechanics` | `src/modifiers/right_stuff_modifier_factory.rs` | ✓ |  |
| `factory/SendToBoxReasonFactory.java` | `—` | `replaced by SendToBoxReason::for_name (ffb-model model/send_to_box_reason.rs)` | — |  |
| `factory/SeriousInjuryFactory.java` | `ffb-model` | `src/factory/serious_injury_factory.rs` | ✓ |  |
| `factory/ServerStatusFactory.java` | `ffb-model` | `src/factory/server_status_factory.rs` | ○ | R5.1: no ServerStatus name lookup |
| `factory/SkillCategoryFactory.java` | `ffb-model` | `src/factory/skill_category_factory.rs` | ✓ |  |
| `factory/SkillFactory.java` | `ffb-model` | `src/factory/skill_factory.rs` | ✓ |  |
| `factory/SkillPropertiesFactory.java` | `ffb-model` | `src/factory/skill_properties_factory.rs` | ○ | R5.1: no skill-property name lookup |
| `factory/SkillUseFactory.java` | `—` | `replaced by SkillUse::for_name (ffb-model model/skill_use.rs)` | — |  |
| `factory/SoundIdFactory.java` | `ffb-model` | `src/factory/sound_id_factory.rs` | ✓ |  |
| `factory/SpecialEffectFactory.java` | `—` | `replaced by SpecialEffect::for_name (ffb-model model/special_effect.rs)` | — |  |
| `factory/TeamStatusFactory.java` | `—` | `replaced by TeamStatus::from_name / from_id (ffb-model enums/team.rs)` | — |  |
| `factory/TemporaryStatModifierFactory.java` | `ffb-model` | `src/factory/temporary_stat_modifier_factory.rs` | ○ | R5.1: no TemporaryStatModifier name lookup |
| `factory/TurnModeFactory.java` | `—` | `replaced by TurnMode::for_name (ffb-model model/turn_mode.rs)` | — |  |
| `factory/WeatherFactory.java` | `ffb-model` | `src/factory/weather_factory.rs` | ✓ |  |

### factory/application/ (1 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `factory/application/NetCommandIdFactory.java` | `—` | `replaced by NetCommandId::from_name (ffb-model enums/net.rs)` | — |  |

### factory/bb2016/ (3 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `factory/bb2016/ArmorModifiers.java` | `ffb-mechanics` | `src/modifiers/bb2016/armor_modifiers.rs` | ✓ |  |
| `factory/bb2016/InjuryModifiers.java` | `ffb-mechanics` | `src/modifiers/bb2016/injury_modifiers.rs` | ✓ |  |
| `factory/bb2016/JumpModifierFactory.java` | `ffb-mechanics` | `src/modifiers/jump_modifier_factory.rs` | ~ |  |

### factory/bb2020/ (3 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `factory/bb2020/ArmorModifiers.java` | `ffb-mechanics` | `src/modifiers/bb2020/armor_modifiers.rs` | ✓ |  |
| `factory/bb2020/InjuryModifiers.java` | `ffb-mechanics` | `src/modifiers/bb2020/injury_modifiers.rs` | ✓ |  |
| `factory/bb2020/PrayerFactory.java` | `ffb-model` | `src/factory/bb2020/prayer_factory.rs` | ✓ |  |

### factory/bb2025/ (3 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `factory/bb2025/ArmorModifiers.java` | `ffb-mechanics` | `src/modifiers/bb2025/armor_modifiers.rs` | ✓ |  |
| `factory/bb2025/InjuryModifiers.java` | `ffb-mechanics` | `src/modifiers/bb2025/injury_modifiers.rs` | ✓ |  |
| `factory/bb2025/PrayerFactory.java` | `ffb-model` | `src/factory/bb2025/prayer_factory.rs` | ✓ |  |

### factory/common/ (1 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `factory/common/GoForItModifierFactory.java` | `ffb-mechanics` | `src/modifiers/go_for_it_modifier_factory.rs` | ✓ |  |

### factory/mixed/ (2 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `factory/mixed/CasualtyModifierFactory.java` | `ffb-mechanics` | `src/modifiers/casualty_modifier_factory.rs` | ✓ |  |
| `factory/mixed/JumpModifierFactory.java` | `ffb-mechanics` | `src/modifiers/jump_modifier_factory.rs` | ✓ |  |

### inducement/ (16 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `inducement/BriberyAndCorruptionAction.java` | `ffb-model` | `src/inducement/bribery_and_corruption_action.rs` | ✓ |  |
| `inducement/Card.java` | `ffb-model` | `src/inducement/card.rs` | ✓ |  |
| `inducement/CardChoice.java` | `ffb-model` | `src/inducement/card_choice.rs` | ✓ |  |
| `inducement/CardChoices.java` | `ffb-model` | `src/inducement/card_choices.rs` | ✓ |  |
| `inducement/CardHandlerKey.java` | `ffb-model` | `src/inducement/card_handler_key.rs` | ✓ |  |
| `inducement/CardReport.java` | `ffb-model` | `src/inducement/card_report.rs` | ✓ |  |
| `inducement/Cards.java` | `ffb-model` | `src/inducement/cards.rs` | ✓ |  |
| `inducement/CardType.java` | `ffb-model` | `src/inducement/card_type.rs` | ✓ |  |
| `inducement/EnhancementProvider.java` | `ffb-model` | `src/inducement/enhancement_provider.rs` | ✓ |  |
| `inducement/Inducement.java` | `ffb-model` | `src/inducement/inducement.rs` | ✓ |  |
| `inducement/InducementCollection.java` | `ffb-model` | `src/inducement/inducement_collection.rs` | ✓ |  |
| `inducement/InducementDuration.java` | `—` | `replaced by enum InducementDuration (ffb-model enums/card.rs, all seven variants)` | — |  |
| `inducement/InducementPhase.java` | `ffb-model` | `src/inducement/inducement_phase.rs` | ✓ |  |
| `inducement/InducementType.java` | `ffb-model` | `src/inducement/inducement_type.rs` | ✓ |  |
| `inducement/Prayer.java` | `ffb-model` | `src/inducement/prayer.rs` | ✓ |  |
| `inducement/Usage.java` | `ffb-model` | `src/inducement/usage.rs` | ✓ |  |

### inducement/bb2016/ (4 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `inducement/bb2016/CardHandlerKey.java` | `ffb-model` | `src/inducement/bb2016/card_handler_key.rs` | ✓ |  |
| `inducement/bb2016/Cards.java` | `ffb-model` | `src/inducement/bb2016/cards.rs` | ✓ |  |
| `inducement/bb2016/CardType.java` | `ffb-model` | `src/inducement/bb2016/card_type.rs` | ✓ |  |
| `inducement/bb2016/InducementCollection.java` | `ffb-model` | `src/inducement/bb2016/inducement_collection.rs` | ✓ |  |

### inducement/bb2020/ (6 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `inducement/bb2020/CardHandlerKey.java` | `ffb-model` | `src/inducement/bb2020/card_handler_key.rs` | ✓ |  |
| `inducement/bb2020/Cards.java` | `ffb-model` | `src/inducement/bb2020/cards.rs` | ✓ |  |
| `inducement/bb2020/CardType.java` | `ffb-model` | `src/inducement/bb2020/card_type.rs` | ✓ |  |
| `inducement/bb2020/InducementCollection.java` | `ffb-model` | `src/inducement/bb2020/inducement_collection.rs` | ✓ |  |
| `inducement/bb2020/Prayer.java` | `ffb-model` | `src/inducement/bb2020/prayer.rs` | ✓ |  |
| `inducement/bb2020/Prayers.java` | `ffb-model` | `src/inducement/bb2020/prayers.rs` | ✓ |  |

### inducement/bb2025/ (3 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `inducement/bb2025/InducementCollection.java` | `ffb-model` | `src/inducement/bb2025/inducement_collection.rs` | ✓ |  |
| `inducement/bb2025/Prayer.java` | `ffb-model` | `src/inducement/bb2025/prayer.rs` | ✓ |  |
| `inducement/bb2025/Prayers.java` | `ffb-model` | `src/inducement/bb2025/prayers.rs` | ✓ |  |

### injury/ (48 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `injury/BallAndChain.java` | `ffb-model` | `src/injury/ball_and_chain.rs` | ✓ |  |
| `injury/Bitten.java` | `ffb-model` | `src/injury/bitten.rs` | ✓ |  |
| `injury/Block.java` | `ffb-model` | `src/injury/block.rs` | ✓ |  |
| `injury/BlockProne.java` | `ffb-model` | `src/injury/block_prone.rs` | ✓ |  |
| `injury/BlockProneForSpp.java` | `ffb-model` | `src/injury/block_prone_for_spp.rs` | ✓ |  |
| `injury/BlockStunned.java` | `ffb-model` | `src/injury/block_stunned.rs` | ✓ |  |
| `injury/BlockStunnedForSpp.java` | `ffb-model` | `src/injury/block_stunned_for_spp.rs` | ✓ |  |
| `injury/Bomb.java` | `ffb-model` | `src/injury/bomb.rs` | ✓ |  |
| `injury/BombForSpp.java` | `ffb-model` | `src/injury/bomb_for_spp.rs` | ✓ |  |
| `injury/BreatheFire.java` | `ffb-model` | `src/injury/breathe_fire.rs` | ✓ |  |
| `injury/BreatheFireForSpp.java` | `ffb-model` | `src/injury/breathe_fire_for_spp.rs` | ✓ |  |
| `injury/Chainsaw.java` | `ffb-model` | `src/injury/chainsaw.rs` | ✓ |  |
| `injury/ChainsawForSpp.java` | `ffb-model` | `src/injury/chainsaw_for_spp.rs` | ✓ |  |
| `injury/CrowdPush.java` | `ffb-model` | `src/injury/crowd_push.rs` | ✓ |  |
| `injury/CrowdPushForSpp.java` | `ffb-model` | `src/injury/crowd_push_for_spp.rs` | ✓ |  |
| `injury/DropDodge.java` | `ffb-model` | `src/injury/drop_dodge.rs` | ✓ |  |
| `injury/DropDodgeForSpp.java` | `ffb-model` | `src/injury/drop_dodge_for_spp.rs` | ✓ |  |
| `injury/DropGFI.java` | `ffb-model` | `src/injury/drop_gfi.rs` | ✓ |  |
| `injury/DropJump.java` | `ffb-model` | `src/injury/drop_jump.rs` | ✓ |  |
| `injury/EatPlayer.java` | `ffb-model` | `src/injury/eat_player.rs` | ✓ |  |
| `injury/Fireball.java` | `ffb-model` | `src/injury/fireball.rs` | ✓ |  |
| `injury/Foul.java` | `ffb-model` | `src/injury/foul.rs` | ✓ |  |
| `injury/FoulForSpp.java` | `ffb-model` | `src/injury/foul_for_spp.rs` | ✓ |  |
| `injury/FoulForSppWithChainsaw.java` | `ffb-model` | `src/injury/foul_for_spp_with_chainsaw.rs` | ✓ |  |
| `injury/FoulWithChainsaw.java` | `ffb-model` | `src/injury/foul_with_chainsaw.rs` | ✓ |  |
| `injury/InjuryType.java` | `ffb-model` | `src/injury/injury_type.rs` | ✓ |  |
| `injury/KegHit.java` | `ffb-model` | `src/injury/keg_hit.rs` | ✓ |  |
| `injury/KTMCrowd.java` | `ffb-model` | `src/injury/ktm_crowd.rs` | ✓ |  |
| `injury/KTMFumbleApoKoInjury.java` | `ffb-model` | `src/injury/ktm_fumble_apo_ko_injury.rs` | ✓ |  |
| `injury/KTMFumbleInjury.java` | `ffb-model` | `src/injury/ktm_fumble_injury.rs` | ✓ |  |
| `injury/KTMInjury.java` | `ffb-model` | `src/injury/ktm_injury.rs` | ✓ |  |
| `injury/Lightning.java` | `ffb-model` | `src/injury/lightning.rs` | ✓ |  |
| `injury/PilingOnArmour.java` | `ffb-model` | `src/injury/piling_on_armour.rs` | ✓ |  |
| `injury/PilingOnInjury.java` | `ffb-model` | `src/injury/piling_on_injury.rs` | ✓ |  |
| `injury/PilingOnKnockedOut.java` | `ffb-model` | `src/injury/piling_on_knocked_out.rs` | ✓ |  |
| `injury/ProjectileVomit.java` | `ffb-model` | `src/injury/projectile_vomit.rs` | ✓ |  |
| `injury/QuickBite.java` | `ffb-model` | `src/injury/quick_bite.rs` | ✓ |  |
| `injury/Sabotaged.java` | `ffb-model` | `src/injury/sabotaged.rs` | ✓ |  |
| `injury/Saboteur.java` | `ffb-model` | `src/injury/saboteur.rs` | ✓ |  |
| `injury/Stab.java` | `ffb-model` | `src/injury/stab.rs` | ✓ |  |
| `injury/StabForSpp.java` | `ffb-model` | `src/injury/stab_for_spp.rs` | ✓ |  |
| `injury/ThenIStartedBlastin.java` | `ffb-model` | `src/injury/then_i_started_blastin.rs` | ✓ |  |
| `injury/ThrowARock.java` | `ffb-model` | `src/injury/throw_a_rock.rs` | ✓ |  |
| `injury/TrapDoorFall.java` | `ffb-model` | `src/injury/trap_door_fall.rs` | ✓ |  |
| `injury/TrapDoorFallForSpp.java` | `ffb-model` | `src/injury/trap_door_fall_for_spp.rs` | ✓ |  |
| `injury/TTMHitPlayer.java` | `ffb-model` | `src/injury/ttm_hit_player.rs` | ✓ |  |
| `injury/TTMHitPlayerForSpp.java` | `ffb-model` | `src/injury/ttm_hit_player_for_spp.rs` | ✓ |  |
| `injury/TTMLanding.java` | `ffb-model` | `src/injury/ttm_landing.rs` | ✓ |  |

### injury/context/ (4 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `injury/context/IInjuryContextModification.java` | `ffb-model` | `src/injury/context/i_injury_context_modification.rs` | ✓ |  |
| `injury/context/InjuryContext.java` | `ffb-model` | `src/injury/context/injury_context.rs` | ✓ |  |
| `injury/context/InjuryModification.java` | `ffb-model` | `src/injury/context/injury_modification.rs` | ✓ |  |
| `injury/context/ModifiedInjuryContext.java` | `ffb-model` | `src/injury/context/modified_injury_context.rs` | ✓ |  |

### json/ (35 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `json/IJsonOption.java` | `—` | `—` | — |  |
| `json/IJsonReadable.java` | `—` | `—` | — |  |
| `json/IJsonSerializable.java` | `—` | `—` | — |  |
| `json/IJsonWriteable.java` | `—` | `—` | — |  |
| `json/JsonAbstractOption.java` | `—` | `—` | — |  |
| `json/JsonArrayOption.java` | `—` | `—` | — |  |
| `json/JsonBooleanArrayOption.java` | `—` | `—` | — |  |
| `json/JsonBooleanMapOption.java` | `—` | `—` | — |  |
| `json/JsonBooleanOption.java` | `—` | `—` | — |  |
| `json/JsonDateOption.java` | `—` | `—` | — |  |
| `json/JsonEnumWithNameOption.java` | `—` | `—` | — |  |
| `json/JsonFieldCoordinateArrayOption.java` | `—` | `—` | — |  |
| `json/JsonFieldCoordinateMapOption.java` | `—` | `—` | — |  |
| `json/JsonFieldCoordinateOption.java` | `—` | `—` | — |  |
| `json/JsonIntArrayOption.java` | `—` | `—` | — |  |
| `json/JsonIntegerListMapOption.java` | `—` | `—` | — |  |
| `json/JsonIntegerMapOption.java` | `—` | `—` | — |  |
| `json/JsonIntOption.java` | `—` | `—` | — |  |
| `json/JsonLegacySkillValuesOption.java` | `—` | `—` | — |  |
| `json/JsonLongOption.java` | `—` | `—` | — |  |
| `json/JsonObjectOption.java` | `—` | `—` | — |  |
| `json/JsonPlayerStateOption.java` | `—` | `—` | — |  |
| `json/JsonSkillPropertiesMapOption.java` | `—` | `—` | — |  |
| `json/JsonSkillValuesMapOption.java` | `—` | `—` | — |  |
| `json/JsonSkillWithValuesMapOption.java` | `—` | `—` | — |  |
| `json/JsonStringArrayOption.java` | `—` | `—` | — |  |
| `json/JsonStringListMapOption.java` | `—` | `—` | — |  |
| `json/JsonStringMapListOption.java` | `—` | `—` | — |  |
| `json/JsonStringMapOption.java` | `—` | `—` | — |  |
| `json/JsonStringOption.java` | `—` | `—` | — |  |
| `json/JsonTemporaryModifiersMapOption.java` | `—` | `—` | — |  |
| `json/JsonValueOption.java` | `—` | `—` | — |  |
| `json/LZString.java` | `—` | `—` | — |  |
| `json/MissingKeyException.java` | `—` | `—` | — |  |
| `json/UtilJson.java` | `—` | `—` | — |  |

### kickoff/ (2 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `kickoff/KickoffResult.java` | `ffb-model` | `src/kickoff/kickoff_result.rs` | ✓ |  |
| `kickoff/KickoffResultMapping.java` | `ffb-model` | `src/kickoff/kickoff_result_mapping.rs` | ✓ |  |

### kickoff/bb2016/ (2 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `kickoff/bb2016/KickoffResult.java` | `ffb-model` | `src/kickoff/bb2016/kickoff_result.rs` | ✓ |  |
| `kickoff/bb2016/KickoffResultMapping.java` | `ffb-model` | `src/kickoff/bb2016/kickoff_result_mapping.rs` | ✓ |  |

### kickoff/bb2020/ (2 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `kickoff/bb2020/KickoffResult.java` | `ffb-model` | `src/kickoff/bb2020/kickoff_result.rs` | ✓ |  |
| `kickoff/bb2020/KickoffResultMapping.java` | `ffb-model` | `src/kickoff/bb2020/kickoff_result_mapping.rs` | ✓ |  |

### kickoff/bb2025/ (2 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `kickoff/bb2025/KickoffResult.java` | `ffb-model` | `src/kickoff/bb2025/kickoff_result.rs` | ✓ |  |
| `kickoff/bb2025/KickoffResultMapping.java` | `ffb-model` | `src/kickoff/bb2025/kickoff_result_mapping.rs` | ✓ |  |

### marking/ (4 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `marking/FieldMarker.java` | `ffb-model` | `src/marking/field_marker.rs` | ✓ |  |
| `marking/PlayerMarker.java` | `ffb-model` | `src/marking/player_marker.rs` | ✓ |  |
| `marking/SortMode.java` | `ffb-model` | `src/marking/sort_mode.rs` | ✓ |  |
| `marking/TransientPlayerMarker.java` | `ffb-model` | `src/marking/transient_player_marker.rs` | ✓ |  |

### mechanics/ (16 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `mechanics/AgilityMechanic.java` | `ffb-mechanics` | `src/agility_mechanic.rs` | ✓ |  |
| `mechanics/ApothecaryMechanic.java` | `ffb-mechanics` | `src/apothecary_mechanic.rs` | ✓ |  |
| `mechanics/GameMechanic.java` | `ffb-mechanics` | `src/game_mechanic.rs` | ✓ |  |
| `mechanics/InjuryMechanic.java` | `ffb-mechanics` | `src/injury_mechanic.rs` | ✓ |  |
| `mechanics/JumpMechanic.java` | `ffb-mechanics` | `src/jump_mechanic.rs` | ✓ |  |
| `mechanics/Mechanic.java` | `ffb-mechanics` | `src/mechanic.rs` | ✓ |  |
| `mechanics/OnTheBallMechanic.java` | `ffb-mechanics` | `src/on_the_ball_mechanic.rs` | ✓ |  |
| `mechanics/PassMechanic.java` | `ffb-mechanics` | `src/pass_mechanic.rs` | ✓ |  |
| `mechanics/PassResult.java` | `ffb-mechanics` | `src/pass_result.rs` | ✓ |  |
| `mechanics/SkillMechanic.java` | `ffb-mechanics` | `src/skill_mechanic.rs` | ✓ |  |
| `mechanics/SppMechanic.java` | `ffb-mechanics` | `src/spp_mechanic.rs` | ✓ |  |
| `mechanics/StatsDrawingModifier.java` | `ffb-mechanics` | `src/stats_drawing_modifier.rs` | ✓ |  |
| `mechanics/StatsMechanic.java` | `ffb-mechanics` | `src/stats_mechanic.rs` | ✓ |  |
| `mechanics/ThrowInMechanic.java` | `ffb-mechanics` | `src/throw_in_mechanic.rs` | ✓ |  |
| `mechanics/TtmMechanic.java` | `ffb-mechanics` | `src/ttm_mechanic.rs` | ✓ |  |
| `mechanics/Wording.java` | `ffb-mechanics` | `src/wording.rs` | ✓ |  |

### mechanics/bb2016/ (12 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `mechanics/bb2016/AgilityMechanic.java` | `ffb-mechanics` | `src/bb2016/agility_mechanic.rs` | ✓ |  |
| `mechanics/bb2016/ApothecaryMechanic.java` | `ffb-mechanics` | `src/bb2016/apothecary_mechanic.rs` | ✓ |  |
| `mechanics/bb2016/GameMechanic.java` | `ffb-mechanics` | `src/bb2016/game_mechanic.rs` | ✓ |  |
| `mechanics/bb2016/InjuryMechanic.java` | `ffb-mechanics` | `src/bb2016/injury_mechanic.rs` | ✓ |  |
| `mechanics/bb2016/JumpMechanic.java` | `ffb-mechanics` | `src/bb2016/jump_mechanic.rs` | ✓ |  |
| `mechanics/bb2016/OnTheBallMechanic.java` | `ffb-mechanics` | `src/bb2016/on_the_ball_mechanic.rs` | ✓ |  |
| `mechanics/bb2016/PassMechanic.java` | `ffb-mechanics` | `src/bb2016/pass_mechanic.rs` | ✓ |  |
| `mechanics/bb2016/SkillMechanic.java` | `ffb-mechanics` | `src/bb2016/skill_mechanic.rs` | ✓ |  |
| `mechanics/bb2016/SppMechanic.java` | `ffb-mechanics` | `src/bb2016/spp_mechanic.rs` | ✓ |  |
| `mechanics/bb2016/StatsMechanic.java` | `ffb-mechanics` | `src/bb2016/stats_mechanic.rs` | ✓ |  |
| `mechanics/bb2016/ThrowInMechanic.java` | `ffb-mechanics` | `src/bb2016/throw_in_mechanic.rs` | ✓ |  |
| `mechanics/bb2016/TtmMechanic.java` | `ffb-mechanics` | `src/bb2016/ttm_mechanic.rs` | ✓ |  |

### mechanics/bb2020/ (10 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `mechanics/bb2020/AgilityMechanic.java` | `ffb-mechanics` | `src/bb2020/agility_mechanic.rs` | ✓ |  |
| `mechanics/bb2020/ApothecaryMechanic.java` | `ffb-mechanics` | `src/bb2020/apothecary_mechanic.rs` | ✓ |  |
| `mechanics/bb2020/GameMechanic.java` | `ffb-mechanics` | `src/bb2020/game_mechanic.rs` | ✓ |  |
| `mechanics/bb2020/InjuryMechanic.java` | `ffb-mechanics` | `src/bb2020/injury_mechanic.rs` | ✓ |  |
| `mechanics/bb2020/JumpMechanic.java` | `ffb-mechanics` | `src/bb2020/jump_mechanic.rs` | ✓ |  |
| `mechanics/bb2020/PassMechanic.java` | `ffb-mechanics` | `src/bb2020/pass_mechanic.rs` | ✓ |  |
| `mechanics/bb2020/SkillMechanic.java` | `ffb-mechanics` | `src/bb2020/skill_mechanic.rs` | ✓ |  |
| `mechanics/bb2020/SppMechanic.java` | `ffb-mechanics` | `src/bb2020/spp_mechanic.rs` | ✓ |  |
| `mechanics/bb2020/ThrowInMechanic.java` | `ffb-mechanics` | `src/bb2020/throw_in_mechanic.rs` | ✓ |  |
| `mechanics/bb2020/TtmMechanic.java` | `ffb-mechanics` | `src/bb2020/ttm_mechanic.rs` | ✓ |  |

### mechanics/bb2025/ (10 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `mechanics/bb2025/AgilityMechanic.java` | `ffb-mechanics` | `src/bb2025/agility_mechanic.rs` | ✓ |  |
| `mechanics/bb2025/ApothecaryMechanic.java` | `ffb-mechanics` | `src/bb2025/apothecary_mechanic.rs` | ✓ |  |
| `mechanics/bb2025/GameMechanic.java` | `ffb-mechanics` | `src/bb2025/game_mechanic.rs` | ✓ |  |
| `mechanics/bb2025/InjuryMechanic.java` | `ffb-mechanics` | `src/bb2025/injury_mechanic.rs` | ✓ |  |
| `mechanics/bb2025/JumpMechanic.java` | `ffb-mechanics` | `src/bb2025/jump_mechanic.rs` | ✓ |  |
| `mechanics/bb2025/PassMechanic.java` | `ffb-mechanics` | `src/bb2025/pass_mechanic.rs` | ✓ |  |
| `mechanics/bb2025/SkillMechanic.java` | `ffb-mechanics` | `src/bb2025/skill_mechanic.rs` | ✓ |  |
| `mechanics/bb2025/SppMechanic.java` | `ffb-mechanics` | `src/bb2025/spp_mechanic.rs` | ✓ |  |
| `mechanics/bb2025/ThrowInMechanic.java` | `ffb-mechanics` | `src/bb2025/throw_in_mechanic.rs` | ✓ |  |
| `mechanics/bb2025/TtmMechanic.java` | `ffb-mechanics` | `src/bb2025/ttm_mechanic.rs` | ✓ |  |

### mechanics/mixed/ (2 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `mechanics/mixed/OnTheBallMechanic.java` | `ffb-mechanics` | `src/mixed/on_the_ball_mechanic.rs` | ✓ |  |
| `mechanics/mixed/StatsMechanic.java` | `ffb-mechanics` | `src/mixed/stats_mechanic.rs` | ✓ |  |

### model/ (37 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `model/ActingPlayer.java` | `ffb-model` | `src/model/acting_player.rs` | ✓ |  |
| `model/Animation.java` | `ffb-model` | `src/model/animation.rs` | ✓ |  |
| `model/AnimationType.java` | `ffb-model` | `src/model/animation_type.rs` | ✓ |  |
| `model/BlitzTurnState.java` | `ffb-model` | `src/model/blitz_turn_state.rs` | ✓ |  |
| `model/BlockKind.java` | `ffb-model` | `src/model/block_kind.rs` | ✓ |  |
| `model/BlockRoll.java` | `ffb-model` | `src/model/block_roll.rs` | ✓ |  |
| `model/BlockRollProperties.java` | `ffb-model` | `src/model/block_roll_properties.rs` | ✓ |  |
| `model/BlockTarget.java` | `ffb-model` | `src/model/block_target.rs` | ✓ |  |
| `model/EnhancementRegistry.java` | `ffb-model` | `src/model/enhancement_registry.rs` | ✓ |  |
| `model/FieldModel.java` | `ffb-model` | `src/model/field_model.rs` | ✓ |  |
| `model/Game.java` | `ffb-model` | `src/model/game.rs` | ✓ |  |
| `model/GameOptions.java` | `ffb-model` | `src/model/game_options.rs` | ✓ |  |
| `model/GameResult.java` | `ffb-model` | `src/model/game_result.rs` | ✓ |  |
| `model/GameRules.java` | `ffb-model` | `src/model/game_rules.rs` | ✓ |  |
| `model/InducementSet.java` | `ffb-model` | `src/model/inducement_set.rs` | ✓ |  |
| `model/InjuryTypeConstants.java` | `ffb-model` | `src/model/injury_type_constants.rs` | ✓ |  |
| `model/ISkillBehaviour.java` | `ffb-model` | `src/model/i_skill_behaviour.rs` | ○ | R4.3: Rust dispatches behaviours through skill_behaviour/dispatch.rs, no common interface |
| `model/Keyword.java` | `ffb-model` | `src/model/keyword.rs` | ✓ |  |
| `model/KickTeamMateRange.java` | `ffb-model` | `src/model/kick_team_mate_range.rs` | ✓ |  |
| `model/Player.java` | `ffb-model` | `src/model/player.rs` | ✓ |  |
| `model/PlayerModifier.java` | `ffb-model` | `src/model/player_modifier.rs` | ✓ |  |
| `model/PlayerResult.java` | `ffb-model` | `src/model/player_result.rs` | ✓ |  |
| `model/PlayerStats.java` | `ffb-model` | `src/model/player_stats.rs` | ✓ |  |
| `model/PlayerStatus.java` | `ffb-model` | `src/model/player_status.rs` | ✓ |  |
| `model/Position.java` | `ffb-model` | `src/model/position.rs` | ✓ |  |
| `model/Roster.java` | `ffb-model` | `src/model/roster.rs` | ✓ |  |
| `model/RosterPlayer.java` | `ffb-model` | `src/model/roster_player.rs` | ✓ |  |
| `model/RosterPosition.java` | `ffb-model` | `src/model/roster_position.rs` | ✓ |  |
| `model/RosterSkeleton.java` | `ffb-model` | `src/model/roster_skeleton.rs` | ✓ |  |
| `model/SpecialRule.java` | `ffb-model` | `src/model/special_rule.rs` | ✓ |  |
| `model/TargetSelectionState.java` | `ffb-model` | `src/model/target_selection_state.rs` | ✓ |  |
| `model/Team.java` | `ffb-model` | `src/model/team.rs` | ✓ |  |
| `model/TeamResult.java` | `ffb-model` | `src/model/team_result.rs` | ✓ |  |
| `model/TeamSkeleton.java` | `ffb-model` | `src/model/team_skeleton.rs` | ✓ |  |
| `model/TurnData.java` | `ffb-model` | `src/model/turn_data.rs` | ✓ |  |
| `model/ZappedPlayer.java` | `ffb-model` | `src/model/zapped_player.rs` | ✓ |  |
| `model/ZappedPosition.java` | `ffb-model` | `src/model/zapped_position.rs` | ✓ |  |

### model/change/ (7 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `model/change/IModelChangeObserver.java` | `ffb-model` | `src/model/change/i_model_change_observer.rs` | ✓ |  |
| `model/change/ModelChange.java` | `ffb-model` | `src/model/change/model_change.rs` | ✓ |  |
| `model/change/ModelChangeDataType.java` | `ffb-model` | `src/model/change/model_change_data_type.rs` | ✓ |  |
| `model/change/ModelChangeId.java` | `ffb-model` | `src/model/change/model_change_id.rs` | ✓ |  |
| `model/change/ModelChangeList.java` | `ffb-model` | `src/model/change/model_change_list.rs` | ✓ |  |
| `model/change/ModelChangeObservable.java` | `ffb-model` | `src/model/change/model_change_observable.rs` | ✓ |  |
| `model/change/ModelChangeProcessor.java` | `ffb-model` | `src/model/change/model_change_processor.rs` | ✓ |  |

### model/property/ (5 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `model/property/CancelSkillProperty.java` | `ffb-model` | `src/model/property/cancel_skill_property.rs` | ✓ |  |
| `model/property/ISkillProperty.java` | `ffb-model` | `src/model/property/i_skill_property.rs` | ✓ |  |
| `model/property/NamedProperties.java` | `ffb-model` | `src/model/property/named_properties.rs` | ✓ |  |
| `model/property/NamedProperty.java` | `ffb-model` | `src/model/property/named_property.rs` | ✓ |  |
| `model/property/PassingProperty.java` | `ffb-model` | `src/model/property/passing_property.rs` | ✓ |  |

### model/sketch/ (2 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `model/sketch/Sketch.java` | `ffb-model` | `src/model/sketch/sketch.rs` | ✓ |  |
| `model/sketch/SketchState.java` | `ffb-model` | `src/model/sketch/sketch_state.rs` | ✓ |  |

### model/skill/ (8 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `model/skill/AnimosityValueEvaluator.java` | `ffb-model` | `src/model/skill/animosity_value_evaluator.rs` | ✓ |  |
| `model/skill/DeclareCondition.java` | `ffb-model` | `src/model/skill/declare_condition.rs` | ✓ |  |
| `model/skill/Skill.java` | `ffb-model` | `src/model/skill/skill.rs` | ✓ |  |
| `model/skill/SkillClassWithValue.java` | `ffb-model` | `src/model/skill/skill_class_with_value.rs` | ✓ |  |
| `model/skill/SkillDisplayInfo.java` | `ffb-model` | `src/model/skill/skill_display_info.rs` | ✓ |  |
| `model/skill/SkillUsageType.java` | `ffb-model` | `src/model/skill/skill_usage_type.rs` | ✓ |  |
| `model/skill/SkillValueEvaluator.java` | `ffb-model` | `src/model/skill/skill_value_evaluator.rs` | ✓ |  |
| `model/skill/SkillWithValue.java` | `ffb-model` | `src/model/skill/skill_with_value.rs` | ✓ |  |

### model/stadium/ (2 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `model/stadium/OnPitchEnhancement.java` | `ffb-model` | `src/model/stadium/on_pitch_enhancement.rs` | ✓ |  |
| `model/stadium/TrapDoor.java` | `ffb-model` | `src/model/stadium/trap_door.rs` | ✓ |  |

### modifiers/ (59 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `modifiers/ArmorModifier.java` | `ffb-mechanics` | `src/modifiers/armor_modifier.rs` | ✓ |  |
| `modifiers/ArmorModifierContext.java` | `ffb-mechanics` | `src/modifiers/armor_modifier_context.rs` | ✓ |  |
| `modifiers/CatchContext.java` | `ffb-mechanics` | `src/modifiers/catch_context.rs` | ✓ |  |
| `modifiers/CatchModifier.java` | `ffb-mechanics` | `src/modifiers/catch_modifier.rs` | ✓ |  |
| `modifiers/CatchModifierCollection.java` | `ffb-mechanics` | `src/modifiers/catch_modifier_collection.rs` | ✓ |  |
| `modifiers/DodgeContext.java` | `ffb-mechanics` | `src/modifiers/dodge_context.rs` | ✓ |  |
| `modifiers/DodgeModifier.java` | `ffb-mechanics` | `src/modifiers/dodge_modifier.rs` | ✓ |  |
| `modifiers/DodgeModifierCollection.java` | `ffb-mechanics` | `src/modifiers/dodge_modifier_collection.rs` | ✓ |  |
| `modifiers/GazeModifier.java` | `ffb-mechanics` | `src/modifiers/gaze_modifier.rs` | ✓ |  |
| `modifiers/GazeModifierCollection.java` | `ffb-mechanics` | `src/modifiers/gaze_modifier_collection.rs` | ✓ |  |
| `modifiers/GazeModifierContext.java` | `ffb-mechanics` | `src/modifiers/gaze_modifier_context.rs` | ✓ |  |
| `modifiers/GoForItContext.java` | `ffb-mechanics` | `src/modifiers/go_for_it_context.rs` | ✓ |  |
| `modifiers/GoForItModifier.java` | `ffb-mechanics` | `src/modifiers/go_for_it_modifier.rs` | ✓ |  |
| `modifiers/GoForItModifierCollection.java` | `ffb-mechanics` | `src/modifiers/go_for_it_modifier_collection.rs` | ✓ |  |
| `modifiers/InjuryModifier.java` | `ffb-mechanics` | `src/modifiers/injury_modifier.rs` | ✓ |  |
| `modifiers/InjuryModifierContext.java` | `ffb-mechanics` | `src/modifiers/injury_modifier_context.rs` | ✓ |  |
| `modifiers/InterceptionContext.java` | `ffb-mechanics` | `src/modifiers/interception_context.rs` | ✓ |  |
| `modifiers/InterceptionModifier.java` | `ffb-mechanics` | `src/modifiers/interception_modifier.rs` | ✓ |  |
| `modifiers/InterceptionModifierCollection.java` | `ffb-mechanics` | `src/modifiers/interception_modifier_collection.rs` | ✓ |  |
| `modifiers/IRegistrationAwareModifier.java` | `ffb-mechanics` | `src/modifiers/i_registration_aware_modifier.rs` | ✓ |  |
| `modifiers/JumpContext.java` | `ffb-mechanics` | `src/modifiers/jump_context.rs` | ✓ |  |
| `modifiers/JumpModifier.java` | `ffb-mechanics` | `src/modifiers/jump_modifier.rs` | ✓ |  |
| `modifiers/JumpModifierCollection.java` | `ffb-mechanics` | `src/modifiers/jump_modifier_collection.rs` | ✓ |  |
| `modifiers/JumpUpContext.java` | `ffb-mechanics` | `src/modifiers/jump_up_context.rs` | ✓ |  |
| `modifiers/JumpUpModifier.java` | `ffb-mechanics` | `src/modifiers/jump_up_modifier.rs` | ✓ |  |
| `modifiers/JumpUpModifierCollection.java` | `ffb-mechanics` | `src/modifiers/jump_up_modifier_collection.rs` | ✓ |  |
| `modifiers/ModifierAggregator.java` | `ffb-mechanics` | `src/modifiers/modifier_aggregator.rs` | ✓ |  |
| `modifiers/ModifierCollection.java` | `ffb-mechanics` | `src/modifiers/modifier_collection.rs` | ✓ |  |
| `modifiers/ModifierContext.java` | `ffb-mechanics` | `src/modifiers/modifier_context.rs` | ✓ |  |
| `modifiers/ModifierType.java` | `ffb-mechanics` | `src/modifiers/modifier_type.rs` | ✓ |  |
| `modifiers/PassContext.java` | `ffb-mechanics` | `src/modifiers/pass_context.rs` | ✓ |  |
| `modifiers/PassModifier.java` | `ffb-mechanics` | `src/modifiers/pass_modifier.rs` | ✓ |  |
| `modifiers/PassModifierCollection.java` | `ffb-mechanics` | `src/modifiers/pass_modifier_collection.rs` | ✓ |  |
| `modifiers/PickupContext.java` | `ffb-mechanics` | `src/modifiers/pickup_context.rs` | ✓ |  |
| `modifiers/PickupModifier.java` | `ffb-mechanics` | `src/modifiers/pickup_modifier.rs` | ✓ |  |
| `modifiers/PickupModifierCollection.java` | `ffb-mechanics` | `src/modifiers/pickup_modifier_collection.rs` | ✓ |  |
| `modifiers/PlayerStatKey.java` | `ffb-mechanics` | `src/modifiers/player_stat_key.rs` | ✓ |  |
| `modifiers/PlayerStatLimit.java` | `ffb-mechanics` | `src/modifiers/player_stat_limit.rs` | ✓ |  |
| `modifiers/RegistrationAwareModifier.java` | `ffb-mechanics` | `src/modifiers/registration_aware_modifier.rs` | ✓ |  |
| `modifiers/RightStuffContext.java` | `ffb-mechanics` | `src/modifiers/right_stuff_context.rs` | ✓ |  |
| `modifiers/RightStuffModifier.java` | `ffb-mechanics` | `src/modifiers/right_stuff_modifier.rs` | ✓ |  |
| `modifiers/RightStuffModifierCollection.java` | `ffb-mechanics` | `src/modifiers/right_stuff_modifier_collection.rs` | ✓ |  |
| `modifiers/RollModifier.java` | `ffb-mechanics` | `src/modifiers/roll_modifier.rs` | ✓ |  |
| `modifiers/SpecialEffectArmourModifier.java` | `ffb-mechanics` | `src/modifiers/special_effect_armour_modifier.rs` | ✓ |  |
| `modifiers/SpecialEffectInjuryModifier.java` | `ffb-mechanics` | `src/modifiers/special_effect_injury_modifier.rs` | ✓ |  |
| `modifiers/StatBasedRollModifier.java` | `ffb-mechanics` | `src/modifiers/stat_based_roll_modifier.rs` | ✓ |  |
| `modifiers/StatBasedRollModifierFactory.java` | `ffb-mechanics` | `src/modifiers/stat_based_roll_modifier_factory.rs` | ✓ |  |
| `modifiers/StaticArmourModifier.java` | `ffb-mechanics` | `src/modifiers/static_armour_modifier.rs` | ✓ |  |
| `modifiers/StaticInjuryModifier.java` | `ffb-mechanics` | `src/modifiers/static_injury_modifier.rs` | ✓ |  |
| `modifiers/StaticInjuryModifierAttacker.java` | `ffb-mechanics` | `src/modifiers/static_injury_modifier_attacker.rs` | ✓ |  |
| `modifiers/StaticInjuryModifierDefender.java` | `ffb-mechanics` | `src/modifiers/static_injury_modifier_defender.rs` | ✓ |  |
| `modifiers/TemporaryEnhancements.java` | `ffb-mechanics` | `src/modifiers/temporary_enhancements.rs` | ✓ |  |
| `modifiers/TemporaryStatDecrementer.java` | `ffb-mechanics` | `src/modifiers/temporary_stat_decrementer.rs` | ✓ |  |
| `modifiers/TemporaryStatIncrementer.java` | `ffb-mechanics` | `src/modifiers/temporary_stat_incrementer.rs` | ✓ |  |
| `modifiers/TemporaryStatModifier.java` | `ffb-mechanics` | `src/modifiers/temporary_stat_modifier.rs` | ✓ |  |
| `modifiers/VariableArmourModifier.java` | `ffb-mechanics` | `src/modifiers/variable_armour_modifier.rs` | ✓ |  |
| `modifiers/VariableInjuryModifier.java` | `ffb-mechanics` | `src/modifiers/variable_injury_modifier.rs` | ✓ |  |
| `modifiers/VariableInjuryModifierAttacker.java` | `ffb-mechanics` | `src/modifiers/variable_injury_modifier_attacker.rs` | ✓ |  |
| `modifiers/VariableInjuryModifierDefender.java` | `ffb-mechanics` | `src/modifiers/variable_injury_modifier_defender.rs` | ✓ |  |

### modifiers/bb2016/ (8 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `modifiers/bb2016/CatchModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2016/catch_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2016/DodgeModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2016/dodge_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2016/GazeModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2016/gaze_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2016/InterceptionModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2016/interception_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2016/JumpModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2016/jump_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2016/JumpUpModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2016/jump_up_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2016/PassModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2016/pass_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2016/RightStuffModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2016/right_stuff_modifier_collection.rs` | ✓ |  |

### modifiers/bb2020/ (6 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `modifiers/bb2020/CasualtyModifier.java` | `ffb-mechanics` | `src/modifiers/bb2020/casualty_modifier.rs` | ✓ |  |
| `modifiers/bb2020/CasualtyNigglingModifier.java` | `ffb-mechanics` | `src/modifiers/bb2020/casualty_niggling_modifier.rs` | ✓ |  |
| `modifiers/bb2020/CatchModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2020/catch_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2020/GazeModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2020/gaze_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2020/InterceptionModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2020/interception_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2020/RightStuffModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2020/right_stuff_modifier_collection.rs` | ✓ |  |

### modifiers/bb2025/ (4 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `modifiers/bb2025/CatchModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2025/catch_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2025/GoForItModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2025/go_for_it_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2025/InterceptionModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2025/interception_modifier_collection.rs` | ✓ |  |
| `modifiers/bb2025/RightStuffModifierCollection.java` | `ffb-mechanics` | `src/modifiers/bb2025/right_stuff_modifier_collection.rs` | ✓ |  |

### modifiers/mixed/ (5 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `modifiers/mixed/DodgeModifierCollection.java` | `ffb-mechanics` | `src/modifiers/mixed/dodge_modifier_collection.rs` | ✓ |  |
| `modifiers/mixed/GoForItModifierCollection.java` | `ffb-mechanics` | `src/modifiers/mixed/go_for_it_modifier_collection.rs` | ✓ |  |
| `modifiers/mixed/JumpModifierCollection.java` | `ffb-mechanics` | `src/modifiers/mixed/jump_modifier_collection.rs` | ✓ |  |
| `modifiers/mixed/JumpUpModifierCollection.java` | `ffb-mechanics` | `src/modifiers/mixed/jump_up_modifier_collection.rs` | ✓ |  |
| `modifiers/mixed/PassModifierCollection.java` | `ffb-mechanics` | `src/modifiers/mixed/pass_modifier_collection.rs` | ✓ |  |

### net/ (9 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `net/GameCoach.java` | `ffb-protocol` | `src/game_coach.rs` | ✓ |  |
| `net/IConnectionListener.java` | `ffb-protocol` | `src/i_connection_listener.rs` | ✓ |  |
| `net/INetCommandHandler.java` | `ffb-protocol` | `src/i_net_command_handler.rs` | ✓ |  |
| `net/NetCommand.java` | `ffb-protocol` | `src/net_command.rs` | ✓ |  |
| `net/NetCommandFactory.java` | `ffb-protocol` | `src/net_command_factory.rs` | ✓ |  |
| `net/NetCommandId.java` | `ffb-protocol` | `src/net_command_id.rs` | ✓ |  |
| `net/NetCommandLog.java` | `ffb-protocol` | `src/net_command_log.rs` | ✓ |  |
| `net/ServerStatus.java` | `ffb-protocol` | `src/server_status.rs` | ✓ |  |
| `net/SocketChangeRequest.java` | `ffb-protocol` | `src/socket_change_request.rs` | ✓ |  |

### net/commands/ (128 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `net/commands/ClientCommand.java` | `ffb-protocol` | `src/commands/client_command.rs` | ✓ |  |
| `net/commands/ClientCommandActingPlayer.java` | `ffb-protocol` | `src/commands/client_command_acting_player.rs` | ✓ |  |
| `net/commands/ClientCommandAddSketch.java` | `ffb-protocol` | `src/commands/client_command_add_sketch.rs` | ✓ |  |
| `net/commands/ClientCommandApothecaryChoice.java` | `ffb-protocol` | `src/commands/client_command_apothecary_choice.rs` | ✓ |  |
| `net/commands/ClientCommandArgueTheCall.java` | `ffb-protocol` | `src/commands/client_command_argue_the_call.rs` | ✓ |  |
| `net/commands/ClientCommandBlitzMove.java` | `ffb-protocol` | `src/commands/client_command_blitz_move.rs` | ✓ |  |
| `net/commands/ClientCommandBlock.java` | `ffb-protocol` | `src/commands/client_command_block.rs` | ✓ |  |
| `net/commands/ClientCommandBlockChoice.java` | `ffb-protocol` | `src/commands/client_command_block_choice.rs` | ✓ |  |
| `net/commands/ClientCommandBlockOrReRollChoiceForTarget.java` | `ffb-protocol` | `src/commands/client_command_block_or_re_roll_choice_for_target.rs` | ✓ |  |
| `net/commands/ClientCommandBloodlustAction.java` | `ffb-protocol` | `src/commands/client_command_bloodlust_action.rs` | ✓ |  |
| `net/commands/ClientCommandBuyCard.java` | `ffb-protocol` | `src/commands/client_command_buy_card.rs` | ✓ |  |
| `net/commands/ClientCommandBuyInducements.java` | `ffb-protocol` | `src/commands/client_command_buy_inducements.rs` | ✓ |  |
| `net/commands/ClientCommandClearSketches.java` | `ffb-protocol` | `src/commands/client_command_clear_sketches.rs` | ✓ |  |
| `net/commands/ClientCommandCloseSession.java` | `ffb-protocol` | `src/commands/client_command_close_session.rs` | ✓ |  |
| `net/commands/ClientCommandCoinChoice.java` | `ffb-protocol` | `src/commands/client_command_coin_choice.rs` | ✓ |  |
| `net/commands/ClientCommandConcedeGame.java` | `ffb-protocol` | `src/commands/client_command_concede_game.rs` | ✓ |  |
| `net/commands/ClientCommandConfirm.java` | `ffb-protocol` | `src/commands/client_command_confirm.rs` | ✓ |  |
| `net/commands/ClientCommandDebugClientState.java` | `ffb-protocol` | `src/commands/client_command_debug_client_state.rs` | ✓ |  |
| `net/commands/ClientCommandEndTurn.java` | `ffb-protocol` | `src/commands/client_command_end_turn.rs` | ✓ |  |
| `net/commands/ClientCommandFieldCoordinate.java` | `ffb-protocol` | `src/commands/client_command_field_coordinate.rs` | ✓ |  |
| `net/commands/ClientCommandFollowupChoice.java` | `ffb-protocol` | `src/commands/client_command_followup_choice.rs` | ✓ |  |
| `net/commands/ClientCommandFoul.java` | `ffb-protocol` | `src/commands/client_command_foul.rs` | ✓ |  |
| `net/commands/ClientCommandGaze.java` | `ffb-protocol` | `src/commands/client_command_gaze.rs` | ✓ |  |
| `net/commands/ClientCommandHandOver.java` | `ffb-protocol` | `src/commands/client_command_hand_over.rs` | ✓ |  |
| `net/commands/ClientCommandIllegalProcedure.java` | `ffb-protocol` | `src/commands/client_command_illegal_procedure.rs` | ✓ |  |
| `net/commands/ClientCommandInterceptorChoice.java` | `ffb-protocol` | `src/commands/client_command_interceptor_choice.rs` | ✓ |  |
| `net/commands/ClientCommandJoin.java` | `ffb-protocol` | `src/commands/client_command_join.rs` | ✓ |  |
| `net/commands/ClientCommandJoinReplay.java` | `ffb-protocol` | `src/commands/client_command_join_replay.rs` | ✓ |  |
| `net/commands/ClientCommandJourneymen.java` | `ffb-protocol` | `src/commands/client_command_journeymen.rs` | ✓ |  |
| `net/commands/ClientCommandKeywordSelection.java` | `ffb-protocol` | `src/commands/client_command_keyword_selection.rs` | ✓ |  |
| `net/commands/ClientCommandKickoff.java` | `ffb-protocol` | `src/commands/client_command_kickoff.rs` | ✓ |  |
| `net/commands/ClientCommandKickOffResultChoice.java` | `ffb-protocol` | `src/commands/client_command_kick_off_result_choice.rs` | ✓ |  |
| `net/commands/ClientCommandKickTeamMate.java` | `ffb-protocol` | `src/commands/client_command_kick_team_mate.rs` | ✓ |  |
| `net/commands/ClientCommandLoadAutomaticPlayerMarkings.java` | `ffb-protocol` | `src/commands/client_command_load_automatic_player_markings.rs` | ✓ |  |
| `net/commands/ClientCommandMove.java` | `ffb-protocol` | `src/commands/client_command_move.rs` | ✓ |  |
| `net/commands/ClientCommandPass.java` | `ffb-protocol` | `src/commands/client_command_pass.rs` | ✓ |  |
| `net/commands/ClientCommandPasswordChallenge.java` | `ffb-protocol` | `src/commands/client_command_password_challenge.rs` | ✓ |  |
| `net/commands/ClientCommandPettyCash.java` | `ffb-protocol` | `src/commands/client_command_petty_cash.rs` | ✓ |  |
| `net/commands/ClientCommandPickUpChoice.java` | `ffb-protocol` | `src/commands/client_command_pick_up_choice.rs` | ✓ |  |
| `net/commands/ClientCommandPileDriver.java` | `ffb-protocol` | `src/commands/client_command_pile_driver.rs` | ✓ |  |
| `net/commands/ClientCommandPing.java` | `ffb-protocol` | `src/commands/client_command_ping.rs` | ✓ |  |
| `net/commands/ClientCommandPlayerChoice.java` | `ffb-protocol` | `src/commands/client_command_player_choice.rs` | ✓ |  |
| `net/commands/ClientCommandPositionSelection.java` | `ffb-protocol` | `src/commands/client_command_position_selection.rs` | ✓ |  |
| `net/commands/ClientCommandPuntToCrowd.java` | `ffb-protocol` | `src/commands/client_command_punt_to_crowd.rs` | ✓ |  |
| `net/commands/ClientCommandPushback.java` | `ffb-protocol` | `src/commands/client_command_pushback.rs` | ✓ |  |
| `net/commands/ClientCommandReceiveChoice.java` | `ffb-protocol` | `src/commands/client_command_receive_choice.rs` | ✓ |  |
| `net/commands/ClientCommandRemoveSketches.java` | `ffb-protocol` | `src/commands/client_command_remove_sketches.rs` | ✓ |  |
| `net/commands/ClientCommandReplay.java` | `ffb-protocol` | `src/commands/client_command_replay.rs` | ✓ |  |
| `net/commands/ClientCommandReplayStatus.java` | `ffb-protocol` | `src/commands/client_command_replay_status.rs` | ✓ |  |
| `net/commands/ClientCommandRequestVersion.java` | `ffb-protocol` | `src/commands/client_command_request_version.rs` | ✓ |  |
| `net/commands/ClientCommandSelectCardToBuy.java` | `ffb-protocol` | `src/commands/client_command_select_card_to_buy.rs` | ✓ |  |
| `net/commands/ClientCommandSelectWeather.java` | `ffb-protocol` | `src/commands/client_command_select_weather.rs` | ✓ |  |
| `net/commands/ClientCommandSetBlockTargetSelection.java` | `ffb-protocol` | `src/commands/client_command_set_block_target_selection.rs` | ✓ |  |
| `net/commands/ClientCommandSetMarker.java` | `ffb-protocol` | `src/commands/client_command_set_marker.rs` | ✓ |  |
| `net/commands/ClientCommandSetPreventSketching.java` | `ffb-protocol` | `src/commands/client_command_set_prevent_sketching.rs` | ✓ |  |
| `net/commands/ClientCommandSetupPlayer.java` | `ffb-protocol` | `src/commands/client_command_setup_player.rs` | ✓ |  |
| `net/commands/ClientCommandSketchAddCoordinate.java` | `ffb-protocol` | `src/commands/client_command_sketch_add_coordinate.rs` | ✓ |  |
| `net/commands/ClientCommandSketchSetColor.java` | `ffb-protocol` | `src/commands/client_command_sketch_set_color.rs` | ✓ |  |
| `net/commands/ClientCommandSketchSetLabel.java` | `ffb-protocol` | `src/commands/client_command_sketch_set_label.rs` | ✓ |  |
| `net/commands/ClientCommandSkillSelection.java` | `ffb-protocol` | `src/commands/client_command_skill_selection.rs` | ✓ |  |
| `net/commands/ClientCommandStartGame.java` | `ffb-protocol` | `src/commands/client_command_start_game.rs` | ✓ |  |
| `net/commands/ClientCommandSwoop.java` | `ffb-protocol` | `src/commands/client_command_swoop.rs` | ✓ |  |
| `net/commands/ClientCommandSynchronousMultiBlock.java` | `ffb-protocol` | `src/commands/client_command_synchronous_multi_block.rs` | ✓ |  |
| `net/commands/ClientCommandTalk.java` | `ffb-protocol` | `src/commands/client_command_talk.rs` | ✓ |  |
| `net/commands/ClientCommandTargetSelected.java` | `ffb-protocol` | `src/commands/client_command_target_selected.rs` | ✓ |  |
| `net/commands/ClientCommandTeamSetupDelete.java` | `ffb-protocol` | `src/commands/client_command_team_setup_delete.rs` | ✓ |  |
| `net/commands/ClientCommandTeamSetupLoad.java` | `ffb-protocol` | `src/commands/client_command_team_setup_load.rs` | ✓ |  |
| `net/commands/ClientCommandTeamSetupSave.java` | `ffb-protocol` | `src/commands/client_command_team_setup_save.rs` | ✓ |  |
| `net/commands/ClientCommandThrowKeg.java` | `ffb-protocol` | `src/commands/client_command_throw_keg.rs` | ✓ |  |
| `net/commands/ClientCommandThrowTeamMate.java` | `ffb-protocol` | `src/commands/client_command_throw_team_mate.rs` | ✓ |  |
| `net/commands/ClientCommandTouchback.java` | `ffb-protocol` | `src/commands/client_command_touchback.rs` | ✓ |  |
| `net/commands/ClientCommandTransferReplayControl.java` | `ffb-protocol` | `src/commands/client_command_transfer_replay_control.rs` | ✓ |  |
| `net/commands/ClientCommandUnsetBlockTargetSelection.java` | `ffb-protocol` | `src/commands/client_command_unset_block_target_selection.rs` | ✓ |  |
| `net/commands/ClientCommandUpdatePlayerMarkings.java` | `ffb-protocol` | `src/commands/client_command_update_player_markings.rs` | ✓ |  |
| `net/commands/ClientCommandUseApothecaries.java` | `ffb-protocol` | `src/commands/client_command_use_apothecaries.rs` | ✓ |  |
| `net/commands/ClientCommandUseApothecary.java` | `ffb-protocol` | `src/commands/client_command_use_apothecary.rs` | ✓ |  |
| `net/commands/ClientCommandUseBrawler.java` | `ffb-protocol` | `src/commands/client_command_use_brawler.rs` | ✓ |  |
| `net/commands/ClientCommandUseChainsaw.java` | `ffb-protocol` | `src/commands/client_command_use_chainsaw.rs` | ✓ |  |
| `net/commands/ClientCommandUseConsummateReRollForBlock.java` | `ffb-protocol` | `src/commands/client_command_use_consummate_re_roll_for_block.rs` | ✓ |  |
| `net/commands/ClientCommandUseFumblerooskie.java` | `ffb-protocol` | `src/commands/client_command_use_fumblerooskie.rs` | ✓ |  |
| `net/commands/ClientCommandUseHatred.java` | `ffb-protocol` | `src/commands/client_command_use_hatred.rs` | ✓ |  |
| `net/commands/ClientCommandUseIgors.java` | `ffb-protocol` | `src/commands/client_command_use_igors.rs` | ✓ |  |
| `net/commands/ClientCommandUseInducement.java` | `ffb-protocol` | `src/commands/client_command_use_inducement.rs` | ✓ |  |
| `net/commands/ClientCommandUseMultiBlockDiceReRoll.java` | `ffb-protocol` | `src/commands/client_command_use_multi_block_dice_re_roll.rs` | ✓ |  |
| `net/commands/ClientCommandUseProReRollForBlock.java` | `ffb-protocol` | `src/commands/client_command_use_pro_re_roll_for_block.rs` | ✓ |  |
| `net/commands/ClientCommandUseReRoll.java` | `ffb-protocol` | `src/commands/client_command_use_re_roll.rs` | ✓ |  |
| `net/commands/ClientCommandUseReRollForTarget.java` | `ffb-protocol` | `src/commands/client_command_use_re_roll_for_target.rs` | ✓ |  |
| `net/commands/ClientCommandUserSettings.java` | `ffb-protocol` | `src/commands/client_command_user_settings.rs` | ✓ |  |
| `net/commands/ClientCommandUseSingleBlockDieReRoll.java` | `ffb-protocol` | `src/commands/client_command_use_single_block_die_re_roll.rs` | ✓ |  |
| `net/commands/ClientCommandUseSkill.java` | `ffb-protocol` | `src/commands/client_command_use_skill.rs` | ✓ |  |
| `net/commands/ClientCommandUseTeamMatesWisdom.java` | `ffb-protocol` | `src/commands/client_command_use_team_mates_wisdom.rs` | ✓ |  |
| `net/commands/ClientCommandWizardSpell.java` | `ffb-protocol` | `src/commands/client_command_wizard_spell.rs` | ✓ |  |
| `net/commands/ClientSketchCommand.java` | `ffb-protocol` | `src/commands/client_sketch_command.rs` | ✓ |  |
| `net/commands/ICommandWithActingPlayer.java` | `ffb-protocol` | `src/commands/i_command_with_acting_player.rs` | ✓ |  |
| `net/commands/ServerCommand.java` | `ffb-protocol` | `src/commands/server_command.rs` | ✓ |  |
| `net/commands/ServerCommandAddPlayer.java` | `ffb-protocol` | `src/commands/server_command_add_player.rs` | ✓ |  |
| `net/commands/ServerCommandAddSketches.java` | `ffb-protocol` | `src/commands/server_command_add_sketches.rs` | ✓ |  |
| `net/commands/ServerCommandAdminMessage.java` | `ffb-protocol` | `src/commands/server_command_admin_message.rs` | ✓ |  |
| `net/commands/ServerCommandAutomaticPlayerMarkings.java` | `ffb-protocol` | `src/commands/server_command_automatic_player_markings.rs` | ✓ |  |
| `net/commands/ServerCommandClearSketches.java` | `ffb-protocol` | `src/commands/server_command_clear_sketches.rs` | ✓ |  |
| `net/commands/ServerCommandGameList.java` | `ffb-protocol` | `src/commands/server_command_game_list.rs` | ✓ |  |
| `net/commands/ServerCommandGameState.java` | `ffb-protocol` | `src/commands/server_command_game_state.rs` | ✓ |  |
| `net/commands/ServerCommandGameTime.java` | `ffb-protocol` | `src/commands/server_command_game_time.rs` | ✓ |  |
| `net/commands/ServerCommandJoin.java` | `ffb-protocol` | `src/commands/server_command_join.rs` | ✓ |  |
| `net/commands/ServerCommandLeave.java` | `ffb-protocol` | `src/commands/server_command_leave.rs` | ✓ |  |
| `net/commands/ServerCommandModelSync.java` | `ffb-protocol` | `src/commands/server_command_model_sync.rs` | ✓ |  |
| `net/commands/ServerCommandPasswordChallenge.java` | `ffb-protocol` | `src/commands/server_command_password_challenge.rs` | ✓ |  |
| `net/commands/ServerCommandPong.java` | `ffb-protocol` | `src/commands/server_command_pong.rs` | ✓ |  |
| `net/commands/ServerCommandRemovePlayer.java` | `ffb-protocol` | `src/commands/server_command_remove_player.rs` | ✓ |  |
| `net/commands/ServerCommandRemoveSketches.java` | `ffb-protocol` | `src/commands/server_command_remove_sketches.rs` | ✓ |  |
| `net/commands/ServerCommandReplay.java` | `ffb-protocol` | `src/commands/server_command_replay.rs` | ✓ |  |
| `net/commands/ServerCommandReplayControl.java` | `ffb-protocol` | `src/commands/server_command_replay_control.rs` | ✓ |  |
| `net/commands/ServerCommandReplayStatus.java` | `ffb-protocol` | `src/commands/server_command_replay_status.rs` | ✓ |  |
| `net/commands/ServerCommandSetPreventSketching.java` | `ffb-protocol` | `src/commands/server_command_set_prevent_sketching.rs` | ✓ |  |
| `net/commands/ServerCommandSketchAddCoordinate.java` | `ffb-protocol` | `src/commands/server_command_sketch_add_coordinate.rs` | ✓ |  |
| `net/commands/ServerCommandSketchSetColor.java` | `ffb-protocol` | `src/commands/server_command_sketch_set_color.rs` | ✓ |  |
| `net/commands/ServerCommandSketchSetLabel.java` | `ffb-protocol` | `src/commands/server_command_sketch_set_label.rs` | ✓ |  |
| `net/commands/ServerCommandSound.java` | `ffb-protocol` | `src/commands/server_command_sound.rs` | ✓ |  |
| `net/commands/ServerCommandStatus.java` | `ffb-protocol` | `src/commands/server_command_status.rs` | ✓ |  |
| `net/commands/ServerCommandTalk.java` | `ffb-protocol` | `src/commands/server_command_talk.rs` | ✓ |  |
| `net/commands/ServerCommandTeamList.java` | `ffb-protocol` | `src/commands/server_command_team_list.rs` | ✓ |  |
| `net/commands/ServerCommandTeamSetupList.java` | `ffb-protocol` | `src/commands/server_command_team_setup_list.rs` | ✓ |  |
| `net/commands/ServerCommandUnzapPlayer.java` | `ffb-protocol` | `src/commands/server_command_unzap_player.rs` | ✓ |  |
| `net/commands/ServerCommandUpdateLocalPlayerMarkers.java` | `ffb-protocol` | `src/commands/server_command_update_local_player_markers.rs` | ✓ |  |
| `net/commands/ServerCommandUserSettings.java` | `ffb-protocol` | `src/commands/server_command_user_settings.rs` | ✓ |  |
| `net/commands/ServerCommandVersion.java` | `ffb-protocol` | `src/commands/server_command_version.rs` | ✓ |  |
| `net/commands/ServerCommandZapPlayer.java` | `ffb-protocol` | `src/commands/server_command_zap_player.rs` | ✓ |  |
| `net/commands/UtilNetCommand.java` | `ffb-protocol` | `src/commands/util_net_command.rs` | ✓ |  |

### option/ (7 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `option/GameOptionAbstract.java` | `ffb-model` | `src/option/game_option_abstract.rs` | ✓ |  |
| `option/GameOptionBoolean.java` | `ffb-model` | `src/option/game_option_boolean.rs` | ✓ |  |
| `option/GameOptionId.java` | `ffb-model` | `src/option/game_option_id.rs` | ✓ |  |
| `option/GameOptionInt.java` | `ffb-model` | `src/option/game_option_int.rs` | ✓ |  |
| `option/GameOptionString.java` | `ffb-model` | `src/option/game_option_string.rs` | ✓ |  |
| `option/IGameOption.java` | `ffb-model` | `src/option/i_game_option.rs` | ✓ |  |
| `option/UtilGameOption.java` | `ffb-model` | `src/option/util_game_option.rs` | ✓ |  |

### report/ (70 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `report/IReport.java` | `ffb-model` | `src/report/i_report.rs` | ~ |  |
| `report/NoDiceReport.java` | `ffb-model` | `src/report/no_dice_report.rs` | ~ |  |
| `report/ReportAlwaysHungryRoll.java` | `ffb-model` | `src/report/report_always_hungry_roll.rs` | ~ |  |
| `report/ReportAnimosityRoll.java` | `ffb-model` | `src/report/report_animosity_roll.rs` | ~ |  |
| `report/ReportApothecaryChoice.java` | `ffb-model` | `src/report/report_apothecary_choice.rs` | ~ |  |
| `report/ReportBiteSpectator.java` | `ffb-model` | `src/report/report_bite_spectator.rs` | ~ |  |
| `report/ReportBlock.java` | `ffb-model` | `src/report/report_block.rs` | ~ |  |
| `report/ReportBlockChoice.java` | `ffb-model` | `src/report/report_block_choice.rs` | ~ |  |
| `report/ReportBlockRoll.java` | `ffb-model` | `src/report/report_block_roll.rs` | ~ |  |
| `report/ReportBloodLustRoll.java` | `ffb-model` | `src/report/report_blood_lust_roll.rs` | ~ |  |
| `report/ReportBombExplodesAfterCatch.java` | `ffb-model` | `src/report/report_bomb_explodes_after_catch.rs` | ~ |  |
| `report/ReportBombOutOfBounds.java` | `ffb-model` | `src/report/report_bomb_out_of_bounds.rs` | ~ |  |
| `report/ReportBribesRoll.java` | `ffb-model` | `src/report/report_bribes_roll.rs` | ~ |  |
| `report/ReportCardDeactivated.java` | `ffb-model` | `src/report/report_card_deactivated.rs` | ~ |  |
| `report/ReportCardEffectRoll.java` | `ffb-model` | `src/report/report_card_effect_roll.rs` | ~ |  |
| `report/ReportCatchRoll.java` | `ffb-model` | `src/report/report_catch_roll.rs` | ~ |  |
| `report/ReportChainsawRoll.java` | `ffb-model` | `src/report/report_chainsaw_roll.rs` | ~ |  |
| `report/ReportCoinThrow.java` | `ffb-model` | `src/report/report_coin_throw.rs` | ~ |  |
| `report/ReportConfusionRoll.java` | `ffb-model` | `src/report/report_confusion_roll.rs` | ~ |  |
| `report/ReportDauntlessRoll.java` | `ffb-model` | `src/report/report_dauntless_roll.rs` | ~ |  |
| `report/ReportDefectingPlayers.java` | `ffb-model` | `src/report/report_defecting_players.rs` | ~ |  |
| `report/ReportDoubleHiredStarPlayer.java` | `ffb-model` | `src/report/report_double_hired_star_player.rs` | ~ |  |
| `report/ReportEscapeRoll.java` | `ffb-model` | `src/report/report_escape_roll.rs` | ~ |  |
| `report/ReportFoul.java` | `ffb-model` | `src/report/report_foul.rs` | ~ |  |
| `report/ReportFoulAppearanceRoll.java` | `ffb-model` | `src/report/report_foul_appearance_roll.rs` | ~ |  |
| `report/ReportFumbblResultUpload.java` | `ffb-model` | `src/report/report_fumbbl_result_upload.rs` | ~ |  |
| `report/ReportGameOptions.java` | `ffb-model` | `src/report/report_game_options.rs` | ~ |  |
| `report/ReportGoForItRoll.java` | `ffb-model` | `src/report/report_go_for_it_roll.rs` | ~ |  |
| `report/ReportHandOver.java` | `ffb-model` | `src/report/report_hand_over.rs` | ~ |  |
| `report/ReportId.java` | `ffb-model` | `src/report/report_id.rs` | ~ |  |
| `report/ReportInducement.java` | `ffb-model` | `src/report/report_inducement.rs` | ~ |  |
| `report/ReportInjury.java` | `ffb-model` | `src/report/report_injury.rs` | ~ |  |
| `report/ReportInterceptionRoll.java` | `ffb-model` | `src/report/report_interception_roll.rs` | ~ |  |
| `report/ReportJumpRoll.java` | `ffb-model` | `src/report/report_jump_roll.rs` | ~ |  |
| `report/ReportJumpUpRoll.java` | `ffb-model` | `src/report/report_jump_up_roll.rs` | ~ |  |
| `report/ReportKickoffResult.java` | `ffb-model` | `src/report/report_kickoff_result.rs` | ~ |  |
| `report/ReportKickoffScatter.java` | `ffb-model` | `src/report/report_kickoff_scatter.rs` | ~ |  |
| `report/ReportLeader.java` | `ffb-model` | `src/report/report_leader.rs` | ~ |  |
| `report/ReportList.java` | `ffb-model` | `src/report/report_list.rs` | ~ |  |
| `report/ReportMasterChefRoll.java` | `ffb-model` | `src/report/report_master_chef_roll.rs` | ~ |  |
| `report/ReportMostValuablePlayers.java` | `ffb-model` | `src/report/report_most_valuable_players.rs` | ~ |  |
| `report/ReportPassBlock.java` | `ffb-model` | `src/report/report_pass_block.rs` | ~ |  |
| `report/ReportPassDeviate.java` | `ffb-model` | `src/report/report_pass_deviate.rs` | ~ |  |
| `report/ReportPettyCash.java` | `ffb-model` | `src/report/report_petty_cash.rs` | ~ |  |
| `report/ReportPickupRoll.java` | `ffb-model` | `src/report/report_pickup_roll.rs` | ~ |  |
| `report/ReportPilingOn.java` | `ffb-model` | `src/report/report_piling_on.rs` | ~ |  |
| `report/ReportPlayCard.java` | `ffb-model` | `src/report/report_play_card.rs` | ~ |  |
| `report/ReportPlayerAction.java` | `ffb-model` | `src/report/report_player_action.rs` | ~ |  |
| `report/ReportPushback.java` | `ffb-model` | `src/report/report_pushback.rs` | ~ |  |
| `report/ReportRaiseDead.java` | `ffb-model` | `src/report/report_raise_dead.rs` | ~ |  |
| `report/ReportReceiveChoice.java` | `ffb-model` | `src/report/report_receive_choice.rs` | ~ |  |
| `report/ReportRegenerationRoll.java` | `ffb-model` | `src/report/report_regeneration_roll.rs` | ~ |  |
| `report/ReportReRoll.java` | `ffb-model` | `src/report/report_re_roll.rs` | ~ |  |
| `report/ReportRightStuffRoll.java` | `ffb-model` | `src/report/report_right_stuff_roll.rs` | ~ |  |
| `report/ReportRiotousRookies.java` | `ffb-model` | `src/report/report_riotous_rookies.rs` | ~ |  |
| `report/ReportSafeThrowRoll.java` | `ffb-model` | `src/report/report_safe_throw_roll.rs` | ~ |  |
| `report/ReportScatterBall.java` | `ffb-model` | `src/report/report_scatter_ball.rs` | ~ |  |
| `report/ReportScatterPlayer.java` | `ffb-model` | `src/report/report_scatter_player.rs` | ~ |  |
| `report/ReportSecretWeaponBan.java` | `ffb-model` | `src/report/report_secret_weapon_ban.rs` | ~ |  |
| `report/ReportSkillRoll.java` | `ffb-model` | `src/report/report_skill_roll.rs` | ~ |  |
| `report/ReportSkillUse.java` | `ffb-model` | `src/report/report_skill_use.rs` | ~ |  |
| `report/ReportSpecialEffectRoll.java` | `ffb-model` | `src/report/report_special_effect_roll.rs` | ~ |  |
| `report/ReportStandUpRoll.java` | `ffb-model` | `src/report/report_stand_up_roll.rs` | ~ |  |
| `report/ReportStartHalf.java` | `ffb-model` | `src/report/report_start_half.rs` | ~ |  |
| `report/ReportThrowIn.java` | `ffb-model` | `src/report/report_throw_in.rs` | ~ |  |
| `report/ReportTimeoutEnforced.java` | `ffb-model` | `src/report/report_timeout_enforced.rs` | ~ |  |
| `report/ReportWeather.java` | `ffb-model` | `src/report/report_weather.rs` | ~ |  |
| `report/ReportWeepingDaggerRoll.java` | `ffb-model` | `src/report/report_weeping_dagger_roll.rs` | ~ |  |
| `report/ReportWizardUse.java` | `ffb-model` | `src/report/report_wizard_use.rs` | ~ |  |
| `report/UtilReport.java` | `ffb-model` | `src/report/util_report.rs` | ~ |  |

### report/bb2016/ (24 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `report/bb2016/ReportApothecaryRoll.java` | `ffb-model` | `src/report/bb2016/report_apothecary_roll.rs` | ~ |  |
| `report/bb2016/ReportArgueTheCallRoll.java` | `ffb-model` | `src/report/bb2016/report_argue_the_call_roll.rs` | ~ |  |
| `report/bb2016/ReportCardsBought.java` | `ffb-model` | `src/report/bb2016/report_cards_bought.rs` | ~ |  |
| `report/bb2016/ReportDodgeRoll.java` | `ffb-model` | `src/report/bb2016/report_dodge_roll.rs` | ~ |  |
| `report/bb2016/ReportFanFactorRollPostMatch.java` | `ffb-model` | `src/report/bb2016/report_fan_factor_roll_post_match.rs` | ~ |  |
| `report/bb2016/ReportHypnoticGazeRoll.java` | `ffb-model` | `src/report/bb2016/report_hypnotic_gaze_roll.rs` | ~ |  |
| `report/bb2016/ReportInducementsBought.java` | `ffb-model` | `src/report/bb2016/report_inducements_bought.rs` | ~ |  |
| `report/bb2016/ReportInjury.java` | `ffb-model` | `src/report/bb2016/report_injury.rs` | ~ |  |
| `report/bb2016/ReportKickoffExtraReRoll.java` | `ffb-model` | `src/report/bb2016/report_kickoff_extra_re_roll.rs` | ~ |  |
| `report/bb2016/ReportKickoffPitchInvasion.java` | `ffb-model` | `src/report/bb2016/report_kickoff_pitch_invasion.rs` | ~ |  |
| `report/bb2016/ReportKickoffRiot.java` | `ffb-model` | `src/report/bb2016/report_kickoff_riot.rs` | ~ |  |
| `report/bb2016/ReportKickoffThrowARock.java` | `ffb-model` | `src/report/bb2016/report_kickoff_throw_a_rock.rs` | ~ |  |
| `report/bb2016/ReportKickTeamMateRoll.java` | `ffb-model` | `src/report/bb2016/report_kick_team_mate_roll.rs` | ~ |  |
| `report/bb2016/ReportNervesOfSteel.java` | `ffb-model` | `src/report/bb2016/report_nerves_of_steel.rs` | ~ |  |
| `report/bb2016/ReportNoPlayersToField.java` | `ffb-model` | `src/report/bb2016/report_no_players_to_field.rs` | ~ |  |
| `report/bb2016/ReportPassRoll.java` | `ffb-model` | `src/report/bb2016/report_pass_roll.rs` | ~ |  |
| `report/bb2016/ReportPenaltyShootout.java` | `ffb-model` | `src/report/bb2016/report_penalty_shootout.rs` | ~ |  |
| `report/bb2016/ReportReferee.java` | `ffb-model` | `src/report/bb2016/report_referee.rs` | ~ |  |
| `report/bb2016/ReportSpectators.java` | `ffb-model` | `src/report/bb2016/report_spectators.rs` | ~ |  |
| `report/bb2016/ReportSwoopPlayer.java` | `ffb-model` | `src/report/bb2016/report_swoop_player.rs` | ~ |  |
| `report/bb2016/ReportTentaclesShadowingRoll.java` | `ffb-model` | `src/report/bb2016/report_tentacles_shadowing_roll.rs` | ~ |  |
| `report/bb2016/ReportThrowTeamMateRoll.java` | `ffb-model` | `src/report/bb2016/report_throw_team_mate_roll.rs` | ~ |  |
| `report/bb2016/ReportTurnEnd.java` | `ffb-model` | `src/report/bb2016/report_turn_end.rs` | ~ |  |
| `report/bb2016/ReportWinningsRoll.java` | `ffb-model` | `src/report/bb2016/report_winnings_roll.rs` | ~ |  |

### report/bb2020/ (8 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `report/bb2020/ReportCardsAndInducementsBought.java` | `ffb-model` | `src/report/bb2020/report_cards_and_inducements_bought.rs` | ~ |  |
| `report/bb2020/ReportCheeringFans.java` | `ffb-model` | `src/report/bb2020/report_cheering_fans.rs` | ~ |  |
| `report/bb2020/ReportKickoffOfficiousRef.java` | `ffb-model` | `src/report/bb2020/report_kickoff_officious_ref.rs` | ~ |  |
| `report/bb2020/ReportOfficiousRefRoll.java` | `ffb-model` | `src/report/bb2020/report_officious_ref_roll.rs` | ~ |  |
| `report/bb2020/ReportPrayerRoll.java` | `ffb-model` | `src/report/bb2020/report_prayer_roll.rs` | ~ |  |
| `report/bb2020/ReportSkillUseOtherPlayer.java` | `ffb-model` | `src/report/bb2020/report_skill_use_other_player.rs` | ~ |  |
| `report/bb2020/ReportSwoopPlayer.java` | `ffb-model` | `src/report/bb2020/report_swoop_player.rs` | ~ |  |
| `report/bb2020/ReportTwoForOne.java` | `ffb-model` | `src/report/bb2020/report_two_for_one.rs` | ~ |  |

### report/bb2025/ (20 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `report/bb2025/ReportCheeringFans.java` | `ffb-model` | `src/report/bb2025/report_cheering_fans.rs` | ~ |  |
| `report/bb2025/ReportChompRemoved.java` | `ffb-model` | `src/report/bb2025/report_chomp_removed.rs` | ~ |  |
| `report/bb2025/ReportChompRoll.java` | `ffb-model` | `src/report/bb2025/report_chomp_roll.rs` | ~ |  |
| `report/bb2025/ReportDodgySnackRoll.java` | `ffb-model` | `src/report/bb2025/report_dodgy_snack_roll.rs` | ~ |  |
| `report/bb2025/ReportGettingEvenRoll.java` | `ffb-model` | `src/report/bb2025/report_getting_even_roll.rs` | ~ |  |
| `report/bb2025/ReportKickoffDodgySnack.java` | `ffb-model` | `src/report/bb2025/report_kickoff_dodgy_snack.rs` | ~ |  |
| `report/bb2025/ReportMascotUsed.java` | `ffb-model` | `src/report/bb2025/report_mascot_used.rs` | ~ |  |
| `report/bb2025/ReportPickupRoll.java` | `ffb-model` | `src/report/bb2025/report_pickup_roll.rs` | ~ |  |
| `report/bb2025/ReportPrayerRoll.java` | `ffb-model` | `src/report/bb2025/report_prayer_roll.rs` | ~ |  |
| `report/bb2025/ReportPrayersAndInducementsBought.java` | `ffb-model` | `src/report/bb2025/report_prayers_and_inducements_bought.rs` | ~ |  |
| `report/bb2025/ReportPuntDirection.java` | `ffb-model` | `src/report/bb2025/report_punt_direction.rs` | ~ |  |
| `report/bb2025/ReportPuntDistance.java` | `ffb-model` | `src/report/bb2025/report_punt_distance.rs` | ~ |  |
| `report/bb2025/ReportSaboteurRoll.java` | `ffb-model` | `src/report/bb2025/report_saboteur_roll.rs` | ~ |  |
| `report/bb2025/ReportSteadyFootingRoll.java` | `ffb-model` | `src/report/bb2025/report_steady_footing_roll.rs` | ~ |  |
| `report/bb2025/ReportSwarmingRoll.java` | `ffb-model` | `src/report/bb2025/report_swarming_roll.rs` | ~ |  |
| `report/bb2025/ReportSwoopDirection.java` | `ffb-model` | `src/report/bb2025/report_swoop_direction.rs` | ~ |  |
| `report/bb2025/ReportSwoopPlayer.java` | `ffb-model` | `src/report/bb2025/report_swoop_player.rs` | ~ |  |
| `report/bb2025/ReportTeamCaptainRoll.java` | `ffb-model` | `src/report/bb2025/report_team_captain_roll.rs` | ~ |  |
| `report/bb2025/ReportTeamEvent.java` | `ffb-model` | `src/report/bb2025/report_team_event.rs` | ~ |  |
| `report/bb2025/ReportThrowAtPlayer.java` | `ffb-model` | `src/report/bb2025/report_throw_at_player.rs` | ~ |  |

### report/logcontrol/ (1 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `report/logcontrol/SkipInjuryParts.java` | `ffb-model` | `src/report/skip_injury_parts.rs` | ~ |  |

### report/mixed/ (68 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `report/mixed/ReportAllYouCanEatRoll.java` | `ffb-model` | `src/report/mixed/report_all_you_can_eat_roll.rs` | ~ |  |
| `report/mixed/ReportAnimalSavagery.java` | `ffb-model` | `src/report/mixed/report_animal_savagery.rs` | ~ |  |
| `report/mixed/ReportApothecaryRoll.java` | `ffb-model` | `src/report/mixed/report_apothecary_roll.rs` | ~ |  |
| `report/mixed/ReportArgueTheCallRoll.java` | `ffb-model` | `src/report/mixed/report_argue_the_call_roll.rs` | ~ |  |
| `report/mixed/ReportBalefulHexRoll.java` | `ffb-model` | `src/report/mixed/report_baleful_hex_roll.rs` | ~ |  |
| `report/mixed/ReportBiasedRef.java` | `ffb-model` | `src/report/mixed/report_biased_ref.rs` | ~ |  |
| `report/mixed/ReportBlitzRoll.java` | `ffb-model` | `src/report/mixed/report_blitz_roll.rs` | ~ |  |
| `report/mixed/ReportBlockReRoll.java` | `ffb-model` | `src/report/mixed/report_block_re_roll.rs` | ~ |  |
| `report/mixed/ReportBreatheFire.java` | `ffb-model` | `src/report/mixed/report_breathe_fire.rs` | ~ |  |
| `report/mixed/ReportBriberyAndCorruptionReRoll.java` | `ffb-model` | `src/report/mixed/report_bribery_and_corruption_re_roll.rs` | ~ |  |
| `report/mixed/ReportBrilliantCoachingReRollsLost.java` | `ffb-model` | `src/report/mixed/report_brilliant_coaching_re_rolls_lost.rs` | ~ |  |
| `report/mixed/ReportCatchOfTheDayRoll.java` | `ffb-model` | `src/report/mixed/report_catch_of_the_day_roll.rs` | ~ |  |
| `report/mixed/ReportCloudBurster.java` | `ffb-model` | `src/report/mixed/report_cloud_burster.rs` | ~ |  |
| `report/mixed/ReportDedicatedFans.java` | `ffb-model` | `src/report/mixed/report_dedicated_fans.rs` | ~ |  |
| `report/mixed/ReportDodgeRoll.java` | `ffb-model` | `src/report/mixed/report_dodge_roll.rs` | ~ |  |
| `report/mixed/ReportDoubleHiredStaff.java` | `ffb-model` | `src/report/mixed/report_double_hired_staff.rs` | ~ |  |
| `report/mixed/ReportEvent.java` | `ffb-model` | `src/report/mixed/report_event.rs` | ~ |  |
| `report/mixed/ReportFanFactor.java` | `ffb-model` | `src/report/mixed/report_fan_factor.rs` | ~ |  |
| `report/mixed/ReportFreePettyCash.java` | `ffb-model` | `src/report/mixed/report_free_petty_cash.rs` | ~ |  |
| `report/mixed/ReportFumblerooskie.java` | `ffb-model` | `src/report/mixed/report_fumblerooskie.rs` | ~ |  |
| `report/mixed/ReportHitAndRun.java` | `ffb-model` | `src/report/mixed/report_hit_and_run.rs` | ~ |  |
| `report/mixed/ReportHypnoticGazeRoll.java` | `ffb-model` | `src/report/mixed/report_hypnotic_gaze_roll.rs` | ~ |  |
| `report/mixed/ReportIndomitable.java` | `ffb-model` | `src/report/mixed/report_indomitable.rs` | ~ |  |
| `report/mixed/ReportInjury.java` | `ffb-model` | `src/report/mixed/report_injury.rs` | ~ |  |
| `report/mixed/ReportKickoffExtraReRoll.java` | `ffb-model` | `src/report/mixed/report_kickoff_extra_re_roll.rs` | ~ |  |
| `report/mixed/ReportKickoffPitchInvasion.java` | `ffb-model` | `src/report/mixed/report_kickoff_pitch_invasion.rs` | ~ |  |
| `report/mixed/ReportKickoffSequenceActivationsCount.java` | `ffb-model` | `src/report/mixed/report_kickoff_sequence_activations_count.rs` | ~ |  |
| `report/mixed/ReportKickoffSequenceActivationsExhausted.java` | `ffb-model` | `src/report/mixed/report_kickoff_sequence_activations_exhausted.rs` | ~ |  |
| `report/mixed/ReportKickoffTimeout.java` | `ffb-model` | `src/report/mixed/report_kickoff_timeout.rs` | ~ |  |
| `report/mixed/ReportKickTeamMateFumble.java` | `ffb-model` | `src/report/mixed/report_kick_team_mate_fumble.rs` | ~ |  |
| `report/mixed/ReportLookIntoMyEyesRoll.java` | `ffb-model` | `src/report/mixed/report_look_into_my_eyes_roll.rs` | ~ |  |
| `report/mixed/ReportModifiedDodgeResultSuccessful.java` | `ffb-model` | `src/report/mixed/report_modified_dodge_result_successful.rs` | ~ |  |
| `report/mixed/ReportModifiedPassResult.java` | `ffb-model` | `src/report/mixed/report_modified_pass_result.rs` | ~ |  |
| `report/mixed/ReportNervesOfSteel.java` | `ffb-model` | `src/report/mixed/report_nerves_of_steel.rs` | ~ |  |
| `report/mixed/ReportOldPro.java` | `ffb-model` | `src/report/mixed/report_old_pro.rs` | ~ |  |
| `report/mixed/ReportPassRoll.java` | `ffb-model` | `src/report/mixed/report_pass_roll.rs` | ~ |  |
| `report/mixed/ReportPenaltyShootout.java` | `ffb-model` | `src/report/mixed/report_penalty_shootout.rs` | ~ |  |
| `report/mixed/ReportPickMeUp.java` | `ffb-model` | `src/report/mixed/report_pick_me_up.rs` | ~ |  |
| `report/mixed/ReportPickupRoll.java` | `ffb-model` | `src/report/mixed/report_pickup_roll.rs` | ~ |  |
| `report/mixed/ReportPlaceBallDirection.java` | `ffb-model` | `src/report/mixed/report_place_ball_direction.rs` | ~ |  |
| `report/mixed/ReportPlayerEvent.java` | `ffb-model` | `src/report/mixed/report_player_event.rs` | ~ |  |
| `report/mixed/ReportPrayerAmount.java` | `ffb-model` | `src/report/mixed/report_prayer_amount.rs` | ~ |  |
| `report/mixed/ReportPrayerEnd.java` | `ffb-model` | `src/report/mixed/report_prayer_end.rs` | ~ |  |
| `report/mixed/ReportPrayerWasted.java` | `ffb-model` | `src/report/mixed/report_prayer_wasted.rs` | ~ |  |
| `report/mixed/ReportProjectileVomit.java` | `ffb-model` | `src/report/mixed/report_projectile_vomit.rs` | ~ |  |
| `report/mixed/ReportPumpUpTheCrowdReRoll.java` | `ffb-model` | `src/report/mixed/report_pump_up_the_crowd_re_roll.rs` | ~ |  |
| `report/mixed/ReportPumpUpTheCrowdReRollsLost.java` | `ffb-model` | `src/report/mixed/report_pump_up_the_crowd_re_rolls_lost.rs` | ~ |  |
| `report/mixed/ReportQuickSnapRoll.java` | `ffb-model` | `src/report/mixed/report_quick_snap_roll.rs` | ~ |  |
| `report/mixed/ReportRaidingParty.java` | `ffb-model` | `src/report/mixed/report_raiding_party.rs` | ~ |  |
| `report/mixed/ReportReferee.java` | `ffb-model` | `src/report/mixed/report_referee.rs` | ~ |  |
| `report/mixed/ReportSelectBlitzTarget.java` | `ffb-model` | `src/report/mixed/report_select_blitz_target.rs` | ~ |  |
| `report/mixed/ReportSelectGazeTarget.java` | `ffb-model` | `src/report/mixed/report_select_gaze_target.rs` | ~ |  |
| `report/mixed/ReportShowStarReRoll.java` | `ffb-model` | `src/report/mixed/report_show_star_re_roll.rs` | ~ |  |
| `report/mixed/ReportShowStarReRollsLost.java` | `ffb-model` | `src/report/mixed/report_show_star_re_rolls_lost.rs` | ~ |  |
| `report/mixed/ReportSkillWasted.java` | `ffb-model` | `src/report/mixed/report_skill_wasted.rs` | ~ |  |
| `report/mixed/ReportSolidDefenceRoll.java` | `ffb-model` | `src/report/mixed/report_solid_defence_roll.rs` | ~ |  |
| `report/mixed/ReportStallerDetected.java` | `ffb-model` | `src/report/mixed/report_staller_detected.rs` | ~ |  |
| `report/mixed/ReportSwarmingRoll.java` | `ffb-model` | `src/report/mixed/report_swarming_roll.rs` | ~ |  |
| `report/mixed/ReportTentaclesShadowingRoll.java` | `ffb-model` | `src/report/mixed/report_tentacles_shadowing_roll.rs` | ~ |  |
| `report/mixed/ReportThenIStartedBlastin.java` | `ffb-model` | `src/report/mixed/report_then_i_started_blastin.rs` | ~ |  |
| `report/mixed/ReportThrowAtStallingPlayer.java` | `ffb-model` | `src/report/mixed/report_throw_at_stalling_player.rs` | ~ |  |
| `report/mixed/ReportThrownKeg.java` | `ffb-model` | `src/report/mixed/report_thrown_keg.rs` | ~ |  |
| `report/mixed/ReportThrowTeamMateRoll.java` | `ffb-model` | `src/report/mixed/report_throw_team_mate_roll.rs` | ~ |  |
| `report/mixed/ReportTrapDoor.java` | `ffb-model` | `src/report/mixed/report_trap_door.rs` | ~ |  |
| `report/mixed/ReportTurnEnd.java` | `ffb-model` | `src/report/mixed/report_turn_end.rs` | ~ |  |
| `report/mixed/ReportWeatherMageResult.java` | `ffb-model` | `src/report/mixed/report_weather_mage_result.rs` | ~ |  |
| `report/mixed/ReportWeatherMageRoll.java` | `ffb-model` | `src/report/mixed/report_weather_mage_roll.rs` | ~ |  |
| `report/mixed/ReportWinnings.java` | `ffb-model` | `src/report/mixed/report_winnings.rs` | ~ |  |

### root/ (85 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `ApothecaryMode.java` | `ffb-model` | `src/model/apothecary_mode.rs` | ✓ |  |
| `ApothecaryStatus.java` | `ffb-model` | `src/model/apothecary_status.rs` | ✓ |  |
| `ApothecaryType.java` | `ffb-model` | `src/model/apothecary_type.rs` | ✓ |  |
| `BlockDiceCategory.java` | `ffb-model` | `src/model/block_dice_category.rs` | ✓ |  |
| `BlockResult.java` | `ffb-model` | `src/model/block_result.rs` | ✓ |  |
| `BloodSpot.java` | `ffb-model` | `src/model/blood_spot.rs` | ✓ |  |
| `BoxType.java` | `ffb-model` | `src/model/box_type.rs` | ✓ |  |
| `BreatheFireResult.java` | `ffb-model` | `src/model/breathe_fire_result.rs` | ✓ |  |
| `CardEffect.java` | `ffb-model` | `src/model/card_effect.rs` | ✓ |  |
| `CardTarget.java` | `ffb-model` | `src/model/card_target.rs` | ✓ |  |
| `CatchScatterThrowInMode.java` | `ffb-model` | `src/model/catch_scatter_throw_in_mode.rs` | ✓ |  |
| `ChatCommand.java` | `ffb-model` | `src/model/chat_command.rs` | ✓ |  |
| `ClientMode.java` | `ffb-model` | `src/model/client_mode.rs` | ✓ |  |
| `ClientStateId.java` | `ffb-model` | `src/model/client_state_id.rs` | ✓ |  |
| `CommonProperty.java` | `ffb-model` | `src/model/common_property.rs` | ✓ |  |
| `CommonPropertyValue.java` | `ffb-model` | `src/model/common_property_value.rs` | ✓ |  |
| `ConcedeGameStatus.java` | `ffb-model` | `src/model/concede_game_status.rs` | ✓ |  |
| `Constant.java` | `ffb-model` | `src/model/constant.rs` | ✓ |  |
| `DefenderAction.java` | `ffb-model` | `src/model/defender_action.rs` | ✓ |  |
| `DiceCategory.java` | `ffb-model` | `src/model/dice_category.rs` | ✓ |  |
| `DiceCategoryFactory.java` | `ffb-model` | `src/model/dice_category_factory.rs` | ✓ |  |
| `DiceDecoration.java` | `ffb-model` | `src/model/dice_decoration.rs` | ✓ |  |
| `Direction.java` | `ffb-model` | `src/model/direction.rs` | ✓ |  |
| `DirectionDiceCategory.java` | `ffb-model` | `src/model/direction_dice_category.rs` | ✓ |  |
| `FactoryManager.java` | `ffb-model` | `src/model/factory_manager.rs` | ✓ |  |
| `FactoryType.java` | `ffb-model` | `src/model/factory_type.rs` | ✓ |  |
| `FantasyFootballConstants.java` | `ffb-model` | `src/model/fantasy_football_constants.rs` | ✓ |  |
| `FantasyFootballException.java` | `ffb-model` | `src/model/fantasy_football_exception.rs` | ✓ |  |
| `FieldCoordinate.java` | `ffb-model` | `src/model/field_coordinate.rs` | ✓ |  |
| `FieldCoordinateBounds.java` | `ffb-model` | `src/model/field_coordinate_bounds.rs` | ✓ |  |
| `FieldModelChangeEvent.java` | `ffb-model` | `src/model/field_model_change_event.rs` | ✓ |  |
| `GameList.java` | `ffb-model` | `src/model/game_list.rs` | ✓ |  |
| `GameListEntry.java` | `ffb-model` | `src/model/game_list_entry.rs` | ✓ |  |
| `GameStatus.java` | `ffb-model` | `src/model/game_status.rs` | ✓ |  |
| `HasReRollProperties.java` | `ffb-model` | `src/model/has_re_roll_properties.rs` | ✓ |  |
| `HeatExhaustion.java` | `ffb-model` | `src/model/heat_exhaustion.rs` | ✓ |  |
| `IClientProperty.java` | `ffb-model` | `src/model/i_client_property.rs` | ✓ |  |
| `IClientPropertyValue.java` | `ffb-model` | `src/model/i_client_property_value.rs` | ✓ |  |
| `IDialogParameter.java` | `ffb-model` | `src/model/i_dialog_parameter.rs` | ✓ |  |
| `IFieldModelChangeListener.java` | `ffb-model` | `src/model/i_field_model_change_listener.rs` | ✓ |  |
| `IIconProperty.java` | `ffb-model` | `src/model/i_icon_property.rs` | ✓ |  |
| `IKeyedItem.java` | `ffb-model` | `src/model/i_keyed_item.rs` | ✓ |  |
| `IKickOffResult.java` | `ffb-model` | `src/model/i_kick_off_result.rs` | ✓ |  |
| `INamedObject.java` | `ffb-model` | `src/model/i_named_object.rs` | ✓ |  |
| `InjuryAttribute.java` | `ffb-model` | `src/model/injury_attribute.rs` | ✓ |  |
| `KeyedItemRegistry.java` | `ffb-model` | `src/model/keyed_item_registry.rs` | ✓ |  |
| `KeywordChoiceMode.java` | `ffb-model` | `src/model/keyword_choice_mode.rs` | ✓ |  |
| `KnockoutRecovery.java` | `ffb-model` | `src/model/knockout_recovery.rs` | ✓ |  |
| `LeaderState.java` | `ffb-model` | `src/model/leader_state.rs` | ✓ |  |
| `MoveSquare.java` | `ffb-model` | `src/model/move_square.rs` | ✓ |  |
| `Pair.java` | `ffb-model` | `src/model/pair.rs` | ✓ |  |
| `PassingDistance.java` | `ffb-model` | `src/model/passing_distance.rs` | ✓ |  |
| `PasswordChallenge.java` | `ffb-model` | `src/model/password_challenge.rs` | ✓ |  |
| `PlayerAction.java` | `ffb-model` | `src/model/player_action.rs` | ✓ |  |
| `PlayerChoiceMode.java` | `ffb-model` | `src/model/player_choice_mode.rs` | ✓ |  |
| `PlayerGender.java` | `ffb-model` | `src/model/player_gender.rs` | ✓ |  |
| `PlayerState.java` | `ffb-model` | `src/model/player_state.rs` | ✓ |  |
| `PlayerType.java` | `ffb-model` | `src/model/player_type.rs` | ✓ |  |
| `PositionChoiceMode.java` | `ffb-model` | `src/model/position_choice_mode.rs` | ✓ |  |
| `Pushback.java` | `ffb-model` | `src/model/pushback.rs` | ✓ |  |
| `PushbackMode.java` | `ffb-model` | `src/model/pushback_mode.rs` | ✓ |  |
| `PushbackSquare.java` | `ffb-model` | `src/model/pushback_square.rs` | ✓ |  |
| `RangeRuler.java` | `ffb-model` | `src/model/range_ruler.rs` | ✓ |  |
| `ReRolledAction.java` | `ffb-model` | `src/model/re_rolled_action.rs` | ✓ |  |
| `ReRolledActions.java` | `ffb-model` | `src/model/re_rolled_actions.rs` | ✓ |  |
| `ReRollProperty.java` | `ffb-model` | `src/model/re_roll_property.rs` | ✓ |  |
| `ReRollSource.java` | `ffb-model` | `src/model/re_roll_source.rs` | ✓ |  |
| `ReRollSources.java` | `ffb-model` | `src/model/re_roll_sources.rs` | ✓ |  |
| `RulesCollection.java` | `ffb-model` | `src/model/rules_collection.rs` | ✓ |  |
| `RulesCollections.java` | `ffb-model` | `src/model/rules_collections.rs` | ✓ |  |
| `SendToBoxReason.java` | `ffb-model` | `src/model/send_to_box_reason.rs` | ✓ |  |
| `SeriousInjury.java` | `ffb-model` | `src/model/serious_injury.rs` | ✓ |  |
| `SkillCategory.java` | `ffb-model` | `src/model/skill_category.rs` | ✓ |  |
| `SkillChoiceMode.java` | `ffb-model` | `src/model/skill_choice_mode.rs` | ✓ |  |
| `SkillUse.java` | `ffb-model` | `src/model/skill_use.rs` | ✓ |  |
| `SoundId.java` | `ffb-model` | `src/model/sound_id.rs` | ✓ |  |
| `SpecialEffect.java` | `ffb-model` | `src/model/special_effect.rs` | ✓ |  |
| `StatusType.java` | `ffb-model` | `src/model/status_type.rs` | ✓ |  |
| `TeamList.java` | `ffb-model` | `src/model/team_list.rs` | ✓ |  |
| `TeamListEntry.java` | `ffb-model` | `src/model/team_list_entry.rs` | ✓ |  |
| `TeamSetup.java` | `ffb-model` | `src/model/team_setup.rs` | ✓ |  |
| `TeamStatus.java` | `ffb-model` | `src/model/team_status.rs` | ✓ |  |
| `TrackNumber.java` | `ffb-model` | `src/model/track_number.rs` | ✓ |  |
| `TurnMode.java` | `ffb-model` | `src/model/turn_mode.rs` | ✓ |  |
| `Weather.java` | `ffb-model` | `src/model/weather.rs` | ✓ |  |

### skill/ (2 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `skill/ArmourIncrease.java` | `ffb-model` | `src/skill/armour_increase.rs` | ✓ |  |
| `skill/StrengthIncrease.java` | `ffb-model` | `src/skill/strength_increase.rs` | ✓ |  |

### skill/bb2016/ (56 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `skill/bb2016/Accurate.java` | `ffb-model` | `src/skill/bb2016/accurate.rs` | ✓ |  |
| `skill/bb2016/AlwaysHungry.java` | `ffb-model` | `src/skill/bb2016/always_hungry.rs` | ✓ |  |
| `skill/bb2016/Animosity.java` | `ffb-model` | `src/skill/bb2016/animosity.rs` | ✓ |  |
| `skill/bb2016/ArmourIncrease.java` | `ffb-model` | `src/skill/bb2016/armour_increase.rs` | ✓ |  |
| `skill/bb2016/BallAndChain.java` | `ffb-model` | `src/skill/bb2016/ball_and_chain.rs` | ✓ |  |
| `skill/bb2016/BloodLust.java` | `ffb-model` | `src/skill/bb2016/blood_lust.rs` | ✓ |  |
| `skill/bb2016/Bombardier.java` | `ffb-model` | `src/skill/bb2016/bombardier.rs` | ✓ |  |
| `skill/bb2016/BoneHead.java` | `ffb-model` | `src/skill/bb2016/bone_head.rs` | ✓ |  |
| `skill/bb2016/BreakTackle.java` | `ffb-model` | `src/skill/bb2016/break_tackle.rs` | ✓ |  |
| `skill/bb2016/Chainsaw.java` | `ffb-model` | `src/skill/bb2016/chainsaw.rs` | ✓ |  |
| `skill/bb2016/Claw.java` | `ffb-model` | `src/skill/bb2016/claw.rs` | ✓ |  |
| `skill/bb2016/Decay.java` | `ffb-model` | `src/skill/bb2016/decay.rs` | ✓ |  |
| `skill/bb2016/DirtyPlayer.java` | `ffb-model` | `src/skill/bb2016/dirty_player.rs` | ✓ |  |
| `skill/bb2016/Disposable.java` | `ffb-model` | `src/skill/bb2016/disposable.rs` | ✓ |  |
| `skill/bb2016/DivingTackle.java` | `ffb-model` | `src/skill/bb2016/diving_tackle.rs` | ✓ |  |
| `skill/bb2016/FanFavourite.java` | `ffb-model` | `src/skill/bb2016/fan_favourite.rs` | ✓ |  |
| `skill/bb2016/Frenzy.java` | `ffb-model` | `src/skill/bb2016/frenzy.rs` | ✓ |  |
| `skill/bb2016/Grab.java` | `ffb-model` | `src/skill/bb2016/grab.rs` | ✓ |  |
| `skill/bb2016/Guard.java` | `ffb-model` | `src/skill/bb2016/guard.rs` | ✓ |  |
| `skill/bb2016/HypnoticGaze.java` | `ffb-model` | `src/skill/bb2016/hypnotic_gaze.rs` | ✓ |  |
| `skill/bb2016/KickOffReturn.java` | `ffb-model` | `src/skill/bb2016/kick_off_return.rs` | ✓ |  |
| `skill/bb2016/KickTeamMate.java` | `ffb-model` | `src/skill/bb2016/kick_team_mate.rs` | ✓ |  |
| `skill/bb2016/Leap.java` | `ffb-model` | `src/skill/bb2016/leap.rs` | ✓ |  |
| `skill/bb2016/Loner.java` | `ffb-model` | `src/skill/bb2016/loner.rs` | ✓ |  |
| `skill/bb2016/MightyBlow.java` | `ffb-model` | `src/skill/bb2016/mighty_blow.rs` | ✓ |  |
| `skill/bb2016/MonstrousMouth.java` | `ffb-model` | `src/skill/bb2016/monstrous_mouth.rs` | ✓ |  |
| `skill/bb2016/MultipleBlock.java` | `ffb-model` | `src/skill/bb2016/multiple_block.rs` | ✓ |  |
| `skill/bb2016/NervesOfSteel.java` | `ffb-model` | `src/skill/bb2016/nerves_of_steel.rs` | ✓ |  |
| `skill/bb2016/NoHands.java` | `ffb-model` | `src/skill/bb2016/no_hands.rs` | ✓ |  |
| `skill/bb2016/NurglesRot.java` | `ffb-model` | `src/skill/bb2016/nurgles_rot.rs` | ✓ |  |
| `skill/bb2016/PassBlock.java` | `ffb-model` | `src/skill/bb2016/pass_block.rs` | ✓ |  |
| `skill/bb2016/PilingOn.java` | `ffb-model` | `src/skill/bb2016/piling_on.rs` | ✓ |  |
| `skill/bb2016/PrehensileTail.java` | `ffb-model` | `src/skill/bb2016/prehensile_tail.rs` | ✓ |  |
| `skill/bb2016/ReallyStupid.java` | `ffb-model` | `src/skill/bb2016/really_stupid.rs` | ✓ |  |
| `skill/bb2016/Regeneration.java` | `ffb-model` | `src/skill/bb2016/regeneration.rs` | ✓ |  |
| `skill/bb2016/RightStuff.java` | `ffb-model` | `src/skill/bb2016/right_stuff.rs` | ✓ |  |
| `skill/bb2016/SafeThrow.java` | `ffb-model` | `src/skill/bb2016/safe_throw.rs` | ✓ |  |
| `skill/bb2016/SecretWeapon.java` | `ffb-model` | `src/skill/bb2016/secret_weapon.rs` | ✓ |  |
| `skill/bb2016/Shadowing.java` | `ffb-model` | `src/skill/bb2016/shadowing.rs` | ✓ |  |
| `skill/bb2016/SideStep.java` | `ffb-model` | `src/skill/bb2016/side_step.rs` | ✓ |  |
| `skill/bb2016/SneakyGit.java` | `ffb-model` | `src/skill/bb2016/sneaky_git.rs` | ✓ |  |
| `skill/bb2016/Stab.java` | `ffb-model` | `src/skill/bb2016/stab.rs` | ✓ |  |
| `skill/bb2016/Stakes.java` | `ffb-model` | `src/skill/bb2016/stakes.rs` | ✓ |  |
| `skill/bb2016/StrengthIncrease.java` | `ffb-model` | `src/skill/bb2016/strength_increase.rs` | ✓ |  |
| `skill/bb2016/StrongArm.java` | `ffb-model` | `src/skill/bb2016/strong_arm.rs` | ✓ |  |
| `skill/bb2016/Stunty.java` | `ffb-model` | `src/skill/bb2016/stunty.rs` | ✓ |  |
| `skill/bb2016/SureFeet.java` | `ffb-model` | `src/skill/bb2016/sure_feet.rs` | ✓ |  |
| `skill/bb2016/Swarming.java` | `ffb-model` | `src/skill/bb2016/swarming.rs` | ✓ |  |
| `skill/bb2016/Swoop.java` | `ffb-model` | `src/skill/bb2016/swoop.rs` | ✓ |  |
| `skill/bb2016/TakeRoot.java` | `ffb-model` | `src/skill/bb2016/take_root.rs` | ✓ |  |
| `skill/bb2016/ThrowTeamMate.java` | `ffb-model` | `src/skill/bb2016/throw_team_mate.rs` | ✓ |  |
| `skill/bb2016/Timmmber.java` | `ffb-model` | `src/skill/bb2016/timmmber.rs` | ✓ |  |
| `skill/bb2016/Titchy.java` | `ffb-model` | `src/skill/bb2016/titchy.rs` | ✓ |  |
| `skill/bb2016/VeryLongLegs.java` | `ffb-model` | `src/skill/bb2016/very_long_legs.rs` | ✓ |  |
| `skill/bb2016/WeepingDagger.java` | `ffb-model` | `src/skill/bb2016/weeping_dagger.rs` | ✓ |  |
| `skill/bb2016/WildAnimal.java` | `ffb-model` | `src/skill/bb2016/wild_animal.rs` | ✓ |  |

### skill/bb2020/ (56 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `skill/bb2020/Animosity.java` | `ffb-model` | `src/skill/bb2020/animosity.rs` | ✓ |  |
| `skill/bb2020/BallAndChain.java` | `ffb-model` | `src/skill/bb2020/ball_and_chain.rs` | ✓ |  |
| `skill/bb2020/Bombardier.java` | `ffb-model` | `src/skill/bb2020/bombardier.rs` | ✓ |  |
| `skill/bb2020/BoneHead.java` | `ffb-model` | `src/skill/bb2020/bone_head.rs` | ✓ |  |
| `skill/bb2020/Brawler.java` | `ffb-model` | `src/skill/bb2020/brawler.rs` | ✓ |  |
| `skill/bb2020/BreakTackle.java` | `ffb-model` | `src/skill/bb2020/break_tackle.rs` | ✓ |  |
| `skill/bb2020/BreatheFire.java` | `ffb-model` | `src/skill/bb2020/breathe_fire.rs` | ✓ |  |
| `skill/bb2020/Chainsaw.java` | `ffb-model` | `src/skill/bb2020/chainsaw.rs` | ✓ |  |
| `skill/bb2020/CloudBurster.java` | `ffb-model` | `src/skill/bb2020/cloud_burster.rs` | ✓ |  |
| `skill/bb2020/Defensive.java` | `ffb-model` | `src/skill/bb2020/defensive.rs` | ✓ |  |
| `skill/bb2020/DirtyPlayer.java` | `ffb-model` | `src/skill/bb2020/dirty_player.rs` | ✓ |  |
| `skill/bb2020/Fumblerooskie.java` | `ffb-model` | `src/skill/bb2020/fumblerooskie.rs` | ✓ |  |
| `skill/bb2020/HitAndRun.java` | `ffb-model` | `src/skill/bb2020/hit_and_run.rs` | ✓ |  |
| `skill/bb2020/HypnoticGaze.java` | `ffb-model` | `src/skill/bb2020/hypnotic_gaze.rs` | ✓ |  |
| `skill/bb2020/Leap.java` | `ffb-model` | `src/skill/bb2020/leap.rs` | ✓ |  |
| `skill/bb2020/MightyBlow.java` | `ffb-model` | `src/skill/bb2020/mighty_blow.rs` | ✓ |  |
| `skill/bb2020/MonstrousMouth.java` | `ffb-model` | `src/skill/bb2020/monstrous_mouth.rs` | ✓ |  |
| `skill/bb2020/NoHands.java` | `ffb-model` | `src/skill/bb2020/no_hands.rs` | ✓ |  |
| `skill/bb2020/PassingIncrease.java` | `ffb-model` | `src/skill/bb2020/passing_increase.rs` | ✓ |  |
| `skill/bb2020/PileDriver.java` | `ffb-model` | `src/skill/bb2020/pile_driver.rs` | ✓ |  |
| `skill/bb2020/PilingOn.java` | `ffb-model` | `src/skill/bb2020/piling_on.rs` | ✓ |  |
| `skill/bb2020/PogoStick.java` | `ffb-model` | `src/skill/bb2020/pogo_stick.rs` | ✓ |  |
| `skill/bb2020/ProjectileVomit.java` | `ffb-model` | `src/skill/bb2020/projectile_vomit.rs` | ✓ |  |
| `skill/bb2020/ReallyStupid.java` | `ffb-model` | `src/skill/bb2020/really_stupid.rs` | ✓ |  |
| `skill/bb2020/Regeneration.java` | `ffb-model` | `src/skill/bb2020/regeneration.rs` | ✓ |  |
| `skill/bb2020/RightStuff.java` | `ffb-model` | `src/skill/bb2020/right_stuff.rs` | ✓ |  |
| `skill/bb2020/RunningPass.java` | `ffb-model` | `src/skill/bb2020/running_pass.rs` | ✓ |  |
| `skill/bb2020/Shadowing.java` | `ffb-model` | `src/skill/bb2020/shadowing.rs` | ✓ |  |
| `skill/bb2020/SideStep.java` | `ffb-model` | `src/skill/bb2020/side_step.rs` | ✓ |  |
| `skill/bb2020/SneakyGit.java` | `ffb-model` | `src/skill/bb2020/sneaky_git.rs` | ✓ |  |
| `skill/bb2020/special/ASneakyPair.java` | `ffb-model` | `src/skill/bb2020/a_sneaky_pair.rs` | ✓ |  |
| `skill/bb2020/special/BlastIt.java` | `ffb-model` | `src/skill/bb2020/blast_it.rs` | ✓ |  |
| `skill/bb2020/special/BrutalBlock.java` | `ffb-model` | `src/skill/bb2020/brutal_block.rs` | ✓ |  |
| `skill/bb2020/special/BurstOfSpeed.java` | `ffb-model` | `src/skill/bb2020/burst_of_speed.rs` | ✓ |  |
| `skill/bb2020/special/ConsummateProfessional.java` | `ffb-model` | `src/skill/bb2020/consummate_professional.rs` | ✓ |  |
| `skill/bb2020/special/DwarfenScourge.java` | `ffb-model` | `src/skill/bb2020/dwarfen_scourge.rs` | ✓ |  |
| `skill/bb2020/special/ExcuseMeAreYouAZoat.java` | `ffb-model` | `src/skill/bb2020/excuse_me_are_you_a_zoat.rs` | ✓ |  |
| `skill/bb2020/special/FrenziedRush.java` | `ffb-model` | `src/skill/bb2020/frenzied_rush.rs` | ✓ |  |
| `skill/bb2020/special/GhostlyFlames.java` | `ffb-model` | `src/skill/bb2020/ghostly_flames.rs` | ✓ |  |
| `skill/bb2020/special/Incorporeal.java` | `ffb-model` | `src/skill/bb2020/incorporeal.rs` | ✓ |  |
| `skill/bb2020/special/LordOfChaos.java` | `ffb-model` | `src/skill/bb2020/lord_of_chaos.rs` | ✓ |  |
| `skill/bb2020/special/MasterAssassin.java` | `ffb-model` | `src/skill/bb2020/master_assassin.rs` | ✓ |  |
| `skill/bb2020/special/MesmerizingDance.java` | `ffb-model` | `src/skill/bb2020/mesmerizing_dance.rs` | ✓ |  |
| `skill/bb2020/special/PumpUpTheCrowd.java` | `ffb-model` | `src/skill/bb2020/pump_up_the_crowd.rs` | ✓ |  |
| `skill/bb2020/special/PutridRegurgitation.java` | `ffb-model` | `src/skill/bb2020/putrid_regurgitation.rs` | ✓ |  |
| `skill/bb2020/special/TheBallista.java` | `ffb-model` | `src/skill/bb2020/the_ballista.rs` | ✓ |  |
| `skill/bb2020/special/ThenIStartedBlastin.java` | `ffb-model` | `src/skill/bb2020/then_i_started_blastin.rs` | ✓ |  |
| `skill/bb2020/special/TwoForOne.java` | `ffb-model` | `src/skill/bb2020/two_for_one.rs` | ✓ |  |
| `skill/bb2020/special/WhirlingDervish.java` | `ffb-model` | `src/skill/bb2020/whirling_dervish.rs` | ✓ |  |
| `skill/bb2020/special/WisdomOfTheWhiteDwarf.java` | `ffb-model` | `src/skill/bb2020/wisdom_of_the_white_dwarf.rs` | ✓ |  |
| `skill/bb2020/Stab.java` | `ffb-model` | `src/skill/bb2020/stab.rs` | ✓ |  |
| `skill/bb2020/StrengthIncrease.java` | `ffb-model` | `src/skill/bb2020/strength_increase.rs` | ✓ |  |
| `skill/bb2020/SureFeet.java` | `ffb-model` | `src/skill/bb2020/sure_feet.rs` | ✓ |  |
| `skill/bb2020/Swarming.java` | `ffb-model` | `src/skill/bb2020/swarming.rs` | ✓ |  |
| `skill/bb2020/Swoop.java` | `ffb-model` | `src/skill/bb2020/swoop.rs` | ✓ |  |
| `skill/bb2020/VeryLongLegs.java` | `ffb-model` | `src/skill/bb2020/very_long_legs.rs` | ✓ |  |

### skill/bb2025/ (75 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `skill/bb2025/AgilityIncrease.java` | `ffb-model` | `src/skill/bb2025/agility_increase.rs` | ✓ |  |
| `skill/bb2025/Animosity.java` | `ffb-model` | `src/skill/bb2025/animosity.rs` | ✓ |  |
| `skill/bb2025/BallAndChain.java` | `ffb-model` | `src/skill/bb2025/ball_and_chain.rs` | ✓ |  |
| `skill/bb2025/BigHand.java` | `ffb-model` | `src/skill/bb2025/big_hand.rs` | ✓ |  |
| `skill/bb2025/Bombardier.java` | `ffb-model` | `src/skill/bb2025/bombardier.rs` | ✓ |  |
| `skill/bb2025/BoneHead.java` | `ffb-model` | `src/skill/bb2025/bone_head.rs` | ✓ |  |
| `skill/bb2025/Brawler.java` | `ffb-model` | `src/skill/bb2025/brawler.rs` | ✓ |  |
| `skill/bb2025/BreakTackle.java` | `ffb-model` | `src/skill/bb2025/break_tackle.rs` | ✓ |  |
| `skill/bb2025/BreatheFire.java` | `ffb-model` | `src/skill/bb2025/breathe_fire.rs` | ✓ |  |
| `skill/bb2025/Bullseye.java` | `ffb-model` | `src/skill/bb2025/bullseye.rs` | ✓ |  |
| `skill/bb2025/Chainsaw.java` | `ffb-model` | `src/skill/bb2025/chainsaw.rs` | ✓ |  |
| `skill/bb2025/CloudBurster.java` | `ffb-model` | `src/skill/bb2025/cloud_burster.rs` | ✓ |  |
| `skill/bb2025/Defensive.java` | `ffb-model` | `src/skill/bb2025/defensive.rs` | ✓ |  |
| `skill/bb2025/DirtyPlayer.java` | `ffb-model` | `src/skill/bb2025/dirty_player.rs` | ✓ |  |
| `skill/bb2025/Dodge.java` | `ffb-model` | `src/skill/bb2025/dodge.rs` | ✓ |  |
| `skill/bb2025/EyeGouge.java` | `ffb-model` | `src/skill/bb2025/eye_gouge.rs` | ✓ |  |
| `skill/bb2025/Fumblerooski.java` | `ffb-model` | `src/skill/bb2025/fumblerooski.rs` | ✓ |  |
| `skill/bb2025/GiveAndGo.java` | `ffb-model` | `src/skill/bb2025/give_and_go.rs` | ✓ |  |
| `skill/bb2025/Hatred.java` | `ffb-model` | `src/skill/bb2025/hatred.rs` | ✓ |  |
| `skill/bb2025/HitAndRun.java` | `ffb-model` | `src/skill/bb2025/hit_and_run.rs` | ✓ |  |
| `skill/bb2025/HypnoticGaze.java` | `ffb-model` | `src/skill/bb2025/hypnotic_gaze.rs` | ✓ |  |
| `skill/bb2025/Insignificant.java` | `ffb-model` | `src/skill/bb2025/insignificant.rs` | ✓ |  |
| `skill/bb2025/Juggernaut.java` | `ffb-model` | `src/skill/bb2025/juggernaut.rs` | ✓ |  |
| `skill/bb2025/Kick.java` | `ffb-model` | `src/skill/bb2025/kick.rs` | ✓ |  |
| `skill/bb2025/Leader.java` | `ffb-model` | `src/skill/bb2025/leader.rs` | ✓ |  |
| `skill/bb2025/Leap.java` | `ffb-model` | `src/skill/bb2025/leap.rs` | ✓ |  |
| `skill/bb2025/LethalFlight.java` | `ffb-model` | `src/skill/bb2025/lethal_flight.rs` | ✓ |  |
| `skill/bb2025/LoneFouler.java` | `ffb-model` | `src/skill/bb2025/lone_fouler.rs` | ✓ |  |
| `skill/bb2025/MightyBlow.java` | `ffb-model` | `src/skill/bb2025/mighty_blow.rs` | ✓ |  |
| `skill/bb2025/MonstrousMouth.java` | `ffb-model` | `src/skill/bb2025/monstrous_mouth.rs` | ✓ |  |
| `skill/bb2025/NoBall.java` | `ffb-model` | `src/skill/bb2025/no_ball.rs` | ✓ |  |
| `skill/bb2025/PassingIncrease.java` | `ffb-model` | `src/skill/bb2025/passing_increase.rs` | ✓ |  |
| `skill/bb2025/PileDriver.java` | `ffb-model` | `src/skill/bb2025/pile_driver.rs` | ✓ |  |
| `skill/bb2025/Pogo.java` | `ffb-model` | `src/skill/bb2025/pogo.rs` | ✓ |  |
| `skill/bb2025/Pro.java` | `ffb-model` | `src/skill/bb2025/pro.rs` | ✓ |  |
| `skill/bb2025/ProjectileVomit.java` | `ffb-model` | `src/skill/bb2025/projectile_vomit.rs` | ✓ |  |
| `skill/bb2025/Punt.java` | `ffb-model` | `src/skill/bb2025/punt.rs` | ✓ |  |
| `skill/bb2025/PutTheBootIn.java` | `ffb-model` | `src/skill/bb2025/put_the_boot_in.rs` | ✓ |  |
| `skill/bb2025/QuickFoul.java` | `ffb-model` | `src/skill/bb2025/quick_foul.rs` | ✓ |  |
| `skill/bb2025/ReallyStupid.java` | `ffb-model` | `src/skill/bb2025/really_stupid.rs` | ✓ |  |
| `skill/bb2025/Regeneration.java` | `ffb-model` | `src/skill/bb2025/regeneration.rs` | ✓ |  |
| `skill/bb2025/RightStuff.java` | `ffb-model` | `src/skill/bb2025/right_stuff.rs` | ✓ |  |
| `skill/bb2025/Saboteur.java` | `ffb-model` | `src/skill/bb2025/saboteur.rs` | ✓ |  |
| `skill/bb2025/Shadowing.java` | `ffb-model` | `src/skill/bb2025/shadowing.rs` | ✓ |  |
| `skill/bb2025/Sidestep.java` | `ffb-model` | `src/skill/bb2025/sidestep.rs` | ✓ |  |
| `skill/bb2025/SneakyGit.java` | `ffb-model` | `src/skill/bb2025/sneaky_git.rs` | ✓ |  |
| `skill/bb2025/special/ASneakyPair.java` | `ffb-model` | `src/skill/bb2025/special/a_sneaky_pair.rs` | ✓ |  |
| `skill/bb2025/special/BlastinSolvesEverything.java` | `ffb-model` | `src/skill/bb2025/special/blastin_solves_everything.rs` | ✓ |  |
| `skill/bb2025/special/BlastIt.java` | `ffb-model` | `src/skill/bb2025/special/blast_it.rs` | ✓ |  |
| `skill/bb2025/special/DwarvenScourge.java` | `ffb-model` | `src/skill/bb2025/special/dwarven_scourge.rs` | ✓ |  |
| `skill/bb2025/special/ExcuseMeAreYouAZoat.java` | `ffb-model` | `src/skill/bb2025/special/excuse_me_are_you_a_zoat.rs` | ✓ |  |
| `skill/bb2025/special/FrenziedRush.java` | `ffb-model` | `src/skill/bb2025/special/frenzied_rush.rs` | ✓ |  |
| `skill/bb2025/special/Incorporeal.java` | `ffb-model` | `src/skill/bb2025/special/incorporeal.rs` | ✓ |  |
| `skill/bb2025/special/KrumpAndSmash.java` | `ffb-model` | `src/skill/bb2025/special/krump_and_smash.rs` | ✓ |  |
| `skill/bb2025/special/LordOfChaos.java` | `ffb-model` | `src/skill/bb2025/special/lord_of_chaos.rs` | ✓ |  |
| `skill/bb2025/special/MasterAssassin.java` | `ffb-model` | `src/skill/bb2025/special/master_assassin.rs` | ✓ |  |
| `skill/bb2025/special/MesmerisingDance.java` | `ffb-model` | `src/skill/bb2025/special/mesmerising_dance.rs` | ✓ |  |
| `skill/bb2025/special/PumpUpTheCrowd.java` | `ffb-model` | `src/skill/bb2025/special/pump_up_the_crowd.rs` | ✓ |  |
| `skill/bb2025/special/PutridRegurgitation.java` | `ffb-model` | `src/skill/bb2025/special/putrid_regurgitation.rs` | ✓ |  |
| `skill/bb2025/special/SlashingNails.java` | `ffb-model` | `src/skill/bb2025/special/slashing_nails.rs` | ✓ |  |
| `skill/bb2025/special/TeamCaptain.java` | `ffb-model` | `src/skill/bb2025/special/team_captain.rs` | ✓ |  |
| `skill/bb2025/special/TheBallista.java` | `ffb-model` | `src/skill/bb2025/special/the_ballista.rs` | ✓ |  |
| `skill/bb2025/special/WhirlingDervish.java` | `ffb-model` | `src/skill/bb2025/special/whirling_dervish.rs` | ✓ |  |
| `skill/bb2025/special/WisdomOfTheWhiteDwarf.java` | `ffb-model` | `src/skill/bb2025/special/wisdom_of_the_white_dwarf.rs` | ✓ |  |
| `skill/bb2025/special/WoodlandFury.java` | `ffb-model` | `src/skill/bb2025/special/woodland_fury.rs` | ✓ |  |
| `skill/bb2025/special/WorkingInTandem.java` | `ffb-model` | `src/skill/bb2025/special/working_in_tandem.rs` | ✓ |  |
| `skill/bb2025/Stab.java` | `ffb-model` | `src/skill/bb2025/stab.rs` | ✓ |  |
| `skill/bb2025/SteadyFooting.java` | `ffb-model` | `src/skill/bb2025/steady_footing.rs` | ✓ |  |
| `skill/bb2025/StrengthIncrease.java` | `ffb-model` | `src/skill/bb2025/strength_increase.rs` | ✓ |  |
| `skill/bb2025/SureFeet.java` | `ffb-model` | `src/skill/bb2025/sure_feet.rs` | ✓ |  |
| `skill/bb2025/Swoop.java` | `ffb-model` | `src/skill/bb2025/swoop.rs` | ✓ |  |
| `skill/bb2025/Taunt.java` | `ffb-model` | `src/skill/bb2025/taunt.rs` | ✓ |  |
| `skill/bb2025/Unsteady.java` | `ffb-model` | `src/skill/bb2025/unsteady.rs` | ✓ |  |
| `skill/bb2025/VeryLongLegs.java` | `ffb-model` | `src/skill/bb2025/very_long_legs.rs` | ✓ |  |
| `skill/bb2025/ViolentInnovator.java` | `ffb-model` | `src/skill/bb2025/violent_innovator.rs` | ✓ |  |

### skill/common/ (23 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `skill/common/Block.java` | `ffb-model` | `src/skill/common/block.rs` | ✓ |  |
| `skill/common/Catch.java` | `ffb-model` | `src/skill/common/catch.rs` | ✓ |  |
| `skill/common/Dauntless.java` | `ffb-model` | `src/skill/common/dauntless.rs` | ✓ |  |
| `skill/common/DisturbingPresence.java` | `ffb-model` | `src/skill/common/disturbing_presence.rs` | ✓ |  |
| `skill/common/DivingCatch.java` | `ffb-model` | `src/skill/common/diving_catch.rs` | ✓ |  |
| `skill/common/DumpOff.java` | `ffb-model` | `src/skill/common/dump_off.rs` | ✓ |  |
| `skill/common/ExtraArms.java` | `ffb-model` | `src/skill/common/extra_arms.rs` | ✓ |  |
| `skill/common/Fend.java` | `ffb-model` | `src/skill/common/fend.rs` | ✓ |  |
| `skill/common/FoulAppearance.java` | `ffb-model` | `src/skill/common/foul_appearance.rs` | ✓ |  |
| `skill/common/HailMaryPass.java` | `ffb-model` | `src/skill/common/hail_mary_pass.rs` | ✓ |  |
| `skill/common/Horns.java` | `ffb-model` | `src/skill/common/horns.rs` | ✓ |  |
| `skill/common/JumpUp.java` | `ffb-model` | `src/skill/common/jump_up.rs` | ✓ |  |
| `skill/common/MovementIncrease.java` | `ffb-model` | `src/skill/common/movement_increase.rs` | ✓ |  |
| `skill/common/Pass.java` | `ffb-model` | `src/skill/common/pass.rs` | ✓ |  |
| `skill/common/Sprint.java` | `ffb-model` | `src/skill/common/sprint.rs` | ✓ |  |
| `skill/common/StandFirm.java` | `ffb-model` | `src/skill/common/stand_firm.rs` | ✓ |  |
| `skill/common/StripBall.java` | `ffb-model` | `src/skill/common/strip_ball.rs` | ✓ |  |
| `skill/common/SureHands.java` | `ffb-model` | `src/skill/common/sure_hands.rs` | ✓ |  |
| `skill/common/Tackle.java` | `ffb-model` | `src/skill/common/tackle.rs` | ✓ |  |
| `skill/common/Tentacles.java` | `ffb-model` | `src/skill/common/tentacles.rs` | ✓ |  |
| `skill/common/ThickSkull.java` | `ffb-model` | `src/skill/common/thick_skull.rs` | ✓ |  |
| `skill/common/TwoHeads.java` | `ffb-model` | `src/skill/common/two_heads.rs` | ✓ |  |
| `skill/common/Wrestle.java` | `ffb-model` | `src/skill/common/wrestle.rs` | ✓ |  |

### skill/mixed/ (85 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `skill/mixed/Accurate.java` | `ffb-model` | `src/skill/mixed/accurate.rs` | ✓ |  |
| `skill/mixed/AgilityIncrease.java` | `ffb-model` | `src/skill/mixed/agility_increase.rs` | ✓ |  |
| `skill/mixed/AlwaysHungry.java` | `ffb-model` | `src/skill/mixed/always_hungry.rs` | ✓ |  |
| `skill/mixed/AnimalSavagery.java` | `ffb-model` | `src/skill/mixed/animal_savagery.rs` | ✓ |  |
| `skill/mixed/ArmBar.java` | `ffb-model` | `src/skill/mixed/arm_bar.rs` | ✓ |  |
| `skill/mixed/ArmourIncrease.java` | `ffb-model` | `src/skill/mixed/armour_increase.rs` | ✓ |  |
| `skill/mixed/BigHand.java` | `ffb-model` | `src/skill/mixed/big_hand.rs` | ✓ |  |
| `skill/mixed/Bloodlust.java` | `ffb-model` | `src/skill/mixed/bloodlust.rs` | ✓ |  |
| `skill/mixed/Cannoneer.java` | `ffb-model` | `src/skill/mixed/cannoneer.rs` | ✓ |  |
| `skill/mixed/Claws.java` | `ffb-model` | `src/skill/mixed/claws.rs` | ✓ |  |
| `skill/mixed/Decay.java` | `ffb-model` | `src/skill/mixed/decay.rs` | ✓ |  |
| `skill/mixed/DivingTackle.java` | `ffb-model` | `src/skill/mixed/diving_tackle.rs` | ✓ |  |
| `skill/mixed/Dodge.java` | `ffb-model` | `src/skill/mixed/dodge.rs` | ✓ |  |
| `skill/mixed/Drunkard.java` | `ffb-model` | `src/skill/mixed/drunkard.rs` | ✓ |  |
| `skill/mixed/Frenzy.java` | `ffb-model` | `src/skill/mixed/frenzy.rs` | ✓ |  |
| `skill/mixed/Grab.java` | `ffb-model` | `src/skill/mixed/grab.rs` | ✓ |  |
| `skill/mixed/Guard.java` | `ffb-model` | `src/skill/mixed/guard.rs` | ✓ |  |
| `skill/mixed/IronHardSkin.java` | `ffb-model` | `src/skill/mixed/iron_hard_skin.rs` | ✓ |  |
| `skill/mixed/Juggernaut.java` | `ffb-model` | `src/skill/mixed/juggernaut.rs` | ✓ |  |
| `skill/mixed/Kick.java` | `ffb-model` | `src/skill/mixed/kick.rs` | ✓ |  |
| `skill/mixed/KickTeamMate.java` | `ffb-model` | `src/skill/mixed/kick_team_mate.rs` | ✓ |  |
| `skill/mixed/Leader.java` | `ffb-model` | `src/skill/mixed/leader.rs` | ✓ |  |
| `skill/mixed/Loner.java` | `ffb-model` | `src/skill/mixed/loner.rs` | ✓ |  |
| `skill/mixed/MultipleBlock.java` | `ffb-model` | `src/skill/mixed/multiple_block.rs` | ✓ |  |
| `skill/mixed/MyBall.java` | `ffb-model` | `src/skill/mixed/my_ball.rs` | ✓ |  |
| `skill/mixed/NervesOfSteel.java` | `ffb-model` | `src/skill/mixed/nerves_of_steel.rs` | ✓ |  |
| `skill/mixed/OnTheBall.java` | `ffb-model` | `src/skill/mixed/on_the_ball.rs` | ✓ |  |
| `skill/mixed/PickMeUp.java` | `ffb-model` | `src/skill/mixed/pick_me_up.rs` | ✓ |  |
| `skill/mixed/PlagueRidden.java` | `ffb-model` | `src/skill/mixed/plague_ridden.rs` | ✓ |  |
| `skill/mixed/PrehensileTail.java` | `ffb-model` | `src/skill/mixed/prehensile_tail.rs` | ✓ |  |
| `skill/mixed/Pro.java` | `ffb-model` | `src/skill/mixed/pro.rs` | ✓ |  |
| `skill/mixed/SafePairOfHands.java` | `ffb-model` | `src/skill/mixed/safe_pair_of_hands.rs` | ✓ |  |
| `skill/mixed/SafePass.java` | `ffb-model` | `src/skill/mixed/safe_pass.rs` | ✓ |  |
| `skill/mixed/SecretWeapon.java` | `ffb-model` | `src/skill/mixed/secret_weapon.rs` | ✓ |  |
| `skill/mixed/special/AllYouCanEat.java` | `ffb-model` | `src/skill/mixed/special/all_you_can_eat.rs` | ✓ |  |
| `skill/mixed/special/BalefulHex.java` | `ffb-model` | `src/skill/mixed/special/baleful_hex.rs` | ✓ |  |
| `skill/mixed/special/BeerBarrelBash.java` | `ffb-model` | `src/skill/mixed/special/beer_barrel_bash.rs` | ✓ |  |
| `skill/mixed/special/BlackInk.java` | `ffb-model` | `src/skill/mixed/special/black_ink.rs` | ✓ |  |
| `skill/mixed/special/BlindRage.java` | `ffb-model` | `src/skill/mixed/special/blind_rage.rs` | ✓ |  |
| `skill/mixed/special/BoundingLeap.java` | `ffb-model` | `src/skill/mixed/special/bounding_leap.rs` | ✓ |  |
| `skill/mixed/special/BugmansXXXXXX.java` | `ffb-model` | `src/skill/mixed/special/bugmans_xxxxxx.rs` | ✓ |  |
| `skill/mixed/special/CatchOfTheDay.java` | `ffb-model` | `src/skill/mixed/special/catch_of_the_day.rs` | ✓ |  |
| `skill/mixed/special/CrushingBlow.java` | `ffb-model` | `src/skill/mixed/special/crushing_blow.rs` | ✓ |  |
| `skill/mixed/special/FuriousOutburst.java` | `ffb-model` | `src/skill/mixed/special/furious_outburst.rs` | ✓ |  |
| `skill/mixed/special/FuryOfTheBloodGod.java` | `ffb-model` | `src/skill/mixed/special/fury_of_the_blood_god.rs` | ✓ |  |
| `skill/mixed/special/GoredByTheBull.java` | `ffb-model` | `src/skill/mixed/special/gored_by_the_bull.rs` | ✓ |  |
| `skill/mixed/special/HalflingLuck.java` | `ffb-model` | `src/skill/mixed/special/halfling_luck.rs` | ✓ |  |
| `skill/mixed/special/IllBeBack.java` | `ffb-model` | `src/skill/mixed/special/ill_be_back.rs` | ✓ |  |
| `skill/mixed/special/Indomitable.java` | `ffb-model` | `src/skill/mixed/special/indomitable.rs` | ✓ |  |
| `skill/mixed/special/Kaboom.java` | `ffb-model` | `src/skill/mixed/special/kaboom.rs` | ✓ |  |
| `skill/mixed/special/KeenPlayer.java` | `ffb-model` | `src/skill/mixed/special/keen_player.rs` | ✓ |  |
| `skill/mixed/special/KickEmWhileTheyReDown.java` | `ffb-model` | `src/skill/mixed/special/kick_em_while_they_re_down.rs` | ✓ |  |
| `skill/mixed/special/LookIntoMyEyes.java` | `ffb-model` | `src/skill/mixed/special/look_into_my_eyes.rs` | ✓ |  |
| `skill/mixed/special/MaximumCarnage.java` | `ffb-model` | `src/skill/mixed/special/maximum_carnage.rs` | ✓ |  |
| `skill/mixed/special/OldPro.java` | `ffb-model` | `src/skill/mixed/special/old_pro.rs` | ✓ |  |
| `skill/mixed/special/PrimalSavagery.java` | `ffb-model` | `src/skill/mixed/special/primal_savagery.rs` | ✓ |  |
| `skill/mixed/special/QuickBite.java` | `ffb-model` | `src/skill/mixed/special/quick_bite.rs` | ✓ |  |
| `skill/mixed/special/RaidingParty.java` | `ffb-model` | `src/skill/mixed/special/raiding_party.rs` | ✓ |  |
| `skill/mixed/special/Ram.java` | `ffb-model` | `src/skill/mixed/special/ram.rs` | ✓ |  |
| `skill/mixed/special/Reliable.java` | `ffb-model` | `src/skill/mixed/special/reliable.rs` | ✓ |  |
| `skill/mixed/special/SavageBlow.java` | `ffb-model` | `src/skill/mixed/special/savage_blow.rs` | ✓ |  |
| `skill/mixed/special/SavageMauling.java` | `ffb-model` | `src/skill/mixed/special/savage_mauling.rs` | ✓ |  |
| `skill/mixed/special/ShotToNothing.java` | `ffb-model` | `src/skill/mixed/special/shot_to_nothing.rs` | ✓ |  |
| `skill/mixed/special/Slayer.java` | `ffb-model` | `src/skill/mixed/special/slayer.rs` | ✓ |  |
| `skill/mixed/special/SneakiestOfTheLot.java` | `ffb-model` | `src/skill/mixed/special/sneakiest_of_the_lot.rs` | ✓ |  |
| `skill/mixed/special/StarOfTheShow.java` | `ffb-model` | `src/skill/mixed/special/star_of_the_show.rs` | ✓ |  |
| `skill/mixed/special/StrongPassingGame.java` | `ffb-model` | `src/skill/mixed/special/strong_passing_game.rs` | ✓ |  |
| `skill/mixed/special/SwiftAsTheBreeze.java` | `ffb-model` | `src/skill/mixed/special/swift_as_the_breeze.rs` | ✓ |  |
| `skill/mixed/special/TastyMorsel.java` | `ffb-model` | `src/skill/mixed/special/tasty_morsel.rs` | ✓ |  |
| `skill/mixed/special/TheFlashingBlade.java` | `ffb-model` | `src/skill/mixed/special/the_flashing_blade.rs` | ✓ |  |
| `skill/mixed/special/ThinkingMansTroll.java` | `ffb-model` | `src/skill/mixed/special/thinking_mans_troll.rs` | ✓ |  |
| `skill/mixed/special/ToxinConnoisseur.java` | `ffb-model` | `src/skill/mixed/special/toxin_connoisseur.rs` | ✓ |  |
| `skill/mixed/special/Treacherous.java` | `ffb-model` | `src/skill/mixed/special/treacherous.rs` | ✓ |  |
| `skill/mixed/special/UnstoppableMomentum.java` | `ffb-model` | `src/skill/mixed/special/unstoppable_momentum.rs` | ✓ |  |
| `skill/mixed/special/ViciousVines.java` | `ffb-model` | `src/skill/mixed/special/vicious_vines.rs` | ✓ |  |
| `skill/mixed/special/WatchOut.java` | `ffb-model` | `src/skill/mixed/special/watch_out.rs` | ✓ |  |
| `skill/mixed/special/Yoink.java` | `ffb-model` | `src/skill/mixed/special/yoink.rs` | ✓ |  |
| `skill/mixed/StrongArm.java` | `ffb-model` | `src/skill/mixed/strong_arm.rs` | ✓ |  |
| `skill/mixed/Stunty.java` | `ffb-model` | `src/skill/mixed/stunty.rs` | ✓ |  |
| `skill/mixed/TakeRoot.java` | `ffb-model` | `src/skill/mixed/take_root.rs` | ✓ |  |
| `skill/mixed/ThrowTeamMate.java` | `ffb-model` | `src/skill/mixed/throw_team_mate.rs` | ✓ |  |
| `skill/mixed/Timmmber.java` | `ffb-model` | `src/skill/mixed/timmmber.rs` | ✓ |  |
| `skill/mixed/Titchy.java` | `ffb-model` | `src/skill/mixed/titchy.rs` | ✓ |  |
| `skill/mixed/Trickster.java` | `ffb-model` | `src/skill/mixed/trickster.rs` | ✓ |  |
| `skill/mixed/UnchannelledFury.java` | `ffb-model` | `src/skill/mixed/unchannelled_fury.rs` | ✓ |  |

### stats/ (6 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `stats/DicePoolStat.java` | `—` | `not needed: IReport.addStats, the only user, has no caller in ffb-java (dice statistics for an outside consumer)` | — |  |
| `stats/DieBase.java` | `—` | `not needed: IReport.addStats, the only user, has no caller in ffb-java (dice statistics for an outside consumer)` | — |  |
| `stats/DieStat.java` | `—` | `not needed: IReport.addStats, the only user, has no caller in ffb-java (dice statistics for an outside consumer)` | — |  |
| `stats/DoubleDiceStat.java` | `—` | `not needed: IReport.addStats, the only user, has no caller in ffb-java (dice statistics for an outside consumer)` | — |  |
| `stats/SingleDieStat.java` | `—` | `not needed: IReport.addStats, the only user, has no caller in ffb-java (dice statistics for an outside consumer)` | — |  |
| `stats/TeamMapping.java` | `—` | `not needed: IReport.addStats, the only user, has no caller in ffb-java (dice statistics for an outside consumer)` | — |  |

### util/ (19 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `util/ArrayTool.java` | `ffb-model` | `src/util/array_tool.rs` | ✓ |  |
| `util/DateTool.java` | `ffb-model` | `src/util/date_tool.rs` | ✓ |  |
| `util/FileIterator.java` | `ffb-model` | `src/util/file_iterator.rs` | ✓ |  |
| `util/ListTool.java` | `ffb-model` | `src/util/list_tool.rs` | ✓ |  |
| `util/NaturalOrderComparator.java` | `ffb-model` | `src/util/natural_order_comparator.rs` | ✓ |  |
| `util/RaiseType.java` | `ffb-model` | `src/util/raise_type.rs` | ✓ |  |
| `util/RawScanner.java` | `ffb-model` | `src/util/raw_scanner.rs` | ✓ |  |
| `util/Scanner.java` | `ffb-model` | `src/util/scanner.rs` | ✓ |  |
| `util/ScannerSingleton.java` | `ffb-model` | `src/util/scanner_singleton.rs` | ✓ |  |
| `util/StringTool.java` | `ffb-model` | `src/util/string_tool.rs` | ✓ |  |
| `util/UtilActingPlayer.java` | `ffb-model` | `src/util/util_acting_player.rs` | ✓ |  |
| `util/UtilBox.java` | `ffb-model` | `src/util/util_box.rs` | ✓ |  |
| `util/UtilCards.java` | `ffb-model` | `src/util/util_cards.rs` | ✓ |  |
| `util/UtilDisturbingPresence.java` | `ffb-model` | `src/util/util_disturbing_presence.rs` | ✓ |  |
| `util/UtilPassing.java` | `ffb-model` | `src/util/util_passing.rs` | ✓ |  |
| `util/UtilPlayer.java` | `ffb-model` | `src/util/util_player.rs` | ✓ |  |
| `util/UtilRangeRuler.java` | `ffb-model` | `src/util/util_range_ruler.rs` | ✓ |  |
| `util/UtilTeamValue.java` | `ffb-model` | `src/util/util_team_value.rs` | ✓ |  |
| `util/UtilUrl.java` | `ffb-model` | `src/util/util_url.rs` | ✓ |  |

### util/pathfinding/ (7 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `util/pathfinding/PathFindContext.java` | `ffb-model` | `src/util/pathfinding/path_find_context.rs` | ✓ |  |
| `util/pathfinding/PathFindData.java` | `ffb-model` | `src/util/pathfinding/path_find_data.rs` | ✓ |  |
| `util/pathfinding/PathFinderExtension.java` | `ffb-model` | `src/util/pathfinding/path_finder_extension.rs` | ✓ |  |
| `util/pathfinding/PathFinderWithMultiJump.java` | `ffb-model` | `src/util/pathfinding/path_finder_with_multi_jump.rs` | ✓ |  |
| `util/pathfinding/PathFinderWithPassBlockSupport.java` | `ffb-model` | `src/util/pathfinding/path_finder_with_pass_block_support.rs` | ✓ |  |
| `util/pathfinding/PathFindNode.java` | `ffb-model` | `src/util/pathfinding/path_find_node.rs` | ✓ |  |
| `util/pathfinding/PathFindState.java` | `ffb-model` | `src/util/pathfinding/path_find_state.rs` | ✓ |  |

### util/rng/ (1 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `util/rng/EntropySource.java` | `ffb-model` | `src/util/rng/entropy_source.rs` | ✓ |  |

### xml/ (5 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `xml/IXmlReadable.java` | `ffb-model` | `src/xml/i_xml_readable.rs` | ~ |  |
| `xml/IXmlSerializable.java` | `ffb-model` | `src/xml/i_xml_serializable.rs` | ○ | R5.4 / R5.6: the readable half exists (xml/i_xml_readable.rs), the writeable half does not |
| `xml/IXmlWriteable.java` | `ffb-model` | `src/xml/i_xml_writeable.rs` | ○ | R5.4 / R5.6: Rust reads roster and team XML (IXmlReadable) but writes none |
| `xml/UtilXml.java` | `ffb-model` | `src/xml/util_xml.rs` | ~ |  |
| `xml/XmlHandler.java` | `ffb-model` | `src/xml/xml_handler.rs` | ~ |  |

## Module: ffb-server

### server/ (31 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/ActionStatus.java` | `ffb-engine` | `src/action_status.rs` | ✓ |  |
| `server/ActiveEffects.java` | `ffb-engine` | `src/active_effects.rs` | ✓ |  |
| `server/CardDeck.java` | `ffb-engine` | `src/card_deck.rs` | ✓ |  |
| `server/DbUpdater.java` | `ffb-server` | `src/db_updater.rs` | ✓ |  |
| `server/DebugLog.java` | `ffb-server` | `src/debug_log.rs` | ✓ |  |
| `server/DiceInterpreter.java` | `ffb-engine` | `src/dice_interpreter.rs` | ✓ |  |
| `server/DiceRoller.java` | `ffb-engine` | `src/dice_roller.rs` | ✓ |  |
| `server/FantasyFootballServer.java` | `ffb-server` | `src/fantasy_football_server.rs` | ✓ |  |
| `server/GameCache.java` | `ffb-server` | `src/game_cache.rs` | ✓ |  |
| `server/GameLog.java` | `ffb-engine` | `src/game_log.rs` | ✓ |  |
| `server/GameStartMode.java` | `ffb-engine` | `src/game_start_mode.rs` | ✓ |  |
| `server/GameState.java` | `ffb-server` | `src/game_state.rs` | ✓ |  |
| `server/IdGenerator.java` | `ffb-engine` | `src/id_generator.rs` | ✓ |  |
| `server/IGameIdListener.java` | `ffb-engine` | `src/i_game_id_listener.rs` | ✓ |  |
| `server/InjuryResult.java` | `ffb-engine` | `src/injury_result.rs` | ✓ |  |
| `server/IServerJsonOption.java` | `ffb-engine` | `src/i_server_json_option.rs` | ✓ |  |
| `server/IServerLogLevel.java` | `ffb-engine` | `src/i_server_log_level.rs` | ✓ |  |
| `server/IServerProperty.java` | `ffb-engine` | `src/i_server_property.rs` | ✓ |  |
| `server/PrayerState.java` | `ffb-engine` | `src/prayer_state.rs` | ✓ |  |
| `server/ReplayCache.java` | `ffb-engine` | `src/replay_cache.rs` | ✓ |  |
| `server/ReplayState.java` | `ffb-engine` | `src/replay_state.rs` | ✓ |  |
| `server/RosterCache.java` | `ffb-server` | `src/roster_cache.rs` | ✓ |  |
| `server/ServerMode.java` | `ffb-engine` | `src/server_mode.rs` | ✓ |  |
| `server/ServerReplay.java` | `ffb-engine` | `src/server_replay.rs` | ✓ |  |
| `server/ServerReplayer.java` | `ffb-engine` | `src/server_replayer.rs` | ✓ |  |
| `server/ServerSketchManager.java` | `ffb-engine` | `src/server_sketch_manager.rs` | ✓ |  |
| `server/ServerUrlProperty.java` | `ffb-engine` | `src/server_url_property.rs` | ✓ |  |
| `server/SessionMode.java` | `ffb-engine` | `src/session_mode.rs` | ✓ |  |
| `server/Talk.java` | `ffb-engine` | `src/talk.rs` | ✓ |  |
| `server/TeamCache.java` | `ffb-server` | `src/team_cache.rs` | ✓ |  |
| `server/TeamSetupCache.java` | `ffb-server` | `src/team_setup_cache.rs` | ✓ |  |

### server/admin/ (9 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/admin/AdminConnector.java` | `ffb-server` | `src/admin/admin_connector.rs` | ~ |  |
| `server/admin/AdminList.java` | `ffb-server` | `src/admin/admin_list.rs` | ~ |  |
| `server/admin/AdminListEntry.java` | `ffb-server` | `src/admin/admin_list_entry.rs` | ~ |  |
| `server/admin/AdminServlet.java` | `ffb-server` | `src/admin/admin_servlet.rs` | ~ |  |
| `server/admin/BackupServlet.java` | `ffb-server` | `src/admin/backup_servlet.rs` | ~ |  |
| `server/admin/GameStateConnector.java` | `ffb-server` | `src/admin/game_state_connector.rs` | ~ |  |
| `server/admin/GameStateService.java` | `ffb-server` | `src/admin/game_state_service.rs` | ~ |  |
| `server/admin/GameStateServlet.java` | `ffb-server` | `src/admin/game_state_servlet.rs` | ~ |  |
| `server/admin/UtilBackup.java` | `ffb-server` | `src/admin/util_backup.rs` | ~ |  |

### server/commandline/ (2 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/commandline/InifileParamFilter.java` | `ffb-server` | `src/commandline/inifile_param_filter.rs` | ~ |  |
| `server/commandline/InifileParamFilterResult.java` | `ffb-server` | `src/commandline/inifile_param_filter_result.rs` | ~ |  |

### server/db/ (55 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/db/DbConnectionManager.java` | `ffb-server` | `src/db/db_connection_manager.rs` | ~ |  |
| `server/db/DbInitializer.java` | `ffb-server` | `src/db/db_initializer.rs` | ~ |  |
| `server/db/DbQueryFactory.java` | `ffb-server` | `src/db/db_query_factory.rs` | ~ |  |
| `server/db/DbStatement.java` | `ffb-server` | `src/db/db_statement.rs` | ~ |  |
| `server/db/DbStatementId.java` | `ffb-server` | `src/db/db_statement_id.rs` | ~ |  |
| `server/db/DbTransaction.java` | `ffb-server` | `src/db/db_transaction.rs` | ~ |  |
| `server/db/DbUpdateFactory.java` | `ffb-server` | `src/db/db_update_factory.rs` | ~ |  |
| `server/db/DbUpdateStatement.java` | `ffb-server` | `src/db/db_update_statement.rs` | ~ |  |
| `server/db/DefaultDbUpdateParameter.java` | `ffb-server` | `src/db/default_db_update_parameter.rs` | ~ |  |
| `server/db/delete/DbGamesInfoDelete.java` | `ffb-server` | `src/db/delete/db_games_info_delete.rs` | ~ |  |
| `server/db/delete/DbGamesInfoDeleteParameter.java` | `ffb-server` | `src/db/delete/db_games_info_delete_parameter.rs` | ~ |  |
| `server/db/delete/DbGamesSerializedDelete.java` | `ffb-server` | `src/db/delete/db_games_serialized_delete.rs` | ~ |  |
| `server/db/delete/DbGamesSerializedDeleteParameter.java` | `ffb-server` | `src/db/delete/db_games_serialized_delete_parameter.rs` | ~ |  |
| `server/db/delete/DbPlayerMarkersDelete.java` | `ffb-server` | `src/db/delete/db_player_markers_delete.rs` | ~ |  |
| `server/db/delete/DbPlayerMarkersDeleteParameter.java` | `ffb-server` | `src/db/delete/db_player_markers_delete_parameter.rs` | ~ |  |
| `server/db/delete/DbTeamSetupsDelete.java` | `ffb-server` | `src/db/delete/db_team_setups_delete.rs` | ~ |  |
| `server/db/delete/DbTeamSetupsDeleteParameter.java` | `ffb-server` | `src/db/delete/db_team_setups_delete_parameter.rs` | ~ |  |
| `server/db/delete/DbUserSettingsDelete.java` | `ffb-server` | `src/db/delete/db_user_settings_delete.rs` | ~ |  |
| `server/db/delete/DbUserSettingsDeleteParameter.java` | `ffb-server` | `src/db/delete/db_user_settings_delete_parameter.rs` | ~ |  |
| `server/db/delete/DefaultDbUpdateParameter.java` | `ffb-server` | `src/db/delete/default_db_update_parameter.rs` | ~ |  |
| `server/db/IDbStatementFactory.java` | `ffb-server` | `src/db/i_db_statement_factory.rs` | ~ |  |
| `server/db/IDbTableCoaches.java` | `ffb-server` | `src/db/i_db_table_coaches.rs` | ~ |  |
| `server/db/IDbTableGamesInfo.java` | `ffb-server` | `src/db/i_db_table_games_info.rs` | ~ |  |
| `server/db/IDbTableGamesSerialized.java` | `ffb-server` | `src/db/i_db_table_games_serialized.rs` | ~ |  |
| `server/db/IDbTablePlayerMarkers.java` | `ffb-server` | `src/db/i_db_table_player_markers.rs` | ~ |  |
| `server/db/IDbTableTeamSetups.java` | `ffb-server` | `src/db/i_db_table_team_setups.rs` | ~ |  |
| `server/db/IDbTableUserSettings.java` | `ffb-server` | `src/db/i_db_table_user_settings.rs` | ~ |  |
| `server/db/IDbUpdateParameter.java` | `ffb-server` | `src/db/i_db_update_parameter.rs` | ~ |  |
| `server/db/IDbUpdateParameterList.java` | `ffb-server` | `src/db/i_db_update_parameter_list.rs` | ~ |  |
| `server/db/IDbUpdateWithGameState.java` | `ffb-server` | `src/db/i_db_update_with_game_state.rs` | ~ |  |
| `server/db/insert/DbGamesSerializedInsert.java` | `ffb-server` | `src/db/insert/db_games_serialized_insert.rs` | ~ |  |
| `server/db/insert/DbGamesSerializedInsertParameter.java` | `ffb-server` | `src/db/insert/db_games_serialized_insert_parameter.rs` | ~ |  |
| `server/db/insert/DbPlayerMarkersInsert.java` | `ffb-server` | `src/db/insert/db_player_markers_insert.rs` | ~ |  |
| `server/db/insert/DbPlayerMarkersInsertParameter.java` | `ffb-server` | `src/db/insert/db_player_markers_insert_parameter.rs` | ~ |  |
| `server/db/insert/DbPlayerMarkersInsertParameterList.java` | `ffb-server` | `src/db/insert/db_player_markers_insert_parameter_list.rs` | ~ |  |
| `server/db/insert/DbTeamSetupsInsert.java` | `ffb-server` | `src/db/insert/db_team_setups_insert.rs` | ~ |  |
| `server/db/insert/DbTeamSetupsInsertParameter.java` | `ffb-server` | `src/db/insert/db_team_setups_insert_parameter.rs` | ~ |  |
| `server/db/insert/DbUserSettingsInsert.java` | `ffb-server` | `src/db/insert/db_user_settings_insert.rs` | ~ |  |
| `server/db/insert/DbUserSettingsInsertParameter.java` | `ffb-server` | `src/db/insert/db_user_settings_insert_parameter.rs` | ~ |  |
| `server/db/insert/DbUserSettingsInsertParameterList.java` | `ffb-server` | `src/db/insert/db_user_settings_insert_parameter_list.rs` | ~ |  |
| `server/db/query/DbAdminListByIdQuery.java` | `ffb-server` | `src/db/query/db_admin_list_by_id_query.rs` | ~ |  |
| `server/db/query/DbAdminListByStatusQuery.java` | `ffb-server` | `src/db/query/db_admin_list_by_status_query.rs` | ~ |  |
| `server/db/query/DbGameListQueryOpenGamesByCoach.java` | `ffb-server` | `src/db/query/db_game_list_query_open_games_by_coach.rs` | ~ |  |
| `server/db/query/DbGamesInfoInsertQuery.java` | `ffb-server` | `src/db/query/db_games_info_insert_query.rs` | ~ |  |
| `server/db/query/DbGamesSerializedQuery.java` | `ffb-server` | `src/db/query/db_games_serialized_query.rs` | ~ |  |
| `server/db/query/DbPasswordForCoachQuery.java` | `ffb-server` | `src/db/query/db_password_for_coach_query.rs` | ~ |  |
| `server/db/query/DbPlayerMarkersQuery.java` | `ffb-server` | `src/db/query/db_player_markers_query.rs` | ~ |  |
| `server/db/query/DbTeamSetupsForTeamQuery.java` | `ffb-server` | `src/db/query/db_team_setups_for_team_query.rs` | ~ |  |
| `server/db/query/DbTeamSetupsQuery.java` | `ffb-server` | `src/db/query/db_team_setups_query.rs` | ~ |  |
| `server/db/query/DbTestGameListQuery.java` | `ffb-server` | `src/db/query/db_test_game_list_query.rs` | ~ |  |
| `server/db/query/DbUserSettingsQuery.java` | `ffb-server` | `src/db/query/db_user_settings_query.rs` | ~ |  |
| `server/db/update/DbGamesInfoUpdate.java` | `ffb-server` | `src/db/update/db_games_info_update.rs` | ~ |  |
| `server/db/update/DbGamesInfoUpdateParameter.java` | `ffb-server` | `src/db/update/db_games_info_update_parameter.rs` | ~ |  |
| `server/db/update/DbGamesSerializedUpdate.java` | `ffb-server` | `src/db/update/db_games_serialized_update.rs` | ~ |  |
| `server/db/update/DbGamesSerializedUpdateParameter.java` | `ffb-server` | `src/db/update/db_games_serialized_update_parameter.rs` | ~ |  |

### server/factory/ (9 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/factory/bb2025/DeferredCommandFactory.java` | `ffb-engine` | `src/factory/bb2025/deferred_command_factory.rs` | ✓ |  |
| `server/factory/bb2025/DeferredCommandIdFactory.java` | `ffb-engine` | `src/factory/bb2025/deferred_command_id_factory.rs` | ✓ |  |
| `server/factory/CardHandlerFactory.java` | `ffb-engine` | `src/factory/card_handler_factory.rs` | ✓ |  |
| `server/factory/InjuryTypeServerFactory.java` | `—` | `replaced by injury::make_injury_type (ffb-engine injury.rs)` | — |  |
| `server/factory/mixed/PrayerHandlerFactory.java` | `ffb-engine` | `src/factory/mixed/prayer_handler_factory.rs` | ✓ |  |
| `server/factory/ObserverFactory.java` | `ffb-engine` | `src/factory/observer_factory.rs` | ✓ |  |
| `server/factory/SequenceGeneratorFactory.java` | `ffb-engine` | `src/factory/sequence_generator_factory.rs` | ✓ |  |
| `server/factory/StepActionFactory.java` | `ffb-engine` | `src/factory/step_action_factory.rs` | ✓ |  |
| `server/factory/StepIdFactory.java` | `ffb-engine` | `src/factory/step_id_factory.rs` | ✓ |  |

### server/handler/ (108 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/handler/AbstractServerCommandHandlerSketch.java` | `ffb-server` | `src/handler/abstract_server_command_handler_sketch.rs` | ~ |  |
| `server/handler/IReceivedCommandHandler.java` | `ffb-server` | `src/handler/i_received_command_handler.rs` | ~ |  |
| `server/handler/RedeployHandler.java` | `ffb-server` | `src/handler/redeploy_handler.rs` | ~ |  |
| `server/handler/ServerCommandHandler.java` | `ffb-server` | `src/handler/server_command_handler.rs` | ~ |  |
| `server/handler/ServerCommandHandlerAddLoadedTeam.java` | `ffb-server` | `src/handler/server_command_handler_add_loaded_team.rs` | ~ |  |
| `server/handler/ServerCommandHandlerAddSketch.java` | `ffb-server` | `src/handler/server_command_handler_add_sketch.rs` | ~ |  |
| `server/handler/ServerCommandHandlerApplyAutomatedPlayerMarkings.java` | `ffb-server` | `src/handler/server_command_handler_apply_automated_player_markings.rs` | ~ |  |
| `server/handler/ServerCommandHandlerCalculateAutomaticPlayerMarkings.java` | `ffb-server` | `src/handler/server_command_handler_calculate_automatic_player_markings.rs` | ~ |  |
| `server/handler/ServerCommandHandlerClearSketches.java` | `ffb-server` | `src/handler/server_command_handler_clear_sketches.rs` | ~ |  |
| `server/handler/ServerCommandHandlerCloseGame.java` | `ffb-server` | `src/handler/server_command_handler_close_game.rs` | ~ |  |
| `server/handler/ServerCommandHandlerCloseSession.java` | `ffb-server` | `src/handler/server_command_handler_close_session.rs` | ~ |  |
| `server/handler/ServerCommandHandlerDeleteGame.java` | `ffb-server` | `src/handler/server_command_handler_delete_game.rs` | ~ |  |
| `server/handler/ServerCommandHandlerFactory.java` | `ffb-server` | `src/handler/server_command_handler_factory.rs` | ~ |  |
| `server/handler/ServerCommandHandlerFumbblGameChecked.java` | `ffb-server` | `src/handler/server_command_handler_fumbbl_game_checked.rs` | ~ |  |
| `server/handler/ServerCommandHandlerFumbblTeamLoaded.java` | `ffb-server` | `src/handler/server_command_handler_fumbbl_team_loaded.rs` | ~ |  |
| `server/handler/ServerCommandHandlerJoin.java` | `ffb-server` | `src/handler/server_command_handler_join.rs` | ~ |  |
| `server/handler/ServerCommandHandlerJoinApproved.java` | `ffb-server` | `src/handler/server_command_handler_join_approved.rs` | ~ |  |
| `server/handler/ServerCommandHandlerJoinReplay.java` | `ffb-server` | `src/handler/server_command_handler_join_replay.rs` | ~ |  |
| `server/handler/ServerCommandHandlerLoadAutomaticPlayerMarkings.java` | `ffb-server` | `src/handler/server_command_handler_load_automatic_player_markings.rs` | ~ |  |
| `server/handler/ServerCommandHandlerPasswordChallenge.java` | `ffb-server` | `src/handler/server_command_handler_password_challenge.rs` | ~ |  |
| `server/handler/ServerCommandHandlerPing.java` | `ffb-server` | `src/handler/server_command_handler_ping.rs` | ~ |  |
| `server/handler/ServerCommandHandlerRemoveSketches.java` | `ffb-server` | `src/handler/server_command_handler_remove_sketches.rs` | ~ |  |
| `server/handler/ServerCommandHandlerReplay.java` | `ffb-server` | `src/handler/server_command_handler_replay.rs` | ~ |  |
| `server/handler/ServerCommandHandlerReplayLoaded.java` | `ffb-server` | `src/handler/server_command_handler_replay_loaded.rs` | ~ |  |
| `server/handler/ServerCommandHandlerReplayStatus.java` | `ffb-server` | `src/handler/server_command_handler_replay_status.rs` | ~ |  |
| `server/handler/ServerCommandHandlerRequestVersion.java` | `ffb-server` | `src/handler/server_command_handler_request_version.rs` | ~ |  |
| `server/handler/ServerCommandHandlerScheduleGame.java` | `ffb-server` | `src/handler/server_command_handler_schedule_game.rs` | ~ |  |
| `server/handler/ServerCommandHandlerSetMarker.java` | `ffb-server` | `src/handler/server_command_handler_set_marker.rs` | ~ |  |
| `server/handler/ServerCommandHandlerSetPreventSketching.java` | `ffb-server` | `src/handler/server_command_handler_set_prevent_sketching.rs` | ~ |  |
| `server/handler/ServerCommandHandlerSketchAddCoordinate.java` | `ffb-server` | `src/handler/server_command_handler_sketch_add_coordinate.rs` | ~ |  |
| `server/handler/ServerCommandHandlerSketchSetColor.java` | `ffb-server` | `src/handler/server_command_handler_sketch_set_color.rs` | ~ |  |
| `server/handler/ServerCommandHandlerSketchSetLabel.java` | `ffb-server` | `src/handler/server_command_handler_sketch_set_label.rs` | ~ |  |
| `server/handler/ServerCommandHandlerSocketClosed.java` | `ffb-server` | `src/handler/server_command_handler_socket_closed.rs` | ~ |  |
| `server/handler/ServerCommandHandlerTalk.java` | `ffb-server` | `src/handler/server_command_handler_talk.rs` | ~ |  |
| `server/handler/ServerCommandHandlerTransferControl.java` | `ffb-server` | `src/handler/server_command_handler_transfer_control.rs` | ~ |  |
| `server/handler/ServerCommandHandlerUpdatePlayerMarkings.java` | `ffb-server` | `src/handler/server_command_handler_update_player_markings.rs` | ~ |  |
| `server/handler/ServerCommandHandlerUploadGame.java` | `ffb-server` | `src/handler/server_command_handler_upload_game.rs` | ~ |  |
| `server/handler/ServerCommandHandlerUserSettings.java` | `ffb-server` | `src/handler/server_command_handler_user_settings.rs` | ~ |  |
| `server/handler/talk/CommandAdapter.java` | `ffb-server` | `src/handler/talk/command_adapter.rs` | ~ |  |
| `server/handler/talk/DecoratingCommandAdapter.java` | `ffb-server` | `src/handler/talk/decorating_command_adapter.rs` | ~ |  |
| `server/handler/talk/IdentityCommandAdapter.java` | `ffb-server` | `src/handler/talk/identity_command_adapter.rs` | ~ |  |
| `server/handler/talk/TalkHandler.java` | `ffb-server` | `src/handler/talk/talk_handler.rs` | ~ |  |
| `server/handler/talk/TalkHandlerActivated.java` | `ffb-server` | `src/handler/talk/talk_handler_activated.rs` | ~ |  |
| `server/handler/talk/TalkHandlerActivatedLive.java` | `ffb-server` | `src/handler/talk/talk_handler_activated_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerActivatedTest.java` | `ffb-server` | `src/handler/talk/talk_handler_activated_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerBox.java` | `ffb-server` | `src/handler/talk/talk_handler_box.rs` | ~ |  |
| `server/handler/talk/TalkHandlerBoxLive.java` | `ffb-server` | `src/handler/talk/talk_handler_box_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerBoxTest.java` | `ffb-server` | `src/handler/talk/talk_handler_box_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerCard.java` | `ffb-server` | `src/handler/talk/talk_handler_card.rs` | ~ |  |
| `server/handler/talk/TalkHandlerEmote.java` | `ffb-server` | `src/handler/talk/talk_handler_emote.rs` | ~ |  |
| `server/handler/talk/TalkHandlerGameId.java` | `ffb-server` | `src/handler/talk/talk_handler_game_id.rs` | ~ |  |
| `server/handler/talk/TalkHandlerGames.java` | `ffb-server` | `src/handler/talk/talk_handler_games.rs` | ~ |  |
| `server/handler/talk/TalkHandlerInjury.java` | `ffb-server` | `src/handler/talk/talk_handler_injury.rs` | ~ |  |
| `server/handler/talk/TalkHandlerInjuryLive.java` | `ffb-server` | `src/handler/talk/talk_handler_injury_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerInjuryTest.java` | `ffb-server` | `src/handler/talk/talk_handler_injury_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerMessage.java` | `ffb-server` | `src/handler/talk/talk_handler_message.rs` | ~ |  |
| `server/handler/talk/TalkHandlerMoveBall.java` | `ffb-server` | `src/handler/talk/talk_handler_move_ball.rs` | ~ |  |
| `server/handler/talk/TalkHandlerMoveBallLive.java` | `ffb-server` | `src/handler/talk/talk_handler_move_ball_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerMoveBallTest.java` | `ffb-server` | `src/handler/talk/talk_handler_move_ball_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerMovePlayer.java` | `ffb-server` | `src/handler/talk/talk_handler_move_player.rs` | ~ |  |
| `server/handler/talk/TalkHandlerMovePlayerLive.java` | `ffb-server` | `src/handler/talk/talk_handler_move_player_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerMovePlayerTest.java` | `ffb-server` | `src/handler/talk/talk_handler_move_player_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerOption.java` | `ffb-server` | `src/handler/talk/talk_handler_option.rs` | ~ |  |
| `server/handler/talk/TalkHandlerOptions.java` | `ffb-server` | `src/handler/talk/talk_handler_options.rs` | ~ |  |
| `server/handler/talk/TalkHandlerPlayingLive.java` | `ffb-server` | `src/handler/talk/talk_handler_playing_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerPrayer.java` | `ffb-server` | `src/handler/talk/talk_handler_prayer.rs` | ~ |  |
| `server/handler/talk/TalkHandlerProne.java` | `ffb-server` | `src/handler/talk/talk_handler_prone.rs` | ~ |  |
| `server/handler/talk/TalkHandlerProneLive.java` | `ffb-server` | `src/handler/talk/talk_handler_prone_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerProneTest.java` | `ffb-server` | `src/handler/talk/talk_handler_prone_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerRedeploy.java` | `ffb-server` | `src/handler/talk/talk_handler_redeploy.rs` | ~ |  |
| `server/handler/talk/TalkHandlerReRoll.java` | `ffb-server` | `src/handler/talk/talk_handler_re_roll.rs` | ~ |  |
| `server/handler/talk/TalkHandlerReRollLive.java` | `ffb-server` | `src/handler/talk/talk_handler_re_roll_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerReRollTest.java` | `ffb-server` | `src/handler/talk/talk_handler_re_roll_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerResetStateLive.java` | `ffb-server` | `src/handler/talk/talk_handler_reset_state_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerRoll.java` | `ffb-server` | `src/handler/talk/talk_handler_roll.rs` | ~ |  |
| `server/handler/talk/TalkHandlerSetBall.java` | `ffb-server` | `src/handler/talk/talk_handler_set_ball.rs` | ~ |  |
| `server/handler/talk/TalkHandlerSetBallLive.java` | `ffb-server` | `src/handler/talk/talk_handler_set_ball_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerSetBallTest.java` | `ffb-server` | `src/handler/talk/talk_handler_set_ball_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerSetPlayer.java` | `ffb-server` | `src/handler/talk/talk_handler_set_player.rs` | ~ |  |
| `server/handler/talk/TalkHandlerSetPlayerLive.java` | `ffb-server` | `src/handler/talk/talk_handler_set_player_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerSetPlayerTest.java` | `ffb-server` | `src/handler/talk/talk_handler_set_player_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerSkill.java` | `ffb-server` | `src/handler/talk/talk_handler_skill.rs` | ~ |  |
| `server/handler/talk/TalkHandlerSkillLive.java` | `ffb-server` | `src/handler/talk/talk_handler_skill_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerSkillTest.java` | `ffb-server` | `src/handler/talk/talk_handler_skill_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerSound.java` | `ffb-server` | `src/handler/talk/talk_handler_sound.rs` | ~ |  |
| `server/handler/talk/TalkHandlerSounds.java` | `ffb-server` | `src/handler/talk/talk_handler_sounds.rs` | ~ |  |
| `server/handler/talk/TalkHandlerSpecs.java` | `ffb-server` | `src/handler/talk/talk_handler_specs.rs` | ~ |  |
| `server/handler/talk/TalkHandlerStandup.java` | `ffb-server` | `src/handler/talk/talk_handler_standup.rs` | ~ |  |
| `server/handler/talk/TalkHandlerStandupLive.java` | `ffb-server` | `src/handler/talk/talk_handler_standup_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerStandupTest.java` | `ffb-server` | `src/handler/talk/talk_handler_standup_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerStat.java` | `ffb-server` | `src/handler/talk/talk_handler_stat.rs` | ~ |  |
| `server/handler/talk/TalkHandlerStatLive.java` | `ffb-server` | `src/handler/talk/talk_handler_stat_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerStatTest.java` | `ffb-server` | `src/handler/talk/talk_handler_stat_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerStun.java` | `ffb-server` | `src/handler/talk/talk_handler_stun.rs` | ~ |  |
| `server/handler/talk/TalkHandlerStunLive.java` | `ffb-server` | `src/handler/talk/talk_handler_stun_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerStunTest.java` | `ffb-server` | `src/handler/talk/talk_handler_stun_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerTurnLive.java` | `ffb-server` | `src/handler/talk/talk_handler_turn_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerTurnMode.java` | `ffb-server` | `src/handler/talk/talk_handler_turn_mode.rs` | ~ |  |
| `server/handler/talk/TalkHandlerTurnModeLive.java` | `ffb-server` | `src/handler/talk/talk_handler_turn_mode_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerTurnModelTest.java` | `ffb-server` | `src/handler/talk/talk_handler_turn_model_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerTurnTest.java` | `ffb-server` | `src/handler/talk/talk_handler_turn_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerUsedActions.java` | `ffb-server` | `src/handler/talk/talk_handler_used_actions.rs` | ~ |  |
| `server/handler/talk/TalkHandlerUsedActionsLive.java` | `ffb-server` | `src/handler/talk/talk_handler_used_actions_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerUsedActionsTest.java` | `ffb-server` | `src/handler/talk/talk_handler_used_actions_test.rs` | ~ |  |
| `server/handler/talk/TalkHandlerWeather.java` | `ffb-server` | `src/handler/talk/talk_handler_weather.rs` | ~ |  |
| `server/handler/talk/TalkHandlerWeatherLive.java` | `ffb-server` | `src/handler/talk/talk_handler_weather_live.rs` | ~ |  |
| `server/handler/talk/TalkHandlerWeatherTest.java` | `ffb-server` | `src/handler/talk/talk_handler_weather_test.rs` | ~ |  |
| `server/handler/talk/TalkRequirements.java` | `ffb-server` | `src/handler/talk/talk_requirements.rs` | ~ |  |

### server/inducements/ (75 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/inducements/bb2016/cards/ChopBlockHandler.java` | `ffb-engine` | `src/inducements/bb2016/cards/chop_block_handler.rs` | ✓ |  |
| `server/inducements/bb2016/cards/CustardPieHandler.java` | `ffb-engine` | `src/inducements/bb2016/cards/custard_pie_handler.rs` | ✓ |  |
| `server/inducements/bb2016/cards/DistractHandler.java` | `ffb-engine` | `src/inducements/bb2016/cards/distract_handler.rs` | ✓ |  |
| `server/inducements/bb2016/cards/ForceShieldHandler.java` | `ffb-engine` | `src/inducements/bb2016/cards/force_shield_handler.rs` | ✓ |  |
| `server/inducements/bb2016/cards/IllegalSubstitutionHandler.java` | `ffb-engine` | `src/inducements/bb2016/cards/illegal_substitution_handler.rs` | ✓ |  |
| `server/inducements/bb2016/cards/PitTrapHandler.java` | `ffb-engine` | `src/inducements/bb2016/cards/pit_trap_handler.rs` | ✓ |  |
| `server/inducements/bb2016/cards/RabbitsFootHandler.java` | `ffb-engine` | `src/inducements/bb2016/cards/rabbits_foot_handler.rs` | ✓ |  |
| `server/inducements/bb2016/cards/WitchBrewHandler.java` | `ffb-engine` | `src/inducements/bb2016/cards/witch_brew_handler.rs` | ✓ |  |
| `server/inducements/bb2020/cards/ChopBlockHandler.java` | `ffb-engine` | `src/inducements/bb2020/cards/chop_block_handler.rs` | ✓ |  |
| `server/inducements/bb2020/cards/CustardPieHandler.java` | `ffb-engine` | `src/inducements/bb2020/cards/custard_pie_handler.rs` | ✓ |  |
| `server/inducements/bb2020/cards/DistractHandler.java` | `ffb-engine` | `src/inducements/bb2020/cards/distract_handler.rs` | ✓ |  |
| `server/inducements/bb2020/cards/ForceShieldHandler.java` | `ffb-engine` | `src/inducements/bb2020/cards/force_shield_handler.rs` | ✓ |  |
| `server/inducements/bb2020/cards/IllegalSubstitutionHandler.java` | `ffb-engine` | `src/inducements/bb2020/cards/illegal_substitution_handler.rs` | ✓ |  |
| `server/inducements/bb2020/cards/PitTrapHandler.java` | `ffb-engine` | `src/inducements/bb2020/cards/pit_trap_handler.rs` | ✓ |  |
| `server/inducements/bb2020/cards/RabbitsFootHandler.java` | `ffb-engine` | `src/inducements/bb2020/cards/rabbits_foot_handler.rs` | ✓ |  |
| `server/inducements/bb2020/cards/WitchBrewHandler.java` | `ffb-engine` | `src/inducements/bb2020/cards/witch_brew_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/BadHabitsHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/bad_habits_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/BlessedStatueOfNuffleHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/blessed_statue_of_nuffle_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/FanInteractionHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/fan_interaction_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/FoulingFrenzyHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/fouling_frenzy_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/FriendsWithTheRefHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/friends_with_the_ref_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/GreasyCleatsHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/greasy_cleats_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/IntensiveTrainingHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/intensive_training_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/IronManHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/iron_man_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/KnuckleDustersHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/knuckle_dusters_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/MolesUnderThePitchHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/moles_under_the_pitch_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/NecessaryViolenceHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/necessary_violence_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/OpponentPlayerSelector.java` | `ffb-engine` | `src/inducements/bb2020/prayers/opponent_player_selector.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/PerfectPassingHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/perfect_passing_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/PlayerSelector.java` | `ffb-engine` | `src/inducements/bb2020/prayers/player_selector.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/StilettoHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/stiletto_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/ThrowARockHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/throw_a_rock_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/TreacherousTrapdoorHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/treacherous_trapdoor_handler.rs` | ✓ |  |
| `server/inducements/bb2020/prayers/UnderScrutinyHandler.java` | `ffb-engine` | `src/inducements/bb2020/prayers/under_scrutiny_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/BadHabitsHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/bad_habits_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/BlessedStatueOfNuffleHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/blessed_statue_of_nuffle_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/DazzlingCatchingHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/dazzling_catching_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/FanInteractionHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/fan_interaction_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/FoulingFrenzyHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/fouling_frenzy_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/FriendsWithTheRefHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/friends_with_the_ref_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/GreasyCleatsHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/greasy_cleats_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/IntensiveTrainingHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/intensive_training_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/IronManHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/iron_man_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/KnuckleDustersHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/knuckle_dusters_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/MolesUnderThePitchHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/moles_under_the_pitch_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/OpponentPlayerSelector.java` | `ffb-engine` | `src/inducements/bb2025/prayers/opponent_player_selector.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/PerfectPassingHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/perfect_passing_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/PlayerSelector.java` | `ffb-engine` | `src/inducements/bb2025/prayers/player_selector.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/StilettoHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/stiletto_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/ThrowARockHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/throw_a_rock_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/TreacherousTrapdoorHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/treacherous_trapdoor_handler.rs` | ✓ |  |
| `server/inducements/bb2025/prayers/UnderScrutinyHandler.java` | `ffb-engine` | `src/inducements/bb2025/prayers/under_scrutiny_handler.rs` | ✓ |  |
| `server/inducements/CardHandler.java` | `ffb-engine` | `src/inducements/card_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/BadHabitsHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/bad_habits_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/BlessedStatueOfNuffleHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/blessed_statue_of_nuffle_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/DialogPrayerHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/dialog_prayer_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/EnhancementRemover.java` | `ffb-engine` | `src/inducements/mixed/prayers/enhancement_remover.rs` | ✓ |  |
| `server/inducements/mixed/prayers/FanInteractionHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/fan_interaction_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/FoulingFrenzyHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/fouling_frenzy_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/FriendsWithTheRefHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/friends_with_the_ref_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/GreasyCleatsHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/greasy_cleats_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/IntensiveTrainingHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/intensive_training_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/IronManHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/iron_man_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/KnuckleDustersHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/knuckle_dusters_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/MolesUnderThePitchHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/moles_under_the_pitch_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/PerfectPassingHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/perfect_passing_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/PlayerSelector.java` | `ffb-engine` | `src/inducements/mixed/prayers/player_selector.rs` | ✓ |  |
| `server/inducements/mixed/prayers/PrayerDialogSelection.java` | `ffb-engine` | `src/inducements/mixed/prayers/prayer_dialog_selection.rs` | ✓ |  |
| `server/inducements/mixed/prayers/PrayerHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/prayer_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/RandomSelectionPrayerHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/random_selection_prayer_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/SelectPlayerPrayerHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/select_player_prayer_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/StilettoHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/stiletto_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/ThrowARockHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/throw_a_rock_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/TreacherousTrapdoorHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/treacherous_trapdoor_handler.rs` | ✓ |  |
| `server/inducements/mixed/prayers/UnderScrutinyHandler.java` | `ffb-engine` | `src/inducements/mixed/prayers/under_scrutiny_handler.rs` | ✓ |  |

### server/injury/ (68 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/injury/injuryType/InjuryTypeBallAndChain.java` | `ffb-engine` | `src/injury/injuryType/injury_type_ball_and_chain.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeBitten.java` | `ffb-engine` | `src/injury/injuryType/injury_type_bitten.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeBlock.java` | `ffb-engine` | `src/injury/injuryType/injury_type_block.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeBlockProne.java` | `ffb-engine` | `src/injury/injuryType/injury_type_block_prone.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeBlockProneForSpp.java` | `ffb-engine` | `src/injury/injuryType/injury_type_block_prone_for_spp.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeBlockStunned.java` | `ffb-engine` | `src/injury/injuryType/injury_type_block_stunned.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeBlockStunnedForSpp.java` | `ffb-engine` | `src/injury/injuryType/injury_type_block_stunned_for_spp.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeBomb.java` | `ffb-engine` | `src/injury/injuryType/injury_type_bomb.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeBombWithModifier.java` | `ffb-engine` | `src/injury/injuryType/injury_type_bomb_with_modifier.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeBombWithModifierForSpp.java` | `ffb-engine` | `src/injury/injuryType/injury_type_bomb_with_modifier_for_spp.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeBreatheFire.java` | `ffb-engine` | `src/injury/injuryType/injury_type_breathe_fire.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeBreatheFireForSpp.java` | `ffb-engine` | `src/injury/injuryType/injury_type_breathe_fire_for_spp.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeChainsaw.java` | `ffb-engine` | `src/injury/injuryType/injury_type_chainsaw.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeChainsawForSpp.java` | `ffb-engine` | `src/injury/injuryType/injury_type_chainsaw_for_spp.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeCrowd.java` | `ffb-engine` | `src/injury/injuryType/injury_type_crowd.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeCrowdPush.java` | `ffb-engine` | `src/injury/injuryType/injury_type_crowd_push.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeCrowdPushForSpp.java` | `ffb-engine` | `src/injury/injuryType/injury_type_crowd_push_for_spp.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeDropDodge.java` | `ffb-engine` | `src/injury/injuryType/injury_type_drop_dodge.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeDropDodgeForSpp.java` | `ffb-engine` | `src/injury/injuryType/injury_type_drop_dodge_for_spp.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeDropGFI.java` | `ffb-engine` | `src/injury/injuryType/injury_type_drop_gfi.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeDropJump.java` | `ffb-engine` | `src/injury/injuryType/injury_type_drop_jump.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeEatPlayer.java` | `ffb-engine` | `src/injury/injuryType/injury_type_eat_player.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeFireball.java` | `ffb-engine` | `src/injury/injuryType/injury_type_fireball.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeFoul.java` | `ffb-engine` | `src/injury/injuryType/injury_type_foul.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeFoulForSpp.java` | `ffb-engine` | `src/injury/injuryType/injury_type_foul_for_spp.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeFumbledKtm.java` | `ffb-engine` | `src/injury/injuryType/injury_type_fumbled_ktm.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeFumbledKtmApoKo.java` | `ffb-engine` | `src/injury/injuryType/injury_type_fumbled_ktm_apo_ko.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeKegHit.java` | `ffb-engine` | `src/injury/injuryType/injury_type_keg_hit.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeKTMCrowd.java` | `ffb-engine` | `src/injury/injuryType/injury_type_ktm_crowd.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeKTMInjury.java` | `ffb-engine` | `src/injury/injuryType/injury_type_ktm_injury.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeLightning.java` | `ffb-engine` | `src/injury/injuryType/injury_type_lightning.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypePilingOnArmour.java` | `ffb-engine` | `src/injury/injuryType/injury_type_piling_on_armour.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypePilingOnInjury.java` | `ffb-engine` | `src/injury/injuryType/injury_type_piling_on_injury.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypePilingOnKnockedOut.java` | `ffb-engine` | `src/injury/injuryType/injury_type_piling_on_knocked_out.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeProjectileVomit.java` | `ffb-engine` | `src/injury/injuryType/injury_type_projectile_vomit.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeQuickBite.java` | `ffb-engine` | `src/injury/injuryType/injury_type_quick_bite.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeSabotaged.java` | `ffb-engine` | `src/injury/injuryType/injury_type_sabotaged.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeSaboteur.java` | `ffb-engine` | `src/injury/injuryType/injury_type_saboteur.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeServer.java` | `ffb-engine` | `src/injury/injuryType/injury_type_server.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeStab.java` | `ffb-engine` | `src/injury/injuryType/injury_type_stab.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeStabForSpp.java` | `ffb-engine` | `src/injury/injuryType/injury_type_stab_for_spp.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeThenIStartedBlastin.java` | `ffb-engine` | `src/injury/injuryType/injury_type_then_i_started_blastin.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeThrowARock.java` | `ffb-engine` | `src/injury/injuryType/injury_type_throw_a_rock.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeThrowARockStalling.java` | `ffb-engine` | `src/injury/injuryType/injury_type_throw_a_rock_stalling.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeTrapDoorFall.java` | `ffb-engine` | `src/injury/injuryType/injury_type_trap_door_fall.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeTrapDoorFallForSpp.java` | `ffb-engine` | `src/injury/injuryType/injury_type_trap_door_fall_for_spp.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeTTMHitPlayer.java` | `ffb-engine` | `src/injury/injuryType/injury_type_ttm_hit_player.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeTTMHitPlayerForSpp.java` | `ffb-engine` | `src/injury/injuryType/injury_type_ttm_hit_player_for_spp.rs` | ✓ |  |
| `server/injury/injuryType/InjuryTypeTTMLanding.java` | `ffb-engine` | `src/injury/injuryType/injury_type_ttm_landing.rs` | ✓ |  |
| `server/injury/injuryType/ModificationAwareInjuryTypeServer.java` | `ffb-engine` | `src/injury/injuryType/modification_aware_injury_type_server.rs` | ✓ |  |
| `server/injury/modification/AvOrInjModification.java` | `ffb-engine` | `src/injury/modification/av_or_inj_modification.rs` | ✓ |  |
| `server/injury/modification/bb2020/SlayerModification.java` | `ffb-engine` | `src/injury/modification/bb2020/slayer_modification.rs` | ✓ |  |
| `server/injury/modification/bb2020/ToxinConnoisseurModification.java` | `ffb-engine` | `src/injury/modification/bb2020/toxin_connoisseur_modification.rs` | ✓ |  |
| `server/injury/modification/bb2025/KrumpAndSmashModification.java` | `ffb-engine` | `src/injury/modification/bb2025/krump_and_smash_modification.rs` | ✓ |  |
| `server/injury/modification/bb2025/LoneFoulerModification.java` | `ffb-engine` | `src/injury/modification/bb2025/lone_fouler_modification.rs` | ✓ |  |
| `server/injury/modification/bb2025/MasterAssassinModification.java` | `ffb-engine` | `src/injury/modification/bb2025/master_assassin_modification.rs` | ✓ |  |
| `server/injury/modification/bb2025/RerollArmourModification.java` | `ffb-engine` | `src/injury/modification/bb2025/reroll_armour_modification.rs` | ✓ |  |
| `server/injury/modification/bb2025/SlayerModification.java` | `ffb-engine` | `src/injury/modification/bb2025/slayer_modification.rs` | ✓ |  |
| `server/injury/modification/bb2025/ToxinConnoisseurModification.java` | `ffb-engine` | `src/injury/modification/bb2025/toxin_connoisseur_modification.rs` | ✓ |  |
| `server/injury/modification/BrutalBlockModification.java` | `ffb-engine` | `src/injury/modification/brutal_block_modification.rs` | ✓ |  |
| `server/injury/modification/CrushingBlowModification.java` | `ffb-engine` | `src/injury/modification/crushing_blow_modification.rs` | ✓ |  |
| `server/injury/modification/GhostlyFlamesModification.java` | `ffb-engine` | `src/injury/modification/ghostly_flames_modification.rs` | ✓ |  |
| `server/injury/modification/InjuryContextModification.java` | `ffb-engine` | `src/injury/modification/injury_context_modification.rs` | ✓ |  |
| `server/injury/modification/MasterAssassinModification.java` | `ffb-engine` | `src/injury/modification/master_assassin_modification.rs` | ✓ |  |
| `server/injury/modification/ModificationParams.java` | `ffb-engine` | `src/injury/modification/modification_params.rs` | ✓ |  |
| `server/injury/modification/OldProModification.java` | `ffb-engine` | `src/injury/modification/old_pro_modification.rs` | ✓ |  |
| `server/injury/modification/OldProModificationParams.java` | `ffb-engine` | `src/injury/modification/old_pro_modification_params.rs` | ✓ |  |
| `server/injury/modification/SavageMaulingModification.java` | `ffb-engine` | `src/injury/modification/savage_mauling_modification.rs` | ✓ |  |

### server/marking/ (4 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/marking/ApplyTo.java` | `ffb-engine` | `src/marking/apply_to.rs` | ✓ |  |
| `server/marking/AutoMarkingConfig.java` | `ffb-engine` | `src/marking/auto_marking_config.rs` | ✓ |  |
| `server/marking/AutoMarkingRecord.java` | `ffb-engine` | `src/marking/auto_marking_record.rs` | ✓ |  |
| `server/marking/MarkerGenerator.java` | `ffb-engine` | `src/marking/marker_generator.rs` | ✓ |  |

### server/mechanic/ (10 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/mechanic/bb2016/RollMechanic.java` | `ffb-engine` | `src/mechanic/bb2016/roll_mechanic.rs` | ✓ |  |
| `server/mechanic/bb2020/RollMechanic.java` | `ffb-engine` | `src/mechanic/bb2020/roll_mechanic.rs` | ✓ |  |
| `server/mechanic/bb2025/RollMechanic.java` | `ffb-engine` | `src/mechanic/bb2025/roll_mechanic.rs` | ✓ |  |
| `server/mechanic/bb2025/SetupMechanic.java` | `ffb-engine` | `src/mechanic/bb2025/setup_mechanic.rs` | ✓ |  |
| `server/mechanic/bb2025/StateMechanic.java` | `ffb-engine` | `src/mechanic/bb2025/state_mechanic.rs` | ✓ |  |
| `server/mechanic/mixed/SetupMechanic.java` | `ffb-engine` | `src/mechanic/mixed/setup_mechanic.rs` | ✓ |  |
| `server/mechanic/mixed/StateMechanic.java` | `ffb-engine` | `src/mechanic/mixed/state_mechanic.rs` | ✓ |  |
| `server/mechanic/RollMechanic.java` | `ffb-engine` | `src/mechanic/roll_mechanic.rs` | ✓ |  |
| `server/mechanic/SetupMechanic.java` | `ffb-engine` | `src/mechanic/setup_mechanic.rs` | ✓ |  |
| `server/mechanic/StateMechanic.java` | `ffb-engine` | `src/mechanic/state_mechanic.rs` | ✓ |  |

### server/model/ (7 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/model/change/ChompRemovalObserver.java` | `ffb-engine` | `src/model/change/chomp_removal_observer.rs` | ✓ |  |
| `server/model/change/ConditionalModelChangeObserver.java` | `ffb-engine` | `src/model/change/conditional_model_change_observer.rs` | ✓ |  |
| `server/model/DropPlayerContext.java` | `ffb-engine` | `src/model/drop_player_context.rs` | ✓ |  |
| `server/model/DropPlayerContextBuilder.java` | `ffb-engine` | `src/model/drop_player_context_builder.rs` | ✓ |  |
| `server/model/SkillBehaviour.java` | `ffb-engine` | `src/model/skill_behaviour.rs` | ✓ |  |
| `server/model/SteadyFootingContext.java` | `ffb-engine` | `src/model/steady_footing_context.rs` | ✓ |  |
| `server/model/StepModifier.java` | `ffb-engine` | `src/model/step_modifier.rs` | ✓ |  |

### server/net/ (26 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/net/commands/InternalServerCommand.java` | `ffb-server` | `src/net/commands/internal_server_command.rs` | ~ |  |
| `server/net/commands/InternalServerCommandAddLoadedTeam.java` | `ffb-server` | `src/net/commands/internal_server_command_add_loaded_team.rs` | ~ |  |
| `server/net/commands/InternalServerCommandApplyAutomatedPlayerMarkings.java` | `ffb-server` | `src/net/commands/internal_server_command_apply_automated_player_markings.rs` | ~ |  |
| `server/net/commands/InternalServerCommandCalculateAutomaticPlayerMarkings.java` | `ffb-server` | `src/net/commands/internal_server_command_calculate_automatic_player_markings.rs` | ~ |  |
| `server/net/commands/InternalServerCommandClearCache.java` | `ffb-server` | `src/net/commands/internal_server_command_clear_cache.rs` | ~ |  |
| `server/net/commands/InternalServerCommandCloseGame.java` | `ffb-server` | `src/net/commands/internal_server_command_close_game.rs` | ~ |  |
| `server/net/commands/InternalServerCommandDeleteGame.java` | `ffb-server` | `src/net/commands/internal_server_command_delete_game.rs` | ~ |  |
| `server/net/commands/InternalServerCommandFumbblGameChecked.java` | `ffb-server` | `src/net/commands/internal_server_command_fumbbl_game_checked.rs` | ~ |  |
| `server/net/commands/InternalServerCommandFumbblGameCreated.java` | `ffb-server` | `src/net/commands/internal_server_command_fumbbl_game_created.rs` | ~ |  |
| `server/net/commands/InternalServerCommandFumbblTeamLoaded.java` | `ffb-server` | `src/net/commands/internal_server_command_fumbbl_team_loaded.rs` | ~ |  |
| `server/net/commands/InternalServerCommandJoinApproved.java` | `ffb-server` | `src/net/commands/internal_server_command_join_approved.rs` | ~ |  |
| `server/net/commands/InternalServerCommandReplayLoaded.java` | `ffb-server` | `src/net/commands/internal_server_command_replay_loaded.rs` | ~ |  |
| `server/net/commands/InternalServerCommandScheduleGame.java` | `ffb-server` | `src/net/commands/internal_server_command_schedule_game.rs` | ~ |  |
| `server/net/commands/InternalServerCommandSocketClosed.java` | `ffb-server` | `src/net/commands/internal_server_command_socket_closed.rs` | ~ |  |
| `server/net/commands/InternalServerCommandUploadGame.java` | `ffb-server` | `src/net/commands/internal_server_command_upload_game.rs` | ~ |  |
| `server/net/CommandServlet.java` | `ffb-server` | `src/net/command_servlet.rs` | ~ |  |
| `server/net/CommandSocket.java` | `ffb-server` | `src/net/command_socket.rs` | ~ |  |
| `server/net/FileServlet.java` | `ffb-server` | `src/net/file_servlet.rs` | ~ |  |
| `server/net/ReceivedCommand.java` | `ffb-server` | `src/net/received_command.rs` | ~ |  |
| `server/net/ReplaySessionManager.java` | `ffb-server` | `src/net/replay_session_manager.rs` | ~ |  |
| `server/net/ServerCommunication.java` | `ffb-server` | `src/net/server_communication.rs` | ~ |  |
| `server/net/ServerDbKeepAliveTask.java` | `ffb-server` | `src/net/server_db_keep_alive_task.rs` | ~ |  |
| `server/net/ServerGameTimeTask.java` | `ffb-server` | `src/net/server_game_time_task.rs` | ~ |  |
| `server/net/ServerNetworkEntropyTask.java` | `ffb-server` | `src/net/server_network_entropy_task.rs` | ~ |  |
| `server/net/SessionManager.java` | `ffb-server` | `src/net/session_manager.rs` | ~ |  |
| `server/net/SessionTimeoutTask.java` | `ffb-server` | `src/net/session_timeout_task.rs` | ~ |  |

### server/request/ (21 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/request/fumbbl/AbstractFumbblRequestLoadPlayerMarkings.java` | `ffb-server` | `src/request/fumbbl/abstract_fumbbl_request_load_player_markings.rs` | ~ |  |
| `server/request/fumbbl/FumbblGameState.java` | `ffb-server` | `src/request/fumbbl/fumbbl_game_state.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestCheckAuthorization.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_check_authorization.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestCheckGamestate.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_check_gamestate.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestCreateGamestate.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_create_gamestate.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestLoadPlayerMarkings.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_load_player_markings.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestLoadPlayerMarkingsForGameVersion.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_load_player_markings_for_game_version.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestLoadTeam.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_load_team.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestLoadTeamList.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_load_team_list.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestPasswordChallenge.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_password_challenge.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestRemoveGamestate.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_remove_gamestate.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestResumeGamestate.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_resume_gamestate.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestUpdateGamestate.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_update_gamestate.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestUploadResults.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_upload_results.rs` | ~ |  |
| `server/request/fumbbl/FumbblRequestUploadTalk.java` | `ffb-server` | `src/request/fumbbl/fumbbl_request_upload_talk.rs` | ~ |  |
| `server/request/fumbbl/FumbblResult.java` | `ffb-server` | `src/request/fumbbl/fumbbl_result.rs` | ~ |  |
| `server/request/fumbbl/UtilFumbblRequest.java` | `ffb-server` | `src/request/fumbbl/util_fumbbl_request.rs` | ~ |  |
| `server/request/ServerRequest.java` | `ffb-server` | `src/request/server_request.rs` | ~ |  |
| `server/request/ServerRequestLoadReplay.java` | `ffb-server` | `src/request/server_request_load_replay.rs` | ~ |  |
| `server/request/ServerRequestProcessor.java` | `ffb-server` | `src/request/server_request_processor.rs` | ~ |  |
| `server/request/ServerRequestSaveReplay.java` | `ffb-server` | `src/request/server_request_save_replay.rs` | ~ |  |

### server/skillbehaviour/ (1 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/skillbehaviour/StepHook.java` | `ffb-engine` | `src/skill_behaviour/step_hook.rs` | ✓ |  |

### server/skillbehaviour/bb2016/ (34 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/skillbehaviour/bb2016/AgilityIncreaseBehaviour.java` | `—` | `replaced by AgilityIncreaseModifier (ffb-engine skill_behaviour/bb2016/stat_increase_behaviours.rs)` | — |  |
| `server/skillbehaviour/bb2016/AnimosityBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/animosity_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/ArmourIncreaseBehaviour.java` | `ffb-engine` | `src/skill_behaviour/mixed/armour_increase_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/BloodLustBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/blood_lust_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/BombardierBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/bombardier_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/BoneHeadBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/bone_head_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/CatchBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/catch_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/DauntlessBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/dauntless_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/DivingTackleBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/diving_tackle_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/DodgeBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/dodge_behaviour.rs` | ~ |  |
| `server/skillbehaviour/bb2016/DumpOffBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/dump_off_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/FoulAppearanceBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/foul_appearance_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/GrabBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/grab_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/JumpUpBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/jump_up_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/LeapBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/leap_behaviour.rs` | ~ |  |
| `server/skillbehaviour/bb2016/MonstrousMouthBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/monstrous_mouth_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/MovementIncreaseBehaviour.java` | `ffb-engine` | `src/skill_behaviour/mixed/movement_increase_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/PassBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/pass_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/PilingOnBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/piling_on_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/ReallyStupidBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/really_stupid_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/SafeThrowBehaviour.java` | `—` | `replaced by step_hook::hooked_steps, bb2016 PassIntercept -> SAFE_THROW (ffb-engine skill_behaviour/step_hook.rs)` | — |  |
| `server/skillbehaviour/bb2016/ShadowingBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/shadowing_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/SideStepBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/side_step_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/SneakyGitBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/sneaky_git_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/StabBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/stab_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/StandFirmBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/stand_firm_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/StrengthIncreaseBehaviour.java` | `—` | `replaced by StrengthIncreaseModifier (ffb-engine skill_behaviour/bb2016/stat_increase_behaviours.rs)` | — |  |
| `server/skillbehaviour/bb2016/SwarmingBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/swarming_behaviour.rs` | ~ |  |
| `server/skillbehaviour/bb2016/SwoopBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/swoop_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/TakeRootBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/take_root_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/TentaclesBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/tentacles_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/ThrowTeamMateBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/throw_team_mate_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/WildAnimalBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/wild_animal_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2016/WrestleBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2016/wrestle_behaviour.rs` | ✓ |  |

### server/skillbehaviour/bb2020/ (39 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/skillbehaviour/bb2020/AbstractPassBehaviour.java` | `—` | `replaced by the shared StepPass modifier in ffb-engine skill_behaviour/bb2020/pass_behaviour.rs (used by the_ballista_behaviour.rs)` | — |  |
| `server/skillbehaviour/bb2020/AgilityIncreaseBehaviour.java` | `—` | `replaced by AgilityIncreaseModifier (ffb-engine skill_behaviour/bb2020/stat_increase_behaviours.rs)` | — |  |
| `server/skillbehaviour/bb2020/AnimalSavageryBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/animal_savagery_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/AnimosityBehaviour.java` | `—` | `replaced by bb2025 AnimosityBehaviour (ffb-engine skill_behaviour/bb2025/animosity_behaviour.rs), identical Java body` | — |  |
| `server/skillbehaviour/bb2020/BloodLustBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/blood_lust_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/BombardierBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/bombardier_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/BoneHeadBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/bone_head_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/BrutalBlockBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> BrutalBlockModification` | — |  |
| `server/skillbehaviour/bb2020/CatchBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/catch_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/CloudBursterBehaviour.java` | `—` | `replaced by step_hook::hooked_steps, bb2020 PassIntercept -> CLOUD_BURSTER; the nested StepCloudBurster is step/bb2020/pass/step_cloud_burster.rs` | — |  |
| `server/skillbehaviour/bb2020/DivingTackleBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/diving_tackle_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/DodgeBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/dodge_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/DumpOffBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/dump_off_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/DwarfenScourgeBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> AvOrInjModification` | — |  |
| `server/skillbehaviour/bb2020/FoulAppearanceBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/foul_appearance_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/GhostlyFlamesBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> GhostlyFlamesModification` | — |  |
| `server/skillbehaviour/bb2020/GrabBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/grab_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/MasterAssassinBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> MasterAssassinModification` | — |  |
| `server/skillbehaviour/bb2020/MonstrousMouthBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/monstrous_mouth_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/PassBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/pass_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/PassingIncreaseBehaviour.java` | `—` | `replaced by PassingIncreaseModifier (ffb-engine skill_behaviour/bb2020/stat_increase_behaviours.rs)` | — |  |
| `server/skillbehaviour/bb2020/PilingOnBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/piling_on_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/ReallyStupidBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/really_stupid_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/ShadowingBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/shadowing_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/SideStepBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/side_step_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/SlayerBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> bb2020 SlayerModification` | — |  |
| `server/skillbehaviour/bb2020/SneakyGitBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/sneaky_git_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/StabBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/stab_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/StandFirmBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/stand_firm_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/StrengthIncreaseBehaviour.java` | `—` | `replaced by StrengthIncreaseModifier (ffb-engine skill_behaviour/bb2020/stat_increase_behaviours.rs)` | — |  |
| `server/skillbehaviour/bb2020/SwarmingBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/swarming_behaviour.rs` | ~ |  |
| `server/skillbehaviour/bb2020/SwoopBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/swoop_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/TakeRootBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/take_root_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/TentaclesBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/tentacles_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/TheBallistaBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/the_ballista_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/ThrowTeamMateBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/throw_team_mate_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/ToxinConnoisseurBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> bb2020 ToxinConnoisseurModification` | — |  |
| `server/skillbehaviour/bb2020/UnchannelledFuryBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/unchannelled_fury_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2020/WrestleBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2020/wrestle_behaviour.rs` | ✓ |  |

### server/skillbehaviour/bb2025/ (40 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/skillbehaviour/bb2025/AbstractPassBehaviour.java` | `—` | `replaced by the shared StepPass modifier in ffb-engine skill_behaviour/bb2025/pass_behaviour.rs (used by the_ballista_behaviour.rs)` | — |  |
| `server/skillbehaviour/bb2025/AgilityIncreaseBehaviour.java` | `—` | `replaced by AgilityIncreaseModifier (ffb-engine skill_behaviour/bb2025/stat_increase_behaviours.rs)` | — |  |
| `server/skillbehaviour/bb2025/AnimalSavageryBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/animal_savagery_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/AnimosityBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/animosity_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/BloodLustBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/blood_lust_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/BombardierBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/bombardier_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/BoneHeadBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/bone_head_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/BullseyeBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/bullseye_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/CatchBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/catch_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/DivingTackleBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/diving_tackle_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/DodgeBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/dodge_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/DumpOffBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/dump_off_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/DwarvenScourgeBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> AvOrInjModification` | — |  |
| `server/skillbehaviour/bb2025/EyeGougeBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/eye_gouge_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/FoulAppearanceBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/foul_appearance_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/GrabBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/grab_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/JuggernautBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/juggernaut_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/KrumpAndSmashBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> bb2025 KrumpAndSmashModification` | — |  |
| `server/skillbehaviour/bb2025/LoneFoulerBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> bb2025 LoneFoulerModification` | — |  |
| `server/skillbehaviour/bb2025/MasterAssassinBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> bb2025 MasterAssassinModification` | — |  |
| `server/skillbehaviour/bb2025/MonstrousMouthBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/monstrous_mouth_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/PassBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/pass_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/PassingIncreaseBehaviour.java` | `—` | `replaced by PassingIncreaseModifier (ffb-engine skill_behaviour/bb2025/stat_increase_behaviours.rs)` | — |  |
| `server/skillbehaviour/bb2025/ReallyStupidBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/really_stupid_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/SaboteurBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/saboteur_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/ShadowingBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/shadowing_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/SidestepBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/sidestep_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/SlayerBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> bb2025 SlayerModification` | — |  |
| `server/skillbehaviour/bb2025/SneakyGitBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/sneaky_git_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/StabBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/stab_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/StandFirmBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/stand_firm_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/StrengthIncreaseBehaviour.java` | `—` | `replaced by StrengthIncreaseModifier (ffb-engine skill_behaviour/bb2025/stat_increase_behaviours.rs)` | — |  |
| `server/skillbehaviour/bb2025/SwoopBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/swoop_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/TakeRootBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/take_root_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/TentaclesBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/tentacles_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/TheBallistaBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/the_ballista_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/ThrowTeamMateBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/throw_team_mate_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/ToxinConnoisseurBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> bb2025 ToxinConnoisseurModification` | — |  |
| `server/skillbehaviour/bb2025/UnchannelledFuryBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/unchannelled_fury_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/bb2025/WrestleBehaviour.java` | `ffb-engine` | `src/skill_behaviour/bb2025/wrestle_behaviour.rs` | ✓ |  |

### server/skillbehaviour/common/ (1 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/skillbehaviour/common/HornsBehaviour.java` | `ffb-engine` | `src/skill_behaviour/common/horns_behaviour.rs` | ✓ |  |

### server/skillbehaviour/mixed/ (14 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/skillbehaviour/mixed/AbstractDodgingBehaviour.java` | `ffb-engine` | `src/skill_behaviour/mixed/abstract_dodging_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/mixed/AbstractStepModifierMultipleBlock.java` | `ffb-engine` | `src/skill_behaviour/mixed/abstract_step_modifier_multiple_block.rs` | ~ |  |
| `server/skillbehaviour/mixed/ArmourIncreaseBehaviour.java` | `ffb-engine` | `src/skill_behaviour/mixed/armour_increase_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/mixed/BlindRageBehaviour.java` | `ffb-engine` | `src/skill_behaviour/mixed/blind_rage_behaviour.rs` | ~ |  |
| `server/skillbehaviour/mixed/CrushingBlowBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> CrushingBlowModification` | — |  |
| `server/skillbehaviour/mixed/DauntlessBehaviour.java` | `ffb-engine` | `src/skill_behaviour/mixed/dauntless_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/mixed/IndomitableBehaviour.java` | `ffb-engine` | `src/skill_behaviour/mixed/indomitable_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/mixed/JuggernautBehaviour.java` | `ffb-engine` | `src/skill_behaviour/mixed/juggernaut_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/mixed/JumpUpBehaviour.java` | `ffb-engine` | `src/skill_behaviour/mixed/jump_up_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/mixed/MovementIncreaseBehaviour.java` | `ffb-engine` | `src/skill_behaviour/mixed/movement_increase_behaviour.rs` | ✓ |  |
| `server/skillbehaviour/mixed/OldProBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> OldProModification` | — |  |
| `server/skillbehaviour/mixed/RamBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> AvOrInjModification` | — |  |
| `server/skillbehaviour/mixed/SavageMaulingBehaviour.java` | `—` | `replaced by injury::modification::modification_for_skill (ffb-engine injury/modification/mod.rs) -> SavageMaulingModification` | — |  |
| `server/skillbehaviour/mixed/WatchOutBehaviour.java` | `ffb-engine` | `src/skill_behaviour/mixed/watch_out_behaviour.rs` | ✓ |  |

### server/step/ (23 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/step/AbstractStep.java` | `ffb-engine` | `src/step/abstract_step.rs` | ✓ |  |
| `server/step/AbstractStepWithReRoll.java` | `ffb-engine` | `src/step/abstract_step_with_re_roll.rs` | ✓ |  |
| `server/step/DeferredCommand.java` | `ffb-engine` | `src/step/deferred_command.rs` | ✓ |  |
| `server/step/DeferredCommandId.java` | `ffb-engine` | `src/step/deferred_command_id.rs` | ✓ |  |
| `server/step/HasIdForSingleUseReRoll.java` | `ffb-engine` | `src/step/has_id_for_single_use_re_roll.rs` | ✓ |  |
| `server/step/IStackModifier.java` | `ffb-engine` | `src/step/i_stack_modifier.rs` | ✓ |  |
| `server/step/IStep.java` | `ffb-engine` | `src/step/i_step.rs` | ✓ |  |
| `server/step/IStepLabel.java` | `ffb-engine` | `src/step/i_step_label.rs` | ✓ |  |
| `server/step/StepAction.java` | `ffb-engine` | `src/step/step_action.rs` | ✓ |  |
| `server/step/StepCommandStatus.java` | `ffb-engine` | `src/step/step_command_status.rs` | ✓ |  |
| `server/step/StepException.java` | `ffb-engine` | `src/step/step_exception.rs` | ✓ |  |
| `server/step/StepFactory.java` | `ffb-engine` | `src/step/step_factory.rs` | ✓ |  |
| `server/step/StepGotoLabel.java` | `ffb-engine` | `src/step/step_goto_label.rs` | ✓ | live |
| `server/step/StepId.java` | `ffb-engine` | `src/step/step_id.rs` | ✓ |  |
| `server/step/StepNextStep.java` | `ffb-engine` | `src/step/step_next_step.rs` | ✓ | live |
| `server/step/StepNextStepAndRepeat.java` | `ffb-engine` | `src/step/step_next_step_and_repeat.rs` | ✓ | live |
| `server/step/StepParameter.java` | `ffb-engine` | `src/step/step_parameter.rs` | ✓ |  |
| `server/step/StepParameterKey.java` | `ffb-engine` | `src/step/step_parameter_key.rs` | ✓ |  |
| `server/step/StepParameterSet.java` | `ffb-engine` | `src/step/step_parameter_set.rs` | ✓ |  |
| `server/step/StepResetToMove.java` | `ffb-engine` | `src/step/step_reset_to_move.rs` | ✓ | live |
| `server/step/StepResult.java` | `ffb-engine` | `src/step/step_result.rs` | ✓ |  |
| `server/step/StepStack.java` | `ffb-engine` | `src/step/step_stack.rs` | ✓ |  |
| `server/step/UtilServerSteps.java` | `ffb-engine` | `src/step/util_server_steps.rs` | ✓ |  |

### server/step/action/ (24 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/step/action/block/StepBlockStatistics.java` | `ffb-engine` | `src/step/action/block/step_block_statistics.rs` | ✓ | live |
| `server/step/action/block/StepDauntless.java` | `ffb-engine` | `src/step/action/block/step_dauntless.rs` | ✓ | live |
| `server/step/action/block/StepDropFallingPlayers.java` | `ffb-engine` | `src/step/action/block/step_drop_falling_players.rs` | ✓ | live |
| `server/step/action/block/StepDumpOff.java` | `ffb-engine` | `src/step/action/block/step_dump_off.rs` | ✓ | live |
| `server/step/action/block/StepHorns.java` | `ffb-engine` | `src/step/action/block/step_horns.rs` | ✓ | live |
| `server/step/action/block/StepJuggernaut.java` | `ffb-engine` | `src/step/action/block/step_juggernaut.rs` | ✓ | live |
| `server/step/action/block/StepStab.java` | `ffb-engine` | `src/step/action/block/step_stab.rs` | ✓ | live |
| `server/step/action/block/StepWrestle.java` | `ffb-engine` | `src/step/action/block/step_wrestle.rs` | ✓ | live |
| `server/step/action/block/UtilBlockSequence.java` | `ffb-engine` | `src/step/action/block/util_block_sequence.rs` | ✓ |  |
| `server/step/action/common/StepBoneHead.java` | `ffb-engine` | `src/step/action/common/step_bone_head.rs` | ✓ | live |
| `server/step/action/common/StepReallyStupid.java` | `ffb-engine` | `src/step/action/common/step_really_stupid.rs` | ✓ | live |
| `server/step/action/foul/StepReferee.java` | `ffb-engine` | `src/step/action/foul/step_referee.rs` | ✓ | live |
| `server/step/action/ktm/StepEndKickTeamMate.java` | `ffb-engine` | `src/step/action/ktm/step_end_kick_team_mate.rs` | ✓ | live |
| `server/step/action/ktm/StepInitKickTeamMate.java` | `ffb-engine` | `src/step/action/ktm/step_init_kick_team_mate.rs` | ✓ | live |
| `server/step/action/ktm/StepKickTeamMate.java` | `ffb-engine` | `src/step/action/ktm/step_kick_team_mate.rs` | ✓ | live |
| `server/step/action/ktm/StepKickTeamMateDoubleRolled.java` | `ffb-engine` | `src/step/action/ktm/step_kick_team_mate_double_rolled.rs` | ✓ | live |
| `server/step/action/move/StepDivingTackle.java` | `ffb-engine` | `src/step/action/move_/step_diving_tackle.rs` | ✓ | live |
| `server/step/action/pass/StepAnimosity.java` | `ffb-engine` | `src/step/action/pass/step_animosity.rs` | ✓ | live |
| `server/step/action/pass/StepBombardier.java` | `ffb-engine` | `src/step/action/pass/step_bombardier.rs` | ✓ | live |
| `server/step/action/pass/StepDispatchPassing.java` | `ffb-engine` | `src/step/action/pass/step_dispatch_passing.rs` | ✓ | live |
| `server/step/action/pass/StepHandOver.java` | `ffb-engine` | `src/step/action/pass/step_hand_over.rs` | ✓ | live |
| `server/step/action/select/StepJumpUp.java` | `ffb-engine` | `src/step/action/select/step_jump_up.rs` | ✓ | live |
| `server/step/action/ttm/StepEatTeamMate.java` | `ffb-engine` | `src/step/action/ttm/step_eat_team_mate.rs` | ✓ | live |
| `server/step/action/ttm/UtilThrowTeamMateSequence.java` | `ffb-engine` | `src/step/action/ttm/util_throw_team_mate_sequence.rs` | ✓ |  |

### server/step/bb2016/ (78 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/step/bb2016/block/StepBlockBallAndChain.java` | `ffb-engine` | `src/step/bb2016/block/step_block_ball_and_chain.rs` | ✓ | live |
| `server/step/bb2016/block/StepBlockChainsaw.java` | `ffb-engine` | `src/step/bb2016/block/step_block_chainsaw.rs` | ✓ | live |
| `server/step/bb2016/block/StepBlockChoice.java` | `ffb-engine` | `src/step/bb2016/block/step_block_choice.rs` | ✓ | live |
| `server/step/bb2016/block/StepBlockDodge.java` | `ffb-engine` | `src/step/bb2016/block/step_block_dodge.rs` | ✓ | live |
| `server/step/bb2016/block/StepBlockRoll.java` | `ffb-engine` | `src/step/bb2016/block/step_block_roll.rs` | ✓ | live |
| `server/step/bb2016/block/StepBothDown.java` | `ffb-engine` | `src/step/bb2016/block/step_both_down.rs` | ✓ | live |
| `server/step/bb2016/block/StepEndBlocking.java` | `ffb-engine` | `src/step/bb2016/block/step_end_blocking.rs` | ✓ | live |
| `server/step/bb2016/block/StepFollowup.java` | `ffb-engine` | `src/step/bb2016/block/step_followup.rs` | ✓ | live |
| `server/step/bb2016/end/StepFanFactor.java` | `ffb-engine` | `src/step/bb2016/end/step_fan_factor.rs` | ✓ | live |
| `server/step/bb2016/end/StepInitEndGame.java` | `ffb-engine` | `src/step/bb2016/end/step_init_end_game.rs` | ✓ | live |
| `server/step/bb2016/end/StepMvp.java` | `ffb-engine` | `src/step/bb2016/end/step_mvp.rs` | ✓ | live |
| `server/step/bb2016/end/StepPenaltyShootout.java` | `ffb-engine` | `src/step/bb2016/end/step_penalty_shootout.rs` | ✓ | live |
| `server/step/bb2016/end/StepPlayerLoss.java` | `ffb-engine` | `src/step/bb2016/end/step_player_loss.rs` | ✓ | live |
| `server/step/bb2016/end/StepWinnings.java` | `ffb-engine` | `src/step/bb2016/end/step_winnings.rs` | ✓ | live |
| `server/step/bb2016/foul/StepBribes.java` | `ffb-engine` | `src/step/bb2016/foul/step_bribes.rs` | ✓ | live |
| `server/step/bb2016/foul/StepEjectPlayer.java` | `ffb-engine` | `src/step/bb2016/foul/step_eject_player.rs` | ✓ | live |
| `server/step/bb2016/foul/StepEndFouling.java` | `ffb-engine` | `src/step/bb2016/foul/step_end_fouling.rs` | ✓ | live |
| `server/step/bb2016/foul/StepFoul.java` | `ffb-engine` | `src/step/bb2016/foul/step_foul.rs` | ✓ | live |
| `server/step/bb2016/foul/StepFoulChainsaw.java` | `ffb-engine` | `src/step/bb2016/foul/step_foul_chainsaw.rs` | ✓ | live |
| `server/step/bb2016/foul/StepInitFouling.java` | `ffb-engine` | `src/step/bb2016/foul/step_init_fouling.rs` | ✓ | live |
| `server/step/bb2016/move/StepEndMoving.java` | `ffb-engine` | `src/step/bb2016/move_/step_end_moving.rs` | ✓ | live |
| `server/step/bb2016/move/StepEndSelecting.java` | `ffb-engine` | `src/step/bb2016/move_/step_end_selecting.rs` | ✓ | live |
| `server/step/bb2016/move/StepGoForIt.java` | `ffb-engine` | `src/step/bb2016/move_/step_go_for_it.rs` | ✓ | live |
| `server/step/bb2016/move/StepHypnoticGaze.java` | `ffb-engine` | `src/step/bb2016/move_/step_hypnotic_gaze.rs` | ✓ | live |
| `server/step/bb2016/move/StepInitMoving.java` | `ffb-engine` | `src/step/bb2016/move_/step_init_moving.rs` | ✓ | live |
| `server/step/bb2016/move/StepInitSelecting.java` | `ffb-engine` | `src/step/bb2016/move_/step_init_selecting.rs` | ✓ | live |
| `server/step/bb2016/move/StepJump.java` | `ffb-engine` | `src/step/bb2016/move_/step_jump.rs` | ✓ | live |
| `server/step/bb2016/move/StepMove.java` | `ffb-engine` | `src/step/bb2016/move_/step_move.rs` | ✓ | live |
| `server/step/bb2016/move/StepMoveBallAndChain.java` | `ffb-engine` | `src/step/bb2016/move_/step_move_ball_and_chain.rs` | ✓ | live |
| `server/step/bb2016/move/StepMoveDodge.java` | `ffb-engine` | `src/step/bb2016/move_/step_move_dodge.rs` | ✓ | live |
| `server/step/bb2016/move/StepTentacles.java` | `ffb-engine` | `src/step/bb2016/move_/step_tentacles.rs` | ✓ | live |
| `server/step/bb2016/pass/StepEndPassing.java` | `ffb-engine` | `src/step/bb2016/pass/step_end_passing.rs` | ✓ | live |
| `server/step/bb2016/pass/StepHailMaryPass.java` | `ffb-engine` | `src/step/bb2016/pass/step_hail_mary_pass.rs` | ✓ | live |
| `server/step/bb2016/pass/StepInitPassing.java` | `ffb-engine` | `src/step/bb2016/pass/step_init_passing.rs` | ✓ | live |
| `server/step/bb2016/pass/StepIntercept.java` | `ffb-engine` | `src/step/bb2016/pass/step_intercept.rs` | ✓ | live |
| `server/step/bb2016/pass/StepMissedPass.java` | `ffb-engine` | `src/step/bb2016/pass/step_missed_pass.rs` | ✓ | live |
| `server/step/bb2016/pass/StepPass.java` | `ffb-engine` | `src/step/bb2016/pass/step_pass.rs` | ✓ | live |
| `server/step/bb2016/pass/StepPassBlock.java` | `ffb-engine` | `src/step/bb2016/pass/step_pass_block.rs` | ✓ | live |
| `server/step/bb2016/pass/StepSafeThrow.java` | `ffb-engine` | `src/step/bb2016/pass/step_safe_throw.rs` | ✓ | live |
| `server/step/bb2016/special/StepEndBomb.java` | `ffb-engine` | `src/step/bb2016/special/step_end_bomb.rs` | ✓ | live |
| `server/step/bb2016/special/StepInitBomb.java` | `ffb-engine` | `src/step/bb2016/special/step_init_bomb.rs` | ✓ | live |
| `server/step/bb2016/start/StepBuyCards.java` | `ffb-engine` | `src/step/bb2016/start/step_buy_cards.rs` | ✓ | live |
| `server/step/bb2016/start/StepBuyInducements.java` | `ffb-engine` | `src/step/bb2016/start/step_buy_inducements.rs` | ✓ | live |
| `server/step/bb2016/start/StepPettyCash.java` | `ffb-engine` | `src/step/bb2016/start/step_petty_cash.rs` | ✓ | live |
| `server/step/bb2016/start/StepSpectators.java` | `ffb-engine` | `src/step/bb2016/start/step_spectators.rs` | ✓ | live |
| `server/step/bb2016/StepApothecary.java` | `ffb-engine` | `src/step/bb2016/step_apothecary.rs` | ✓ | live |
| `server/step/bb2016/StepApplyKickoffResult.java` | `ffb-engine` | `src/step/bb2016/step_apply_kickoff_result.rs` | ✓ | live |
| `server/step/bb2016/StepBlitzTurn.java` | `ffb-engine` | `src/step/bb2016/step_blitz_turn.rs` | ✓ | live |
| `server/step/bb2016/StepBloodLust.java` | `ffb-engine` | `src/step/bb2016/step_blood_lust.rs` | ✓ | live |
| `server/step/bb2016/StepCatchScatterThrowIn.java` | `ffb-engine` | `src/step/bb2016/step_catch_scatter_throw_in.rs` | ✓ | live |
| `server/step/bb2016/StepDropDivingTackler.java` | `ffb-engine` | `src/step/bb2016/step_drop_diving_tackler.rs` | ✓ | live |
| `server/step/bb2016/StepEndFeeding.java` | `ffb-engine` | `src/step/bb2016/step_end_feeding.rs` | ✓ | live |
| `server/step/bb2016/StepEndInducement.java` | `ffb-engine` | `src/step/bb2016/step_end_inducement.rs` | ✓ | live |
| `server/step/bb2016/StepEndTurn.java` | `ffb-engine` | `src/step/bb2016/step_end_turn.rs` | ✓ | live |
| `server/step/bb2016/StepFallDown.java` | `ffb-engine` | `src/step/bb2016/step_fall_down.rs` | ✓ | live |
| `server/step/bb2016/StepFoulAppearance.java` | `ffb-engine` | `src/step/bb2016/step_foul_appearance.rs` | ✓ | live |
| `server/step/bb2016/StepInitBlocking.java` | `ffb-engine` | `src/step/bb2016/step_init_blocking.rs` | ✓ | live |
| `server/step/bb2016/StepInitFeeding.java` | `ffb-engine` | `src/step/bb2016/step_init_feeding.rs` | ✓ | live |
| `server/step/bb2016/StepInitInducement.java` | `ffb-engine` | `src/step/bb2016/step_init_inducement.rs` | ✓ | live |
| `server/step/bb2016/StepKickoffResultRoll.java` | `ffb-engine` | `src/step/bb2016/step_kickoff_result_roll.rs` | ✓ | live |
| `server/step/bb2016/StepKickoffScatterRoll.java` | `ffb-engine` | `src/step/bb2016/step_kickoff_scatter_roll.rs` | ✓ | live |
| `server/step/bb2016/StepPickUp.java` | `ffb-engine` | `src/step/bb2016/step_pick_up.rs` | ✓ | live |
| `server/step/bb2016/StepPushback.java` | `ffb-engine` | `src/step/bb2016/step_pushback.rs` | ✓ | live |
| `server/step/bb2016/StepSetup.java` | `ffb-engine` | `src/step/bb2016/step_setup.rs` | ✓ | live |
| `server/step/bb2016/StepShadowing.java` | `ffb-engine` | `src/step/bb2016/step_shadowing.rs` | ✓ | live |
| `server/step/bb2016/StepSpecialEffect.java` | `ffb-engine` | `src/step/bb2016/step_special_effect.rs` | ✓ | live |
| `server/step/bb2016/StepStandUp.java` | `ffb-engine` | `src/step/bb2016/step_stand_up.rs` | ✓ | live |
| `server/step/bb2016/StepTakeRoot.java` | `ffb-engine` | `src/step/bb2016/step_take_root.rs` | ✓ | live |
| `server/step/bb2016/StepWildAnimal.java` | `ffb-engine` | `src/step/bb2016/step_wild_animal.rs` | ✓ | live |
| `server/step/bb2016/StepWizard.java` | `ffb-engine` | `src/step/bb2016/step_wizard.rs` | ✓ | live |
| `server/step/bb2016/ttm/StepAlwaysHungry.java` | `ffb-engine` | `src/step/bb2016/ttm/step_always_hungry.rs` | ✓ | live |
| `server/step/bb2016/ttm/StepEndScatterPlayer.java` | `ffb-engine` | `src/step/bb2016/ttm/step_end_scatter_player.rs` | ✓ | live |
| `server/step/bb2016/ttm/StepEndThrowTeamMate.java` | `ffb-engine` | `src/step/bb2016/ttm/step_end_throw_team_mate.rs` | ✓ | live |
| `server/step/bb2016/ttm/StepFumbleTtmPass.java` | `ffb-engine` | `src/step/bb2016/ttm/step_fumble_ttm_pass.rs` | ✓ | live |
| `server/step/bb2016/ttm/StepInitScatterPlayer.java` | `ffb-engine` | `src/step/bb2016/ttm/step_init_scatter_player.rs` | ✓ | live |
| `server/step/bb2016/ttm/StepInitThrowTeamMate.java` | `ffb-engine` | `src/step/bb2016/ttm/step_init_throw_team_mate.rs` | ✓ | live |
| `server/step/bb2016/ttm/StepRightStuff.java` | `ffb-engine` | `src/step/bb2016/ttm/step_right_stuff.rs` | ✓ | live |
| `server/step/bb2016/ttm/StepThrowTeamMate.java` | `ffb-engine` | `src/step/bb2016/ttm/step_throw_team_mate.rs` | ✓ | live |

### server/step/bb2020/ (88 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/step/bb2020/block/StepBlockChainsaw.java` | `ffb-engine` | `src/step/bb2020/block/step_block_chainsaw.rs` | ✓ | live |
| `server/step/bb2020/block/StepBlockChoice.java` | `ffb-engine` | `src/step/bb2020/block/step_block_choice.rs` | ✓ | live |
| `server/step/bb2020/block/StepBlockRoll.java` | `ffb-engine` | `src/step/bb2020/block/step_block_roll.rs` | ✓ | live |
| `server/step/bb2020/block/StepEndBlocking.java` | `ffb-engine` | `src/step/bb2020/block/step_end_blocking.rs` | ✓ | live |
| `server/step/bb2020/block/StepFollowup.java` | `ffb-engine` | `src/step/bb2020/block/step_followup.rs` | ✓ | live |
| `server/step/bb2020/block/StepHitAndRun.java` | `ffb-engine` | `src/step/bb2020/block/step_hit_and_run.rs` | ✓ | live |
| `server/step/bb2020/block/StepInitBlocking.java` | `ffb-engine` | `src/step/bb2020/block/step_init_blocking.rs` | ✓ | live |
| `server/step/bb2020/block/StepPushback.java` | `ffb-engine` | `src/step/bb2020/block/step_pushback.rs` | ✓ | live |
| `server/step/bb2020/block/StepTrickster.java` | `ffb-engine` | `src/step/bb2020/block/step_trickster.rs` | ✓ | live |
| `server/step/bb2020/end/StepAssignTouchdowns.java` | `ffb-engine` | `src/step/bb2020/end/step_assign_touchdowns.rs` | ✓ | live |
| `server/step/bb2020/end/StepInitEndGame.java` | `ffb-engine` | `src/step/bb2020/end/step_init_end_game.rs` | ✓ | live |
| `server/step/bb2020/end/StepMvp.java` | `ffb-engine` | `src/step/bb2020/end/step_mvp.rs` | ✓ | live |
| `server/step/bb2020/end/StepPlayerLoss.java` | `ffb-engine` | `src/step/bb2020/end/step_player_loss.rs` | ✓ | live |
| `server/step/bb2020/end/StepWinnings.java` | `ffb-engine` | `src/step/bb2020/end/step_winnings.rs` | ✓ | live |
| `server/step/bb2020/foul/StepBribes.java` | `ffb-engine` | `src/step/bb2020/foul/step_bribes.rs` | ✓ | live |
| `server/step/bb2020/foul/StepEndFouling.java` | `ffb-engine` | `src/step/bb2020/foul/step_end_fouling.rs` | ✓ | live |
| `server/step/bb2020/foul/StepInitFouling.java` | `ffb-engine` | `src/step/bb2020/foul/step_init_fouling.rs` | ✓ | live |
| `server/step/bb2020/gaze/StepSelectGazeTarget.java` | `ffb-engine` | `src/step/bb2020/gaze/step_select_gaze_target.rs` | ✓ | live |
| `server/step/bb2020/gaze/StepSelectGazeTargetEnd.java` | `ffb-engine` | `src/step/bb2020/gaze/step_select_gaze_target_end.rs` | ✓ | live |
| `server/step/bb2020/inducements/StepEndInducement.java` | `ffb-engine` | `src/step/bb2020/inducements/step_end_inducement.rs` | ✓ | live |
| `server/step/bb2020/inducements/StepInitInducement.java` | `ffb-engine` | `src/step/bb2020/inducements/step_init_inducement.rs` | ✓ | live |
| `server/step/bb2020/kickoff/StepKickoffResultRoll.java` | `ffb-engine` | `src/step/bb2020/kickoff/step_kickoff_result_roll.rs` | ✓ | live |
| `server/step/bb2020/kickoff/StepSetup.java` | `ffb-engine` | `src/step/bb2020/kickoff/step_setup.rs` | ✓ | live |
| `server/step/bb2020/move/StepEndMoving.java` | `ffb-engine` | `src/step/bb2020/move_/step_end_moving.rs` | ✓ | live |
| `server/step/bb2020/move/StepEndSelecting.java` | `ffb-engine` | `src/step/bb2020/move_/step_end_selecting.rs` | ✓ | live |
| `server/step/bb2020/move/StepFallDown.java` | `ffb-engine` | `src/step/bb2020/move_/step_fall_down.rs` | ✓ | live |
| `server/step/bb2020/move/StepGoForIt.java` | `ffb-engine` | `src/step/bb2020/move_/step_go_for_it.rs` | ✓ | live |
| `server/step/bb2020/move/StepHypnoticGaze.java` | `ffb-engine` | `src/step/bb2020/move_/step_hypnotic_gaze.rs` | ✓ | live |
| `server/step/bb2020/move/StepInitMoving.java` | `ffb-engine` | `src/step/bb2020/move_/step_init_moving.rs` | ✓ | live |
| `server/step/bb2020/move/StepJump.java` | `ffb-engine` | `src/step/bb2020/move_/step_jump.rs` | ✓ | live |
| `server/step/bb2020/move/StepMove.java` | `ffb-engine` | `src/step/bb2020/move_/step_move.rs` | ✓ | live |
| `server/step/bb2020/move/StepMoveDodge.java` | `ffb-engine` | `src/step/bb2020/move_/step_move_dodge.rs` | ✓ | live |
| `server/step/bb2020/move/StepPickUp.java` | `ffb-engine` | `src/step/bb2020/move_/step_pick_up.rs` | ✓ | live |
| `server/step/bb2020/move/StepShadowing.java` | `ffb-engine` | `src/step/bb2020/move_/step_shadowing.rs` | ✓ | live |
| `server/step/bb2020/move/StepStandUp.java` | `ffb-engine` | `src/step/bb2020/move_/step_stand_up.rs` | ✓ | live |
| `server/step/bb2020/multiblock/StepApothecaryMultiple.java` | `ffb-engine` | `src/step/bb2020/multiblock/step_apothecary_multiple.rs` | ✓ | live |
| `server/step/bb2020/multiblock/StepBlockRollMultiple.java` | `ffb-engine` | `src/step/bb2020/multiblock/step_block_roll_multiple.rs` | ✓ | live |
| `server/step/bb2020/multiblock/StepMultipleBlockFork.java` | `ffb-engine` | `src/step/bb2020/multiblock/step_multiple_block_fork.rs` | ✓ | live |
| `server/step/bb2020/multiblock/StepReportStabInjury.java` | `ffb-engine` | `src/step/bb2020/multiblock/step_report_stab_injury.rs` | ✓ | live |
| `server/step/bb2020/pass/StepEndPassing.java` | `ffb-engine` | `src/step/bb2020/pass/step_end_passing.rs` | ✓ | live |
| `server/step/bb2020/pass/StepHailMaryPass.java` | `ffb-engine` | `src/step/bb2020/pass/step_hail_mary_pass.rs` | ✓ | live |
| `server/step/bb2020/pass/StepIntercept.java` | `ffb-engine` | `src/step/bb2020/pass/step_intercept.rs` | ✓ | live |
| `server/step/bb2020/pass/StepMissedPass.java` | `ffb-engine` | `src/step/bb2020/pass/step_missed_pass.rs` | ✓ | live |
| `server/step/bb2020/pass/StepPass.java` | `ffb-engine` | `src/step/bb2020/pass/step_pass.rs` | ✓ | live |
| `server/step/bb2020/pass/StepResolvePass.java` | `ffb-engine` | `src/step/bb2020/pass/step_resolve_pass.rs` | ✓ | live |
| `server/step/bb2020/shared/StepBloodLust.java` | `ffb-engine` | `src/step/bb2020/shared/step_blood_lust.rs` | ✓ | live |
| `server/step/bb2020/shared/StepCatchScatterThrowIn.java` | `ffb-engine` | `src/step/bb2020/shared/step_catch_scatter_throw_in.rs` | ✓ | live |
| `server/step/bb2020/shared/StepCheckStalling.java` | `ffb-engine` | `src/step/bb2020/shared/step_check_stalling.rs` | ✓ | live |
| `server/step/bb2020/shared/StepEndFeeding.java` | `ffb-engine` | `src/step/bb2020/shared/step_end_feeding.rs` | ✓ | live |
| `server/step/bb2020/shared/StepInitActivation.java` | `ffb-engine` | `src/step/bb2020/shared/step_init_activation.rs` | ✓ | live |
| `server/step/bb2020/shared/StepInitFeeding.java` | `ffb-engine` | `src/step/bb2020/shared/step_init_feeding.rs` | ✓ | live |
| `server/step/bb2020/shared/StepInitSelecting.java` | `ffb-engine` | `src/step/bb2020/shared/step_init_selecting.rs` | ✓ | live |
| `server/step/bb2020/shared/StepPlaceBall.java` | `ffb-engine` | `src/step/bb2020/shared/step_place_ball.rs` | ✓ | live |
| `server/step/bb2020/shared/StepTakeRoot.java` | `ffb-engine` | `src/step/bb2020/shared/step_take_root.rs` | ✓ | live |
| `server/step/bb2020/special/StepInitBomb.java` | `ffb-engine` | `src/step/bb2020/special/step_init_bomb.rs` | ✓ | live |
| `server/step/bb2020/start/StepBuyCardsAndInducements.java` | `ffb-engine` | `src/step/bb2020/start/step_buy_cards_and_inducements.rs` | ✓ | live |
| `server/step/bb2020/StepApothecary.java` | `ffb-engine` | `src/step/bb2020/step_apothecary.rs` | ✓ | live |
| `server/step/bb2020/StepApplyKickoffResult.java` | `ffb-engine` | `src/step/bb2020/step_apply_kickoff_result.rs` | ✓ | live |
| `server/step/bb2020/StepBalefulHex.java` | `ffb-engine` | `src/step/bb2020/step_baleful_hex.rs` | ✓ | live |
| `server/step/bb2020/StepBlackInk.java` | `ffb-engine` | `src/step/bb2020/step_black_ink.rs` | ✓ | live |
| `server/step/bb2020/StepBlitzTurn.java` | `ffb-engine` | `src/step/bb2020/step_blitz_turn.rs` | ✓ | live |
| `server/step/bb2020/StepBreatheFire.java` | `ffb-engine` | `src/step/bb2020/step_breathe_fire.rs` | ✓ | live |
| `server/step/bb2020/StepCatchOfTheDay.java` | `ffb-engine` | `src/step/bb2020/step_catch_of_the_day.rs` | ✓ | live |
| `server/step/bb2020/StepEndFuriousOutburst.java` | `ffb-engine` | `src/step/bb2020/step_end_furious_outburst.rs` | ✓ | live |
| `server/step/bb2020/StepEndTurn.java` | `ffb-engine` | `src/step/bb2020/step_end_turn.rs` | ✓ | live |
| `server/step/bb2020/StepHandleDropPlayerContext.java` | `ffb-engine` | `src/step/bb2020/step_handle_drop_player_context.rs` | ✓ | live |
| `server/step/bb2020/StepKickoffScatterRoll.java` | `ffb-engine` | `src/step/bb2020/step_kickoff_scatter_roll.rs` | ✓ | live |
| `server/step/bb2020/StepLookIntoMyEyes.java` | `ffb-engine` | `src/step/bb2020/step_look_into_my_eyes.rs` | ✓ | live |
| `server/step/bb2020/StepPrayer.java` | `ffb-engine` | `src/step/bb2020/step_prayer.rs` | ✓ | live |
| `server/step/bb2020/StepPrayers.java` | `ffb-engine` | `src/step/bb2020/step_prayers.rs` | ✓ | live |
| `server/step/bb2020/StepRaidingParty.java` | `ffb-engine` | `src/step/bb2020/step_raiding_party.rs` | ✓ | live |
| `server/step/bb2020/StepSelectBlitzTarget.java` | `ffb-engine` | `src/step/bb2020/step_select_blitz_target.rs` | ✓ | live |
| `server/step/bb2020/StepSetActingPlayerAndTeam.java` | `ffb-engine` | `src/step/bb2020/step_set_acting_player_and_team.rs` | ✓ | live |
| `server/step/bb2020/StepSetActingTeam.java` | `ffb-engine` | `src/step/bb2020/step_set_acting_team.rs` | ✓ | live |
| `server/step/bb2020/StepSpecialEffect.java` | `ffb-engine` | `src/step/bb2020/step_special_effect.rs` | ✓ | live |
| `server/step/bb2020/StepStallingPlayer.java` | `ffb-engine` | `src/step/bb2020/step_stalling_player.rs` | ✓ | live |
| `server/step/bb2020/StepStateMultipleRolls.java` | `ffb-engine` | `src/step/bb2020/step_state_multiple_rolls.rs` | ✓ | live |
| `server/step/bb2020/StepThenIStartedBlastin.java` | `ffb-engine` | `src/step/bb2020/step_then_i_started_blastin.rs` | ✓ | live |
| `server/step/bb2020/StepTreacherous.java` | `ffb-engine` | `src/step/bb2020/step_treacherous.rs` | ✓ | live |
| `server/step/bb2020/StepWisdomOfTheWhiteDwarf.java` | `ffb-engine` | `src/step/bb2020/step_wisdom_of_the_white_dwarf.rs` | ✓ | live |
| `server/step/bb2020/ttm/StepAlwaysHungry.java` | `ffb-engine` | `src/step/bb2020/ttm/step_always_hungry.rs` | ✓ | live |
| `server/step/bb2020/ttm/StepDispatchScatterPlayer.java` | `ffb-engine` | `src/step/bb2020/ttm/step_dispatch_scatter_player.rs` | ✓ | live |
| `server/step/bb2020/ttm/StepEndScatterPlayer.java` | `ffb-engine` | `src/step/bb2020/ttm/step_end_scatter_player.rs` | ✓ | live |
| `server/step/bb2020/ttm/StepEndThrowTeamMate.java` | `ffb-engine` | `src/step/bb2020/ttm/step_end_throw_team_mate.rs` | ✓ | live |
| `server/step/bb2020/ttm/StepInitScatterPlayer.java` | `ffb-engine` | `src/step/bb2020/ttm/step_init_scatter_player.rs` | ✓ | live |
| `server/step/bb2020/ttm/StepInitThrowTeamMate.java` | `ffb-engine` | `src/step/bb2020/ttm/step_init_throw_team_mate.rs` | ✓ | live |
| `server/step/bb2020/ttm/StepRightStuff.java` | `ffb-engine` | `src/step/bb2020/ttm/step_right_stuff.rs` | ✓ | live |
| `server/step/bb2020/ttm/StepThrowTeamMate.java` | `ffb-engine` | `src/step/bb2020/ttm/step_throw_team_mate.rs` | ✓ | live |

### server/step/bb2025/ (107 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/step/bb2025/block/StepBlockChainsaw.java` | `ffb-engine` | `src/step/bb2025/block/step_block_chainsaw.rs` | ✓ | live |
| `server/step/bb2025/block/StepBlockChoice.java` | `ffb-engine` | `src/step/bb2025/block/step_block_choice.rs` | ✓ | live |
| `server/step/bb2025/block/StepBlockRoll.java` | `ffb-engine` | `src/step/bb2025/block/step_block_roll.rs` | ✓ | live |
| `server/step/bb2025/block/StepBreatheFire.java` | `ffb-engine` | `src/step/bb2025/block/step_breathe_fire.rs` | ✓ | live |
| `server/step/bb2025/block/StepChomp.java` | `ffb-engine` | `src/step/bb2025/block/step_chomp.rs` | ✓ | live |
| `server/step/bb2025/block/StepEndBlocking.java` | `ffb-engine` | `src/step/bb2025/block/step_end_blocking.rs` | ✓ | live |
| `server/step/bb2025/block/StepFollowup.java` | `ffb-engine` | `src/step/bb2025/block/step_followup.rs` | ✓ | live |
| `server/step/bb2025/block/StepHitAndRun.java` | `ffb-engine` | `src/step/bb2025/block/step_hit_and_run.rs` | ✓ | live |
| `server/step/bb2025/block/StepInitBlocking.java` | `ffb-engine` | `src/step/bb2025/block/step_init_blocking.rs` | ✓ | live |
| `server/step/bb2025/block/StepPushback.java` | `ffb-engine` | `src/step/bb2025/block/step_pushback.rs` | ✓ | live |
| `server/step/bb2025/block/StepTrickster.java` | `ffb-engine` | `src/step/bb2025/block/step_trickster.rs` | ✓ | live |
| `server/step/bb2025/command/AnimalSavageryCancelActionCommand.java` | `ffb-engine` | `src/step/bb2025/command/animal_savagery_cancel_action_command.rs` | ✓ |  |
| `server/step/bb2025/command/AnimalSavageryControlCommand.java` | `ffb-engine` | `src/step/bb2025/command/animal_savagery_control_command.rs` | ✓ |  |
| `server/step/bb2025/command/DropPlayerCommand.java` | `ffb-engine` | `src/step/bb2025/command/drop_player_command.rs` | ✓ |  |
| `server/step/bb2025/command/DropPlayerFromBombCommand.java` | `ffb-engine` | `src/step/bb2025/command/drop_player_from_bomb_command.rs` | ✓ |  |
| `server/step/bb2025/command/HitPlayerTurnOverCommand.java` | `ffb-engine` | `src/step/bb2025/command/hit_player_turn_over_command.rs` | ✓ |  |
| `server/step/bb2025/command/RightStuffCommand.java` | `ffb-engine` | `src/step/bb2025/command/right_stuff_command.rs` | ✓ |  |
| `server/step/bb2025/command/StandingUpCommand.java` | `ffb-engine` | `src/step/bb2025/command/standing_up_command.rs` | ✓ |  |
| `server/step/bb2025/end/StepInitEndGame.java` | `ffb-engine` | `src/step/bb2025/end/step_init_end_game.rs` | ✓ | live |
| `server/step/bb2025/end/StepMvp.java` | `ffb-engine` | `src/step/bb2025/end/step_mvp.rs` | ✓ | live |
| `server/step/bb2025/end/StepPlayerLoss.java` | `ffb-engine` | `src/step/bb2025/end/step_player_loss.rs` | ✓ | live |
| `server/step/bb2025/end/StepWinnings.java` | `ffb-engine` | `src/step/bb2025/end/step_winnings.rs` | ✓ | live |
| `server/step/bb2025/foul/StepBribes.java` | `ffb-engine` | `src/step/bb2025/foul/step_bribes.rs` | ✓ | live |
| `server/step/bb2025/foul/StepEndFouling.java` | `ffb-engine` | `src/step/bb2025/foul/step_end_fouling.rs` | ✓ | live |
| `server/step/bb2025/foul/StepInitFouling.java` | `ffb-engine` | `src/step/bb2025/foul/step_init_fouling.rs` | ✓ | live |
| `server/step/bb2025/inducements/StepEndInducement.java` | `ffb-engine` | `src/step/bb2025/inducements/step_end_inducement.rs` | ✓ | live |
| `server/step/bb2025/inducements/StepInitInducement.java` | `ffb-engine` | `src/step/bb2025/inducements/step_init_inducement.rs` | ✓ | live |
| `server/step/bb2025/inducements/StepThrowARock.java` | `ffb-engine` | `src/step/bb2025/inducements/step_throw_a_rock.rs` | ✓ | live |
| `server/step/bb2025/kickoff/StepApplyKickoffResult.java` | `ffb-engine` | `src/step/bb2025/kickoff/step_apply_kickoff_result.rs` | ✓ | live |
| `server/step/bb2025/kickoff/StepBlitzTurn.java` | `ffb-engine` | `src/step/bb2025/kickoff/step_blitz_turn.rs` | ✓ | live |
| `server/step/bb2025/kickoff/StepInitKickoff.java` | `ffb-engine` | `src/step/bb2025/kickoff/step_init_kickoff.rs` | ✓ | live |
| `server/step/bb2025/kickoff/StepKickoff.java` | `ffb-engine` | `src/step/bb2025/kickoff/step_kickoff.rs` | ✓ | live |
| `server/step/bb2025/kickoff/StepKickoffResultRoll.java` | `ffb-engine` | `src/step/bb2025/kickoff/step_kickoff_result_roll.rs` | ✓ | live |
| `server/step/bb2025/kickoff/StepKickoffScatterRoll.java` | `ffb-engine` | `src/step/bb2025/kickoff/step_kickoff_scatter_roll.rs` | ✓ | live |
| `server/step/bb2025/kickoff/StepKickoffScatterRollAskAfter.java` | `ffb-engine` | `src/step/bb2025/kickoff/step_kickoff_scatter_roll_ask_after.rs` | ✓ | live |
| `server/step/bb2025/kickoff/StepSetup.java` | `ffb-engine` | `src/step/bb2025/kickoff/step_setup.rs` | ✓ | live |
| `server/step/bb2025/kickoff/StepSwarming.java` | `ffb-engine` | `src/step/bb2025/kickoff/step_swarming.rs` | ✓ | live |
| `server/step/bb2025/move/StepEndMoving.java` | `ffb-engine` | `src/step/bb2025/move_/step_end_moving.rs` | ✓ | live |
| `server/step/bb2025/move/StepFallDown.java` | `ffb-engine` | `src/step/bb2025/move_/step_fall_down.rs` | ✓ | live |
| `server/step/bb2025/move/StepGoForIt.java` | `ffb-engine` | `src/step/bb2025/move_/step_go_for_it.rs` | ✓ | live |
| `server/step/bb2025/move/StepHypnoticGaze.java` | `ffb-engine` | `src/step/bb2025/move_/step_hypnotic_gaze.rs` | ✓ | live |
| `server/step/bb2025/move/StepInitMoving.java` | `ffb-engine` | `src/step/bb2025/move_/step_init_moving.rs` | ✓ | live |
| `server/step/bb2025/move/StepJump.java` | `ffb-engine` | `src/step/bb2025/move_/step_jump.rs` | ✓ | live |
| `server/step/bb2025/move/StepMove.java` | `ffb-engine` | `src/step/bb2025/move_/step_move.rs` | ✓ | live |
| `server/step/bb2025/move/StepMoveDodge.java` | `ffb-engine` | `src/step/bb2025/move_/step_move_dodge.rs` | ✓ | live |
| `server/step/bb2025/move/StepPickUp.java` | `ffb-engine` | `src/step/bb2025/move_/step_pick_up.rs` | ✓ | live |
| `server/step/bb2025/move/StepShadowing.java` | `ffb-engine` | `src/step/bb2025/move_/step_shadowing.rs` | ✓ | live |
| `server/step/bb2025/move/StepStandUp.java` | `ffb-engine` | `src/step/bb2025/move_/step_stand_up.rs` | ✓ | live |
| `server/step/bb2025/mutliblock/StepApothecaryMultiple.java` | `ffb-engine` | `src/step/bb2025/mutliblock/step_apothecary_multiple.rs` | ✓ | live |
| `server/step/bb2025/mutliblock/StepBlockRollMultiple.java` | `ffb-engine` | `src/step/bb2025/mutliblock/step_block_roll_multiple.rs` | ✓ | live |
| `server/step/bb2025/mutliblock/StepMultipleBlockFork.java` | `ffb-engine` | `src/step/bb2025/mutliblock/step_multiple_block_fork.rs` | ✓ | live |
| `server/step/bb2025/pass/StepEndPassing.java` | `ffb-engine` | `src/step/bb2025/pass/step_end_passing.rs` | ✓ | live |
| `server/step/bb2025/pass/StepHailMaryPass.java` | `ffb-engine` | `src/step/bb2025/pass/step_hail_mary_pass.rs` | ✓ | live |
| `server/step/bb2025/pass/StepHandOver.java` | `ffb-engine` | `src/step/bb2025/pass/step_hand_over.rs` | ✓ | live |
| `server/step/bb2025/pass/StepIntercept.java` | `ffb-engine` | `src/step/bb2025/pass/step_intercept.rs` | ✓ | live |
| `server/step/bb2025/pass/StepMissedPass.java` | `ffb-engine` | `src/step/bb2025/pass/step_missed_pass.rs` | ✓ | live |
| `server/step/bb2025/pass/StepPass.java` | `ffb-engine` | `src/step/bb2025/pass/step_pass.rs` | ✓ | live |
| `server/step/bb2025/pass/StepResolvePass.java` | `ffb-engine` | `src/step/bb2025/pass/step_resolve_pass.rs` | ✓ | live |
| `server/step/bb2025/punt/StepEndPunt.java` | `ffb-engine` | `src/step/bb2025/punt/step_end_punt.rs` | ✓ | live |
| `server/step/bb2025/punt/StepInitPunt.java` | `ffb-engine` | `src/step/bb2025/punt/step_init_punt.rs` | ✓ | live |
| `server/step/bb2025/punt/StepPuntDirection.java` | `ffb-engine` | `src/step/bb2025/punt/step_punt_direction.rs` | ✓ | live |
| `server/step/bb2025/punt/StepPuntDistance.java` | `ffb-engine` | `src/step/bb2025/punt/step_punt_distance.rs` | ✓ | live |
| `server/step/bb2025/shared/StallingExtension.java` | `ffb-engine` | `src/step/bb2025/shared/stalling_extension.rs` | ✓ |  |
| `server/step/bb2025/shared/StepApothecary.java` | `ffb-engine` | `src/step/bb2025/shared/step_apothecary.rs` | ✓ | live |
| `server/step/bb2025/shared/StepBloodLust.java` | `ffb-engine` | `src/step/bb2025/shared/step_blood_lust.rs` | ✓ | live |
| `server/step/bb2025/shared/StepCatchScatterThrowIn.java` | `ffb-engine` | `src/step/bb2025/shared/step_catch_scatter_throw_in.rs` | ✓ | live |
| `server/step/bb2025/shared/StepDropFallingPlayers.java` | `ffb-engine` | `src/step/bb2025/shared/step_drop_falling_players.rs` | ✓ | live |
| `server/step/bb2025/shared/StepEndFeeding.java` | `ffb-engine` | `src/step/bb2025/shared/step_end_feeding.rs` | ✓ | live |
| `server/step/bb2025/shared/StepEndSelecting.java` | `ffb-engine` | `src/step/bb2025/shared/step_end_selecting.rs` | ✓ | live |
| `server/step/bb2025/shared/StepForgoneStalling.java` | `ffb-engine` | `src/step/bb2025/shared/step_forgone_stalling.rs` | ✓ | live |
| `server/step/bb2025/shared/StepGettingEven.java` | `ffb-engine` | `src/step/bb2025/shared/step_getting_even.rs` | ✓ | live |
| `server/step/bb2025/shared/StepHandleDropPlayerContext.java` | `ffb-engine` | `src/step/bb2025/shared/step_handle_drop_player_context.rs` | ✓ | live |
| `server/step/bb2025/shared/StepInitActivation.java` | `ffb-engine` | `src/step/bb2025/shared/step_init_activation.rs` | ✓ | live |
| `server/step/bb2025/shared/StepInitFeeding.java` | `ffb-engine` | `src/step/bb2025/shared/step_init_feeding.rs` | ✓ | live |
| `server/step/bb2025/shared/StepInitSelecting.java` | `ffb-engine` | `src/step/bb2025/shared/step_init_selecting.rs` | ✓ | live |
| `server/step/bb2025/shared/StepPlaceBall.java` | `ffb-engine` | `src/step/bb2025/shared/step_place_ball.rs` | ✓ | live |
| `server/step/bb2025/shared/StepStallingPlayer.java` | `ffb-engine` | `src/step/bb2025/shared/step_stalling_player.rs` | ✓ | live |
| `server/step/bb2025/shared/StepSteadyFooting.java` | `ffb-engine` | `src/step/bb2025/shared/step_steady_footing.rs` | ✓ | live |
| `server/step/bb2025/shared/StepTakeRoot.java` | `ffb-engine` | `src/step/bb2025/shared/step_take_root.rs` | ✓ | live |
| `server/step/bb2025/special/StepInitBomb.java` | `ffb-engine` | `src/step/bb2025/special/step_init_bomb.rs` | ✓ | live |
| `server/step/bb2025/special/StepResolveBomb.java` | `ffb-engine` | `src/step/bb2025/special/step_resolve_bomb.rs` | ✓ | live |
| `server/step/bb2025/special/StepSpecialEffect.java` | `ffb-engine` | `src/step/bb2025/special/step_special_effect.rs` | ✓ | live |
| `server/step/bb2025/start/StepBuyInducements.java` | `ffb-engine` | `src/step/bb2025/start/step_buy_inducements.rs` | ✓ | live |
| `server/step/bb2025/start/StepMasterChef.java` | `ffb-engine` | `src/step/bb2025/start/step_master_chef.rs` | ✓ | live |
| `server/step/bb2025/start/StepPrayers.java` | `ffb-engine` | `src/step/bb2025/start/step_prayers.rs` | ✓ | live |
| `server/step/bb2025/StepAutoGazeZoat.java` | `ffb-engine` | `src/step/bb2025/step_auto_gaze_zoat.rs` | ✓ | live |
| `server/step/bb2025/StepBalefulHex.java` | `ffb-engine` | `src/step/bb2025/step_baleful_hex.rs` | ✓ | live |
| `server/step/bb2025/StepBlackInk.java` | `ffb-engine` | `src/step/bb2025/step_black_ink.rs` | ✓ | live |
| `server/step/bb2025/StepCatchOfTheDay.java` | `ffb-engine` | `src/step/bb2025/step_catch_of_the_day.rs` | ✓ | live |
| `server/step/bb2025/StepEndFuriousOutburst.java` | `ffb-engine` | `src/step/bb2025/step_end_furious_outburst.rs` | ✓ | live |
| `server/step/bb2025/StepEndTurn.java` | `ffb-engine` | `src/step/bb2025/step_end_turn.rs` | ✓ | live |
| `server/step/bb2025/StepLookIntoMyEyes.java` | `ffb-engine` | `src/step/bb2025/step_look_into_my_eyes.rs` | ✓ | live |
| `server/step/bb2025/StepPrayer.java` | `ffb-engine` | `src/step/bb2025/step_prayer.rs` | ✓ | live |
| `server/step/bb2025/StepRaidingParty.java` | `ffb-engine` | `src/step/bb2025/step_raiding_party.rs` | ✓ | live |
| `server/step/bb2025/StepSelectBlitzTarget.java` | `ffb-engine` | `src/step/bb2025/step_select_blitz_target.rs` | ✓ | live |
| `server/step/bb2025/StepThenIStartedBlastin.java` | `ffb-engine` | `src/step/bb2025/step_then_i_started_blastin.rs` | ✓ | live |
| `server/step/bb2025/StepTreacherous.java` | `ffb-engine` | `src/step/bb2025/step_treacherous.rs` | ✓ | live |
| `server/step/bb2025/StepWisdomOfTheWhiteDwarf.java` | `ffb-engine` | `src/step/bb2025/step_wisdom_of_the_white_dwarf.rs` | ✓ | live |
| `server/step/bb2025/ttm/StepAlwaysHungry.java` | `ffb-engine` | `src/step/bb2025/ttm/step_always_hungry.rs` | ✓ | live |
| `server/step/bb2025/ttm/StepDispatchScatterPlayer.java` | `ffb-engine` | `src/step/bb2025/ttm/step_dispatch_scatter_player.rs` | ✓ | live |
| `server/step/bb2025/ttm/StepEndScatterPlayer.java` | `ffb-engine` | `src/step/bb2025/ttm/step_end_scatter_player.rs` | ✓ | live |
| `server/step/bb2025/ttm/StepEndThrowTeamMate.java` | `ffb-engine` | `src/step/bb2025/ttm/step_end_throw_team_mate.rs` | ✓ | live |
| `server/step/bb2025/ttm/StepInitScatterPlayer.java` | `ffb-engine` | `src/step/bb2025/ttm/step_init_scatter_player.rs` | ✓ | live |
| `server/step/bb2025/ttm/StepInitThrowTeamMate.java` | `ffb-engine` | `src/step/bb2025/ttm/step_init_throw_team_mate.rs` | ✓ | live |
| `server/step/bb2025/ttm/StepRightStuff.java` | `ffb-engine` | `src/step/bb2025/ttm/step_right_stuff.rs` | ✓ | live |
| `server/step/bb2025/ttm/StepSwoop.java` | `ffb-engine` | `src/step/bb2025/ttm/step_swoop.rs` | ✓ | live |
| `server/step/bb2025/ttm/StepThrowTeamMate.java` | `ffb-engine` | `src/step/bb2025/ttm/step_throw_team_mate.rs` | ✓ | live |

### server/step/game/ (4 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/step/game/end/StepEndGame.java` | `ffb-engine` | `src/step/game/end/step_end_game.rs` | ✓ | live |
| `server/step/game/start/StepInitStartGame.java` | `ffb-engine` | `src/step/game/start/step_init_start_game.rs` | ✓ | live |
| `server/step/game/start/StepWeather.java` | `ffb-engine` | `src/step/game/start/step_weather.rs` | ✓ | live |
| `server/step/game/start/UtilInducementSequence.java` | `ffb-engine` | `src/step/game/start/util_inducement_sequence.rs` | ✓ |  |

### server/step/generator/ (114 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/step/generator/AutoGazeZoat.java` | `ffb-engine` | `src/step/generator/auto_gaze_zoat.rs` | ✓ |  |
| `server/step/generator/BalefulHex.java` | `ffb-engine` | `src/step/generator/baleful_hex.rs` | ✓ |  |
| `server/step/generator/bb2016/BlitzBlock.java` | `ffb-engine` | `src/step/generator/bb2016/blitz_block.rs` | ✓ |  |
| `server/step/generator/bb2016/BlitzMove.java` | `ffb-engine` | `src/step/generator/bb2016/blitz_move.rs` | ✓ |  |
| `server/step/generator/bb2016/Block.java` | `ffb-engine` | `src/step/generator/bb2016/block.rs` | ✓ |  |
| `server/step/generator/bb2016/Bomb.java` | `ffb-engine` | `src/step/generator/bb2016/bomb.rs` | ✓ |  |
| `server/step/generator/bb2016/EndGame.java` | `ffb-engine` | `src/step/generator/bb2016/end_game.rs` | ✓ |  |
| `server/step/generator/bb2016/EndPlayerAction.java` | `ffb-engine` | `src/step/generator/bb2016/end_player_action.rs` | ✓ |  |
| `server/step/generator/bb2016/Foul.java` | `ffb-engine` | `src/step/generator/bb2016/foul.rs` | ✓ |  |
| `server/step/generator/bb2016/KickTeamMate.java` | `ffb-engine` | `src/step/generator/bb2016/kick_team_mate.rs` | ✓ |  |
| `server/step/generator/bb2016/Move.java` | `ffb-engine` | `src/step/generator/bb2016/move_.rs` | ~ |  |
| `server/step/generator/bb2016/Pass.java` | `ffb-engine` | `src/step/generator/bb2016/pass.rs` | ✓ |  |
| `server/step/generator/bb2016/ScatterPlayer.java` | `ffb-engine` | `src/step/generator/bb2016/scatter_player.rs` | ✓ |  |
| `server/step/generator/bb2016/Select.java` | `ffb-engine` | `src/step/generator/bb2016/select.rs` | ✓ |  |
| `server/step/generator/bb2016/SpecialEffect.java` | `ffb-engine` | `src/step/generator/bb2016/special_effect.rs` | ✓ |  |
| `server/step/generator/bb2016/StartGame.java` | `ffb-engine` | `src/step/generator/bb2016/start_game.rs` | ✓ |  |
| `server/step/generator/bb2016/ThrowTeamMate.java` | `ffb-engine` | `src/step/generator/bb2016/throw_team_mate.rs` | ✓ |  |
| `server/step/generator/bb2020/BalefulHex.java` | `ffb-engine` | `src/step/generator/bb2020/baleful_hex.rs` | ✓ |  |
| `server/step/generator/bb2020/BlackInk.java` | `ffb-engine` | `src/step/generator/bb2020/black_ink.rs` | ✓ |  |
| `server/step/generator/bb2020/BlitzBlock.java` | `ffb-engine` | `src/step/generator/bb2020/blitz_block.rs` | ✓ |  |
| `server/step/generator/bb2020/BlitzMove.java` | `ffb-engine` | `src/step/generator/bb2020/blitz_move.rs` | ✓ |  |
| `server/step/generator/bb2020/Block.java` | `ffb-engine` | `src/step/generator/bb2020/block.rs` | ✓ |  |
| `server/step/generator/bb2020/Bomb.java` | `ffb-engine` | `src/step/generator/bb2020/bomb.rs` | ✓ |  |
| `server/step/generator/bb2020/CatchOfTheDay.java` | `ffb-engine` | `src/step/generator/bb2020/catch_of_the_day.rs` | ✓ |  |
| `server/step/generator/bb2020/EndGame.java` | `ffb-engine` | `src/step/generator/bb2020/end_game.rs` | ✓ |  |
| `server/step/generator/bb2020/EndPlayerAction.java` | `ffb-engine` | `src/step/generator/bb2020/end_player_action.rs` | ✓ |  |
| `server/step/generator/bb2020/Foul.java` | `ffb-engine` | `src/step/generator/bb2020/foul.rs` | ✓ |  |
| `server/step/generator/bb2020/FuriousOutburst.java` | `ffb-engine` | `src/step/generator/bb2020/furious_outburst.rs` | ✓ |  |
| `server/step/generator/bb2020/LookIntoMyEyes.java` | `ffb-engine` | `src/step/generator/bb2020/look_into_my_eyes.rs` | ✓ |  |
| `server/step/generator/bb2020/Move.java` | `ffb-engine` | `src/step/generator/bb2020/move_.rs` | ~ |  |
| `server/step/generator/bb2020/MultiBlock.java` | `ffb-engine` | `src/step/generator/bb2020/multi_block.rs` | ✓ |  |
| `server/step/generator/bb2020/Pass.java` | `ffb-engine` | `src/step/generator/bb2020/pass.rs` | ✓ |  |
| `server/step/generator/bb2020/RaidingParty.java` | `ffb-engine` | `src/step/generator/bb2020/raiding_party.rs` | ✓ |  |
| `server/step/generator/bb2020/ScatterPlayer.java` | `ffb-engine` | `src/step/generator/bb2020/scatter_player.rs` | ✓ |  |
| `server/step/generator/bb2020/Select.java` | `ffb-engine` | `src/step/generator/bb2020/select.rs` | ✓ |  |
| `server/step/generator/bb2020/SelectBlitzTarget.java` | `ffb-engine` | `src/step/generator/bb2020/select_blitz_target.rs` | ✓ |  |
| `server/step/generator/bb2020/SelectGazeTarget.java` | `ffb-engine` | `src/step/generator/bb2020/select_gaze_target.rs` | ✓ |  |
| `server/step/generator/bb2020/SpecialEffect.java` | `ffb-engine` | `src/step/generator/bb2020/special_effect.rs` | ✓ |  |
| `server/step/generator/bb2020/StartGame.java` | `ffb-engine` | `src/step/generator/bb2020/start_game.rs` | ✓ |  |
| `server/step/generator/bb2020/ThenIStartedBlastin.java` | `ffb-engine` | `src/step/generator/bb2020/then_i_started_blastin.rs` | ✓ |  |
| `server/step/generator/bb2020/ThrowKeg.java` | `ffb-engine` | `src/step/generator/bb2020/throw_keg.rs` | ✓ |  |
| `server/step/generator/bb2020/ThrowTeamMate.java` | `ffb-engine` | `src/step/generator/bb2020/throw_team_mate.rs` | ✓ |  |
| `server/step/generator/bb2020/Treacherous.java` | `ffb-engine` | `src/step/generator/bb2020/treacherous.rs` | ✓ |  |
| `server/step/generator/bb2025/ActivationSequenceBuilder.java` | `ffb-engine` | `src/step/generator/bb2025/activation_sequence_builder.rs` | ✓ |  |
| `server/step/generator/bb2025/AutoGazeZoat.java` | `ffb-engine` | `src/step/generator/bb2025/auto_gaze_zoat.rs` | ✓ |  |
| `server/step/generator/bb2025/BalefulHex.java` | `ffb-engine` | `src/step/generator/bb2025/baleful_hex.rs` | ✓ |  |
| `server/step/generator/bb2025/BlackInk.java` | `ffb-engine` | `src/step/generator/bb2025/black_ink.rs` | ✓ |  |
| `server/step/generator/bb2025/BlitzBlock.java` | `ffb-engine` | `src/step/generator/bb2025/blitz_block.rs` | ✓ |  |
| `server/step/generator/bb2025/BlitzMove.java` | `ffb-engine` | `src/step/generator/bb2025/blitz_move.rs` | ✓ |  |
| `server/step/generator/bb2025/Block.java` | `ffb-engine` | `src/step/generator/bb2025/block.rs` | ✓ |  |
| `server/step/generator/bb2025/Bomb.java` | `ffb-engine` | `src/step/generator/bb2025/bomb.rs` | ✓ |  |
| `server/step/generator/bb2025/CatchOfTheDay.java` | `ffb-engine` | `src/step/generator/bb2025/catch_of_the_day.rs` | ✓ |  |
| `server/step/generator/bb2025/EndGame.java` | `ffb-engine` | `src/step/generator/bb2025/end_game.rs` | ✓ |  |
| `server/step/generator/bb2025/EndPlayerAction.java` | `ffb-engine` | `src/step/generator/bb2025/end_player_action.rs` | ✓ |  |
| `server/step/generator/bb2025/EndTurn.java` | `ffb-engine` | `src/step/generator/bb2025/end_turn.rs` | ✓ |  |
| `server/step/generator/bb2025/Foul.java` | `ffb-engine` | `src/step/generator/bb2025/foul.rs` | ✓ |  |
| `server/step/generator/bb2025/FuriousOutburst.java` | `ffb-engine` | `src/step/generator/bb2025/furious_outburst.rs` | ✓ |  |
| `server/step/generator/bb2025/Kickoff.java` | `ffb-engine` | `src/step/generator/bb2025/kickoff.rs` | ✓ |  |
| `server/step/generator/bb2025/LookIntoMyEyes.java` | `ffb-engine` | `src/step/generator/bb2025/look_into_my_eyes.rs` | ✓ |  |
| `server/step/generator/bb2025/Move.java` | `ffb-engine` | `src/step/generator/bb2025/move_.rs` | ~ |  |
| `server/step/generator/bb2025/MultiBlock.java` | `ffb-engine` | `src/step/generator/bb2025/multi_block.rs` | ✓ |  |
| `server/step/generator/bb2025/Pass.java` | `ffb-engine` | `src/step/generator/bb2025/pass.rs` | ✓ |  |
| `server/step/generator/bb2025/Punt.java` | `ffb-engine` | `src/step/generator/bb2025/punt.rs` | ✓ |  |
| `server/step/generator/bb2025/RaidingParty.java` | `ffb-engine` | `src/step/generator/bb2025/raiding_party.rs` | ✓ |  |
| `server/step/generator/bb2025/ScatterPlayer.java` | `ffb-engine` | `src/step/generator/bb2025/scatter_player.rs` | ✓ |  |
| `server/step/generator/bb2025/Select.java` | `ffb-engine` | `src/step/generator/bb2025/select.rs` | ✓ |  |
| `server/step/generator/bb2025/SelectBlitzTarget.java` | `ffb-engine` | `src/step/generator/bb2025/select_blitz_target.rs` | ✓ |  |
| `server/step/generator/bb2025/SpecialEffect.java` | `ffb-engine` | `src/step/generator/bb2025/special_effect.rs` | ✓ |  |
| `server/step/generator/bb2025/StartGame.java` | `ffb-engine` | `src/step/generator/bb2025/start_game.rs` | ✓ |  |
| `server/step/generator/bb2025/ThenIStartedBlastin.java` | `ffb-engine` | `src/step/generator/bb2025/then_i_started_blastin.rs` | ✓ |  |
| `server/step/generator/bb2025/ThrowARock.java` | `ffb-engine` | `src/step/generator/bb2025/throw_a_rock.rs` | ✓ |  |
| `server/step/generator/bb2025/ThrowKeg.java` | `ffb-engine` | `src/step/generator/bb2025/throw_keg.rs` | ✓ |  |
| `server/step/generator/bb2025/ThrowTeamMate.java` | `ffb-engine` | `src/step/generator/bb2025/throw_team_mate.rs` | ✓ |  |
| `server/step/generator/bb2025/Treacherous.java` | `ffb-engine` | `src/step/generator/bb2025/treacherous.rs` | ✓ |  |
| `server/step/generator/BlackInk.java` | `ffb-engine` | `src/step/generator/black_ink.rs` | ✓ |  |
| `server/step/generator/BlitzBlock.java` | `ffb-engine` | `src/step/generator/blitz_block.rs` | ✓ |  |
| `server/step/generator/BlitzMove.java` | `ffb-engine` | `src/step/generator/blitz_move.rs` | ✓ |  |
| `server/step/generator/Block.java` | `ffb-engine` | `src/step/generator/block.rs` | ✓ |  |
| `server/step/generator/CatchOfTheDay.java` | `ffb-engine` | `src/step/generator/catch_of_the_day.rs` | ✓ |  |
| `server/step/generator/common/Inducement.java` | `ffb-engine` | `src/step/generator/common/inducement.rs` | ✓ |  |
| `server/step/generator/common/RiotousRookies.java` | `ffb-engine` | `src/step/generator/common/riotous_rookies.rs` | ✓ |  |
| `server/step/generator/common/SpikedBallApo.java` | `ffb-engine` | `src/step/generator/common/spiked_ball_apo.rs` | ✓ |  |
| `server/step/generator/common/Wizard.java` | `ffb-engine` | `src/step/generator/common/wizard.rs` | ✓ |  |
| `server/step/generator/EndGame.java` | `ffb-engine` | `src/step/generator/end_game.rs` | ✓ |  |
| `server/step/generator/EndPlayerAction.java` | `ffb-engine` | `src/step/generator/end_player_action.rs` | ✓ |  |
| `server/step/generator/EndTurn.java` | `ffb-engine` | `src/step/generator/end_turn.rs` | ✓ |  |
| `server/step/generator/Foul.java` | `ffb-engine` | `src/step/generator/foul.rs` | ✓ |  |
| `server/step/generator/FuriousOutburst.java` | `ffb-engine` | `src/step/generator/furious_outburst.rs` | ✓ |  |
| `server/step/generator/Kickoff.java` | `ffb-engine` | `src/step/generator/kickoff.rs` | ✓ |  |
| `server/step/generator/KickTeamMate.java` | `ffb-engine` | `src/step/generator/kick_team_mate.rs` | ✓ |  |
| `server/step/generator/LookIntoMyEyes.java` | `ffb-engine` | `src/step/generator/look_into_my_eyes.rs` | ✓ |  |
| `server/step/generator/mixed/Card.java` | `ffb-engine` | `src/step/generator/mixed/card.rs` | ✓ |  |
| `server/step/generator/mixed/EndTurn.java` | `ffb-engine` | `src/step/generator/mixed/end_turn.rs` | ✓ |  |
| `server/step/generator/mixed/Kickoff.java` | `ffb-engine` | `src/step/generator/mixed/kickoff.rs` | ✓ |  |
| `server/step/generator/mixed/PileDriver.java` | `ffb-engine` | `src/step/generator/mixed/pile_driver.rs` | ✓ |  |
| `server/step/generator/mixed/QuickBite.java` | `ffb-engine` | `src/step/generator/mixed/quick_bite.rs` | ✓ |  |
| `server/step/generator/Move.java` | `ffb-engine` | `src/step/generator/move_.rs` | ~ |  |
| `server/step/generator/Pass.java` | `ffb-engine` | `src/step/generator/pass.rs` | ✓ |  |
| `server/step/generator/PileDriver.java` | `ffb-engine` | `src/step/generator/pile_driver.rs` | ✓ |  |
| `server/step/generator/Punt.java` | `ffb-engine` | `src/step/generator/punt.rs` | ✓ |  |
| `server/step/generator/QuickBite.java` | `ffb-engine` | `src/step/generator/quick_bite.rs` | ✓ |  |
| `server/step/generator/RadingParty.java` | `ffb-engine` | `src/step/generator/rading_party.rs` | ✓ |  |
| `server/step/generator/ScatterPlayer.java` | `ffb-engine` | `src/step/generator/scatter_player.rs` | ✓ |  |
| `server/step/generator/Select.java` | `ffb-engine` | `src/step/generator/select.rs` | ✓ |  |
| `server/step/generator/SelectBlitzTarget.java` | `ffb-engine` | `src/step/generator/select_blitz_target.rs` | ✓ |  |
| `server/step/generator/SelectGazeTarget.java` | `ffb-engine` | `src/step/generator/select_gaze_target.rs` | ✓ |  |
| `server/step/generator/Sequence.java` | `ffb-engine` | `src/step/generator/sequence.rs` | ✓ |  |
| `server/step/generator/SequenceGenerator.java` | `ffb-engine` | `src/step/generator/sequence_generator.rs` | ✓ |  |
| `server/step/generator/SpecialEffect.java` | `ffb-engine` | `src/step/generator/special_effect.rs` | ✓ |  |
| `server/step/generator/StartGame.java` | `ffb-engine` | `src/step/generator/start_game.rs` | ✓ |  |
| `server/step/generator/ThenIStartedBlastin.java` | `ffb-engine` | `src/step/generator/then_i_started_blastin.rs` | ✓ |  |
| `server/step/generator/ThrowKeg.java` | `ffb-engine` | `src/step/generator/throw_keg.rs` | ✓ |  |
| `server/step/generator/ThrowTeamMate.java` | `ffb-engine` | `src/step/generator/throw_team_mate.rs` | ✓ |  |
| `server/step/generator/Treacherous.java` | `ffb-engine` | `src/step/generator/treacherous.rs` | ✓ |  |

### server/step/mixed/ (54 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/step/mixed/blitz/StepRemoveTargetSelectionState.java` | `ffb-engine` | `src/step/mixed/blitz/step_remove_target_selection_state.rs` | ✓ | live |
| `server/step/mixed/blitz/StepSelectBlitzTargetEnd.java` | `ffb-engine` | `src/step/mixed/blitz/step_select_blitz_target_end.rs` | ✓ | live |
| `server/step/mixed/block/StepBlockBallAndChain.java` | `ffb-engine` | `src/step/mixed/block/step_block_ball_and_chain.rs` | ✓ | live |
| `server/step/mixed/block/StepBothDown.java` | `ffb-engine` | `src/step/mixed/block/step_both_down.rs` | ✓ | live |
| `server/step/mixed/block/StepProjectileVomit.java` | `ffb-engine` | `src/step/mixed/block/step_projectile_vomit.rs` | ✓ | live |
| `server/step/mixed/end/StepDedicatedFans.java` | `ffb-engine` | `src/step/mixed/end/step_dedicated_fans.rs` | ✓ | live |
| `server/step/mixed/end/StepPenaltyShootout.java` | `ffb-engine` | `src/step/mixed/end/step_penalty_shootout.rs` | ✓ | live |
| `server/step/mixed/foul/StepEjectPlayer.java` | `ffb-engine` | `src/step/mixed/foul/step_eject_player.rs` | ✓ | live |
| `server/step/mixed/foul/StepFoul.java` | `ffb-engine` | `src/step/mixed/foul/step_foul.rs` | ✓ | live |
| `server/step/mixed/foul/StepFoulChainsaw.java` | `ffb-engine` | `src/step/mixed/foul/step_foul_chainsaw.rs` | ✓ | live |
| `server/step/mixed/foul/StepPileDriver.java` | `ffb-engine` | `src/step/mixed/foul/step_pile_driver.rs` | ✓ | live |
| `server/step/mixed/inducements/StepPlayCard.java` | `ffb-engine` | `src/step/mixed/inducements/step_play_card.rs` | ✓ | live |
| `server/step/mixed/inducements/StepWeatherMage.java` | `ffb-engine` | `src/step/mixed/inducements/step_weather_mage.rs` | ~ | live |
| `server/step/mixed/kickoff/StepInitKickoff.java` | `ffb-engine` | `src/step/mixed/kickoff/step_init_kickoff.rs` | ✓ | live |
| `server/step/mixed/kickoff/StepKickoff.java` | `ffb-engine` | `src/step/mixed/kickoff/step_kickoff.rs` | ✓ | live |
| `server/step/mixed/kickoff/StepSwarming.java` | `ffb-engine` | `src/step/mixed/kickoff/step_swarming.rs` | ✓ | live |
| `server/step/mixed/move/StepDropDivingTackler.java` | `ffb-engine` | `src/step/mixed/move_/step_drop_diving_tackler.rs` | ✓ | live |
| `server/step/mixed/move/StepMoveBallAndChain.java` | `ffb-engine` | `src/step/mixed/move_/step_move_ball_and_chain.rs` | ✓ | live |
| `server/step/mixed/move/StepResetFumblerooskie.java` | `ffb-engine` | `src/step/mixed/move_/step_reset_fumblerooskie.rs` | ✓ | live |
| `server/step/mixed/move/StepTentacles.java` | `ffb-engine` | `src/step/mixed/move_/step_tentacles.rs` | ✓ | live |
| `server/step/mixed/move/StepTrapDoor.java` | `ffb-engine` | `src/step/mixed/move_/step_trap_door.rs` | ✓ | live |
| `server/step/mixed/multiblock/AbstractStepMultiple.java` | `ffb-engine` | `src/step/mixed/multiblock/abstract_step_multiple.rs` | ✓ |  |
| `server/step/mixed/multiblock/StepDauntlessMultiple.java` | `ffb-engine` | `src/step/mixed/multiblock/step_dauntless_multiple.rs` | ✓ | live |
| `server/step/mixed/multiblock/StepDispatchDumpOff.java` | `ffb-engine` | `src/step/mixed/multiblock/step_dispatch_dump_off.rs` | ✓ | live |
| `server/step/mixed/multiblock/StepDoubleStrength.java` | `ffb-engine` | `src/step/mixed/multiblock/step_double_strength.rs` | ✓ | live |
| `server/step/mixed/multiblock/StepFoulAppearanceMultiple.java` | `ffb-engine` | `src/step/mixed/multiblock/step_foul_appearance_multiple.rs` | ✓ | live |
| `server/step/mixed/pass/state/PassState.java` | `ffb-engine` | `src/step/mixed/pass/state/pass_state.rs` | ✓ |  |
| `server/step/mixed/pass/StepAllYouCanEat.java` | `ffb-engine` | `src/step/mixed/pass/step_all_you_can_eat.rs` | ✓ | live |
| `server/step/mixed/pass/StepInitPassing.java` | `ffb-engine` | `src/step/mixed/pass/step_init_passing.rs` | ✓ | live |
| `server/step/mixed/pass/StepPassBlock.java` | `ffb-engine` | `src/step/mixed/pass/step_pass_block.rs` | ✓ | live |
| `server/step/mixed/shared/StepAnimalSavagery.java` | `ffb-engine` | `src/step/mixed/shared/step_animal_savagery.rs` | ✓ | live |
| `server/step/mixed/shared/StepConsumeParameter.java` | `ffb-engine` | `src/step/mixed/shared/step_consume_parameter.rs` | ✓ | live |
| `server/step/mixed/shared/StepPickMeUp.java` | `ffb-engine` | `src/step/mixed/shared/step_pick_me_up.rs` | ✓ | live |
| `server/step/mixed/shared/StepSetDefender.java` | `ffb-engine` | `src/step/mixed/shared/step_set_defender.rs` | ✓ | live |
| `server/step/mixed/SingleReRollUseState.java` | `ffb-engine` | `src/step/mixed/single_re_roll_use_state.rs` | ✓ |  |
| `server/step/mixed/special/StepEndBomb.java` | `ffb-engine` | `src/step/mixed/special/step_end_bomb.rs` | ✓ | live |
| `server/step/mixed/start/StepPettyCash.java` | `ffb-engine` | `src/step/mixed/start/step_petty_cash.rs` | ✓ | live |
| `server/step/mixed/start/StepSpectators.java` | `ffb-engine` | `src/step/mixed/start/step_spectators.rs` | ✓ | live |
| `server/step/mixed/StepBlockDodge.java` | `ffb-engine` | `src/step/mixed/step_block_dodge.rs` | ✓ | live |
| `server/step/mixed/StepDropActingPlayer.java` | `ffb-engine` | `src/step/mixed/step_drop_acting_player.rs` | ✓ | live |
| `server/step/mixed/StepEndThenIStartedBlastin.java` | `ffb-engine` | `src/step/mixed/step_end_then_i_started_blastin.rs` | ✓ | live |
| `server/step/mixed/StepEndThrowKeg.java` | `ffb-engine` | `src/step/mixed/step_end_throw_keg.rs` | ✓ | live |
| `server/step/mixed/StepFirstMoveFuriousOutburst.java` | `ffb-engine` | `src/step/mixed/step_first_move_furious_outburst.rs` | ✓ | live |
| `server/step/mixed/StepFoulAppearance.java` | `ffb-engine` | `src/step/mixed/step_foul_appearance.rs` | ✓ | live |
| `server/step/mixed/StepInitFuriousOutburst.java` | `ffb-engine` | `src/step/mixed/step_init_furious_outburst.rs` | ✓ | live |
| `server/step/mixed/StepInitLookIntoMyEyes.java` | `ffb-engine` | `src/step/mixed/step_init_look_into_my_eyes.rs` | ✓ | live |
| `server/step/mixed/StepPro.java` | `ffb-engine` | `src/step/mixed/step_pro.rs` | ✓ | live |
| `server/step/mixed/StepQuickBite.java` | `ffb-engine` | `src/step/mixed/step_quick_bite.rs` | ✓ | live |
| `server/step/mixed/StepSecondMoveFuriousOutburst.java` | `ffb-engine` | `src/step/mixed/step_second_move_furious_outburst.rs` | ✓ | live |
| `server/step/mixed/StepThrowKeg.java` | `ffb-engine` | `src/step/mixed/step_throw_keg.rs` | ✓ | live |
| `server/step/mixed/StepUnchannelledFury.java` | `ffb-engine` | `src/step/mixed/step_unchannelled_fury.rs` | ✓ | live |
| `server/step/mixed/StepWizard.java` | `ffb-engine` | `src/step/mixed/step_wizard.rs` | ✓ | live |
| `server/step/mixed/ttm/StepSwoop.java` | `ffb-engine` | `src/step/mixed/ttm/step_swoop.rs` | ✓ | live |
| `server/step/mixed/ttm/TtmToCrowdHandler.java` | `ffb-engine` | `src/step/mixed/ttm/ttm_to_crowd_handler.rs` | ✓ |  |

### server/step/phase/ (7 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/step/phase/inducement/StepRiotousRookies.java` | `ffb-engine` | `src/step/phase/inducement/step_riotous_rookies.rs` | ✓ | live |
| `server/step/phase/kickoff/StepCoinChoice.java` | `ffb-engine` | `src/step/phase/kickoff/step_coin_choice.rs` | ✓ | live |
| `server/step/phase/kickoff/StepEndKickoff.java` | `ffb-engine` | `src/step/phase/kickoff/step_end_kickoff.rs` | ✓ | live |
| `server/step/phase/kickoff/StepKickoffAnimation.java` | `ffb-engine` | `src/step/phase/kickoff/step_kickoff_animation.rs` | ✓ | live |
| `server/step/phase/kickoff/StepKickoffReturn.java` | `ffb-engine` | `src/step/phase/kickoff/step_kickoff_return.rs` | ✓ | live |
| `server/step/phase/kickoff/StepReceiveChoice.java` | `ffb-engine` | `src/step/phase/kickoff/step_receive_choice.rs` | ✓ | live |
| `server/step/phase/kickoff/StepTouchback.java` | `ffb-engine` | `src/step/phase/kickoff/step_touchback.rs` | ✓ | live |

### server/util/ (24 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `server/util/MarkerLoadingService.java` | `ffb-server` | `src/util/marker_loading_service.rs` | ✓ |  |
| `server/util/rng/EntropyPool.java` | `ffb-engine` | `src/util/rng/entropy_pool.rs` | ✓ |  |
| `server/util/rng/EntropyServer.java` | `ffb-engine` | `src/util/rng/entropy_server.rs` | ✓ |  |
| `server/util/rng/Fortuna.java` | `ffb-engine` | `src/util/rng/fortuna.rs` | ✓ |  |
| `server/util/rng/NetworkEntropySource.java` | `ffb-engine` | `src/util/rng/network_entropy_source.rs` | ✓ |  |
| `server/util/ServerUtilBlock.java` | `ffb-engine` | `src/util/server_util_block.rs` | ✓ |  |
| `server/util/ServerUtilPlayer.java` | `ffb-engine` | `src/util/server_util_player.rs` | ✓ |  |
| `server/util/UtilServerCards.java` | `ffb-engine` | `src/util/util_server_cards.rs` | ✓ |  |
| `server/util/UtilServerCatchScatterThrowIn.java` | `ffb-engine` | `src/util/util_server_catch_scatter_throw_in.rs` | ✓ |  |
| `server/util/UtilServerDb.java` | `ffb-engine` | `src/util/util_server_db.rs` | ✓ |  |
| `server/util/UtilServerDialog.java` | `ffb-engine` | `src/util/util_server_dialog.rs` | ✓ |  |
| `server/util/UtilServerGame.java` | `ffb-engine` | `src/util/util_server_game.rs` | ✓ |  |
| `server/util/UtilServerHttpClient.java` | `—` | `replaced by trait HttpClient + ReqwestHttpClient, the five methods (ffb-server request/fumbbl/util_fumbbl_request.rs)` | — |  |
| `server/util/UtilServerInducementUse.java` | `ffb-engine` | `src/util/util_server_inducement_use.rs` | ✓ |  |
| `server/util/UtilServerInjury.java` | `ffb-engine` | `src/step/util_server_injury.rs` | ✓ |  |
| `server/util/UtilServerPlayerMove.java` | `ffb-engine` | `src/util/util_server_player_move.rs` | ✓ |  |
| `server/util/UtilServerPlayerSwoop.java` | `ffb-engine` | `src/util/util_server_player_swoop.rs` | ✓ |  |
| `server/util/UtilServerPushback.java` | `ffb-engine` | `src/util/util_server_pushback.rs` | ✓ |  |
| `server/util/UtilServerReplay.java` | `—` | `replaced by ffb-server util/server_replay.rs (the server owns the replay sessions)` | — |  |
| `server/util/UtilServerReRoll.java` | `ffb-engine` | `src/util/util_server_re_roll.rs` | ✓ |  |
| `server/util/UtilServerSetup.java` | `ffb-engine` | `src/util/util_server_setup.rs` | ✓ |  |
| `server/util/UtilServerStartGame.java` | `ffb-engine` | `src/util/util_server_start_game.rs` | ✓ |  |
| `server/util/UtilServerTimer.java` | `ffb-engine` | `src/util/util_server_timer.rs` | ✓ |  |
| `server/util/UtilSkillBehaviours.java` | `—` | `replaced by skill_behaviour::registry::registry_for (ffb-engine skill_behaviour/registry.rs), the per-edition behaviour registry` | — |  |

## Module: ffb-client-logic

### client/ (31 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/ActionKey.java` | `ffb-client` | `src/client/action_key.rs` | ✓ |  |
| `client/ActionKeyAction.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ActionKeyBindings.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ActionKeyGroup.java` | `ffb-client` | `src/client/action_key_group.rs` | ○ | GUI audit / R5: client logic |
| `client/ActionKeyMultiAction.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ClientData.java` | `ffb-client` | `src/client/client_data.rs` | ✓ |  |
| `client/ClientLayout.java` | `ffb-client` | `src/client/client_layout.rs` | ~ |  |
| `client/ClientParameters.java` | `ffb-client` | `src/client/client_parameters.rs` | ✓ |  |
| `client/ClientReplayer.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/Component.java` | `ffb-client` | `src/client/component.rs` | ~ |  |
| `client/CoordinateConverter.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/DimensionProvider.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/DugoutDimensionProvider.java` | `ffb-client` | `src/client/dugout_dimension_provider.rs` | ○ | GUI audit / R5: client logic |
| `client/FantasyFootballClient.java` | `ffb-client` | `src/client/fantasy_football_client.rs` | ~ |  |
| `client/FieldComponent.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/FontCache.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/GameTitle.java` | `ffb-client` | `src/client/game_title.rs` | ○ | GUI audit / R5: client logic |
| `client/IconCache.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/IProgressListener.java` | `ffb-client` | `src/client/i_progress_listener.rs` | ✓ |  |
| `client/LayoutSettings.java` | `ffb-client` | `src/client/layout_settings.rs` | ○ | GUI audit / R5: client logic |
| `client/ParagraphStyle.java` | `ffb-client` | `src/client/paragraph_style.rs` | ~ |  |
| `client/PitchDimensionProvider.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/PlayerIconFactory.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/RenderContext.java` | `ffb-client` | `src/client/render_context.rs` | ○ | GUI audit / R5: client logic |
| `client/ReplayControl.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/StatusReport.java` | `ffb-client` | `src/client/status_report.rs` | ~ |  |
| `client/StyleProvider.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/TextStyle.java` | `ffb-client` | `src/client/text_style.rs` | ~ |  |
| `client/UiDimensionProvider.java` | `ffb-client` | `src/client/ui_dimension_provider.rs` | ○ | GUI audit / R5: client logic |
| `client/UserInterface.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/UtilStyle.java` | `ffb-client` | `src/client/util_style.rs` | ○ | GUI audit / R5: client logic |

### client/animation/ (14 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/animation/AnimationFrame.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/animation/AnimationProjector.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/animation/AnimationSequenceCard.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/animation/AnimationSequenceChained.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/animation/AnimationSequenceFactory.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/animation/AnimationSequenceKickoff.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/animation/AnimationSequenceMovingEffect.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/animation/AnimationSequenceSpecialEffect.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/animation/AnimationSequenceThrowing.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/animation/CoordinateBasedSteppingStrategy.java` | `ffb-client` | `src/client/animation/coordinate_based_stepping_strategy.rs` | ○ | GUI audit / R5: client logic |
| `client/animation/IAnimationListener.java` | `ffb-client` | `src/client/animation/i_animation_listener.rs` | ○ | GUI audit / R5: client logic |
| `client/animation/IAnimationSequence.java` | `ffb-client` | `src/client/animation/i_animation_sequence.rs` | ○ | GUI audit / R5: client logic |
| `client/animation/SteppingStrategy.java` | `ffb-client` | `src/client/animation/stepping_strategy.rs` | ○ | GUI audit / R5: client logic |
| `client/animation/TimerBasedSteppingStrategy.java` | `—` | `not ported: GUI, imports java.awt` | — |  |

### client/dialog/ (167 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/dialog/AbstractDialogBlock.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/AbstractDialogMultiBlock.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/AbstractDialogMultiBlockProperties.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/CommonPropertyCheckList.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/CommonPropertyCheckListItem.java` | `ffb-client` | `src/client/dialog/common_property_check_list_item.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/CreditEntry.java` | `ffb-client` | `src/client/dialog/credit_entry.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/Dialog.java` | `ffb-client` | `src/client/dialog/dialog.rs` | ~ |  |
| `client/dialog/DialogAbout.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogAboutHandler.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogApothecaryChoice.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogApothecaryChoiceHandler.java` | `ffb-client` | `src/client/dialog/dialog_apothecary_choice_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogArgueTheCall.java` | `ffb-client` | `src/client/dialog/dialog_argue_the_call.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogArgueTheCallHandler.java` | `ffb-client` | `src/client/dialog/dialog_argue_the_call_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogAutoMarking.java` | `ffb-client` | `src/client/dialog/dialog_auto_marking.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogBlockRoll.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogBlockRollHandler.java` | `ffb-client` | `src/client/dialog/dialog_block_roll_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogBlockRollPartialReRoll.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogBlockRollPartialReRollHandler.java` | `ffb-client` | `src/client/dialog/dialog_block_roll_partial_re_roll_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogBlockRollProperties.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogBlockRollPropertiesHandler.java` | `ffb-client` | `src/client/dialog/dialog_block_roll_properties_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogBloodlustAction.java` | `ffb-client` | `src/client/dialog/dialog_bloodlust_action.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogBloodlustActionHandler.java` | `ffb-client` | `src/client/dialog/dialog_bloodlust_action_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogBriberyAndCorruption.java` | `ffb-client` | `src/client/dialog/dialog_bribery_and_corruption.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogBriberyAndCorruptionHandler.java` | `ffb-client` | `src/client/dialog/dialog_bribery_and_corruption_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogBribes.java` | `ffb-client` | `src/client/dialog/dialog_bribes.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogBribesHandler.java` | `ffb-client` | `src/client/dialog/dialog_bribes_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogChangeList.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogChatCommands.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogCoinChoice.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogCoinChoiceHandler.java` | `ffb-client` | `src/client/dialog/dialog_coin_choice_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogConcedeGame.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/dialog/DialogConfirmEndAction.java` | `ffb-client` | `src/client/dialog/dialog_confirm_end_action.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogConfirmEndActionHandler.java` | `ffb-client` | `src/client/dialog/dialog_confirm_end_action_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogCredits.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogDefenderActionHandler.java` | `ffb-client` | `src/client/dialog/dialog_defender_action_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogEndTurn.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogExtensionMascot.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogFollowupChoice.java` | `ffb-client` | `src/client/dialog/dialog_followup_choice.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogFollowupChoiceHandler.java` | `ffb-client` | `src/client/dialog/dialog_followup_choice_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogGameChoice.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogGameConcessionHandler.java` | `ffb-client` | `src/client/dialog/dialog_game_concession_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogGameStatistics.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogGameStatisticsHandler.java` | `ffb-client` | `src/client/dialog/dialog_game_statistics_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogHandler.java` | `ffb-client` | `src/client/dialog/dialog_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogInformation.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogInformationOkayHandler.java` | `ffb-client` | `src/client/dialog/dialog_information_okay_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogInterception.java` | `ffb-client` | `src/client/dialog/dialog_interception.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogInterceptionHandler.java` | `ffb-client` | `src/client/dialog/dialog_interception_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogInvalidSolidDefenceHandler.java` | `ffb-client` | `src/client/dialog/dialog_invalid_solid_defence_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogJoinHandler.java` | `ffb-client` | `src/client/dialog/dialog_join_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogJourneymen.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogJourneymenHandler.java` | `ffb-client` | `src/client/dialog/dialog_journeymen_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogKeyBindings.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogKickOffResult.java` | `ffb-client` | `src/client/dialog/dialog_kick_off_result.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogKickOffResultHandler.java` | `ffb-client` | `src/client/dialog/dialog_kick_off_result_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogKickoffReturnHandler.java` | `ffb-client` | `src/client/dialog/dialog_kickoff_return_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogKickSkillHandler.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/dialog/DialogLeaveGame.java` | `ffb-client` | `src/client/dialog/dialog_leave_game.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogLicense.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogLogin.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogManager.java` | `ffb-client` | `src/client/dialog/dialog_manager.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogOpponentBlockSelection.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/dialog/DialogOpponentBlockSelectionHandler.java` | `ffb-client` | `src/client/dialog/dialog_opponent_block_selection_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogOpponentBlockSelectionProperties.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/dialog/DialogOpponentBlockSelectionPropertiesHandler.java` | `ffb-client` | `src/client/dialog/dialog_opponent_block_selection_properties_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogPassBlockHandler.java` | `ffb-client` | `src/client/dialog/dialog_pass_block_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogPenaltyShootout.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogPenaltyShootoutHandler.java` | `ffb-client` | `src/client/dialog/dialog_penalty_shootout_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogPettyCash.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogPettyCashHandler.java` | `ffb-client` | `src/client/dialog/dialog_petty_cash_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogPickUpChoice.java` | `ffb-client` | `src/client/dialog/dialog_pick_up_choice.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogPickUpChoiceHandler.java` | `ffb-client` | `src/client/dialog/dialog_pick_up_choice_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogPileDriver.java` | `ffb-client` | `src/client/dialog/dialog_pile_driver.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogPileDriverHandler.java` | `ffb-client` | `src/client/dialog/dialog_pile_driver_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogPilingOn.java` | `ffb-client` | `src/client/dialog/dialog_piling_on.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogPilingOnHandler.java` | `ffb-client` | `src/client/dialog/dialog_piling_on_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogPlayerChoice.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogPlayerChoiceHandler.java` | `ffb-client` | `src/client/dialog/dialog_player_choice_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogProgressBar.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogPuntToCrowd.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/dialog/DialogPuntToCrowdHandler.java` | `ffb-client` | `src/client/dialog/dialog_punt_to_crowd_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogReceiveChoice.java` | `ffb-client` | `src/client/dialog/dialog_receive_choice.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogReceiveChoiceHandler.java` | `ffb-client` | `src/client/dialog/dialog_receive_choice_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogReplayModeChoice.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogReRoll.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogReRollBlockForTargets.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogReRollBlockForTargetsHandler.java` | `ffb-client` | `src/client/dialog/dialog_re_roll_block_for_targets_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogReRollBlockForTargetsProperties.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogReRollBlockForTargetsPropertiesHandler.java` | `ffb-client` | `src/client/dialog/dialog_re_roll_block_for_targets_properties_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogReRollForTargets.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogReRollForTargetsHandler.java` | `ffb-client` | `src/client/dialog/dialog_re_roll_for_targets_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogReRollHandler.java` | `ffb-client` | `src/client/dialog/dialog_re_roll_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogReRollProperties.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogReRollPropertiesHandler.java` | `ffb-client` | `src/client/dialog/dialog_re_roll_properties_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogReRollRegenerationMultiple.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogReRollRegenerationMultipleHandler.java` | `ffb-client` | `src/client/dialog/dialog_re_roll_regeneration_multiple_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogScalingFactor.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogSelectBlitzTargetHandler.java` | `ffb-client` | `src/client/dialog/dialog_select_blitz_target_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogSelectGazeTargetHandler.java` | `ffb-client` | `src/client/dialog/dialog_select_gaze_target_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogSelectKeyword.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogSelectKeywordHandler.java` | `ffb-client` | `src/client/dialog/dialog_select_keyword_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogSelectLocalStoredProperties.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogSelectPosition.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogSelectPositionHandler.java` | `ffb-client` | `src/client/dialog/dialog_select_position_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogSelectSkill.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogSelectSkillHandler.java` | `ffb-client` | `src/client/dialog/dialog_select_skill_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogSelectTarget.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogSelectWeather.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogSelectWeatherHandler.java` | `ffb-client` | `src/client/dialog/dialog_select_weather_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogSetupError.java` | `ffb-client` | `src/client/dialog/dialog_setup_error.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogSetupErrorHandler.java` | `ffb-client` | `src/client/dialog/dialog_setup_error_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogSkillUse.java` | `ffb-client` | `src/client/dialog/dialog_skill_use.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogSkillUseHandler.java` | `ffb-client` | `src/client/dialog/dialog_skill_use_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogSoundVolume.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogStartGame.java` | `ffb-client` | `src/client/dialog/dialog_start_game.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogStartGameHandler.java` | `ffb-client` | `src/client/dialog/dialog_start_game_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogSwarmingErrorParameterHandler.java` | `ffb-client` | `src/client/dialog/dialog_swarming_error_parameter_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogSwarmingPlayersHandler.java` | `ffb-client` | `src/client/dialog/dialog_swarming_players_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogTeamChoice.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogTeamSetup.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogTeamSetupHandler.java` | `ffb-client` | `src/client/dialog/dialog_team_setup_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogThreeWayChoice.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogTouchbackHandler.java` | `ffb-client` | `src/client/dialog/dialog_touchback_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogUseApothecaries.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogUseApothecariesHandler.java` | `ffb-client` | `src/client/dialog/dialog_use_apothecaries_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogUseApothecary.java` | `ffb-client` | `src/client/dialog/dialog_use_apothecary.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogUseApothecaryHandler.java` | `ffb-client` | `src/client/dialog/dialog_use_apothecary_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogUseChainsaw.java` | `ffb-client` | `src/client/dialog/dialog_use_chainsaw.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogUseChainsawHandler.java` | `ffb-client` | `src/client/dialog/dialog_use_chainsaw_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogUseIgor.java` | `ffb-client` | `src/client/dialog/dialog_use_igor.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogUseIgorHandler.java` | `ffb-client` | `src/client/dialog/dialog_use_igor_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogUseIgorsHandler.java` | `ffb-client` | `src/client/dialog/dialog_use_igors_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogUseMortuaryAssistant.java` | `ffb-client` | `src/client/dialog/dialog_use_mortuary_assistant.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogUseMortuaryAssistantHandler.java` | `ffb-client` | `src/client/dialog/dialog_use_mortuary_assistant_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogUseMortuaryAssistantsHandler.java` | `ffb-client` | `src/client/dialog/dialog_use_mortuary_assistants_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogWinningsReRoll.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/dialog/DialogWinningsReRollHandler.java` | `ffb-client` | `src/client/dialog/dialog_winnings_re_roll_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/DialogWizardSpell.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/DialogWizardSpellHandler.java` | `ffb-client` | `src/client/dialog/dialog_wizard_spell_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/IDialog.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/dialog/IDialogCloseListener.java` | `ffb-client` | `src/client/dialog/i_dialog_close_listener.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/inducements/AbstractBuyInducementsDialog.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/inducements/DialogBuyCards.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/inducements/DialogBuyCardsAndInducements.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/inducements/DialogBuyCardsAndInducementsHandler.java` | `ffb-client` | `src/client/dialog/inducements/dialog_buy_cards_and_inducements_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/inducements/DialogBuyCardsHandler.java` | `ffb-client` | `src/client/dialog/inducements/dialog_buy_cards_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/inducements/DialogBuyInducements.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/inducements/DialogBuyInducementsHandler.java` | `ffb-client` | `src/client/dialog/inducements/dialog_buy_inducements_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/inducements/DialogBuyPrayersAndInducements.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/inducements/DialogBuyPrayersAndInducementsHandler.java` | `ffb-client` | `src/client/dialog/inducements/dialog_buy_prayers_and_inducements_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/inducements/DialogUseInducement.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/inducements/DialogUseInducementHandler.java` | `ffb-client` | `src/client/dialog/inducements/dialog_use_inducement_handler.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/inducements/DropDownPanel.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/inducements/InfamousStaffTable.java` | `ffb-client` | `src/client/dialog/inducements/infamous_staff_table.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/inducements/InfamousStaffTableModel.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/dialog/inducements/MercenaryTable.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/dialog/inducements/MercenaryTableModel.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/dialog/inducements/StarPlayerTable.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/dialog/inducements/StarPlayerTableModel.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/dialog/KeywordCheckList.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/KeywordCheckListItem.java` | `ffb-client` | `src/client/dialog/keyword_check_list_item.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/PlayerCheckList.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/PlayerCheckListItem.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/dialog/PositionCheckList.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/PositionCheckListItem.java` | `ffb-client` | `src/client/dialog/position_check_list_item.rs` | ○ | GUI audit / R5: client logic |
| `client/dialog/SkillCheckList.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/dialog/SkillCheckListItem.java` | `ffb-client` | `src/client/dialog/skill_check_list_item.rs` | ○ | GUI audit / R5: client logic |

### client/factory/ (1 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/factory/LogicPluginFactory.java` | `ffb-client` | `src/client/factory/logic_plugin_factory.rs` | ✓ |  |

### client/handler/ (27 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/handler/AbstractClientCommandHandlerSketch.java` | `ffb-client` | `src/client/handler/abstract_client_command_handler_sketch.rs` | ✓ |  |
| `client/handler/ClientCommandHandler.java` | `ffb-client` | `src/client/handler/client_command_handler.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerAddPlayer.java` | `ffb-client` | `src/client/handler/client_command_handler_add_player.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerAddSketches.java` | `ffb-client` | `src/client/handler/client_command_handler_add_sketches.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerAdminMessage.java` | `ffb-client` | `src/client/handler/client_command_handler_admin_message.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerClearSketches.java` | `ffb-client` | `src/client/handler/client_command_handler_clear_sketches.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerFactory.java` | `ffb-client` | `src/client/handler/client_command_handler_factory.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerGameState.java` | `ffb-client` | `src/client/handler/client_command_handler_game_state.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerGameTime.java` | `ffb-client` | `src/client/handler/client_command_handler_game_time.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerJoin.java` | `ffb-client` | `src/client/handler/client_command_handler_join.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerLeave.java` | `ffb-client` | `src/client/handler/client_command_handler_leave.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerMode.java` | `ffb-client` | `src/client/handler/client_command_handler_mode.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerModelSync.java` | `ffb-client` | `src/client/handler/client_command_handler_model_sync.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerRemovePlayer.java` | `ffb-client` | `src/client/handler/client_command_handler_remove_player.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerRemoveSketches.java` | `ffb-client` | `src/client/handler/client_command_handler_remove_sketches.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerSetPreventSketching.java` | `ffb-client` | `src/client/handler/client_command_handler_set_prevent_sketching.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerSketchAddCoordinate.java` | `ffb-client` | `src/client/handler/client_command_handler_sketch_add_coordinate.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerSketchSetColor.java` | `ffb-client` | `src/client/handler/client_command_handler_sketch_set_color.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerSketchSetLabel.java` | `ffb-client` | `src/client/handler/client_command_handler_sketch_set_label.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerSocketClosed.java` | `ffb-client` | `src/client/handler/client_command_handler_socket_closed.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerSound.java` | `ffb-client` | `src/client/handler/client_command_handler_sound.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerTalk.java` | `ffb-client` | `src/client/handler/client_command_handler_talk.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerUnzapPlayer.java` | `ffb-client` | `src/client/handler/client_command_handler_unzap_player.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerUpdateLocalPlayerMarkers.java` | `ffb-client` | `src/client/handler/client_command_handler_update_local_player_markers.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerUserSettings.java` | `ffb-client` | `src/client/handler/client_command_handler_user_settings.rs` | ✓ |  |
| `client/handler/ClientCommandHandlerZapPlayer.java` | `ffb-client` | `src/client/handler/client_command_handler_zap_player.rs` | ✓ |  |
| `client/handler/SubHandlerGameStateMarking.java` | `ffb-client` | `src/client/handler/sub_handler_game_state_marking.rs` | ✓ |  |

### client/layer/ (13 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/layer/FieldLayer.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/layer/FieldLayerBloodspots.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/layer/FieldLayerEnhancements.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/layer/FieldLayerMarker.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/layer/FieldLayerOverPlayers.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/layer/FieldLayerPitch.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/layer/FieldLayerPlayers.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/layer/FieldLayerRangeGrid.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/layer/FieldLayerRangeRuler.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/layer/FieldLayerSketches.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/layer/FieldLayerTackleZones.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/layer/FieldLayerTeamLogo.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/layer/FieldLayerUnderPlayers.java` | `—` | `not ported: GUI, imports java.awt` | — |  |

### client/model/ (4 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/model/ChangeList.java` | `ffb-client` | `src/client/model/change_list.rs` | ✓ |  |
| `client/model/ControlAware.java` | `ffb-client` | `src/client/model/control_aware.rs` | ✓ |  |
| `client/model/OnlineAware.java` | `ffb-client` | `src/client/model/online_aware.rs` | ✓ |  |
| `client/model/VersionChangeList.java` | `ffb-client` | `src/client/model/version_change_list.rs` | ✓ |  |

### client/net/ (3 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/net/ClientCommunication.java` | `ffb-client` | `src/client/net/client_communication.rs` | ✓ |  |
| `client/net/ClientPingTask.java` | `ffb-client` | `src/client/net/client_ping_task.rs` | ✓ |  |
| `client/net/CommandEndpoint.java` | `ffb-client` | `src/client/net/command_endpoint.rs` | ✓ |  |

### client/overlay/ (3 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/overlay/Overlay.java` | `ffb-client` | `src/client/overlay/overlay.rs` | ~ |  |
| `client/overlay/sketch/ClientSketchManager.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/overlay/sketch/TriangleCoords.java` | `ffb-client` | `src/client/overlay/sketch/triangle_coords.rs` | ○ | GUI audit / R5: client logic |

### client/report/ (210 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/report/AlwaysHungryMessage.java` | `ffb-client` | `src/client/report/always_hungry_message.rs` | ✓ |  |
| `client/report/AnimosityRollMessage.java` | `ffb-client` | `src/client/report/animosity_roll_message.rs` | ✓ |  |
| `client/report/ApothecaryChoiceMessage.java` | `ffb-client` | `src/client/report/apothecary_choice_message.rs` | ✓ |  |
| `client/report/bb2016/ApothecaryRollMessage.java` | `ffb-client` | `src/client/report/bb2016/apothecary_roll_message.rs` | ✓ |  |
| `client/report/bb2016/ArgueTheCallMessage.java` | `ffb-client` | `src/client/report/bb2016/argue_the_call_message.rs` | ✓ |  |
| `client/report/bb2016/BlockChoiceMessage.java` | `ffb-client` | `src/client/report/bb2016/block_choice_message.rs` | ✓ |  |
| `client/report/bb2016/BloodLustRollMessage.java` | `ffb-client` | `src/client/report/bb2016/blood_lust_roll_message.rs` | ✓ |  |
| `client/report/bb2016/CardsBoughtMessage.java` | `ffb-client` | `src/client/report/bb2016/cards_bought_message.rs` | ✓ |  |
| `client/report/bb2016/FanFactorRollPostMatchMessage.java` | `ffb-client` | `src/client/report/bb2016/fan_factor_roll_post_match_message.rs` | ✓ |  |
| `client/report/bb2016/GoForItRollMessage.java` | `ffb-client` | `src/client/report/bb2016/go_for_it_roll_message.rs` | ✓ |  |
| `client/report/bb2016/HypnoticGazeRollMessage.java` | `ffb-client` | `src/client/report/bb2016/hypnotic_gaze_roll_message.rs` | ✓ |  |
| `client/report/bb2016/InducementMessage.java` | `ffb-client` | `src/client/report/bb2016/inducement_message.rs` | ✓ |  |
| `client/report/bb2016/InducementsBoughtMessage.java` | `ffb-client` | `src/client/report/bb2016/inducements_bought_message.rs` | ✓ |  |
| `client/report/bb2016/InjuryMessage.java` | `ffb-client` | `src/client/report/bb2016/injury_message.rs` | ✓ |  |
| `client/report/bb2016/KickoffExtraReRollMessage.java` | `ffb-client` | `src/client/report/bb2016/kickoff_extra_re_roll_message.rs` | ✓ |  |
| `client/report/bb2016/KickoffPitchInvasionMessage.java` | `ffb-client` | `src/client/report/bb2016/kickoff_pitch_invasion_message.rs` | ✓ |  |
| `client/report/bb2016/KickoffRiotMessage.java` | `ffb-client` | `src/client/report/bb2016/kickoff_riot_message.rs` | ✓ |  |
| `client/report/bb2016/KickoffThrowARockMessage.java` | `ffb-client` | `src/client/report/bb2016/kickoff_throw_a_rock_message.rs` | ✓ |  |
| `client/report/bb2016/KickTeamMateRollMessage.java` | `ffb-client` | `src/client/report/bb2016/kick_team_mate_roll_message.rs` | ✓ |  |
| `client/report/bb2016/MostValuablePlayersMessage.java` | `ffb-client` | `src/client/report/bb2016/most_valuable_players_message.rs` | ✓ |  |
| `client/report/bb2016/NervesOfSteelMessage.java` | `ffb-client` | `src/client/report/bb2016/nerves_of_steel_message.rs` | ✓ |  |
| `client/report/bb2016/NoPlayersToFieldMessage.java` | `ffb-client` | `src/client/report/bb2016/no_players_to_field_message.rs` | ✓ |  |
| `client/report/bb2016/PassRollMessage.java` | `ffb-client` | `src/client/report/bb2016/pass_roll_message.rs` | ✓ |  |
| `client/report/bb2016/PenaltyShootoutMessage.java` | `ffb-client` | `src/client/report/bb2016/penalty_shootout_message.rs` | ✓ |  |
| `client/report/bb2016/RaiseDeadMessage.java` | `ffb-client` | `src/client/report/bb2016/raise_dead_message.rs` | ✓ |  |
| `client/report/bb2016/RefereeMessage.java` | `ffb-client` | `src/client/report/bb2016/referee_message.rs` | ✓ |  |
| `client/report/bb2016/ScatterBallMessage.java` | `ffb-client` | `src/client/report/bb2016/scatter_ball_message.rs` | ✓ |  |
| `client/report/bb2016/ScatterPlayerMessage.java` | `ffb-client` | `src/client/report/bb2016/scatter_player_message.rs` | ✓ |  |
| `client/report/bb2016/SpectatorsMessage.java` | `ffb-client` | `src/client/report/bb2016/spectators_message.rs` | ✓ |  |
| `client/report/bb2016/SwarmingPlayersRollMessage.java` | `ffb-client` | `src/client/report/bb2016/swarming_players_roll_message.rs` | ✓ |  |
| `client/report/bb2016/SwoopPlayerMessage.java` | `ffb-client` | `src/client/report/bb2016/swoop_player_message.rs` | ✓ |  |
| `client/report/bb2016/TentaclesShadowingMessage.java` | `ffb-client` | `src/client/report/bb2016/tentacles_shadowing_message.rs` | ✓ |  |
| `client/report/bb2016/ThrowTeamMateRollMessage.java` | `ffb-client` | `src/client/report/bb2016/throw_team_mate_roll_message.rs` | ✓ |  |
| `client/report/bb2016/TurnEndMessage.java` | `ffb-client` | `src/client/report/bb2016/turn_end_message.rs` | ✓ |  |
| `client/report/bb2016/WinningsRollMessage.java` | `ffb-client` | `src/client/report/bb2016/winnings_roll_message.rs` | ✓ |  |
| `client/report/bb2020/AnimalSavageryMessage.java` | `ffb-client` | `src/client/report/bb2020/animal_savagery_message.rs` | ✓ |  |
| `client/report/bb2020/ApothecaryRollMessage.java` | `ffb-client` | `src/client/report/bb2020/apothecary_roll_message.rs` | ✓ |  |
| `client/report/bb2020/BlitzRollMessage.java` | `ffb-client` | `src/client/report/bb2020/blitz_roll_message.rs` | ✓ |  |
| `client/report/bb2020/CardsAndInducementsBoughtMessage.java` | `ffb-client` | `src/client/report/bb2020/cards_and_inducements_bought_message.rs` | ✓ |  |
| `client/report/bb2020/CheeringFansMessage.java` | `ffb-client` | `src/client/report/bb2020/cheering_fans_message.rs` | ✓ |  |
| `client/report/bb2020/HypnoticGazeRollMessage.java` | `ffb-client` | `src/client/report/bb2020/hypnotic_gaze_roll_message.rs` | ✓ |  |
| `client/report/bb2020/InjuryMessage.java` | `ffb-client` | `src/client/report/bb2020/injury_message.rs` | ✓ |  |
| `client/report/bb2020/KickoffExtraReRollMessage.java` | `ffb-client` | `src/client/report/bb2020/kickoff_extra_re_roll_message.rs` | ✓ |  |
| `client/report/bb2020/KickoffOfficiousRefMessage.java` | `ffb-client` | `src/client/report/bb2020/kickoff_officious_ref_message.rs` | ✓ |  |
| `client/report/bb2020/KickTeamMateFumbleMessage.java` | `ffb-client` | `src/client/report/bb2020/kick_team_mate_fumble_message.rs` | ✓ |  |
| `client/report/bb2020/OfficiousRefRollMessage.java` | `ffb-client` | `src/client/report/bb2020/officious_ref_roll_message.rs` | ✓ |  |
| `client/report/bb2020/PassRollMessage.java` | `ffb-client` | `src/client/report/bb2020/pass_roll_message.rs` | ✓ |  |
| `client/report/bb2020/PrayerAmountMessage.java` | `ffb-client` | `src/client/report/bb2020/prayer_amount_message.rs` | ✓ |  |
| `client/report/bb2020/PrayerRollMessage.java` | `ffb-client` | `src/client/report/bb2020/prayer_roll_message.rs` | ✓ |  |
| `client/report/bb2020/RaiseDeadMessage.java` | `ffb-client` | `src/client/report/bb2020/raise_dead_message.rs` | ✓ |  |
| `client/report/bb2020/SolidDefenceRollMessage.java` | `ffb-client` | `src/client/report/bb2020/solid_defence_roll_message.rs` | ✓ |  |
| `client/report/bb2020/StallerDetectedMessage.java` | `ffb-client` | `src/client/report/bb2020/staller_detected_message.rs` | ✓ |  |
| `client/report/bb2020/SwarmingPlayersRollMessage.java` | `ffb-client` | `src/client/report/bb2020/swarming_players_roll_message.rs` | ✓ |  |
| `client/report/bb2020/SwoopPlayerMessage.java` | `ffb-client` | `src/client/report/bb2020/swoop_player_message.rs` | ✓ |  |
| `client/report/bb2020/TentaclesShadowingMessage.java` | `ffb-client` | `src/client/report/bb2020/tentacles_shadowing_message.rs` | ✓ |  |
| `client/report/bb2020/ThenIStartedBlastinMessage.java` | `ffb-client` | `src/client/report/bb2020/then_i_started_blastin_message.rs` | ✓ |  |
| `client/report/bb2020/ThrowAtStallingPlayerMessage.java` | `ffb-client` | `src/client/report/bb2020/throw_at_stalling_player_message.rs` | ✓ |  |
| `client/report/bb2020/ThrowTeamMateRollMessage.java` | `ffb-client` | `src/client/report/bb2020/throw_team_mate_roll_message.rs` | ✓ |  |
| `client/report/bb2020/TwoForOneMessage.java` | `ffb-client` | `src/client/report/bb2020/two_for_one_message.rs` | ✓ |  |
| `client/report/bb2020/UseFumblerooskieMessage.java` | `ffb-client` | `src/client/report/bb2020/use_fumblerooskie_message.rs` | ✓ |  |
| `client/report/bb2025/AnimalSavageryMessage.java` | `ffb-client` | `src/client/report/bb2025/animal_savagery_message.rs` | ✓ |  |
| `client/report/bb2025/ApothecaryRollMessage.java` | `ffb-client` | `src/client/report/bb2025/apothecary_roll_message.rs` | ✓ |  |
| `client/report/bb2025/BlitzRollMessage.java` | `ffb-client` | `src/client/report/bb2025/blitz_roll_message.rs` | ✓ |  |
| `client/report/bb2025/CheeringFansMessage.java` | `ffb-client` | `src/client/report/bb2025/cheering_fans_message.rs` | ✓ |  |
| `client/report/bb2025/ChompRemovedMessage.java` | `ffb-client` | `src/client/report/bb2025/chomp_removed_message.rs` | ✓ |  |
| `client/report/bb2025/ChompRollMessage.java` | `ffb-client` | `src/client/report/bb2025/chomp_roll_message.rs` | ✓ |  |
| `client/report/bb2025/DodgySnackRollMessage.java` | `ffb-client` | `src/client/report/bb2025/dodgy_snack_roll_message.rs` | ✓ |  |
| `client/report/bb2025/GettingEvenRollMessage.java` | `ffb-client` | `src/client/report/bb2025/getting_even_roll_message.rs` | ✓ |  |
| `client/report/bb2025/HypnoticGazeRollMessage.java` | `ffb-client` | `src/client/report/bb2025/hypnotic_gaze_roll_message.rs` | ✓ |  |
| `client/report/bb2025/InjuryMessage.java` | `ffb-client` | `src/client/report/bb2025/injury_message.rs` | ✓ |  |
| `client/report/bb2025/KickoffDodgySnackMessage.java` | `ffb-client` | `src/client/report/bb2025/kickoff_dodgy_snack_message.rs` | ✓ |  |
| `client/report/bb2025/KickoffExtraReRollMessage.java` | `ffb-client` | `src/client/report/bb2025/kickoff_extra_re_roll_message.rs` | ✓ |  |
| `client/report/bb2025/KickTeamMateFumbleMessage.java` | `ffb-client` | `src/client/report/bb2025/kick_team_mate_fumble_message.rs` | ✓ |  |
| `client/report/bb2025/MascotUsedMessage.java` | `ffb-client` | `src/client/report/bb2025/mascot_used_message.rs` | ✓ |  |
| `client/report/bb2025/PassRollMessage.java` | `ffb-client` | `src/client/report/bb2025/pass_roll_message.rs` | ✓ |  |
| `client/report/bb2025/PickUpRollMessage.java` | `ffb-client` | `src/client/report/bb2025/pick_up_roll_message.rs` | ✓ |  |
| `client/report/bb2025/PrayerAmountMessage.java` | `ffb-client` | `src/client/report/bb2025/prayer_amount_message.rs` | ✓ |  |
| `client/report/bb2025/PrayerRollMessage.java` | `ffb-client` | `src/client/report/bb2025/prayer_roll_message.rs` | ✓ |  |
| `client/report/bb2025/PrayersAndInducementsBoughtMessage.java` | `ffb-client` | `src/client/report/bb2025/prayers_and_inducements_bought_message.rs` | ✓ |  |
| `client/report/bb2025/PuntDirectionMessage.java` | `ffb-client` | `src/client/report/bb2025/punt_direction_message.rs` | ✓ |  |
| `client/report/bb2025/PuntDistanceMessage.java` | `ffb-client` | `src/client/report/bb2025/punt_distance_message.rs` | ✓ |  |
| `client/report/bb2025/PushbackMessage.java` | `ffb-client` | `src/client/report/bb2025/pushback_message.rs` | ✓ |  |
| `client/report/bb2025/RaiseDeadMessage.java` | `ffb-client` | `src/client/report/bb2025/raise_dead_message.rs` | ✓ |  |
| `client/report/bb2025/SaboteurRollMessage.java` | `ffb-client` | `src/client/report/bb2025/saboteur_roll_message.rs` | ✓ |  |
| `client/report/bb2025/SolidDefenceRollMessage.java` | `ffb-client` | `src/client/report/bb2025/solid_defence_roll_message.rs` | ✓ |  |
| `client/report/bb2025/StallerDetectedMessage.java` | `ffb-client` | `src/client/report/bb2025/staller_detected_message.rs` | ✓ |  |
| `client/report/bb2025/SteadyFootingRollMessage.java` | `ffb-client` | `src/client/report/bb2025/steady_footing_roll_message.rs` | ✓ |  |
| `client/report/bb2025/SwarmingPlayersRollMessage.java` | `ffb-client` | `src/client/report/bb2025/swarming_players_roll_message.rs` | ✓ |  |
| `client/report/bb2025/SwoopDirectionMessage.java` | `ffb-client` | `src/client/report/bb2025/swoop_direction_message.rs` | ✓ |  |
| `client/report/bb2025/SwoopPlayerMessage.java` | `ffb-client` | `src/client/report/bb2025/swoop_player_message.rs` | ✓ |  |
| `client/report/bb2025/TeamCaptainRollMessage.java` | `ffb-client` | `src/client/report/bb2025/team_captain_roll_message.rs` | ✓ |  |
| `client/report/bb2025/TeamEventMessage.java` | `ffb-client` | `src/client/report/bb2025/team_event_message.rs` | ✓ |  |
| `client/report/bb2025/TentaclesShadowingMessage.java` | `ffb-client` | `src/client/report/bb2025/tentacles_shadowing_message.rs` | ✓ |  |
| `client/report/bb2025/ThenIStartedBlastinMessage.java` | `ffb-client` | `src/client/report/bb2025/then_i_started_blastin_message.rs` | ✓ |  |
| `client/report/bb2025/ThrowAtPlayerMessage.java` | `ffb-client` | `src/client/report/bb2025/throw_at_player_message.rs` | ✓ |  |
| `client/report/bb2025/ThrowAtStallingPlayerMessage.java` | `ffb-client` | `src/client/report/bb2025/throw_at_stalling_player_message.rs` | ✓ |  |
| `client/report/bb2025/ThrowTeamMateRollMessage.java` | `ffb-client` | `src/client/report/bb2025/throw_team_mate_roll_message.rs` | ✓ |  |
| `client/report/bb2025/UseFumblerooskieMessage.java` | `ffb-client` | `src/client/report/bb2025/use_fumblerooskie_message.rs` | ✓ |  |
| `client/report/BiteSpectatorMessage.java` | `ffb-client` | `src/client/report/bite_spectator_message.rs` | ✓ |  |
| `client/report/BlockMessage.java` | `ffb-client` | `src/client/report/block_message.rs` | ✓ |  |
| `client/report/BlockRollMessage.java` | `ffb-client` | `src/client/report/block_roll_message.rs` | ✓ |  |
| `client/report/BombExplodesAfterCatchMessage.java` | `ffb-client` | `src/client/report/bomb_explodes_after_catch_message.rs` | ✓ |  |
| `client/report/BombOutOfBoundsMessage.java` | `ffb-client` | `src/client/report/bomb_out_of_bounds_message.rs` | ✓ |  |
| `client/report/BribesRollMessage.java` | `ffb-client` | `src/client/report/bribes_roll_message.rs` | ✓ |  |
| `client/report/CardDeactivatedMessage.java` | `ffb-client` | `src/client/report/card_deactivated_message.rs` | ✓ |  |
| `client/report/CardEffectRollMessage.java` | `ffb-client` | `src/client/report/card_effect_roll_message.rs` | ✓ |  |
| `client/report/CatchRollMessage.java` | `ffb-client` | `src/client/report/catch_roll_message.rs` | ✓ |  |
| `client/report/ChainsawRollMessage.java` | `ffb-client` | `src/client/report/chainsaw_roll_message.rs` | ✓ |  |
| `client/report/CoinThrowMessage.java` | `ffb-client` | `src/client/report/coin_throw_message.rs` | ✓ |  |
| `client/report/ConfusionRollMessage.java` | `ffb-client` | `src/client/report/confusion_roll_message.rs` | ✓ |  |
| `client/report/DauntlessRollMessage.java` | `ffb-client` | `src/client/report/dauntless_roll_message.rs` | ✓ |  |
| `client/report/DefectingPlayersMessage.java` | `ffb-client` | `src/client/report/defecting_players_message.rs` | ✓ |  |
| `client/report/DodgeRollMessage.java` | `ffb-client` | `src/client/report/dodge_roll_message.rs` | ✓ |  |
| `client/report/DoubleHiredStarPlayerMessage.java` | `ffb-client` | `src/client/report/double_hired_star_player_message.rs` | ✓ |  |
| `client/report/EscapeRollMessage.java` | `ffb-client` | `src/client/report/escape_roll_message.rs` | ✓ |  |
| `client/report/FoulAppearanceRollMessage.java` | `ffb-client` | `src/client/report/foul_appearance_roll_message.rs` | ✓ |  |
| `client/report/FoulMessage.java` | `ffb-client` | `src/client/report/foul_message.rs` | ✓ |  |
| `client/report/FumbblResultUploadMessage.java` | `ffb-client` | `src/client/report/fumbbl_result_upload_message.rs` | ✓ |  |
| `client/report/GameOptionsMessage.java` | `ffb-client` | `src/client/report/game_options_message.rs` | ✓ |  |
| `client/report/HandOverMessage.java` | `ffb-client` | `src/client/report/hand_over_message.rs` | ✓ |  |
| `client/report/InterceptionRollMessage.java` | `ffb-client` | `src/client/report/interception_roll_message.rs` | ✓ |  |
| `client/report/JumpRollMessage.java` | `ffb-client` | `src/client/report/jump_roll_message.rs` | ✓ |  |
| `client/report/JumpUpRollMessage.java` | `ffb-client` | `src/client/report/jump_up_roll_message.rs` | ✓ |  |
| `client/report/KickoffResultMessage.java` | `ffb-client` | `src/client/report/kickoff_result_message.rs` | ✓ |  |
| `client/report/KickoffScatterMessage.java` | `ffb-client` | `src/client/report/kickoff_scatter_message.rs` | ✓ |  |
| `client/report/LeaderMessage.java` | `ffb-client` | `src/client/report/leader_message.rs` | ✓ |  |
| `client/report/MasterChefRollMessage.java` | `ffb-client` | `src/client/report/master_chef_roll_message.rs` | ✓ |  |
| `client/report/mixed/AllYouCanEatMessage.java` | `ffb-client` | `src/client/report/mixed/all_you_can_eat_message.rs` | ✓ |  |
| `client/report/mixed/ArgueTheCallMessage.java` | `ffb-client` | `src/client/report/mixed/argue_the_call_message.rs` | ✓ |  |
| `client/report/mixed/BalefulHexRollMessage.java` | `ffb-client` | `src/client/report/mixed/baleful_hex_roll_message.rs` | ✓ |  |
| `client/report/mixed/BiasedRefMessage.java` | `ffb-client` | `src/client/report/mixed/biased_ref_message.rs` | ✓ |  |
| `client/report/mixed/BlockChoiceMessage.java` | `ffb-client` | `src/client/report/mixed/block_choice_message.rs` | ✓ |  |
| `client/report/mixed/BlockReRollMessage.java` | `ffb-client` | `src/client/report/mixed/block_re_roll_message.rs` | ✓ |  |
| `client/report/mixed/BloodLustRollMessage.java` | `ffb-client` | `src/client/report/mixed/blood_lust_roll_message.rs` | ✓ |  |
| `client/report/mixed/BreatheFireMessage.java` | `ffb-client` | `src/client/report/mixed/breathe_fire_message.rs` | ✓ |  |
| `client/report/mixed/BriberyAndCorruptionReRollMessage.java` | `ffb-client` | `src/client/report/mixed/bribery_and_corruption_re_roll_message.rs` | ✓ |  |
| `client/report/mixed/BrilliantCoachingReRollsLostMessage.java` | `ffb-client` | `src/client/report/mixed/brilliant_coaching_re_rolls_lost_message.rs` | ✓ |  |
| `client/report/mixed/CatchOfTheDayMessage.java` | `ffb-client` | `src/client/report/mixed/catch_of_the_day_message.rs` | ✓ |  |
| `client/report/mixed/CloudBursterMessage.java` | `ffb-client` | `src/client/report/mixed/cloud_burster_message.rs` | ✓ |  |
| `client/report/mixed/DedicatedFansMessage.java` | `ffb-client` | `src/client/report/mixed/dedicated_fans_message.rs` | ✓ |  |
| `client/report/mixed/DoubleHiredStaffMessage.java` | `ffb-client` | `src/client/report/mixed/double_hired_staff_message.rs` | ✓ |  |
| `client/report/mixed/EventMessage.java` | `ffb-client` | `src/client/report/mixed/event_message.rs` | ✓ |  |
| `client/report/mixed/FanFactorMessage.java` | `ffb-client` | `src/client/report/mixed/fan_factor_message.rs` | ✓ |  |
| `client/report/mixed/FreePettyCashMessage.java` | `ffb-client` | `src/client/report/mixed/free_petty_cash_message.rs` | ✓ |  |
| `client/report/mixed/GoForItRollMessage.java` | `ffb-client` | `src/client/report/mixed/go_for_it_roll_message.rs` | ✓ |  |
| `client/report/mixed/HitAndRunMessage.java` | `ffb-client` | `src/client/report/mixed/hit_and_run_message.rs` | ✓ |  |
| `client/report/mixed/IndomitableMessage.java` | `ffb-client` | `src/client/report/mixed/indomitable_message.rs` | ✓ |  |
| `client/report/mixed/InducementMessage.java` | `ffb-client` | `src/client/report/mixed/inducement_message.rs` | ✓ |  |
| `client/report/mixed/KickoffPitchInvasionMessage.java` | `ffb-client` | `src/client/report/mixed/kickoff_pitch_invasion_message.rs` | ✓ |  |
| `client/report/mixed/KickoffSequenceActivationsCountMessage.java` | `ffb-client` | `src/client/report/mixed/kickoff_sequence_activations_count_message.rs` | ✓ |  |
| `client/report/mixed/KickoffSequenceActivationsExhaustedMessage.java` | `ffb-client` | `src/client/report/mixed/kickoff_sequence_activations_exhausted_message.rs` | ✓ |  |
| `client/report/mixed/KickoffTimeoutMessage.java` | `ffb-client` | `src/client/report/mixed/kickoff_timeout_message.rs` | ✓ |  |
| `client/report/mixed/LookIntoMyEyesRollMessage.java` | `ffb-client` | `src/client/report/mixed/look_into_my_eyes_roll_message.rs` | ✓ |  |
| `client/report/mixed/ModifiedDodgeResultSuccessfulMessage.java` | `ffb-client` | `src/client/report/mixed/modified_dodge_result_successful_message.rs` | ✓ |  |
| `client/report/mixed/ModifiedPassResultMessage.java` | `ffb-client` | `src/client/report/mixed/modified_pass_result_message.rs` | ✓ |  |
| `client/report/mixed/MostValuablePlayersMessage.java` | `ffb-client` | `src/client/report/mixed/most_valuable_players_message.rs` | ✓ |  |
| `client/report/mixed/NervesOfSteelMessage.java` | `ffb-client` | `src/client/report/mixed/nerves_of_steel_message.rs` | ✓ |  |
| `client/report/mixed/OldProMessage.java` | `ffb-client` | `src/client/report/mixed/old_pro_message.rs` | ✓ |  |
| `client/report/mixed/PenaltyShootoutMessage.java` | `ffb-client` | `src/client/report/mixed/penalty_shootout_message.rs` | ✓ |  |
| `client/report/mixed/PickMeUpMessage.java` | `ffb-client` | `src/client/report/mixed/pick_me_up_message.rs` | ✓ |  |
| `client/report/mixed/PickUpRollMessage.java` | `ffb-client` | `src/client/report/mixed/pick_up_roll_message.rs` | ✓ |  |
| `client/report/mixed/PlaceBallDirectionMessage.java` | `ffb-client` | `src/client/report/mixed/place_ball_direction_message.rs` | ✓ |  |
| `client/report/mixed/PlayerEventMessage.java` | `ffb-client` | `src/client/report/mixed/player_event_message.rs` | ✓ |  |
| `client/report/mixed/PrayerEndMessage.java` | `ffb-client` | `src/client/report/mixed/prayer_end_message.rs` | ✓ |  |
| `client/report/mixed/PrayerWastedMessage.java` | `ffb-client` | `src/client/report/mixed/prayer_wasted_message.rs` | ✓ |  |
| `client/report/mixed/ProjectileVomitMessage.java` | `ffb-client` | `src/client/report/mixed/projectile_vomit_message.rs` | ✓ |  |
| `client/report/mixed/PumpUpTheCrowdReRollMessage.java` | `ffb-client` | `src/client/report/mixed/pump_up_the_crowd_re_roll_message.rs` | ✓ |  |
| `client/report/mixed/PumpUpTheCrowdReRollsLostMessage.java` | `ffb-client` | `src/client/report/mixed/pump_up_the_crowd_re_rolls_lost_message.rs` | ✓ |  |
| `client/report/mixed/QuickSnapRollMessage.java` | `ffb-client` | `src/client/report/mixed/quick_snap_roll_message.rs` | ✓ |  |
| `client/report/mixed/RaidingPartyMessage.java` | `ffb-client` | `src/client/report/mixed/raiding_party_message.rs` | ✓ |  |
| `client/report/mixed/RefereeMessage.java` | `ffb-client` | `src/client/report/mixed/referee_message.rs` | ✓ |  |
| `client/report/mixed/ScatterBallMessage.java` | `ffb-client` | `src/client/report/mixed/scatter_ball_message.rs` | ✓ |  |
| `client/report/mixed/ScatterPlayerMessage.java` | `ffb-client` | `src/client/report/mixed/scatter_player_message.rs` | ✓ |  |
| `client/report/mixed/SelectBlitzTargetMessage.java` | `ffb-client` | `src/client/report/mixed/select_blitz_target_message.rs` | ✓ |  |
| `client/report/mixed/SelectGazeTargetMessage.java` | `ffb-client` | `src/client/report/mixed/select_gaze_target_message.rs` | ✓ |  |
| `client/report/mixed/ShowStarReRollMessage.java` | `ffb-client` | `src/client/report/mixed/show_star_re_roll_message.rs` | ✓ |  |
| `client/report/mixed/ShowStarReRollsLostMessage.java` | `ffb-client` | `src/client/report/mixed/show_star_re_rolls_lost_message.rs` | ✓ |  |
| `client/report/mixed/SkillUseOtherPlayerMessage.java` | `ffb-client` | `src/client/report/mixed/skill_use_other_player_message.rs` | ✓ |  |
| `client/report/mixed/SkillWastedMessage.java` | `ffb-client` | `src/client/report/mixed/skill_wasted_message.rs` | ✓ |  |
| `client/report/mixed/ThrownKegMessage.java` | `ffb-client` | `src/client/report/mixed/thrown_keg_message.rs` | ✓ |  |
| `client/report/mixed/TrapDoorMessage.java` | `ffb-client` | `src/client/report/mixed/trap_door_message.rs` | ✓ |  |
| `client/report/mixed/TurnEndMessage.java` | `ffb-client` | `src/client/report/mixed/turn_end_message.rs` | ✓ |  |
| `client/report/mixed/WeatherMageResultMessage.java` | `ffb-client` | `src/client/report/mixed/weather_mage_result_message.rs` | ○ | GUI audit / R5: client logic |
| `client/report/mixed/WeatherMageRollMessage.java` | `ffb-client` | `src/client/report/mixed/weather_mage_roll_message.rs` | ✓ |  |
| `client/report/mixed/WinningsMessage.java` | `ffb-client` | `src/client/report/mixed/winnings_message.rs` | ✓ |  |
| `client/report/PassBlockMessage.java` | `ffb-client` | `src/client/report/pass_block_message.rs` | ✓ |  |
| `client/report/PassDeviateMessage.java` | `ffb-client` | `src/client/report/pass_deviate_message.rs` | ✓ |  |
| `client/report/PettyCashMessage.java` | `ffb-client` | `src/client/report/petty_cash_message.rs` | ✓ |  |
| `client/report/PilingOnMessage.java` | `ffb-client` | `src/client/report/piling_on_message.rs` | ✓ |  |
| `client/report/PlayCardMessage.java` | `ffb-client` | `src/client/report/play_card_message.rs` | ✓ |  |
| `client/report/PlayerActionMessage.java` | `ffb-client` | `src/client/report/player_action_message.rs` | ✓ |  |
| `client/report/PushbackMessage.java` | `ffb-client` | `src/client/report/pushback_message.rs` | ✓ |  |
| `client/report/ReceiveChoiceMessage.java` | `ffb-client` | `src/client/report/receive_choice_message.rs` | ✓ |  |
| `client/report/RegenerationRollMessage.java` | `ffb-client` | `src/client/report/regeneration_roll_message.rs` | ✓ |  |
| `client/report/ReportMessageBase.java` | `ffb-client` | `src/client/report/report_message_base.rs` | ✓ |  |
| `client/report/ReportMessageType.java` | `ffb-client` | `src/client/report/report_message_type.rs` | ✓ |  |
| `client/report/ReRollMessage.java` | `ffb-client` | `src/client/report/re_roll_message.rs` | ✓ |  |
| `client/report/RightStuffRollMessage.java` | `ffb-client` | `src/client/report/right_stuff_roll_message.rs` | ✓ |  |
| `client/report/RiotousRookiesMessage.java` | `ffb-client` | `src/client/report/riotous_rookies_message.rs` | ✓ |  |
| `client/report/SafeThrowRollMessage.java` | `ffb-client` | `src/client/report/safe_throw_roll_message.rs` | ✓ |  |
| `client/report/SecretWeaponBanMessage.java` | `ffb-client` | `src/client/report/secret_weapon_ban_message.rs` | ✓ |  |
| `client/report/SkillUseMessage.java` | `ffb-client` | `src/client/report/skill_use_message.rs` | ✓ |  |
| `client/report/SpellEffectRollMessage.java` | `ffb-client` | `src/client/report/spell_effect_roll_message.rs` | ✓ |  |
| `client/report/StandUpRollMessage.java` | `ffb-client` | `src/client/report/stand_up_roll_message.rs` | ✓ |  |
| `client/report/StartHalfMessage.java` | `ffb-client` | `src/client/report/start_half_message.rs` | ✓ |  |
| `client/report/ThrowInMessage.java` | `ffb-client` | `src/client/report/throw_in_message.rs` | ✓ |  |
| `client/report/TimeoutEnforcedMessage.java` | `ffb-client` | `src/client/report/timeout_enforced_message.rs` | ✓ |  |
| `client/report/WeatherMessage.java` | `ffb-client` | `src/client/report/weather_message.rs` | ✓ |  |
| `client/report/WeepingDaggerRollMessage.java` | `ffb-client` | `src/client/report/weeping_dagger_roll_message.rs` | ✓ |  |
| `client/report/WizardUseMessage.java` | `ffb-client` | `src/client/report/wizard_use_message.rs` | ✓ |  |

### client/sound/ (2 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/sound/ISoundProperty.java` | `ffb-client` | `src/client/sound/i_sound_property.rs` | ○ | GUI audit / R5: client logic |
| `client/sound/SoundEngine.java` | `ffb-client` | `src/client/sound/sound_engine.rs` | ○ | GUI audit / R5: client logic |

### client/state/ (85 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/state/ClientState.java` | `ffb-client` | `src/client/state/client_state.rs` | ✓ |  |
| `client/state/ClientStateFactory.java` | `ffb-client` | `src/client/state/client_state_factory.rs` | ~ |  |
| `client/state/IPlayerPopupMenuKeys.java` | `ffb-client` | `src/client/state/i_player_popup_menu_keys.rs` | ✓ |  |
| `client/state/logic/AbstractBlockLogicModule.java` | `ffb-client` | `src/client/state/logic/abstract_block_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2016/KtmLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2016/ktm_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2020/GazeMoveLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2020/gaze_move_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2020/KickTeamMateLikeThrowLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2020/kick_team_mate_like_throw_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2020/SelectBlitzTargetLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2020/select_blitz_target_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2020/SelectGazeTargetLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2020/select_gaze_target_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2020/StabLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2020/stab_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2020/SynchronousMultiBlockLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2020/synchronous_multi_block_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2020/ThrowKegLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2020/throw_keg_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2020/TricksterLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2020/trickster_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/BlockLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/block_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/BombLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/bomb_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/FoulLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/foul_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/GazeLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/gaze_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/GazeMoveLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/gaze_move_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/HandOverLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/hand_over_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/PassLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/pass_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/PuntLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/punt_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/SelectBlitzTargetLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/select_blitz_target_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/SelectLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/select_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/SwarmingLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/swarming_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/SynchronousMultiBlockLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/synchronous_multi_block_logic_module.rs` | ✓ |  |
| `client/state/logic/bb2025/ThrowKegLogicModule.java` | `ffb-client` | `src/client/state/logic/bb2025/throw_keg_logic_module.rs` | ✓ |  |
| `client/state/logic/BlitzLogicModule.java` | `ffb-client` | `src/client/state/logic/blitz_logic_module.rs` | ✓ |  |
| `client/state/logic/BlockLogicExtension.java` | `ffb-client` | `src/client/state/logic/block_logic_extension.rs` | ✓ |  |
| `client/state/logic/ClientAction.java` | `ffb-client` | `src/client/state/logic/client_action.rs` | ✓ |  |
| `client/state/logic/DumpOffLogicModule.java` | `ffb-client` | `src/client/state/logic/dump_off_logic_module.rs` | ✓ |  |
| `client/state/logic/HighKickLogicModule.java` | `ffb-client` | `src/client/state/logic/high_kick_logic_module.rs` | ✓ |  |
| `client/state/logic/IllegalSubstitutionLogicModule.java` | `ffb-client` | `src/client/state/logic/illegal_substitution_logic_module.rs` | ✓ |  |
| `client/state/logic/Influences.java` | `ffb-client` | `src/client/state/logic/influences.rs` | ✓ |  |
| `client/state/logic/interaction/ActionContext.java` | `ffb-client` | `src/client/state/logic/interaction/action_context.rs` | ✓ |  |
| `client/state/logic/interaction/InteractionResult.java` | `ffb-client` | `src/client/state/logic/interaction/interaction_result.rs` | ✓ |  |
| `client/state/logic/InterceptionLogicModule.java` | `ffb-client` | `src/client/state/logic/interception_logic_module.rs` | ✓ |  |
| `client/state/logic/KickoffLogicModule.java` | `ffb-client` | `src/client/state/logic/kickoff_logic_module.rs` | ✓ |  |
| `client/state/logic/KickoffReturnLogicModule.java` | `ffb-client` | `src/client/state/logic/kickoff_return_logic_module.rs` | ✓ |  |
| `client/state/logic/LogicModule.java` | `ffb-client` | `src/client/state/logic/logic_module.rs` | ✓ |  |
| `client/state/logic/LoginLogicModule.java` | `ffb-client` | `src/client/state/logic/login_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/BlockKindLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/block_kind_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/BlockLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/block_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/BombLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/bomb_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/FoulLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/foul_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/FuriousOutburstLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/furious_outburst_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/GazeLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/gaze_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/HandOverLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/hand_over_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/HitAndRunLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/hit_and_run_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/KickEmBlitzLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/kick_em_blitz_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/KickEmBlockLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/kick_em_block_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/MaximumCarnageLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/maximum_carnage_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/PassLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/pass_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/PutridRegurgitationBlitzLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/putrid_regurgitation_blitz_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/PutridRegurgitationBlockLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/putrid_regurgitation_block_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/RaidingPartyLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/raiding_party_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/SelectLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/select_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/SwarmingLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/swarming_logic_module.rs` | ✓ |  |
| `client/state/logic/mixed/ThenIStartedBlastinLogicModule.java` | `ffb-client` | `src/client/state/logic/mixed/then_i_started_blastin_logic_module.rs` | ✓ |  |
| `client/state/logic/MoveLogicModule.java` | `ffb-client` | `src/client/state/logic/move_logic_module.rs` | ✓ |  |
| `client/state/logic/PassBlockLogicModule.java` | `ffb-client` | `src/client/state/logic/pass_block_logic_module.rs` | ✓ |  |
| `client/state/logic/PlaceBallLogicModule.java` | `ffb-client` | `src/client/state/logic/place_ball_logic_module.rs` | ✓ |  |
| `client/state/logic/plugin/BaseLogicPlugin.java` | `ffb-client` | `src/client/state/logic/plugin/base_logic_plugin.rs` | ✓ |  |
| `client/state/logic/plugin/bb2025/BaseLogicPlugin.java` | `ffb-client` | `src/client/state/logic/plugin/bb2025/base_logic_plugin.rs` | ✓ |  |
| `client/state/logic/plugin/bb2025/BlockLogicExtensionPlugin.java` | `ffb-client` | `src/client/state/logic/plugin/bb2025/block_logic_extension_plugin.rs` | ✓ |  |
| `client/state/logic/plugin/bb2025/MoveLogicPlugin.java` | `ffb-client` | `src/client/state/logic/plugin/bb2025/move_logic_plugin.rs` | ✓ |  |
| `client/state/logic/plugin/BlockLogicExtensionPlugin.java` | `ffb-client` | `src/client/state/logic/plugin/block_logic_extension_plugin.rs` | ✓ |  |
| `client/state/logic/plugin/LogicPlugin.java` | `ffb-client` | `src/client/state/logic/plugin/logic_plugin.rs` | ✓ |  |
| `client/state/logic/plugin/mixed/BaseLogicPlugin.java` | `ffb-client` | `src/client/state/logic/plugin/mixed/base_logic_plugin.rs` | ✓ |  |
| `client/state/logic/plugin/mixed/BlockLogicExtensionPlugin.java` | `ffb-client` | `src/client/state/logic/plugin/mixed/block_logic_extension_plugin.rs` | ✓ |  |
| `client/state/logic/plugin/mixed/MoveLogicPlugin.java` | `ffb-client` | `src/client/state/logic/plugin/mixed/move_logic_plugin.rs` | ✓ |  |
| `client/state/logic/plugin/MoveLogicPlugin.java` | `ffb-client` | `src/client/state/logic/plugin/move_logic_plugin.rs` | ✓ |  |
| `client/state/logic/PushbackLogicModule.java` | `ffb-client` | `src/client/state/logic/pushback_logic_module.rs` | ✓ |  |
| `client/state/logic/QuickSnapLogicModule.java` | `ffb-client` | `src/client/state/logic/quick_snap_logic_module.rs` | ✓ |  |
| `client/state/logic/RangeGridState.java` | `ffb-client` | `src/client/state/logic/range_grid_state.rs` | ✓ |  |
| `client/state/logic/ReplayLogicModule.java` | `ffb-client` | `src/client/state/logic/replay_logic_module.rs` | ✓ |  |
| `client/state/logic/SetupLogicModule.java` | `ffb-client` | `src/client/state/logic/setup_logic_module.rs` | ✓ |  |
| `client/state/logic/SolidDefenceLogicModule.java` | `ffb-client` | `src/client/state/logic/solid_defence_logic_module.rs` | ✓ |  |
| `client/state/logic/SpectateLogicModule.java` | `ffb-client` | `src/client/state/logic/spectate_logic_module.rs` | ✓ |  |
| `client/state/logic/StartGameLogicModule.java` | `ffb-client` | `src/client/state/logic/start_game_logic_module.rs` | ✓ |  |
| `client/state/logic/SwoopLogicModule.java` | `ffb-client` | `src/client/state/logic/swoop_logic_module.rs` | ✓ |  |
| `client/state/logic/ThrowTeamMateLogicModule.java` | `ffb-client` | `src/client/state/logic/throw_team_mate_logic_module.rs` | ✓ |  |
| `client/state/logic/TouchbackLogicModule.java` | `ffb-client` | `src/client/state/logic/touchback_logic_module.rs` | ✓ |  |
| `client/state/logic/WaitForOpponentLogicModule.java` | `ffb-client` | `src/client/state/logic/wait_for_opponent_logic_module.rs` | ✓ |  |
| `client/state/logic/WaitForSetupLogicModule.java` | `ffb-client` | `src/client/state/logic/wait_for_setup_logic_module.rs` | ✓ |  |
| `client/state/logic/WizardLogicModule.java` | `ffb-client` | `src/client/state/logic/wizard_logic_module.rs` | ✓ |  |

### client/ui/ (69 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/ui/BoxButtonComponent.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/BoxComponent.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/BoxSlot.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/chat/Autocomplete.java` | `ffb-client` | `src/client/ui/chat/autocomplete.rs` | ~ |  |
| `client/ui/chat/AutocompleteGenerator.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/chat/ChatSegment.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/chat/EmojiLookup.java` | `ffb-client` | `src/client/ui/chat/emoji_lookup.rs` | ○ | GUI audit / R5: client logic |
| `client/ui/chat/EmojiPicker.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/chat/MessageParser.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/ChatButtonComponent.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/ChatComponent.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/ChatLogDocument.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/ChatLogScrollPane.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/ChatLogTextPane.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/ColorIcon.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/CommandHighlightArea.java` | `ffb-client` | `src/client/ui/command_highlight_area.rs` | ○ | GUI audit / R5: client logic |
| `client/ui/CommandHighlighter.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/GameTitleUpdateTask.java` | `ffb-client` | `src/client/ui/game_title_update_task.rs` | ○ | GUI audit / R5: client logic |
| `client/ui/GraphicsEnhancer.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/IntegerField.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/IReplayMouseListener.java` | `ffb-client` | `src/client/ui/i_replay_mouse_listener.rs` | ○ | GUI audit / R5: client logic |
| `client/ui/LogComponent.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/menu/CardsMenu.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/menu/FfbMenu.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/menu/game/GameModeMenu.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/menu/game/ReplayMenu.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/menu/game/StandardGameMenu.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/menu/GameMenuBar.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/menu/HelpMenu.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/menu/InducementsMenu.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/menu/MissingPlayersMenu.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/menu/OptionsMenu.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/menu/PrayersMenu.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/menu/settings/ClientGraphicsMenu.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/menu/settings/ClientSettingsMenu.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/menu/settings/GamePlayMenu.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/menu/settings/UserSettingsMenu.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/menu/SetupMenu.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/OffsetIcon.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/PlayerDetailComponent.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/ResourceComponent.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/ResourceSlot.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/ResourceValue.java` | `ffb-client` | `src/client/ui/resource_value.rs` | ○ | GUI audit / R5: client logic |
| `client/ui/ScoreBarComponent.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/SideBarComponent.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/ui/strategies/click/ClickStrategy.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/strategies/click/ClickStrategyRegistry.java` | `ffb-client` | `src/client/ui/strategies/click/click_strategy_registry.rs` | ○ | GUI audit / R5: client logic |
| `client/ui/strategies/click/DoubleClickStrategy.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/strategies/click/LeftClickAltStrategy.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/strategies/click/LeftClickCtrlStrategy.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/strategies/click/LeftClickNoModifierStrategy.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/strategies/click/LeftClickShiftStrategy.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/ui/swing/JButton.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/swing/JCheckBox.java` | `ffb-client` | `src/client/ui/swing/j_check_box.rs` | ○ | GUI audit / R5: client logic |
| `client/ui/swing/JComboBox.java` | `ffb-client` | `src/client/ui/swing/j_combo_box.rs` | ○ | GUI audit / R5: client logic |
| `client/ui/swing/JLabel.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/swing/JList.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/swing/JMenu.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/swing/JMenuItem.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/swing/JPasswordField.java` | `ffb-client` | `src/client/ui/swing/j_password_field.rs` | ○ | GUI audit / R5: client logic |
| `client/ui/swing/JProgressBar.java` | `ffb-client` | `src/client/ui/swing/j_progress_bar.rs` | ○ | GUI audit / R5: client logic |
| `client/ui/swing/JRadioButton.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/swing/JRadioButtonMenuItem.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/swing/JTabbedPane.java` | `ffb-client` | `src/client/ui/swing/j_tabbed_pane.rs` | ○ | GUI audit / R5: client logic |
| `client/ui/swing/JTable.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/swing/JTextField.java` | `ffb-client` | `src/client/ui/swing/j_text_field.rs` | ○ | GUI audit / R5: client logic |
| `client/ui/swing/ScaledBorderFactory.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/swing/WrappingEditorKit.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/ui/TurnDiceStatusComponent.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |

### client/util/ (11 files)

| Java File | Rust Crate | Rust Target | Status | Driver |
|-----------|-----------|-------------|--------|--------|
| `client/util/MarkerService.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/util/rng/MouseEntropySource.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/util/UtilClientActionKeys.java` | `ffb-client` | `src/client/util/util_client_action_keys.rs` | ○ | GUI audit / R5: client logic |
| `client/util/UtilClientChat.java` | `—` | `not ported: GUI, imports javax.swing` | — |  |
| `client/util/UtilClientCursor.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/util/UtilClientGraphics.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/util/UtilClientJTable.java` | `—` | `not ported: GUI, imports java.awt and javax.swing` | — |  |
| `client/util/UtilClientPlayerDrag.java` | `—` | `not ported: GUI, imports java.awt` | — |  |
| `client/util/UtilClientReflection.java` | `ffb-client` | `src/client/util/util_client_reflection.rs` | ○ | GUI audit / R5: client logic |
| `client/util/UtilClientThrowTeamMate.java` | `ffb-client` | `src/client/util/util_client_throw_team_mate.rs` | ○ | GUI audit / R5: client logic |
| `client/util/UtilClientTimeout.java` | `ffb-client` | `src/client/util/util_client_timeout.rs` | ✓ |  |

