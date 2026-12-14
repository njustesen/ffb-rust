/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.DivingTackleBehaviour.
///
/// The step (COMMON StepDivingTackle) only holds the state; this hook decides whether a Diving
/// Tackle is offered (eligible tacklers via `findEligibleDivingTacklers`, DIVING_TACKLE_LEAVING_TZ_ONLY)
/// and resolves it. `bb2020.DivingTackleBehaviour` is the same body with the bb2020 tackler lookup
/// and the Incorporeal stat modifier, `bb2016.DivingTackleBehaviour` its own three-way branch; the
/// shared helpers and the tail live here as methods of the step's state.
use crate::dice_interpreter::DiceInterpreter;
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::move_::step_diving_tackle::{StepDivingTackleHookState, StepDivingTackleState};
use crate::step::framework::{StepId, StepOutcome, StepParameter};
#[allow(unused_imports)]
use ffb_model::enums::{Rules, SkillId};
#[allow(unused_imports)]
use ffb_model::model::{ActingPlayer, game::Game};
#[allow(unused_imports)]
use ffb_model::model::skill_use::SkillUse;
#[allow(unused_imports)]
use ffb_model::report::report_skill_use::ReportSkillUse;
#[allow(unused_imports)]
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
#[allow(unused_imports)]
use ffb_model::util::util_player::UtilPlayer;
use ffb_mechanics::modifiers::dodge_context::DodgeContext;
use ffb_mechanics::modifiers::dodge_modifier::DodgeModifier;
use ffb_mechanics::modifiers::dodge_modifier_factory::DodgeModifierFactory;
use ffb_mechanics::modifiers::modifier_type::ModifierType;
use ffb_mechanics::modifiers::player_stat_key::PlayerStatKey;
use ffb_mechanics::modifiers::stat_based_roll_modifier::StatBasedRollModifier;
use ffb_mechanics::modifiers::stat_based_roll_modifier_factory::StatBasedRollModifierFactory;
use ffb_model::option::game_option_id::DIVING_TACKLE_LEAVING_TZ_ONLY;
use ffb_model::option::util_game_option::is_option_enabled;

pub struct DivingTackleBehaviour;

impl DivingTackleBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(DivingTackleStepModifier));
        registry.register(SkillId::DivingTackle, sb);
    }
}

impl Default for DivingTackleBehaviour {
    fn default() -> Self { Self::new() }
}

pub struct DivingTackleStepModifier;

impl StepModifierTrait for DivingTackleStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::DivingTackle }

    fn priority(&self) -> i32 { 0 }

    /// Java: DivingTackleBehaviour.handleExecuteStepHook(StepDivingTackle step, StepState state):
    /// the decision block, then the shared tail (`if (state.usingDivingTackle != null)`).
    fn handle_execute_step(&self, game: &mut Game, _rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepDivingTackleHookState>().expect("StepDivingTackleHookState");
        let prompt = hs.state.execute_step_stat_edition(game, Rules::Bb2025);
        hs.outcome = Some(match prompt {
            Some(out) => out,
            None => hs.state.finish(game, Rules::Bb2025),
        });
        false
    }
}

impl StepDivingTackleState {
    /// Java: `ActingPlayer.statBasedModifier(NamedProperties.canAddStrengthToDodge)`. Hardcoded to
    /// the one skill that currently registers this property: BB2020's `Incorporeal` (Gretchen-only,
    /// `ONCE_PER_GAME`, `setStatBasedRollModifierFactory(name, ST)`). BB2025's differently-scoped
    /// `Incorporeal` (registers `canAvoidDodging` instead — dodges are skipped entirely, an
    /// unrelated mechanic) never produces one, matching Java's edition split.
    pub(crate) fn stat_based_modifier_can_add_strength_to_dodge(
        game: &Game,
        acting: &ActingPlayer,
        rules: Rules,
    ) -> Option<StatBasedRollModifier> {
        if rules != Rules::Bb2020 {
            return None;
        }
        let player = acting.player_id.as_deref().and_then(|id| game.player(id))?;
        if player.has_skill(SkillId::Incorporeal) && !player.used_skills.contains(&SkillId::Incorporeal) {
            Some(StatBasedRollModifierFactory::new("Incorporeal", PlayerStatKey::ST).create(player))
        } else {
            None
        }
    }

