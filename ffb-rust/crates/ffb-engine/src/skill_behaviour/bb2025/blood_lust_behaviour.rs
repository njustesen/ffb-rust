/// 1:1 translation of com.fumbbl.ffb.server.skillbehaviour.bb2025.BloodLustBehaviour.
///
/// Java's StepBloodLust only holds the state and calls `executeStepHooks`; the whole roll, the
/// re-roll and the failure handling live here, in `handleExecuteStepHook`. The step dispatches to
/// it through `dispatch::execute_step_hooks` and the edition's registry, so BB2020 and BB2016 run
/// their own classes (`skill_behaviour::bb2020::blood_lust_behaviour`,
/// `skill_behaviour::bb2016::blood_lust_behaviour`).
use crate::model::skill_behaviour::SkillBehaviour as SbContainer;
use crate::model::step_modifier::StepModifierTrait;
use crate::skill_behaviour::registry::SkillRegistry;
use crate::step::bb2025::shared::step_blood_lust::{BloodLustStatus, StepBloodLustHookState};
use crate::step::framework::{StepId, StepOutcome, StepParameter};
use crate::step::util_server_re_roll::{ask_for_reroll_if_available, use_reroll};
use ffb_mechanics::mechanics::minimum_roll_blood_lust_with;
use ffb_model::enums::{PlayerAction, ReRollSource, SkillId};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::prompts::agent_prompt::AgentPrompt;
use ffb_model::util::rng::GameRng;

/// Blood Lust: vampire must bite a thrall or suffer Blood Lust failure before acting.
pub struct BloodLustBehaviour;

impl BloodLustBehaviour {
    pub fn new() -> Self { Self }

    pub fn register_into(registry: &mut SkillRegistry) {
        let mut sb = SbContainer::new();
        sb.register_step_modifier(Box::new(BloodLustStepModifier));
        registry.register(SkillId::BloodLust, sb);
    }
}

impl Default for BloodLustBehaviour {
    fn default() -> Self { Self::new() }
}

/// The two action lists of this edition's failure branch (Java :114-118).
pub struct Lists {
    /// `Arrays.asList(...).contains(actingPlayer.getPlayerAction())`: the action-change dialog.
    pub dialog: fn(PlayerAction) -> bool,
    /// `boolean changeToMove = ...`: the dialog's pre-selected button.
    pub change_to_move: fn(PlayerAction) -> bool,
}

/// Java bb2025 :114-116.
pub fn shows_action_dialog(action: PlayerAction) -> bool {
    use PlayerAction::*;
    matches!(
        action,
        ViciousVines | Block | Pass | HandOver | ThrowBomb | ThrowTeamMate | KickTeamMate
            | Foul | StandUp | StandUpBlitz | MultipleBlock | SecureTheBall | Punt
    )
}

/// Java bb2025 :118.
pub fn change_to_move(action: PlayerAction) -> bool {
    use PlayerAction::*;
    matches!(action, ViciousVines | Block | ThrowBomb | StandUp | MultipleBlock | SecureTheBall)
}

pub struct BloodLustStepModifier;

impl StepModifierTrait for BloodLustStepModifier {
    fn applies_to(&self, step_id: StepId) -> bool { step_id == StepId::BloodLust }

    fn priority(&self) -> i32 { 0 }

    /// Java: BloodLustBehaviour.handleExecuteStepHook(StepBloodLust step, StepState state)
    fn handle_execute_step(&self, game: &mut Game, rng: &mut GameRng, step_state: &mut dyn std::any::Any) -> bool {
        let state = step_state
            .downcast_mut::<StepBloodLustHookState>()
            .expect("BloodLustStepModifier: step_state must be StepBloodLustHookState");
        execute(game, rng, state, &Lists { dialog: shows_action_dialog, change_to_move });
        false
    }
}

