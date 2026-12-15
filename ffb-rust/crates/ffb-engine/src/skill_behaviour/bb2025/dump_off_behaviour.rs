/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.DumpOffBehaviour.
///
/// Java's StepDumpOff only holds the state; `handleCommandHook` records the defender's answer and
/// `handleExecuteStepHook` offers Dump-Off to a ball-carrying defender and, on a yes, switches to
/// TurnMode.DUMP_OFF and pushes the edition's Pass sequence behind the step itself. The three
/// Java classes share that body and differ in who the defender is and where he stands
/// (`DumpOffEdition`); `skill_behaviour::{bb2016,bb2020}::dump_off_behaviour` pass theirs.
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::action::block::step_dump_off::StepDumpOffHookState;
use crate::step::framework::{StepCommandStatus, StepId, StepOutcome};
use ffb_model::enums::{PlayerAction, Rules, SkillId, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use ffb_model::report::report_skill_use::ReportSkillUse;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;

/// Where the three Java DumpOffBehaviours differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DumpOffEdition {
    /// No target selection: `game.getDefender()` and `state.defenderPosition` only.
    Bb2016,
    /// With a target selection the selected player and his field coordinate.
    Bb2020,
    /// `game.getDefender()`, `state.defenderPosition` falling back to his field coordinate.
    Bb2025,
}

pub struct DumpOffStepModifier;

impl StepModifierTrait for DumpOffStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::DumpOff }

    fn priority(&self) -> i32 { 0 }

    fn handle_command(&self, _game: &mut Game, step_state: &mut dyn std::any::Any, _skill: SkillId, used: bool) -> StepCommandStatus {
        record_answer(step_state, used)
    }

    fn handle_execute_step(&self, game: &mut Game, _rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let hs = step_state.downcast_mut::<StepDumpOffHookState>().expect("StepDumpOffHookState");
        hs.outcome = Some(execute(game, hs, DumpOffEdition::Bb2025));
        false
    }
}

pub struct DumpOffBehaviour;

impl DumpOffBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(DumpOffStepModifier));
        registry.register(SkillId::DumpOff, sb);
    }
}

impl Default for DumpOffBehaviour {
    fn default() -> Self { Self::new() }
}

/// Java `handleCommandHook`: `state.usingDumpOff = useSkillCommand.isSkillUsed()`.
pub fn record_answer(step_state: &mut dyn std::any::Any, used: bool) -> StepCommandStatus {
    let hs = step_state.downcast_mut::<StepDumpOffHookState>().expect("StepDumpOffHookState");
    hs.using_dump_off = Some(used);
    StepCommandStatus::ExecuteStep
}

/// The shared `handleExecuteStepHook`.
pub fn execute(game: &mut Game, hs: &mut StepDumpOffHookState, ed: DumpOffEdition) -> StepOutcome {
    crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
    // 1121 bb2025 DumpOffBehaviour.java:48-51 (n281 43a845f6c): pass blockers moving during a
    // dump-off must not trigger another dump-off. DUMP_OFF_PASS_BLOCK is set only by the bb2025
    // StepPassBlock under §U1.5 DUMP_OFF_PASS_BLOCK.
    if ed == DumpOffEdition::Bb2025 && game.turn_mode == TurnMode::DumpOffPassBlock {
        return StepOutcome::next();
    }
    // The pass is done: restore the turn mode, clear the thrower.
    if game.turn_mode == TurnMode::DumpOff {
        if let Some(old) = hs.old_turn_mode {
            game.set_turn_mode(old);
        }
        game.thrower_id = None;
        return StepOutcome::next();
    }

    if hs.using_dump_off.is_none() {
        if can_use_dump_off(game, hs, ed) {
            let defender_id = dump_off_defender(game, ed).unwrap_or_default();
            crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                game,
                ffb_model::dialog::dialog_parameter_factory::DialogParameter::SkillUse(
                    ffb_model::dialog::dialog_skill_use_parameter::DialogSkillUseParameter {
                        player_id: Some(defender_id.clone()),
                        skill: Some(SkillId::DumpOff),
                        minimum_roll: 0,
                        ..Default::default()
                    },
                ),
                true,
            );
            return StepOutcome::cont().with_prompt(AgentPrompt::SkillUse {
                player_id: defender_id,
                skill_id: SkillId::DumpOff as u16,
                skill_name: format!("{:?}", SkillId::DumpOff),
            });
        }
        // `state.usingDumpOff = false; NEXT_STEP` -- no report (only a declined dialog writes one;
        // bb2016 amazon_vs_dark_elf_league_fumbbl seed 1).
        hs.using_dump_off = Some(false);
        return StepOutcome::next();
    }

    let using = hs.using_dump_off.unwrap_or(false);
    // bb2020 / bb2025: `step.commitTargetSelection()` first, and the thrower / reported player is
    // the selected player when a selection exists; bb2016 reads `game.getDefenderId()`.
    let defender_id = if ed == DumpOffEdition::Bb2016 {
        game.defender_id.clone()
    } else {
        if let Some(ts) = game.field_model.target_selection_state.as_mut() {
            ts.commit();
        }
        game.field_model.target_selection_state.as_ref()
            .map(|ts| ts.selected_player_id.clone())
            .unwrap_or_else(|| game.defender_id.clone())
    };
    if using {
        // Save the turn mode, switch to DUMP_OFF, the defender throws (`setThrowerAction(DUMP_OFF)`,
        // which StepDispatchPassing routes on), the DEFENDER_ACTION dialog,
        // pushCurrentStepOnStack(), the edition's Pass sequence (Java takes it from the edition's
        // SequenceGeneratorFactory).
        hs.old_turn_mode = Some(game.turn_mode);
        game.set_turn_mode(TurnMode::DumpOff);
        game.thrower_id = defender_id.clone();
        game.thrower_action = Some(PlayerAction::DumpOff);
        game.defender_action = Some(PlayerAction::DumpOff);
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::DefenderAction(Default::default()),
            true,
        );
        // FINISH_BACKLOG R2.2b: no SkillUse event here -- Java writes no ReportSkillUse on this
        // branch, and the event stream follows the reports (the driver bridges them).
        let seq = if game.rules == Rules::Bb2016 {
            crate::step::generator::bb2016::pass::Pass::build_sequence(
                &crate::step::generator::bb2016::pass::PassParams { target_coordinate: None },
            )
        } else {
            crate::step::generator::bb2025::pass::Pass::build_sequence(
                &crate::step::generator::bb2025::pass::PassParams { target_coordinate: None, rules: game.rules },
            )
        };
        StepOutcome::next().push_self().push_seq(seq)
    } else {
        // `ReportSkillUse(defenderId, skill, false, null)`: only a declined dialog gets here. Its
        // SkillUse event is bridged from this report.
        game.report_list.add(ReportSkillUse::new_without_skill_use(defender_id.clone(), SkillId::DumpOff, false));
        StepOutcome::next()
    }
}

