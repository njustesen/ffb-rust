/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.foul.StepEjectPlayer`.
///
/// Step in foul sequence to handle ejecting a spotted fouler (BB2016).
/// The hooks run first: the bb2016 SneakyGitBehaviour sets the fouler RESERVE (argued the call),
/// KNOCKED_OUT (Sneaky Git with SNEAKY_GIT_BAN_TO_KO) or BANNED.
/// Then: puts fouler in the box, updates player-state-dependent properties.
/// Publishes END_TURN.
/// If fouler had the ball: publishes CATCH_SCATTER_THROW_IN_MODE::SCATTER_BALL + NEXT_STEP.
/// Otherwise: goto end label.
///
/// Init parameter: GOTO_LABEL_ON_END (mandatory).
/// Receives: FOULER_HAS_BALL, ARGUE_THE_CALL_SUCCESSFUL.
/// Publishes: END_TURN, CATCH_SCATTER_THROW_IN_MODE.
///
/// Publishes ReportSkillWasted for any unused single-use-reroll skills on the ejected player.
use ffb_model::events::GameEvent;
use ffb_model::enums::{PS_RESERVE, PS_BANNED, SkillId};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_box::UtilBox;
use crate::action::Action;
use crate::step::framework::{CatchScatterThrowInMode, Step, StepOutcome, StepId, StepParameter};
use crate::util::util_server_game::UtilServerGame;

/// What the hooks see of Java's `StepEjectPlayer.StepState`.
pub struct StepEjectPlayerHookState {
    /// Java: `state.argueTheCallSuccessful`
    pub argue_the_call_successful: Option<bool>,
}

/// Java: `StepEjectPlayer` (bb2016/foul).
pub struct StepEjectPlayer {
    /// Java: `state.gotoLabelOnEnd` — mandatory init param.
    goto_label_on_end: String,
    /// Java: `state.foulerHasBall`
    fouler_has_ball: Option<bool>,
    /// Java: `state.argueTheCallSuccessful`
    argue_the_call_successful: Option<bool>,
}

impl StepEjectPlayer {
    pub fn new() -> Self {
        Self {
            goto_label_on_end: String::new(),
            fouler_has_ball: None,
            argue_the_call_successful: None,
        }
    }

    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: getGameState().executeStepHooks(this, state) -- the bb2016 SneakyGitBehaviour sets
        // the fouler RESERVE / KNOCKED_OUT / BANNED before he goes into the box.
        let mut hs = StepEjectPlayerHookState { argue_the_call_successful: self.argue_the_call_successful };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::EjectPlayer, &mut hs);
        let mut ejected_event: Option<GameEvent> = None;
        if let Some(player_id) = game.acting_player.player_id.clone() {
            UtilBox::put_player_into_box(game, &player_id);
            // Coverage: mirrors the shared `mixed/foul/step_eject_player.rs` emission. BB2016 runs
            // this step instead, so ejections were invisible for the whole edition. Report-only.
            ejected_event = Some(GameEvent::PlayerEjected { player_id: player_id.clone() });
        }
        UtilBox::refresh_boxes(game);
        if let Some(ref pid) = game.acting_player.player_id.clone() {
            UtilServerGame::check_for_wasted_skills(game, pid);
        }
        UtilServerGame::update_player_state_dependent_properties(game);
        let has_ball = self.fouler_has_ball.unwrap_or(false);
        let out = if has_ball {
            StepOutcome::next()
                .publish(StepParameter::EndTurn(true))
                .publish(StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))
        } else {
            StepOutcome::goto(&self.goto_label_on_end)
                .publish(StepParameter::EndTurn(true))
        };
        match ejected_event {
            Some(ev) => out.with_event(ev),
            None => out,
        }
    }
}

impl Default for StepEjectPlayer {
    fn default() -> Self { Self::new() }
}

impl Step for StepEjectPlayer {
    fn id(&self) -> StepId { StepId::EjectPlayer }

    /// Java bb2016 `StepEjectPlayer.toJsonValue` (:134-140); `foulerHasBall` /
    /// `argueTheCallSuccessful` are Java `Boolean`s (:44-45), absent while null.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnEnd".into(), crate::step::step_json::label(&self.goto_label_on_end));
        if let Some(v) = self.fouler_has_ball {
            obj.insert("foulerHasBall".into(), v.into());
        }
        if let Some(v) = self.argue_the_call_successful {
            obj.insert("argueTheCallSuccessful".into(), v.into());
        }
    }

    /// Java bb2016 `StepEjectPlayer.initFrom` (:143-...): GOTO_LABEL_ON_END, FOULER_HAS_BALL
    /// (Boolean), ARGUE_THE_CALL_SUCCESSFUL (Boolean).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.fouler_has_ball = j.opt_bool("foulerHasBall");
        self.argue_the_call_successful = j.opt_bool("argueTheCallSuccessful");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(s)         => { self.goto_label_on_end = s.clone(); true }
            StepParameter::FoulerHasBall(v)          => { self.fouler_has_ball = Some(*v); true }
            StepParameter::ArgueTheCallSuccessful(v)  => { self.argue_the_call_successful = Some(*v); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    #[test]
    fn no_ball_goto_label() {
        let mut game = make_game();
        let mut step = StepEjectPlayer::new();
        step.goto_label_on_end = "end".into();
        step.fouler_has_ball = Some(false);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::GotoLabel));
        assert_eq!(out.goto_label.as_deref(), Some("end"));
    }

    #[test]
    fn fouler_had_ball_scatter_ball() {
        let mut game = make_game();
        let mut step = StepEjectPlayer::new();
        step.goto_label_on_end = "end".into();
        step.fouler_has_ball = Some(true);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(matches!(out.action, StepAction::NextStep));
        assert!(out.published.iter().any(|p| matches!(p,
            StepParameter::CatchScatterThrowInMode(CatchScatterThrowInMode::ScatterBall))));
    }

    #[test]
    fn publishes_end_turn_always() {
        let mut game = make_game();
        let mut step = StepEjectPlayer::new();
        step.goto_label_on_end = "end".into();
        step.fouler_has_ball = Some(false);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!(out.published.iter().any(|p| matches!(p, StepParameter::EndTurn(true))));
    }

    #[test]
    fn set_parameter_fouler_has_ball() {
        let mut step = StepEjectPlayer::new();
        assert!(step.set_parameter(&StepParameter::FoulerHasBall(true)));
        assert_eq!(step.fouler_has_ball, Some(true));
    }

    #[test]
    fn set_parameter_argue_the_call() {
        let mut step = StepEjectPlayer::new();
        assert!(step.set_parameter(&StepParameter::ArgueTheCallSuccessful(true)));
        assert_eq!(step.argue_the_call_successful, Some(true));
    }

    fn add_player_with_state(game: &mut Game, id: &str, base_state: u32, skills: Vec<SkillId>) {
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState as PS};
        use ffb_model::types::FieldCoordinate;
        use std::collections::HashSet;
        let player = Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skills.into_iter().map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(player);
        game.field_model.set_player_coordinate(id, FieldCoordinate::new(5, 5));
        game.field_model.set_player_state(id, PS::new(base_state));
    }

    #[test]
    fn fouler_set_to_banned_without_sneaky_git() {
        use ffb_model::enums::PS_STANDING;
        let mut game = make_game();
        add_player_with_state(&mut game, "fouler", PS_STANDING, vec![]);
        game.acting_player.player_id = Some("fouler".into());

        let mut step = StepEjectPlayer::new();
        step.goto_label_on_end = "end".into();
        step.fouler_has_ball = Some(false);
        step.start(&mut game, &mut GameRng::new(0));

        let state = game.field_model.player_state("fouler").expect("state");
        assert_eq!(state.base(), PS_BANNED, "fouler should be BANNED");
    }

    #[test]
    fn fouler_banned_records_send_to_box_reason_turn_half() {
        use ffb_model::enums::{PS_STANDING, SendToBoxReason};
        let mut game = make_game();
        add_player_with_state(&mut game, "fouler", PS_STANDING, vec![]);
        game.acting_player.player_id = Some("fouler".into());
        game.turn_data_home.turn_nr = 5;
        game.half = 2;

        let mut step = StepEjectPlayer::new();
        step.goto_label_on_end = "end".into();
        step.fouler_has_ball = Some(false);
        step.start(&mut game, &mut GameRng::new(0));

        let pr = game.game_result.home.player_result("fouler").expect("player result must exist");
        assert_eq!(pr.send_to_box_reason, Some(SendToBoxReason::FoulBan),
            "banned fouler should record FOUL_BAN send-to-box reason");
        assert_eq!(pr.send_to_box_turn, 5);
        assert_eq!(pr.send_to_box_half, 2);
    }

    #[test]
    fn argue_the_call_success_does_not_record_send_to_box() {
        use ffb_model::enums::PS_STANDING;
        let mut game = make_game();
        add_player_with_state(&mut game, "fouler", PS_STANDING, vec![]);
        game.acting_player.player_id = Some("fouler".into());

        let mut step = StepEjectPlayer::new();
        step.goto_label_on_end = "end".into();
        step.fouler_has_ball = Some(false);
        step.argue_the_call_successful = Some(true);
        step.start(&mut game, &mut GameRng::new(0));

        let pr = game.game_result.home.player_result("fouler");
        assert!(
            pr.map(|p| p.send_to_box_reason.is_none()).unwrap_or(true),
            "argue-the-call success should not record a send-to-box reason"
        );
    }

    #[test]
    fn argue_the_call_success_sets_player_to_reserve() {
        use ffb_model::enums::PS_STANDING;
        let mut game = make_game();
        add_player_with_state(&mut game, "fouler", PS_STANDING, vec![]);
        game.acting_player.player_id = Some("fouler".into());

        let mut step = StepEjectPlayer::new();
        step.goto_label_on_end = "end".into();
        step.fouler_has_ball = Some(false);
        step.argue_the_call_successful = Some(true);
        step.start(&mut game, &mut GameRng::new(0));

        let state = game.field_model.player_state("fouler").expect("state");
        assert_eq!(state.base(), PS_RESERVE, "fouler should be RESERVE after argue success");
    }

    #[test]
    fn no_acting_player_does_not_panic() {
        let mut game = make_game();
        // acting_player.player_id is None
        let mut step = StepEjectPlayer::new();
        step.goto_label_on_end = "end".into();
        step.fouler_has_ball = Some(false);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, crate::step::framework::StepAction::GotoLabel);
    }
}