    /// Computes the minimum dodge roll for a full modifier set: `DodgeModifierFactory.findModifiers`
    /// (`find_applicable` + `find_skill_modifiers`) plus, when `include_dt_modifier`, the "Diving
    /// Tackle" (+2, `DIVING_TACKLE` type) modifier — Java: `modifierFactory.forType(ModifierType
    /// .DIVING_TACKLE)`, hardcoded here since the only skill that ever registers a
    /// `DIVING_TACKLE`-type modifier is Diving Tackle itself (`skill/{bb2016,mixed}/
    /// DivingTackle.java`). Not every Java call site adds it — bb2016's post-success tail recheck
    /// omits it while every other call site includes it; see `finish`'s call site for the one place
    /// this varies.
    ///
    /// Returns `(minimum_roll, has_strength_modifier)`. `exclude_strength_modifier`, when true,
    /// removes the first use-strength modifier before computing (Java:
    /// `dodgeModifiers.remove(strengthModifier.get())`).
    ///
    /// Per-edition formula matches the real `AgilityMechanic.minimumRollDodge` bodies exactly
    /// (bb2016 swaps in strength for the base statistic when a use-strength modifier is present and
    /// ignores the stat-based-modifier argument entirely; bb2020/bb2025 always use agility and
    /// subtract the stat-based-modifier value). Implemented inline rather than via the
    /// `AgilityMechanic` trait because `DodgeModifier` has no `Hash`/`Eq` impl, so it cannot be
    /// placed in the `HashSet<DodgeModifier>` the trait's real signature requires — the same reason
    /// `step_move_dodge.rs` already bypasses the trait for its own minimum-roll computation.
    pub(crate) fn dodge_minimum_roll(
        game: &Game,
        rules: Rules,
        acting: &ActingPlayer,
        from: FieldCoordinate,
        to: FieldCoordinate,
        use_break_tackle: bool,
        stat_based_roll_modifier: Option<&StatBasedRollModifier>,
        exclude_strength_modifier: bool,
        include_dt_modifier: bool,
    ) -> (i32, bool) {
        let factory = DodgeModifierFactory::for_rules(rules);
        let ctx = DodgeContext::new_with_break_tackle(game, acting, from, to, use_break_tackle);
        let applicable = factory.find_applicable(&ctx);
        let skill_mods = factory.find_skill_modifiers(&ctx);
        let dt_modifier = DodgeModifier::new("Diving Tackle", 2, ModifierType::DIVING_TACKLE);
        let mut all: Vec<&DodgeModifier> = applicable.into_iter().chain(skill_mods.iter()).collect();
        if include_dt_modifier {
            all.push(&dt_modifier);
        }

        let has_strength = all.iter().any(|m| m.is_use_strength());
        if exclude_strength_modifier {
            if let Some(pos) = all.iter().position(|m| m.is_use_strength()) {
                all.remove(pos);
            }
        }

        let modifier_total: i32 = all.iter().map(|m| m.get_modifier()).sum();
        let stat_modifier = stat_based_roll_modifier.map(|s| s.get_modifier()).unwrap_or(0);
        let player = acting.player_id.as_deref().and_then(|id| game.player(id));

        // Java bb2016 `minimumRollDodge` looks for the use-strength modifier in the set it is
        // GIVEN: once the caller has removed it ("without Break Tackle") the roll is against
        // agility. Reading the flag from before the removal made both minimums equal, so the
        // "use Diving Tackle only to force Break Tackle" question was never put (slann + Slibli v
        // dwarf + Morg bb2016 seed 14: Java uses Diving Tackle, Rust reports wouldNotHelp).
        let uses_strength = all.iter().any(|m| m.is_use_strength());
        let minimum_roll = match rules {
            Rules::Bb2016 => {
                let stat = if uses_strength {
                    player.map(|p| p.strength_with_modifiers()).unwrap_or(0)
                } else {
                    player.map(|p| p.agility_with_modifiers()).unwrap_or(0)
                };
                (6 - stat.min(6) + modifier_total).max(2)
            }
            _ => {
                let agility = player.map(|p| p.agility_with_modifiers()).unwrap_or(0);
                (agility + modifier_total - stat_modifier).max(2)
            }
        };
        (minimum_roll, has_strength)
    }

