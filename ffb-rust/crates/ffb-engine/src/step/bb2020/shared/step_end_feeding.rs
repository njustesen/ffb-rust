use ffb_model::enums::{TurnMode};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_steps::check_touchdown;
use crate::step::generator::bb2025::{Pass, Select};
// Java: Type.EndTurn in a BB2020 game is generator.mixed.EndTurn -- the single END_TURN step.
use crate::step::generator::mixed::EndTurn;
use crate::step::generator::bb2025::pass::PassParams;
use crate::step::generator::bb2025::select::SelectParams;
use crate::step::sequences::inducement_sequence;
use ffb_model::enums::InducementPhase;

/// Final step of the feed sequence. Consumes EndPlayerAction/EndTurn.
/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.shared.StepEndFeeding.
///
/// Differs from the BB2025 class only in having no `checkForgo` field or CHECK_FORGO init
/// parameter: the END_OF_OPPONENT_TURN inducement window is pushed without it.
pub struct StepEndFeeding {
    pub end_player_action: bool,
    pub end_turn: bool,
}

impl StepEndFeeding {
    pub fn new() -> Self {
        Self { end_player_action: false, end_turn: false }
    }
}

impl Default for StepEndFeeding {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndFeeding {
    fn id(&self) -> StepId { StepId::EndFeeding }

    /// Java bb2020 `StepEndFeeding.toJsonValue` (:122-127): END_PLAYER_ACTION, END_TURN.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("endTurn".into(), self.end_turn.into());
    }

    /// Java bb2020 `StepEndFeeding.initFrom` (:130-136): END_PLAYER_ACTION, END_TURN.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_player_action = j.bool("endPlayerAction");
        self.end_turn = j.bool("endTurn");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndPlayerAction(v) => { self.end_player_action = *v; true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            _ => false,
        }
    }

    // Java: setParameter consume()s END_PLAYER_ACTION and END_TURN.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param, StepParameter::EndPlayerAction(_) | StepParameter::EndTurn(_))
    }
}

impl StepEndFeeding {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        // Java: fEndTurn |= UtilServerSteps.checkTouchdown(getGameState())
        self.end_turn |= check_touchdown(game);

        // Java: game.setDefenderId(null)
        game.defender_id = None;

        // Java: markSkillsTrackedOutsideOfActivationAndRemoveEffects(game)
        crate::step::util_server_steps::mark_skills_tracked_outside_of_activation_and_remove_effects(game);

        if self.end_turn {
            if game.turn_mode != TurnMode::PassBlock {
                // Java :88-89: every end turn but PASS_BLOCK first calls
                // changePlayerAction(null, null, false) → clear the acting player, restoring
                // its MOVING base (STANDING+inactive when acted, PRONE when standing up) — in
                // REGULAR, KICKOFF_RETURN and BLITZ (a kick-off Blitz! whose activations run
                // out) alike.
                crate::step::util_server_steps::change_player_action_to_none(game);
            }
            match game.turn_mode {
                TurnMode::PassBlock => {
                    // Java: EndTurn.pushSequence(new EndTurn.SequenceParams(getGameState(), false))
                    let seq = EndTurn::build_sequence();
                    return StepOutcome::next().push_seq(seq);
                }
                TurnMode::Regular => {
                    // Java: Inducement(EndOfOpponentTurn, !home)
                    // Java: Inducement(EndOfOwnTurn, home)
                    // Java: push PickMeUp step
                    let home = game.home_playing;
                    let seq_opponent = inducement_sequence(InducementPhase::EndOfOpponentTurn, !home);
                    let seq_own = inducement_sequence(InducementPhase::EndOfOwnTurn, home);
                    let pick_me_up = vec![
                        crate::step::framework::SequenceStep::new(StepId::PickMeUp),
                    ];
                    // Java push order (last pushed runs first): opponent window pushed FIRST,
                    // own window second, PickMeUp last → run order PickMeUp → END_OF_OWN_TURN
                    // window → END_OF_OPPONENT_TURN window. The opponent window must run LAST:
                    // its InitInducement hands home_playing to the opposing team and its
                    // EndInducement chains into the EndTurn sequence.
                    return StepOutcome::next()
                        .push_seq(seq_opponent)
                        .push_seq(seq_own)
                        .push_seq(pick_me_up);
                }
                TurnMode::KickoffReturn => {
                    let seq = EndTurn::build_sequence();
                    return StepOutcome::next().push_seq(seq);
                }
                _ => {
                    // Other turn modes: just next
                    return StepOutcome::next();
                }
            }
        }

