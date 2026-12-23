use ffb_model::enums::{TurnMode};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_steps::check_touchdown;
use crate::step::generator::bb2025::Select;
use crate::step::generator::bb2016::pass::{Pass, PassParams};
// Java: Type.EndTurn in a BB2016 game is generator.mixed.EndTurn -- the single END_TURN step.
use crate::step::generator::mixed::EndTurn;
use crate::step::generator::bb2025::select::SelectParams;
use crate::step::sequences::{inducement_sequence, inducement_sequence_with_check_forgo};
use ffb_model::enums::InducementPhase;

/// Final step of the feed sequence. Consumes EndPlayerAction/EndTurn/CheckForgo.
/// 1:1 translation of com.fumbbl.ffb.server.step.bb2016.StepEndFeeding.
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.bb2025.shared.StepEndFeeding` with its
/// edition gates resolved for BB2016; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
pub struct StepEndFeeding {
    pub end_player_action: bool,
    pub end_turn: bool,
    pub check_forgo: bool,
}

impl StepEndFeeding {
    pub fn new() -> Self {
        Self { end_player_action: false, end_turn: false, check_forgo: false }
    }
}

impl Default for StepEndFeeding {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndFeeding {
    fn id(&self) -> StepId { StepId::EndFeeding }

    /// Java `bb2016.StepEndFeeding.toJsonValue` (:108-113): END_PLAYER_ACTION, END_TURN. bb2016
    /// has no CHECK_FORGO key (`check_forgo` is a leftover of the bb2025 twin and not written).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("endTurn".into(), self.end_turn.into());
    }

    /// Java `initFrom` (:116-122), the same keys.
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
            StepParameter::CheckForgo(v) => { self.check_forgo = *v; true }
            _ => false,
        }
    }

    // Java: setParameter consume()s END_PLAYER_ACTION and END_TURN (CheckForgo is not consumed).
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

        // Java bb2016 StepEndFeeding has no game.setDefenderId(null) (after a foul the fouled player
        // stays the client's defender: amazon bb2016 seed 10 i=23) and no
        // markSkillsTrackedOutsideOfActivationAndRemoveEffects; both are the later editions'.

        if self.end_turn {
            if game.turn_mode == TurnMode::PassBlock {
                // Java: EndTurn.pushSequence(new EndTurn.SequenceParams(getGameState(), false))
                let seq = EndTurn::build_sequence();
                return StepOutcome::next().push_seq(seq);
            }
            // Java: every other turn mode (REGULAR, BLITZ, KICKOFF_RETURN, ..) --
            //   UtilServerSteps.changePlayerAction(this, null, null, false);
            //   Inducement.pushSequence(END_OF_OWN_TURN, game.isHomePlaying())
            // ONE window: bb2016 has no END_OF_OPPONENT_TURN phase and no PICK_ME_UP step. Its
            // END_INDUCEMENT chains into the EndTurn sequence, and BLITZ_TURN waits for that
            // sequence's END_TURN parameter.
            crate::step::util_server_steps::change_player_action_to_none(game);
            let seq_own = inducement_sequence(InducementPhase::EndOfOwnTurn, game.home_playing);
            return StepOutcome::next().push_seq(seq_own);
        }

        // Java: else if (!fEndPlayerAction && throwerAction != null && throwerAction.isPassing())
        // (:91) — the pass-continuation branch. Java reads the thrower ACTION only, never who the
        // thrower is, and the action is cleared only by Game.startTurn (:268-269): after a pass or
        // a Dump-Off earlier in the turn it is stale. Every activation that bb2016 StepEndSelecting
        // (:161, :200), StepEndMoving, StepEndBlocking and StepEndFouling end reaches this step with
        // fEndPlayerAction true and skips the branch. A `thrower == acting player` guard stood here;
        // Java has none (the bb2020 twin: soak game 4022).
        let thrower_passing = game.thrower_action
            .map(|a| a.is_passing())
            .unwrap_or(false);
        if !self.end_player_action && thrower_passing {
            // Java: Type.Pass in a BB2016 game is `generator.bb2016.Pass`
            // (`new Pass.SequenceParams(getGameState(), game.getPassCoordinate())`).
            let params = PassParams { target_coordinate: game.pass_coordinate };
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

    /// Java bb2016 StepEndFeeding.toJsonValue :108-113, initFrom :116-122.
    #[test]
    fn json_round_trip() {
        let mut step = StepEndFeeding::new();
        step.end_player_action = true;
        step.end_turn = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["endPlayerAction"], serde_json::json!(true));
        assert_eq!(obj["endTurn"], serde_json::json!(true));
        assert!(!obj.contains_key("checkForgo"));
        let mut back = StepEndFeeding::new();
        back.init_json_fields(Rules::Bb2016, &obj);
        assert!(back.end_player_action && back.end_turn);
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2016)
    }

    /// Java StepFactory: a BB2016 game builds `bb2016.StepEndFeeding`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::EndFeeding, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::step_end_feeding::"));
    }

    /// Java bb2016 StepEndFeeding: an ended turn that is not a PASS_BLOCK turn pushes ONE
    /// inducement window, END_OF_OWN_TURN for the playing team -- in REGULAR, BLITZ and
    /// KICKOFF_RETURN alike. No END_OF_OPPONENT_TURN window, no PICK_ME_UP.
    #[test]
    fn an_ended_turn_pushes_one_end_of_own_turn_window_in_every_mode_but_pass_block() {
        for mode in [TurnMode::Regular, TurnMode::Blitz, TurnMode::KickoffReturn] {
            let mut game = make_game();
            game.set_turn_mode(mode);
            game.home_playing = true;
            let mut step = StepEndFeeding::new();
            step.end_turn = true;
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.action, StepAction::NextStep);
            assert_eq!(out.pushes.len(), 1, "{mode:?}: one sequence");
            let seq = &out.pushes[0];
            assert_eq!(seq[0].step_id, StepId::InitInducement);
            assert!(seq[0].params.iter().any(|p| matches!(p,
                StepParameter::InducementPhase(InducementPhase::EndOfOwnTurn))), "{mode:?}");
            assert!(seq[0].params.iter().any(|p| matches!(p, StepParameter::HomeTeam(true))), "{mode:?}");
            assert!(!seq.iter().any(|s| s.step_id == StepId::PickMeUp));
        }
        let mut game = make_game();
        game.set_turn_mode(TurnMode::PassBlock);
        let mut step = StepEndFeeding::new();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 1);
        assert!(out.pushes[0].iter().any(|s| s.step_id == StepId::EndTurn));
        assert!(!out.pushes[0].iter().any(|s| s.step_id == StepId::InitInducement));
    }

    /// Java bb2016 StepEndFeeding has no `game.setDefenderId(null)`.
    #[test]
    fn the_defender_stays_set() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.defender_id = Some("d".into());
        StepEndFeeding::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.defender_id.as_deref(), Some("d"));
    }

    /// Java bb2016 `StepEndFeeding.executeStep` :91-93:
    /// `else if (!fEndPlayerAction && (game.getThrowerAction() != null) && game.getThrowerAction().isPassing())`
    /// pushes the Pass sequence. The condition reads the thrower ACTION only, not who the thrower
    /// is; a pass earlier in the turn leaves it set (`Game.startTurn` :268-269 clears it).
    #[test]
    fn a_stale_passing_thrower_action_pushes_the_pass_sequence_for_another_acting_player() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        game.thrower_id = Some("thrower".into());
        game.thrower_action = Some(ffb_model::enums::PlayerAction::Pass);
        game.acting_player.player_id = Some("other".into());
        game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Move);
        let mut step = StepEndFeeding::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitPassing);
        assert_eq!(game.acting_player.player_id.as_deref(), Some("other"), "the acting player is kept");
    }

    /// The state Java leaves after a Dump-Off: `bb2016/DumpOffBehaviour` :46 `setThrowerId(null)`
    /// with the thrower action still DUMP_OFF (:67), and `PlayerAction.isPassing()` :74-77 counts
    /// DUMP_OFF. `StepEndFeeding` :91 then pushes the Pass sequence when fEndPlayerAction is
    /// false, and falls through to Select (:96-100) when it is true.
    #[test]
    fn the_thrower_action_left_by_a_dump_off_pushes_the_pass_sequence() {
        for (end_player_action, first) in [(false, StepId::InitPassing), (true, StepId::InitSelecting)] {
            let mut game = make_game();
            game.set_turn_mode(TurnMode::Regular);
            game.thrower_id = None;
            game.thrower_action = Some(ffb_model::enums::PlayerAction::DumpOff);
            game.acting_player.player_id = Some("other".into());
            game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::Move);
            let mut step = StepEndFeeding::new();
            step.end_player_action = end_player_action;
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.pushes.len(), 1);
            assert_eq!(out.pushes[0][0].step_id, first, "fEndPlayerAction {end_player_action}");
        }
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
    fn set_parameter_check_forgo_accepted() {
        let mut step = StepEndFeeding::new();
        assert!(step.set_parameter(&StepParameter::CheckForgo(true)));
        assert!(step.check_forgo);
    }

    #[test]
    fn set_parameter_end_player_action_accepted() {
        let mut step = StepEndFeeding::new();
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(true)));
        assert!(step.end_player_action);
    }

}
