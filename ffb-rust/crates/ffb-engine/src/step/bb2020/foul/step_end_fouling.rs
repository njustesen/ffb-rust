use ffb_model::enums::PlayerAction;
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::bb2025::{EndPlayerAction, Move, Select};
use crate::step::generator::bb2025::end_player_action::EndPlayerActionParams;
use crate::step::generator::bb2025::move_::MoveParams;
use crate::step::generator::bb2025::select::SelectParams;
use crate::step::util_server_steps;

/// Final step of the foul sequence. Consumes EndTurn/EndPlayerAction/BloodLustAction/CheckForgo.
/// Handles move-after-foul (SneakyGit) and bloodlust follow-up.
/// 1:1 translation of com.fumbbl.ffb.server.step.bb2020.foul.StepEndFouling: the bb2025 class
/// without CHECK_FORGO and with the SNEAKY_GIT_CAN_MOVE_AFTER_FOUL option in the move-after-foul
/// condition. Rebuilt from the bb2025 port plus that Java diff (FINISH_BACKLOG §R4.2).
pub struct StepEndFouling {
    pub end_turn: bool,
    pub end_player_action: bool,
    pub check_forgo: bool,
    pub bloodlust_action: Option<PlayerAction>,
}

impl StepEndFouling {
    pub fn new() -> Self {
        Self {
            end_turn: false,
            end_player_action: false,
            check_forgo: false,
            bloodlust_action: None,
        }
    }
}

impl Default for StepEndFouling {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndFouling {
    fn id(&self) -> StepId { StepId::EndFouling }

    /// Java bb2020.foul.StepEndFouling `toJsonValue` (:112-118): END_TURN, END_PLAYER_ACTION,
    /// PLAYER_ACTION (no CHECK_FORGO in bb2020).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("playerAction".into(), self.bloodlust_action.map(|a| a.name()).into());
    }

    /// Java bb2020.foul.StepEndFouling `initFrom` (:121-128): END_TURN, END_PLAYER_ACTION,
    /// PLAYER_ACTION (`PlayerActionFactory.forName`).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.bloodlust_action = j.opt_str("playerAction").and_then(|a| PlayerAction::for_name_loaded(&a));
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
            StepParameter::BloodLustAction(v) => { self.bloodlust_action = *v; true }
            // Java bb2020 has no CHECK_FORGO case (bb2025 only): `check_forgo` stays false.
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::EndPlayerAction(_) | StepParameter::EndTurn(_)
            | StepParameter::BloodLustAction(_))
    }
}

impl StepEndFouling {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: ActingPlayer actingPlayer = game.getActingPlayer()
        // Java: Player player = actingPlayer.getPlayer()
        // Java: boolean isOnPitch = FieldCoordinateBounds.FIELD.isInBounds(game.getFieldModel().getPlayerCoordinate(player))
        let player_id = game.acting_player.player_id.clone();
        let is_on_pitch = player_id.as_deref()
            .and_then(|id| game.field_model.player_coordinate(id))
            .is_some();

        let suffering_blood_lust = game.acting_player.suffering_blood_lust;
        if suffering_blood_lust {
            if let Some(action) = self.bloodlust_action {
                // Java: UtilServerSteps.changePlayerAction(this, actingPlayer.getPlayerId(), bloodlustAction, false)
                if let Some(ref pid) = player_id {
                    util_server_steps::change_player_action(game, pid, action, false);
                }
                // Java: the edition's Move generator (`factory.forName(Move)`). The params default
                // to BB2025, so the edition is passed (it was not while bb2020 ran the bb2025 file).
                let seq = Move::build_sequence(&MoveParams { server_revision: crate::step::generator::bb2025::bb2025_revision(game), rules: game.rules, ..Default::default() });
                // Java: actingPlayer.setHasFouled(false)
                game.acting_player.has_fouled = false;
                return StepOutcome::next().push_seq(seq);
            }
        }

        // Java: else if (!fEndTurn && isOnPitch
        //           && player.hasSkillProperty(NamedProperties.canMoveAfterFoul)
        //           && UtilPlayer.isNextMovePossible(game, false))
        let can_move_after_foul = player_id.as_deref()
            .and_then(|id| game.player(id))
            // Edition-aware: bb2025 Sneaky Git registers NO properties (only bb2025 Quick Foul and
            // bb2020 Sneaky Git carry canMoveAfterFoul); the edition-agnostic union let a bb2025
            // Sneaky Git keep moving after the foul (star tier: Lord Borak, nurgle vs vampire
            // bb2025 seed 2).
            .map(|p| p.has_skill_property_in(game.rules, NamedProperties::CAN_MOVE_AFTER_FOUL))
            .unwrap_or(false)
            // Java bb2020 StepEndFouling: `sneakyMove.isEnabled()` (SNEAKY_GIT_CAN_MOVE_AFTER_FOUL,
            // default false) is part of the condition: a bb2020 Sneaky Git ends the action after
            // fouling unless the option is on (bb2025's class has no such term).
            && ffb_model::option::util_game_option::is_option_enabled(
                game, ffb_model::option::game_option_id::SNEAKY_GIT_CAN_MOVE_AFTER_FOUL);