        // Java: else if (!fEndPlayerAction && throwerAction != null && throwerAction.isPassing())
        // (:105) — the pass-continuation branch. Java reads the thrower ACTION only, never who the
        // thrower is, and the action is not cleared when a pass ends: after a pass earlier in the
        // same turn it is stale. Every ordinary activation reaches this step with
        // fEndPlayerAction true and skips the branch; one that ends with it false (mixed
        // StepEndThenIStartedBlastin :78 after bb2020's hitPlayer, which publishes no
        // END_PLAYER_ACTION) gets the Pass sequence for the old thrower, whose StepInitPassing
        // then parks. A `thrower == acting player` guard stood here and kept the home turn going
        // where Java's ended (soak game 4022, black_orc v renegades bb2020 seed 1000004023 i=68).
        let thrower_passing = game.thrower_action
            .map(|a| a.is_passing())
            .unwrap_or(false);
        if !self.end_player_action && thrower_passing {
            let params = PassParams {
                target_coordinate: game.pass_coordinate,
                            rules: game.rules,
            };
            let seq = Pass::build_sequence(&params);
            return StepOutcome::next().push_seq(seq);
        }

        // Java: else if (KickoffReturn || PassBlock) → publish EndPlayerAction
        if matches!(game.turn_mode, TurnMode::KickoffReturn | TurnMode::PassBlock) {
            return StepOutcome::next()
                .publish(StepParameter::EndPlayerAction(true));
        }

        // Java: else → setPassCoordinate(null); changePlayerAction(null, null, false); Select.pushSequence(false)
        game.pass_coordinate = None;
        crate::step::util_server_steps::change_player_action_to_none(game);
        let seq = Select::build_sequence(&SelectParams { update_persistence: false, is_blitz_move: false, rules: game.rules, ..Default::default() });
        StepOutcome::next().push_seq(seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepId};
    use ffb_model::enums::{Rules, TurnMode};