    /// Java: `DivingTackleBehaviour(bb2020/bb2025).handleExecuteStepHook` (identical bodies apart
    /// from the eligible-tackler lookup).
    pub(crate) fn execute_step_stat_edition(&mut self, game: &mut Game, rules: Rules) -> Option<StepOutcome> {
        if rules == Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::OPTIONAL_DODGE_MODIFIERS)
        {
            return self.execute_step_optional_dodge_modifiers(game);
        }
        let acting = game.acting_player.clone();
        let used_stat_based_roll_modifier = if self.using_modifying_skill == Some(true) {
            Self::stat_based_modifier_can_add_strength_to_dodge(game, &acting, rules)
        } else {
            None
        };

        if self.using_diving_tackle.is_none() {
            game.defender_id = None;
            self.using_diving_tackle = Some(false);
            if let Some(from) = self.coordinate_from {
                if game.field_model.player_at(from).is_none() {
                    let to = self.coordinate_to.unwrap_or(from);
                    let diving_tacklers: Vec<String> = if rules == Rules::Bb2025 {
                        let leaving_tz_only = is_option_enabled(game, DIVING_TACKLE_LEAVING_TZ_ONLY);
                        UtilPlayer::find_eligible_diving_tacklers(game, from, to, leaving_tz_only)
                            .into_iter().cloned().collect()
                    } else {
                        UtilPlayer::find_diving_tacklers(game, from, false).into_iter().cloned().collect()
                    };

                    if !diving_tacklers.is_empty() && self.dodge_roll > 0 {
                        let (minimum_roll_with_current, strength_modifier_present) = Self::dodge_minimum_roll(
                            game, rules, &acting, from, to, self.using_break_tackle,
                            used_stat_based_roll_modifier.as_ref(), false, true,
                        );
                        let minimum_roll_without_bt = if strength_modifier_present {
                            Self::dodge_minimum_roll(
                                game, rules, &acting, from, to, self.using_break_tackle,
                                used_stat_based_roll_modifier.as_ref(), true, true,
                            ).0
                        } else {
                            minimum_roll_with_current
                        };

                        let mut descriptions: Vec<String> = Vec::new();
                        let should_prompt;

                        if !DiceInterpreter::is_skill_roll_successful(self.dodge_roll, minimum_roll_with_current) {
                            let available_stat_based_modifier =
                                Self::stat_based_modifier_can_add_strength_to_dodge(game, &acting, rules);

                            if strength_modifier_present {
                                if used_stat_based_roll_modifier.is_none() {
                                    if let Some(ref avail) = available_stat_based_modifier {
                                        let (required, _) = Self::dodge_minimum_roll(
                                            game, rules, &acting, from, to, self.using_break_tackle, Some(avail), false, true,
                                        );
                                        if DiceInterpreter::is_skill_roll_successful(self.dodge_roll, required) {
                                            descriptions.push(format!(
                                                "This will NOT trip the dodger, but will force the use of {}.",
                                                avail.get_report_string()
                                            ));
                                        }
                                    }
                                }
                            } else {
                                // Java bug-for-bug: `dodgeModifiersWithBT` is a fresh set from
                                // `modifierFactory.findModifiers(...)` and the subsequent
                                // `dodgeModifiers.addAll(modifierFactory.forType(DIVING_TACKLE))` adds
                                // the +2 Diving Tackle modifier to the wrong set (`dodgeModifiers`, the
                                // ORIGINAL non-BT-forced set) rather than to `dodgeModifiersWithBT`.
                                // `requiredRoll`/`wouldSucceed` below are therefore always computed
                                // WITHOUT the Diving Tackle modifier — include_dt_modifier=false here
                                // faithfully reproduces that (not the "obviously intended" `true`).
                                let (required, _dodge_modifiers_with_bt_has_strength) = Self::dodge_minimum_roll(
                                    game, rules, &acting, from, to, true,
                                    used_stat_based_roll_modifier.as_ref(), false, false,
                                );
                                // Java bug-for-bug: `strengthModifierCanBeAdded` re-checks the
                                // ORIGINAL (non-BT-forced) modifier set rather than the just-computed
                                // `dodgeModifiersWithBT` — in this branch (strengthModifier absent)
                                // that set never has a use-strength modifier, so it's always false.
                                // Faithfully reproduced rather than "fixed."
                                let strength_modifier_can_be_added = false;

                                if strength_modifier_can_be_added
                                    && DiceInterpreter::is_skill_roll_successful(self.dodge_roll, required)
                                {
                                    descriptions.push(
                                        "This will NOT trip the dodger, but will force the use of BREAK TACKLE.".to_string(),
                                    );
                                } else if used_stat_based_roll_modifier.is_none() {
                                    if let Some(ref avail) = available_stat_based_modifier {
                                        let (required2, _) = Self::dodge_minimum_roll(
                                            game, rules, &acting, from, to, true, Some(avail), false, false,
                                        );
                                        if DiceInterpreter::is_skill_roll_successful(self.dodge_roll, required2) {
                                            descriptions.push(if strength_modifier_can_be_added {
                                                format!(
                                                    "This will only trip the dodger, if BREAK TACKLE and {} are not used.",
                                                    avail.get_report_string()
                                                )
                                            } else {
                                                format!(
                                                    "This will only trip the dodger, if {} is not used.",
                                                    avail.get_report_string()
                                                )
                                            });
                                        }
                                    }
                                }
                            }
                            should_prompt = true;
                        } else if !DiceInterpreter::is_skill_roll_successful(self.dodge_roll, minimum_roll_without_bt) {
                            descriptions.push(
                                "This will NOT trip the dodger, but will force the use of BREAK TACKLE.".to_string(),
                            );
                            should_prompt = true;
                        } else {
                            game.report_list.add(ReportSkillUse::new(
                                None, SkillId::DivingTackle, false, SkillUse::WOULD_NOT_HELP,
                            ));
                            should_prompt = false;
                        }

                        if should_prompt {
                            // Java DivingTackleBehaviour.promptForDT: teamId = isHomePlaying ? teamAway : teamHome;
                            // UtilServerDialog.showDialog(step.getGameState(), new DialogPlayerChoiceParameter(
                            //   teamId, PlayerChoiceMode.DIVING_TACKLE, divingTacklers, descriptions, 1), true)
                            let dialog_team_id = if game.home_playing { game.team_away.id.clone() } else { game.team_home.id.clone() };
                            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                                game,
                                ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                                    ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                                        team_id: Some(dialog_team_id),
                                        player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::DIVING_TACKLE.get_name().to_string()),
                                        player_ids: diving_tacklers.clone(),
                                        descriptions: descriptions.clone(),
                                        max_selects: 1,
                                        min_selects: 0,
                                    },
                                ),
                                true,
                            );
                                                        self.using_diving_tackle = None;
                            return Some(StepOutcome::cont().with_prompt(
                                ffb_model::prompts::AgentPrompt::PlayerChoice {
                                    eligible_players: diving_tacklers,
                                    reason: "DIVING_TACKLE".into(),
                                    descriptions,
                                },
                            ));
                        }
                    }
                }
            }
        }
        None
    }

    /// §U1.5 OPTIONAL_DODGE_MODIFIERS (02ec68aa9 / 2da5139dd; 1121 skillbehaviour/bb2025/
    /// DivingTackleBehaviour.java:50-73, 88-93): the question is always put when a tackler is
    /// eligible, its one description says whether Diving Tackle (with the dodger's selected
    /// modifier skills) trips the dodger. No WOULD_NOT_HELP, no Break Tackle forcing.
    fn execute_step_optional_dodge_modifiers(&mut self, game: &mut Game) -> Option<StepOutcome> {
        use crate::util::dodge_modifier_selection_service as dms;
        if self.using_diving_tackle.is_none() {
            game.defender_id = None;
            self.using_diving_tackle = Some(false);
            if let Some(from) = self.coordinate_from {
                if game.field_model.player_at(from).is_none() {
                    let to = self.coordinate_to.unwrap_or(from);
                    let diving_tacklers = dms::eligible_diving_tacklers(game, from, to);
                    if !diving_tacklers.is_empty() && self.dodge_roll > 0 {
                        let acting = game.acting_player.clone();
                        // a selected skill ignoring every modifier also ignores the one of Diving Tackle
                        let minimum_roll_with_dt = dms::minimum_roll(game, &acting, from, to,
                            &self.selected_modifier_skills, &[dms::DodgeModifierEntry::diving_tackle()]);
                        let trips_dodger = !DiceInterpreter::is_skill_roll_successful(self.dodge_roll, minimum_roll_with_dt);
                        let descriptions = vec![if trips_dodger {
                            "This will trip the dodger.".to_string()
                        } else {
                            "This will NOT trip the dodger, the dodge will still succeed.".to_string()
                        }];
                        let dialog_team_id = if game.home_playing { game.team_away.id.clone() } else { game.team_home.id.clone() };
                        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                            game,
                            ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                                ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                                    team_id: Some(dialog_team_id),
                                    player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::DIVING_TACKLE.get_name().to_string()),
                                    player_ids: diving_tacklers.clone(),
                                    descriptions: descriptions.clone(),
                                    max_selects: 1,
                                    min_selects: 0,
                                },
                            ),
                            true,
                        );
                        self.using_diving_tackle = None;
                        return Some(StepOutcome::cont().with_prompt(
                            ffb_model::prompts::AgentPrompt::PlayerChoice {
                                eligible_players: diving_tacklers,
                                reason: "DIVING_TACKLE".into(),
                                descriptions,
                            },
                        ));
                    }
                }
            }
        }
        None
    }

    /// Java: shared tail of all three `handleExecuteStepHook` bodies
    /// (`if (state.usingDivingTackle != null) { ... }`).
    pub(crate) fn finish(&mut self, game: &mut Game, rules: Rules) -> StepOutcome {
        let using = self.using_diving_tackle.unwrap_or(false);
        if self.using_diving_tackle.is_none() {
            return StepOutcome::next();
        }

        let outcome = StepOutcome::next().publish(StepParameter::UsingDivingTackle(using));
        if !using {
            return outcome;
        }
        // §U1.5 OPTIONAL_DODGE_MODIFIERS (1121 bb2025 DivingTackleBehaviour.java:74-82): the
        // tail only reports STOP_OPPONENT and goes to the label, Break Tackle is not re-checked.
        if rules == Rules::Bb2025
            && game.server_revision.is_on(ffb_model::model::server_revision::sw::OPTIONAL_DODGE_MODIFIERS)
        {
            let defender_id = game.defender_id.clone();
            game.report_list.add(ReportSkillUse::new(defender_id, SkillId::DivingTackle, true, SkillUse::STOP_OPPONENT));
            let label = self.goto_label_on_success.clone();
            return StepOutcome::goto(&label).publish(StepParameter::UsingDivingTackle(true));
        }

        // Java: recheck whether the dodge succeeds with Break Tackle triggered (ie. DT was used
        // only to force Break Tackle use) — if so, mark it as used.
        let acting = game.acting_player.clone();
        let from = self.coordinate_from.unwrap_or(FieldCoordinate::new(0, 0));
        let to = self.coordinate_to.unwrap_or(from);
        let used_stat_based_roll_modifier = if rules != Rules::Bb2016 && self.using_modifying_skill == Some(true) {
            Self::stat_based_modifier_can_add_strength_to_dodge(game, &acting, rules)
        } else {
            None
        };
        // Java: bb2016's tail recheck omits `.addAll(forType(DIVING_TACKLE))` (only the initial
        // decision block adds it there); bb2020/bb2025's tail recheck does add it. A genuine
        // asymmetry in the Java source, faithfully reproduced rather than unified.
        let (minimum_roll, has_strength) = Self::dodge_minimum_roll(
            game, rules, &acting, from, to, false, used_stat_based_roll_modifier.as_ref(), false,
            rules != Rules::Bb2016,
        );

        if has_strength && DiceInterpreter::is_skill_roll_successful(self.dodge_roll, minimum_roll) {
            self.using_break_tackle = true;
            // Java: `actingPlayer.markSkillUsed(strengthSkill)` — the activation set, plus the
            // player only for a usage type tracked outside the activation.
            if let Some(pid) = acting.player_id.as_deref() {
                crate::step::util_server_steps::mark_skill_used(game, pid, SkillId::BreakTackle);
            }
        }

        let defender_id = game.defender_id.clone();
        game.report_list.add(ReportSkillUse::new(
            defender_id, SkillId::DivingTackle, true, SkillUse::STOP_OPPONENT,
        ));

        let label = self.goto_label_on_success.clone();
        let mut result = StepOutcome::goto(&label).publish(StepParameter::UsingDivingTackle(true));
        if self.using_break_tackle {
            result = result.publish(StepParameter::UsingBreakTackle(true));
        }
        result
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_edition_registers_its_own_class() {
        for (rules, module) in [(Rules::Bb2016, "::bb2016::"), (Rules::Bb2020, "::bb2020::"), (Rules::Bb2025, "::bb2025::")] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let name = reg.get(SkillId::DivingTackle).expect("registered").get_step_modifiers()[0].type_name();
            assert!(name.contains(module), "{rules:?}: {name}");
        }
    }
}