/// The body of the BB2020 / BB2025 `handleExecuteStepHook` (the two Java classes differ only in
/// the action lists, which each edition's file passes in).
pub fn execute(game: &mut Game, rng: &mut GameRng, state: &mut StepBloodLustHookState, lists: &Lists) {
    // Java :49-64, the answer to the action-change dialog. Unless a failure label applies the
    // declared action still executes (NEXT_STEP) while the player suffers Blood Lust; the vampire
    // feeds afterwards (vampire seed 1 i=23).
    if state.status == BloodLustStatus::WaitForActionChange {
        let player_action = game.acting_player.player_action;
        let is_standing_up = player_action.map(|a| a.is_standing_up()).unwrap_or(false);
        let is_passing = player_action.map(|a| a.is_passing()).unwrap_or(false);
        let has_label = state.goto_label_on_failure.as_deref().map(|l| !l.is_empty()).unwrap_or(false);
        let mut out = if has_label && (state.bloodlust_action.is_some() || is_passing) {
            StepOutcome::goto(state.goto_label_on_failure.as_deref().unwrap())
        } else {
            StepOutcome::next()
        };
        if is_standing_up {
            out = out.publish(StepParameter::DispatchPlayerAction(player_action));
        } else {
            out = out.publish(StepParameter::MoveStack(vec![]));
            // A CHANGED action (the coach took the dialog's alternate) jumps to the failure label,
            // whose step (StepEndSelecting / StepEndBlocking / StepSelectBlitzTargetEnd) pushes a
            // FRESH Move sequence; Java's client then sends a new path to its StepInitMoving, which
            // nothing discards. Owing the discard here ate exactly that path (R3.2b: vampire bb2025
            // seed 1000793 Block -> Move, bb2020 seed 1000799 Blitz -> Move; Java walked, Rust
            // stood). A kept action continues (NEXT_STEP) and still owes it.
            if state.bloodlust_action.is_none() {
                owe_move_stack_discard(game);
            }
        }
        state.outcome = Some(out.publish(StepParameter::BloodLustAction(state.bloodlust_action)));
        return;
    }

    if !game.turn_mode.check_negatraits() {
        state.outcome = Some(StepOutcome::next());
        return;
    }
    let Some(acting_id) = game.acting_player.player_id.clone() else {
        state.outcome = Some(StepOutcome::next());
        return;
    };

    let re_rolled = state.re_rolled_action.as_deref() == Some("BLOOD_LUST");
    let mut failure = false;
    let do_roll = if re_rolled {
        let used = match state.re_roll_source.clone() {
            Some(source) => use_reroll(game, &ReRollSource::new(source.as_str()), &acting_id, rng),
            None => false,
        };
        if !used {
            failure = true;
            game.acting_player.suffering_blood_lust = true;
        }
        used
    } else {
        // `UtilCards.hasUnusedSkill(actingPlayer, skill)`: the ACTING player's used set, cleared at
        // every activation, so Blood Lust is rolled once per activation.
        game.player(&acting_id).map(|p| p.has_skill(SkillId::BloodLust)).unwrap_or(false)
            && !game.acting_player.used_skills.contains(&SkillId::BloodLust)
    };

    let mut event = None;
    if do_roll {
        if let Some(ts) = game.field_model.target_selection_state.as_mut() {
            ts.commit();
        }
        let good_conditions = game.acting_player.player_action.map(|a| {
            a == PlayerAction::BlitzMove
                || a.is_kicking_downed()
                || a == PlayerAction::Blitz
                || a.is_block_action()
                || a == PlayerAction::MultipleBlock
                || a == PlayerAction::StandUpBlitz
        }).unwrap_or(false);
        let roll = rng.d6();
        // `Math.max(2, getSkillIntValue(skill) - (goodConditions ? 1 : 0))`; the skill's default value is 2.
        let skill_value = game.player(&acting_id).map(|p| p.get_skill_value_int(SkillId::BloodLust, 2)).unwrap_or(2);
        let min_roll = minimum_roll_blood_lust_with(skill_value, good_conditions);
        let successful = crate::dice_interpreter::DiceInterpreter::is_skill_roll_successful(roll, min_roll);
        game.acting_player.used_skills.insert(SkillId::BloodLust);
        let mut prompt = None;
        if !successful {
            failure = true;
            if !re_rolled {
                prompt = ask_for_reroll_if_available(game, "BLOOD_LUST", min_roll, false);
            }
            if prompt.is_none() {
                game.acting_player.suffering_blood_lust = true;
            }
        }
        // `reRolled` is read before the re-roll ask: Rust sets the flag at ask time, Java at use time.
        game.report_list.add(ffb_model::report::report_blood_lust_roll::ReportBloodLustRoll::new(
            Some(acting_id.clone()), successful, roll, min_roll, re_rolled && state.re_roll_source.is_some(), Vec::new(),
        ));
        let ev = GameEvent::BloodLustRoll { player_id: acting_id.clone(), roll, success: successful };
        if let Some(prompt) = prompt {
            // WAITING_FOR_RE_ROLL
            state.updated_re_rolled_action = Some("BLOOD_LUST".into());
            state.updated_re_roll_source = Some("TRR".into());
            state.status = BloodLustStatus::WaitingForReRoll;
            state.outcome = Some(StepOutcome::cont().with_event(ev).with_prompt(prompt));
            return;
        }
        event = Some(ev);
    }

    let out = if !failure {
        state.status = BloodLustStatus::Success;
        StepOutcome::next()
    } else if game.acting_player.player_action.map(lists.dialog).unwrap_or(false) {
        let change_to_move = game.acting_player.player_action.map(lists.change_to_move).unwrap_or(false);
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::BloodlustAction(
                ffb_model::dialog::dialog_bloodlust_action_parameter::DialogBloodlustActionParameter { change_to_move },
            ),
            false,
        );
        state.status = BloodLustStatus::WaitForActionChange;
        StepOutcome::cont().with_prompt(AgentPrompt::BloodlustAction { player_id: acting_id })
    } else {
        state.status = BloodLustStatus::Failure;
        fail_blood_lust(game, state)
    };
    state.outcome = Some(match event { Some(ev) => out.with_event(ev), None => out });
}