    /// Java bb2020 `StepEndFeeding.toJsonValue` (:122-127) and `initFrom` (:130-136).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepEndFeeding::new();
        step.end_player_action = true;
        step.end_turn = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["endTurn"], true);
        let mut back = StepEndFeeding::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert!(back.end_player_action && back.end_turn);
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2020)
    }

    /// Java StepFactory: a BB2020 game builds `bb2020.shared.StepEndFeeding`.
    #[test]
    fn the_driver_builds_this_class_for_bb2020() {
        let step = crate::step::driver::make_step_for(StepId::EndFeeding, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::shared::step_end_feeding::"));
    }

    #[test]
    fn default_pushes_select_sequence() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        let mut step = StepEndFeeding::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitSelecting);
    }

    /// Java bb2020 `StepEndFeeding.executeStep` :105-107:
    /// `else if (!fEndPlayerAction && (game.getThrowerAction() != null) && game.getThrowerAction().isPassing())`
    /// pushes the Pass sequence. The condition reads the thrower ACTION only, not who the thrower
    /// is: after a pass earlier in the turn the action is still set, so an activation that ends
    /// with END_PLAYER_ACTION false (mixed `StepEndThenIStartedBlastin` :78, the star stunned by
    /// his own fumbled shot) gets a Pass sequence, not a Select one (soak game 4022, black_orc v
    /// renegades bb2020 seed 1000004023 i=68: Java's StepInitPassing parks and the turn ends).
    #[test]
    fn a_stale_passing_thrower_action_pushes_the_pass_sequence_for_another_acting_player() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.thrower_id = Some("thrower".into());
        game.thrower_action = Some(ffb_model::enums::PlayerAction::Pass);
        game.acting_player.player_id = Some("star".into());
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Move);
        let mut step = StepEndFeeding::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitPassing);
        assert_eq!(game.acting_player.player_id.as_deref(), Some("star"), "the acting player is kept");
    }

    /// Java :105: the same state with `fEndPlayerAction` true falls through to the Select branch
    /// (:110-114).
    #[test]
    fn a_stale_passing_thrower_action_is_ignored_when_the_player_action_ended() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.thrower_id = Some("thrower".into());
        game.thrower_action = Some(ffb_model::enums::PlayerAction::Pass);
        game.acting_player.player_id = Some("star".into());
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Move);
        let mut step = StepEndFeeding::new();
        step.end_player_action = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitSelecting);
        assert!(game.acting_player.player_id.is_none());
    }

    /// The state Java leaves after a Dump-Off: `bb2020/DumpOffBehaviour` :50 `setThrowerId(null)`
    /// with the thrower action still DUMP_OFF (:84), and `PlayerAction.isPassing()` :74-77 counts
    /// DUMP_OFF. `StepEndFeeding` :105 then pushes the Pass sequence when fEndPlayerAction is
    /// false, and falls through to Select (:110-114) when it is true.
    #[test]
    fn the_thrower_action_left_by_a_dump_off_pushes_the_pass_sequence() {
        for (end_player_action, first) in [(false, StepId::InitPassing), (true, StepId::InitSelecting)] {
            let mut game = make_game();
            game.set_turn_mode(TurnMode::Regular);
            game.thrower_id = None;
            game.thrower_action = Some(ffb_model::enums::PlayerAction::DumpOff);
            game.acting_player.player_id = Some("star".into());
            game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Move);
            let mut step = StepEndFeeding::new();
            step.end_player_action = end_player_action;
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.pushes.len(), 1);
            assert_eq!(out.pushes[0][0].step_id, first, "fEndPlayerAction {end_player_action}");
        }
    }

    #[test]
    fn end_turn_regular_pushes_inducement_and_pick_me_up() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        let mut step = StepEndFeeding::new();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // Java push order (last pushed runs first): opponent window pushed FIRST, own window
        // second, PickMeUp last → pushes = [seq_opponent, seq_own, pick_me_up].
        assert_eq!(out.pushes.len(), 3);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitInducement);
        assert_eq!(out.pushes[2][0].step_id, StepId::PickMeUp);
    }

    // Java bb2020: `new Inducement.SequenceParams(getGameState(),
    //       InducementPhase.END_OF_OPPONENT_TURN, !game.isHomePlaying())` — no checkForgo.
    #[test]
    fn end_turn_regular_pushes_the_opponent_window_without_check_forgo() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        let mut step = StepEndFeeding::new();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        let seq_opponent = &out.pushes[0];
        assert!(seq_opponent.iter().all(|s| !s.params.iter().any(|p| matches!(p, StepParameter::CheckForgo(true)))));
    }

    /// Java bb2020 `StepEndFeeding.executeStep` :84-89: an end turn outside PASS_BLOCK calls
    /// `UtilServerSteps.changePlayerAction(this, null, null, false)` whatever the turn mode, so a
    /// kick-off Blitz! (TurnMode.BLITZ) whose activations ran out (StepInitFeeding :160-176)
    /// clears the acting player too (U3.2, replay 1874882: the last blitzer stayed acting).
    #[test]
    fn end_turn_in_a_blitz_turn_clears_the_acting_player() {
        for mode in [TurnMode::Blitz, TurnMode::KickoffReturn] {
            let mut game = make_game();
            game.set_turn_mode(mode);
            game.acting_player.player_id = Some("p1".into());
            game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Move);
            let mut step = StepEndFeeding::new();
            step.end_turn = true;
            step.start(&mut game, &mut GameRng::new(0));
            assert!(game.acting_player.player_id.is_none(), "{:?}", mode);
            assert!(game.acting_player.player_action.is_none(), "{:?}", mode);
        }
    }

    /// Java :85-87: PASS_BLOCK pushes the EndTurn sequence and leaves the acting player alone.
    #[test]
    fn end_turn_in_pass_block_keeps_the_acting_player() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::PassBlock);
        game.acting_player.player_id = Some("p1".into());
        let mut step = StepEndFeeding::new();
        step.end_turn = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.acting_player.player_id.as_deref(), Some("p1"));
    }

    #[test]
    fn end_turn_pass_block_pushes_end_turn_sequence() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::PassBlock);
        let mut step = StepEndFeeding::new();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0].last().unwrap().step_id, StepId::EndTurn);
    }

    #[test]
    fn kickoff_return_with_end_player_action_publishes_end_player_action() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::KickoffReturn);
        let mut step = StepEndFeeding::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndPlayerAction(true))));
    }

    #[test]
    fn set_parameter_end_turn_accepted() {
        let mut step = StepEndFeeding::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn no_check_forgo_parameter() {
        // BB2020 StepEndFeeding does not accept CheckForgo (unlike BB2025).
        let mut step = StepEndFeeding::new();
        assert!(!step.set_parameter(&StepParameter::CheckForgo(true)));
    }

    #[test]
    fn set_parameter_end_player_action_accepted() {
        let mut step = StepEndFeeding::new();
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(true)));
        assert!(step.end_player_action);
    }

    #[test]
    fn clears_defender_id_on_execute() {
        let mut game = make_game();
        game.defender_id = Some("def".into());
        let mut step = StepEndFeeding::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.defender_id.is_none());
    }
}
