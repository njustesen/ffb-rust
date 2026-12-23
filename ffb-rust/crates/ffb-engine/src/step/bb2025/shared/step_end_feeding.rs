use ffb_model::enums::{TurnMode};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::util_server_steps::check_touchdown;
use crate::step::generator::bb2025::{EndTurn, Pass, Select};
use crate::step::generator::bb2025::end_turn::EndTurnParams;
use crate::step::generator::bb2025::pass::PassParams;
use crate::step::generator::bb2025::select::SelectParams;
use crate::step::sequences::{inducement_sequence, inducement_sequence_with_check_forgo};
use ffb_model::enums::InducementPhase;

/// Final step of the feed sequence. Consumes EndPlayerAction/EndTurn/CheckForgo.
/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.shared.StepEndFeeding.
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

    /// Java `toJsonValue` (bb2025/shared/StepEndFeeding.java:135-141): three primitive booleans.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("checkForgo".into(), self.check_forgo.into());
    }

    /// Java `initFrom` (bb2025/shared/StepEndFeeding.java:144-151).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_player_action = j.bool("endPlayerAction");
        self.end_turn = j.bool("endTurn");
        self.check_forgo = j.bool("checkForgo");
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

        // Java (bb2020/bb2025 shared StepEndFeeding): game.setDefenderId(null). The bb2016
        // StepEndFeeding has no such line: after a foul the fouled player stays the client's
        // defender until the next block/foul/gaze sets or clears it (amazon bb2016 seed 10 i=23,
        // Java defenderId=home_02 after away_09's foul, Rust null).
        game.defender_id = None;

        // Java: markSkillsTrackedOutsideOfActivationAndRemoveEffects(game)
        crate::step::util_server_steps::mark_skills_tracked_outside_of_activation_and_remove_effects(game);

        if self.end_turn {
            // 1121 StepEndFeeding.java:98 (n281): `isPassBlock()`.
            match game.turn_mode {
                TurnMode::PassBlock | TurnMode::DumpOffPassBlock => {
                    // Java: EndTurn.pushSequence(new EndTurn.SequenceParams(getGameState(), false))
                    let seq = EndTurn::build_sequence(&EndTurnParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game), check_forgo: false });
                    return StepOutcome::next().push_seq(seq);
                }
                TurnMode::Regular => {
                    // Java: changePlayerAction(null, null, false) → clear acting player,
                    // restoring its MOVING base (STANDING+inactive when acted, PRONE when
                    // standing up) — full null-path semantics, not just the id clear.
                    crate::step::util_server_steps::change_player_action_to_none(game);
                    // Java: Inducement(EndOfOpponentTurn, !home, checkForgo)
                    // Java: Inducement(EndOfOwnTurn, home)
                    // Java: push PickMeUp step
                    let home = game.home_playing;
                    let seq_opponent = inducement_sequence_with_check_forgo(InducementPhase::EndOfOpponentTurn, !home, self.check_forgo);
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
                    // Java :102 changePlayerAction(null) runs for every mode but PASS_BLOCK.
                    crate::step::util_server_steps::change_player_action_to_none(game);
                    let seq = EndTurn::build_sequence(&EndTurnParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game), check_forgo: false });
                    return StepOutcome::next().push_seq(seq);
                }
                _ => {
                    // Java :102 (e.g. a kick-off Blitz! turnover, FUMBBL 1964104); nothing pushed.
                    crate::step::util_server_steps::change_player_action_to_none(game);
                    return StepOutcome::next();
                }
            }
        }

        // Java: else if (!fEndPlayerAction && throwerAction != null && throwerAction.isPassing())
        // (:118) — the pass-continuation branch. Java reads the thrower ACTION only, never who the
        // thrower is, and the action is cleared only by Game.startTurn (:268-269): after a pass or
        // a Dump-Off earlier in the turn it is stale. Every ordinary activation reaches this step
        // with fEndPlayerAction true and skips the branch; one that ends with it false
        // (StepLookIntoMyEyes :160) gets the Pass sequence. A `thrower == acting player` guard
        // stood here; Java has none (the bb2020 twin: soak game 4022).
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
        // 1121 StepEndFeeding.java:121 (n281): `|| isPassBlock()`.
        if matches!(game.turn_mode, TurnMode::KickoffReturn | TurnMode::PassBlock | TurnMode::DumpOffPassBlock) {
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

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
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

    /// Java bb2025 `shared/StepEndFeeding.executeStep` :118-120:
    /// `else if (!fEndPlayerAction && (game.getThrowerAction() != null) && game.getThrowerAction().isPassing())`
    /// pushes the Pass sequence. The condition reads the thrower ACTION only: a pass earlier in
    /// the turn leaves it set (`Game.startTurn` :268-269 is what clears it), so an activation of
    /// another player that ends with END_PLAYER_ACTION false (`StepLookIntoMyEyes` :160) gets the
    /// Pass sequence.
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

    /// The state Java leaves after a Dump-Off: `bb2025/DumpOffBehaviour` :50 `setThrowerId(null)`
    /// with the thrower action still DUMP_OFF (:80), and `PlayerAction.isPassing()` :74-77 counts
    /// DUMP_OFF. `StepEndFeeding` :118 then pushes the Pass sequence when fEndPlayerAction is
    /// false, and falls through to Select (:123-127) when it is true.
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

    // Java: `new Inducement.SequenceParams(getGameState(), InducementPhase.END_OF_OPPONENT_TURN,
    //       !game.isHomePlaying(), checkForgo)` — the step's own `checkForgo` field (set via the
    // CHECK_FORGO init/step parameter) must reach the opponent-turn inducement sequence's
    // END_INDUCEMENT step, not be silently dropped as `false`.
    #[test]
    fn end_turn_regular_forwards_check_forgo_to_opponent_inducement_sequence() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Regular);
        let mut step = StepEndFeeding::new();
        step.end_turn = true;
        step.check_forgo = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        // pushes: [seq_opponent, seq_own, pick_me_up] (Java push order; last pushed runs first)
        let seq_opponent = &out.pushes[0];
        let end_inducement = seq_opponent.iter().find(|s| s.step_id == StepId::EndInducement)
            .expect("expected EndInducement step in opponent-turn inducement sequence");
        assert!(
            end_inducement.params.iter().any(|p| matches!(p, StepParameter::CheckForgo(true))),
            "expected CheckForgo(true) to be forwarded to opponent-turn EndInducement, got {:?}",
            end_inducement.params
        );
    }

    /// Java StepEndFeeding :97-117: with fEndTurn, every turn mode but PASS_BLOCK runs
    /// `changePlayerAction(this, null, null, false)` -- a kick-off Blitz! turnover too (FUMBBL
    /// 1964104: the fallen blitzer stayed the acting player). PASS_BLOCK keeps it.
    #[test]
    fn end_turn_outside_pass_block_clears_the_acting_player() {
        for (mode, cleared) in [(TurnMode::Blitz, true), (TurnMode::KickoffReturn, true),
                                (TurnMode::Regular, true), (TurnMode::PassBlock, false)] {
            let mut game = make_game();
            game.set_turn_mode(mode);
            game.acting_player.player_id = Some("p".into());
            game.acting_player.player_action = Some(ffb_model::enums::PlayerAction::BlitzMove);
            let mut step = StepEndFeeding::new();
            step.end_turn = true;
            step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(game.acting_player.player_id.is_none(), cleared, "{mode:?}");
        }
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

    #[test]
    fn clears_defender_id_on_execute() {
        let mut game = make_game();
        game.defender_id = Some("def".into());
        let mut step = StepEndFeeding::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.defender_id.is_none());
    }

    /// Java StepEndFeeding.toJsonValue (:135-141) / initFrom (:144-151).
    #[test]
    fn json_round_trip_matches_java_keys() {
        let mut step = StepEndFeeding::new();
        step.end_player_action = true;
        step.end_turn = true;
        step.check_forgo = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["endPlayerAction"], true);
        assert_eq!(obj["endTurn"], true);
        assert_eq!(obj["checkForgo"], true);
        let mut back = StepEndFeeding::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert!(back.end_player_action && back.end_turn && back.check_forgo);
    }
}