/// Java's failure branch without the dialog: `MOVE_STACK null`, then the failure label if one is
/// given, else NEXT_STEP.
pub fn fail_blood_lust(game: &mut Game, state: &StepBloodLustHookState) -> StepOutcome {
    let base = match state.goto_label_on_failure.as_deref() {
        Some(l) if !l.is_empty() => StepOutcome::goto(l),
        _ => StepOutcome::next(),
    };
    owe_move_stack_discard(game);
    let out = base.publish(StepParameter::MoveStack(vec![]));
    // Carried over from the step body this replaces: a BLOOD_LUST_ACTION the step was handed
    // (the Rust step accepts the parameter) is passed on.
    match state.bloodlust_action {
        Some(action) => out.publish(StepParameter::BloodLustAction(Some(action))),
        None => out,
    }
}

/// Java's `MOVE_STACK, null` throws away the path the client delivered at `StepInitSelecting`
/// phase 2. Rust sometimes asks for that path later, at `StepInitMoving`, and then the publish
/// discards nothing, so the discard is owed to the first path that arrives
/// (`ActingPlayer::blood_lust_discards_move_stack`). `has_moved` tells the two apart: when it is
/// already true the publish has a real stack to throw away (bb2020 seed 7 i=29 / i=30). Not for a
/// GAZE, whose first command (CLIENT_GAZE) is already folded into the activation (vampire bb2025
/// seed 19). Nor for a REMOVE_CONFUSION: Java's StepInitSelecting :481 goes NEXT_STEP on the bare
/// declaration, so no path was delivered before the roll (FUMBBL 1964327).
/// Nor when the path was delivered at `StepInitSelecting` (`move_stack_at_selection`, a GUI
/// client's): the `MOVE_STACK` publish discards it as Java's does (FUMBBL bb2020 1875123).
pub fn owe_move_stack_discard(game: &mut Game) {
    if std::mem::take(&mut game.acting_player.move_stack_at_selection) {
        return;
    }
    if !game.acting_player.has_moved
        && !matches!(game.acting_player.player_action, Some(PlayerAction::Gaze) | Some(PlayerAction::RemoveConfusion))
    {
        game.acting_player.blood_lust_discards_move_stack = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_into_adds_step_modifier() {
        let mut reg = SkillRegistry::empty();
        BloodLustBehaviour::register_into(&mut reg);
        let sb = reg.get(SkillId::BloodLust).expect("BloodLust must be registered");
        assert_eq!(sb.get_step_modifiers().len(), 1);
        assert!(BloodLustStepModifier.applies_to(StepId::BloodLust));
        assert!(!BloodLustStepModifier.applies_to(StepId::BlockRoll));
    }

    /// Java bb2025 BloodLustBehaviour :114-116: the actions whose failure opens the action-change
    /// dialog. BLITZ_MOVE and GAZE_MOVE are absent (bb2025 vampire seed 3 step 54).
    #[test]
    fn the_dialog_list_matches_the_java_class() {
        use PlayerAction::*;
        for a in [ViciousVines, Block, Pass, HandOver, ThrowBomb, ThrowTeamMate, KickTeamMate,
                  Foul, StandUp, StandUpBlitz, MultipleBlock, SecureTheBall, Punt] {
            assert!(shows_action_dialog(a), "{a:?}");
        }
        for a in [Move, Blitz, BlitzMove, BlitzSelect, GazeMove, Gaze, PassMove, HandOverMove,
                  FoulMove, ThrowTeamMateMove, KickTeamMateMove, HailMaryPass, DumpOff, PuntMove] {
            assert!(!shows_action_dialog(a), "{a:?}");
        }
    }

    /// Java bb2025 :118.
    #[test]
    fn the_change_to_move_list_matches_the_java_class() {
        use PlayerAction::*;
        for a in [ViciousVines, Block, ThrowBomb, StandUp, MultipleBlock, SecureTheBall] {
            assert!(change_to_move(a), "{a:?}");
        }
        for a in [Pass, HandOver, Foul, StandUpBlitz, Punt, BlitzMove, GazeMove] {
            assert!(!change_to_move(a), "{a:?}");
        }
    }

    /// Java BloodLustBehaviour's failure branch publishes MOVE_STACK null, throwing away the path
    /// the client delivered at StepInitSelecting (bb2020 :177-185) and nothing more. When that
    /// path was delivered there (a GUI client), no discard is owed to the next path: the coach's
    /// re-sent move (FUMBBL bb2020 1875123 cmd 174) must move the vampire.
    #[test]
    fn a_path_delivered_at_selection_owes_no_discard() {
        let mut game = Game::new(crate::step::framework::test_team("home", 0),
            crate::step::framework::test_team("away", 0), ffb_model::enums::Rules::Bb2020);
        game.acting_player.player_action = Some(PlayerAction::Move);
        game.acting_player.move_stack_at_selection = true;
        owe_move_stack_discard(&mut game);
        assert!(!game.acting_player.blood_lust_discards_move_stack);
        assert!(!game.acting_player.move_stack_at_selection, "the fact is used once");
        // the agents' path comes after the roll: the discard is owed, as before
        owe_move_stack_discard(&mut game);
        assert!(game.acting_player.blood_lust_discards_move_stack);
    }
}
