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
/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.foul.StepEndFouling.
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

    /// Java `toJsonValue` (:113-120): END_TURN, END_PLAYER_ACTION, PLAYER_ACTION, CHECK_FORGO.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endPlayerAction".into(), self.end_player_action.into());
        obj.insert("playerAction".into(), self.bloodlust_action.map(|a| a.name()).into());
        obj.insert("checkForgo".into(), self.check_forgo.into());
    }

    /// Java `initFrom` (:123-131): END_TURN, END_PLAYER_ACTION, PLAYER_ACTION, CHECK_FORGO.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.end_player_action = j.bool("endPlayerAction");
        self.bloodlust_action = j.opt_str("playerAction").and_then(|a| PlayerAction::for_name_loaded(&a));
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
            StepParameter::BloodLustAction(v) => { self.bloodlust_action = *v; true }
            StepParameter::CheckForgo(v) => { self.check_forgo = *v; true }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::EndPlayerAction(_) | StepParameter::EndTurn(_)
            | StepParameter::BloodLustAction(_) | StepParameter::CheckForgo(_))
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
        // From FOUL_CLEARS_DEFENDER (upstream c7d5669ea, 0909 StepEndFouling.java:91):
        // game.setDefenderId(null), after the factory lookup and before the Blood Lust branch.
        if game.server_revision.is_on(ffb_model::model::server_revision::sw::FOUL_CLEARS_DEFENDER) {
            game.defender_id = None;
        }

        let suffering_blood_lust = game.acting_player.suffering_blood_lust;
        if suffering_blood_lust {
            if let Some(action) = self.bloodlust_action {
                // Java: UtilServerSteps.changePlayerAction(this, actingPlayer.getPlayerId(), bloodlustAction, false)
                if let Some(ref pid) = player_id {
                    util_server_steps::change_player_action(game, pid, action, false);
                }
                // Java: push Move sequence (bb2025)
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
            ;
        // (bb2020's class adds the SNEAKY_GIT_CAN_MOVE_AFTER_FOUL option to this condition; it is
        // its own file, `bb2020/foul/step_end_fouling.rs`, dispatched since §R4.2.)

        if !self.end_turn && is_on_pitch && can_move_after_foul && UtilPlayer::is_next_move_possible(game, false) {
            // Java: Select.pushSequence(new Select.SequenceParams(getGameState(), true))
            let seq = Select::build_sequence(&SelectParams { update_persistence: true, is_blitz_move: false, ..Default::default() });
            // Java: UtilServerSteps.changePlayerAction(this, player.getId(), PlayerAction.MOVE, false)
            if let Some(ref pid) = player_id {
                util_server_steps::change_player_action(game, pid, PlayerAction::Move, false);
            }
            // Java: actingPlayer.setStandingUp(false)
            game.acting_player.standing_up = false;
            // Rust bridge: tell StepInitSelecting this is the move-after-foul continuation, so
            // its Rust-only `acted` gate keeps him acting as Java does (FUMBBL 1963638 command
            // 243: a deselect before the foul, has_fouled false).
            game.acting_player.move_after_foul = true;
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
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepId};
    use ffb_model::enums::{Rules, PlayerAction, SkillId};
    use ffb_model::model::skill_def::SkillWithValue;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        { let mut g = Game::new(home, away, Rules::Bb2025); g.server_revision = ffb_model::model::server_revision::ServerRevision::base(); g }
    }

    /// Java `initFrom` (:123-131) is the inverse of `toJsonValue` (:113-120).
    #[test]
    fn json_round_trip() {
        let mut step = StepEndFouling::new();
        step.end_turn = true;
        step.end_player_action = true;
        step.check_forgo = true;
        step.bloodlust_action = Some(PlayerAction::Move);
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        let mut back = StepEndFouling::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        let mut again = serde_json::Map::new();
        back.json_fields(Rules::Bb2025, &mut again);
        assert_eq!(obj, again);
        assert!(back.end_turn && back.end_player_action && back.check_forgo);
        assert_eq!(back.bloodlust_action, Some(PlayerAction::Move));
    }

    /// 0909 StepEndFouling.executeStep :91 (upstream c7d5669ea, switch FOUL_CLEARS_DEFENDER): the
    /// fouled defender is cleared at the end of a foul; 3.2.0 :86-133 keeps it.
    #[test]
    fn the_fouled_defender_is_cleared_from_the_switch_on() {
        use ffb_model::model::server_revision::ServerRevision;
        for (rev, kept) in [(ServerRevision::base(), true), (ServerRevision::at("0909").unwrap(), false)] {
            let mut game = make_game();
            game.server_revision = rev;
            game.defender_id = Some("fouled".into());
            StepEndFouling::new().start(&mut game, &mut GameRng::new(0));
            assert_eq!(game.defender_id.is_some(), kept, "{rev:?}");
        }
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
    fn set_parameter_check_forgo() {
        let mut step = StepEndFouling::new();
        assert!(step.set_parameter(&StepParameter::CheckForgo(true)));
        assert!(step.check_forgo);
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

    #[test]
    fn can_move_after_foul_with_sneaky_git_pushes_select() {
        use ffb_model::enums::PlayerState;
        use ffb_model::model::player::Player;
        // PS_STANDING(0x1) | BIT_ACTIVE(0x100) = 0x101
        const ACTIVE_STANDING: PlayerState = PlayerState(0x101);
        use ffb_model::types::FieldCoordinate;

        let mut game = make_game();
        // Put a SneakyGit player on the pitch with moves remaining
        let mut p = Player::default();
        p.id = "p1".into();
        p.movement = 6;
        p.starting_skills.push(SkillWithValue::new(SkillId::QuickFoul));
        game.team_home.players.push(p);
        game.field_model.set_player_state("p1", ACTIVE_STANDING);
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.acting_player.player_id = Some("p1".into());
        game.acting_player.current_move = 0; // hasn't moved yet → is_next_move_possible = true

        let mut step = StepEndFouling::new();
        step.end_turn = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        // should push Select sequence (update_persistence=true)
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitSelecting);
    }

    /// Java bb2025 `SneakyGit` registers no properties (canMoveAfterFoul is bb2020 Sneaky Git /
    /// bb2025 Quick Foul only), so a bb2025 Sneaky Git ends the activation after the foul.
    #[test]
    fn bb2025_sneaky_git_does_not_move_after_the_foul() {
        use ffb_model::enums::PlayerState;
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        const ACTIVE_STANDING: PlayerState = PlayerState(0x101);

        let mut game = make_game();
        assert_eq!(game.rules, ffb_model::enums::Rules::Bb2025);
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
            "a bb2025 Sneaky Git must not be handed a post-foul Select");
        assert!(!game.acting_player.move_after_foul, "no Select continuation, no mark");
    }

    /// `ActingPlayer::move_after_foul` (Rust-only, U6.3) marks the step-stack position Java's
    /// `StepEndFouling.java` :97-102 creates: the Select sequence pushed for a canMoveAfterFoul
    /// player, with `changePlayerAction(MOVE)` and `setStandingUp(false)`, whether or not he
    /// fouled. Set exactly on that branch, never on the EndPlayerAction one.
    #[test]
    fn move_after_foul_marks_the_select_continuation() {
        use ffb_model::enums::PlayerState;
        use ffb_model::model::player::Player;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        let mut p = Player::default();
        p.id = "p1".into();
        p.movement = 6;
        p.starting_skills.push(SkillWithValue::new(SkillId::QuickFoul));
        game.team_home.players.push(p);
        game.field_model.set_player_state("p1", PlayerState(0x101));
        game.field_model.set_player_coordinate("p1", FieldCoordinate::new(5, 5));
        game.acting_player.set_player("p1".into(), PlayerAction::Foul);
        game.acting_player.standing_up = true;
        let out = StepEndFouling::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes[0][0].step_id, StepId::InitSelecting);
        assert!(game.acting_player.move_after_foul);
        assert!(!game.acting_player.has_fouled, "fouled or not (FUMBBL 1963638 command 243)");
        assert_eq!(game.acting_player.player_action, Some(PlayerAction::Move));
        assert!(!game.acting_player.standing_up);

        // :102-105 the else branch (end_turn): EndPlayerAction, no mark.
        let mut game2 = game.clone();
        game2.acting_player.move_after_foul = false;
        let mut step = StepEndFouling::new();
        step.end_turn = true;
        step.start(&mut game2, &mut GameRng::new(0));
        assert!(!game2.acting_player.move_after_foul);
    }
}