        if !self.end_turn && is_on_pitch && can_move_after_foul && UtilPlayer::is_next_move_possible(game, false) {
            // Java: Select.pushSequence(new Select.SequenceParams(getGameState(), true))
            let seq = Select::build_sequence(&SelectParams { update_persistence: true, is_blitz_move: false, rules: game.rules, ..Default::default() });
            // Java: UtilServerSteps.changePlayerAction(this, player.getId(), PlayerAction.MOVE, false)
            if let Some(ref pid) = player_id {
                util_server_steps::change_player_action(game, pid, PlayerAction::Move, false);
            }
            // Java: actingPlayer.setStandingUp(false)
            game.acting_player.standing_up = false;
            return StepOutcome::next().push_seq(seq);
        }

        // Java: else: push EndPlayerAction sequence
        let params = EndPlayerActionParams {
            feeding_allowed: true,
            end_player_action: true,
            end_turn: self.end_turn,
            check_forgo: self.check_forgo,
                    rules: game.rules, revision: game.server_revision,
        };
        StepOutcome::next().push_seq(EndPlayerAction::build_sequence(&params))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java bb2020 StepEndFouling.initFrom (:121-128) reads back what toJsonValue (:112-118) writes.
    #[test]
    fn json_round_trip_restores_the_fields() {
        let rules = ffb_model::enums::Rules::Bb2020;
        let mut step = StepEndFouling::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.bloodlust_action = Some(PlayerAction::FoulMove);
        let mut a = serde_json::Map::new();
        step.json_fields(rules, &mut a);
        let mut back = StepEndFouling::new();
        back.init_json_fields(rules, &a);
        let mut b = serde_json::Map::new();
        back.json_fields(rules, &mut b);
        assert_eq!(a, b);
        assert!(back.end_turn && back.end_player_action);
        assert_eq!(back.bloodlust_action, Some(PlayerAction::FoulMove));
    }
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepId};
    use ffb_model::enums::{Rules, PlayerAction, SkillId};
    use ffb_model::model::skill_def::SkillWithValue;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2020)
    }

    #[test]
    fn default_start_pushes_end_player_action_sequence() {
        let mut game = make_game();
        let mut step = StepEndFouling::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::RemoveTargetSelectionState);
    }

    #[test]
    fn end_turn_true_pushes_end_player_action_with_end_turn() {
        let mut game = make_game();
        let mut step = StepEndFouling::new();
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
    }

    #[test]
    fn set_parameter_end_turn() {
        let mut step = StepEndFouling::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    #[test]
    fn check_forgo_is_not_a_parameter_of_the_bb2020_class() {
        let mut step = StepEndFouling::new();
        assert!(!step.set_parameter(&StepParameter::CheckForgo(true)));
        assert!(!step.consumes_parameter(&StepParameter::CheckForgo(true)));
        assert!(!step.check_forgo);
    }

    #[test]
    fn set_parameter_end_player_action() {
        let mut step = StepEndFouling::new();
        assert!(step.set_parameter(&StepParameter::EndPlayerAction(true)));
        assert!(step.end_player_action);
    }

    #[test]
    fn set_parameter_bloodlust_action() {
        let mut step = StepEndFouling::new();
        assert!(step.set_parameter(&StepParameter::BloodLustAction(Some(PlayerAction::Move))));
        assert_eq!(step.bloodlust_action, Some(PlayerAction::Move));
    }

    // No Java addReport calls in StepEndFouling — verify the step produces no spurious reports.
    #[test]
    fn no_reports_emitted_on_default_path() {
        let mut game = make_game();
        let mut step = StepEndFouling::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.report_list.size(), 0, "StepEndFouling must not emit any reports on the default path");
    }

    #[test]
    fn no_reports_emitted_on_end_turn_path() {
        let mut game = make_game();
        let mut step = StepEndFouling::new();
        step.end_turn = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.report_list.size(), 0, "StepEndFouling must not emit any reports when end_turn=true");
    }

    /// Java bb2020: the move after the foul also needs `sneakyMove.isEnabled()`
    /// (SNEAKY_GIT_CAN_MOVE_AFTER_FOUL, off by default). A bb2020 Sneaky Git, which does carry
    /// `canMoveAfterFoul`, therefore ends the activation after the foul.
    #[test]
    fn bb2020_sneaky_git_does_not_move_after_the_foul_while_the_option_is_off() {
        use ffb_model::enums::PlayerState;
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        const ACTIVE_STANDING: PlayerState = PlayerState(0x101);

        let mut game = make_game();
        assert_eq!(game.rules, ffb_model::enums::Rules::Bb2020);
        let mut p = Player::default();
        p.id = "p1".into();
        p.movement = 6;
        p.starting_skills.push(SkillWithValue::new(SkillId::SneakyGit));
        game.team_home.players.push(p);
        game.field_model.set_player_state("p1", ACTIVE_STANDING);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.current_move = 0;

        let mut step = StepEndFouling::new();
        step.end_turn = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.pushes.iter().all(|seq| seq.first().map(|s| s.step_id) != Some(StepId::InitSelecting)),
            "a bb2020 Sneaky Git gets no post-foul Select while the option is off");
    }
}