/// The player the dialog is shown for.
fn dump_off_defender(game: &Game, ed: DumpOffEdition) -> Option<String> {
    if ed == DumpOffEdition::Bb2020 {
        if let Some(ts) = game.field_model.target_selection_state.as_ref() {
            return ts.selected_player_id.clone();
        }
    }
    game.defender_id.clone()
}

/// The defender's position for the ball check.
fn dump_off_position(game: &Game, hs: &StepDumpOffHookState, defender_id: &str, ed: DumpOffEdition) -> Option<FieldCoordinate> {
    match ed {
        DumpOffEdition::Bb2016 => hs.defender_position,
        DumpOffEdition::Bb2020 => {
            if game.field_model.target_selection_state.is_some() {
                game.field_model.player_coordinate(defender_id)
            } else {
                hs.defender_position
            }
        }
        DumpOffEdition::Bb2025 => hs.defender_position.or_else(|| game.field_model.player_coordinate(defender_id)),
    }
}

/// Dump-Off can be offered: the defender has it, holds the ball (not moving) on his square, and
/// is neither confused nor hypnotized.
fn can_use_dump_off(game: &Game, hs: &StepDumpOffHookState, ed: DumpOffEdition) -> bool {
    let Some(defender_id) = dump_off_defender(game, ed) else { return false };
    if !game.player(&defender_id).map(|p| p.has_skill(SkillId::DumpOff)).unwrap_or(false) {
        return false;
    }
    let Some(position) = dump_off_position(game, hs, &defender_id, ed) else { return false };
    if game.field_model.ball_coordinate != Some(position) || game.field_model.ball_moving {
        return false;
    }
    !game.field_model.player_state(&defender_id).map(|s| s.is_confused() || s.is_hypnotized()).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_into_adds_step_modifier() {
        let mut reg = SkillRegistry::empty();
        DumpOffBehaviour::register_into(&mut reg);
        let sb = reg.get(SkillId::DumpOff).expect("DumpOff must be registered");
        assert_eq!(sb.get_step_modifiers().len(), 1);
        assert!(DumpOffStepModifier.applies_to(StepId::DumpOff));
        assert!(!DumpOffStepModifier.applies_to(StepId::BlockRoll));
    }

    /// 1121 bb2025 DumpOffBehaviour.java:48-51 (n281 43a845f6c): in DUMP_OFF_PASS_BLOCK the step
    /// goes on, keeping the turn mode and the thrower (no second dump-off, no restore).
    #[test]
    fn a_dump_off_pass_block_offers_no_dump_off() {
        let mut game = Game::new(crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0), Rules::Bb2025);
        game.set_turn_mode(TurnMode::DumpOffPassBlock);
        game.thrower_id = Some("d1".into());
        let mut hs = StepDumpOffHookState { old_turn_mode: Some(TurnMode::Blitz), ..Default::default() };
        let out = execute(&mut game, &mut hs, DumpOffEdition::Bb2025);
        assert_eq!(out.action, crate::step::framework::StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::DumpOffPassBlock);
        assert_eq!(game.thrower_id.as_deref(), Some("d1"));
        assert_eq!(hs.using_dump_off, None, "nothing asked");
    }

    #[test]
    fn each_edition_registers_its_own_class() {
        for (rules, module) in [(Rules::Bb2016, "::bb2016::"), (Rules::Bb2020, "::bb2020::"), (Rules::Bb2025, "::bb2025::")] {
            let reg = crate::skill_behaviour::registry::registry_for(rules);
            let name = reg.get(SkillId::DumpOff).expect("registered").get_step_modifiers()[0].type_name();
            assert!(name.contains(module), "{rules:?}: {name}");
        }
    }
}
