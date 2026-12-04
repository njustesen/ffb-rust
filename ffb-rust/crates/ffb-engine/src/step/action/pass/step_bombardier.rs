/// 1:1 translation of com.fumbbl.ffb.server.step.action.pass.StepBombardier (COMMON).
///
/// Java's step only calls `executeStepHooks(this, state)`; BombardierBehaviour sets the bomb turn
/// mode (`skill_behaviour::bb2025::bombardier_behaviour`). No init, no dice, NEXT_STEP.
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::skill_behaviour::dispatch;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

pub struct StepBombardier;

impl StepBombardier {
    pub fn new() -> Self { Self }
}

impl Default for StepBombardier {
    fn default() -> Self { Self::new() }
}

impl Step for StepBombardier {
    fn id(&self) -> StepId { StepId::Bombardier }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

impl StepBombardier {
    /// Java: `getGameState().executeStepHooks(this, state)`, then NEXT_STEP.
    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        dispatch::execute_step_hooks(game, rng, StepId::Bombardier, &mut ());
        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{PlayerAction, Rules, SkillId, TurnMode};
    use ffb_model::model::skill_def::SkillWithValue;

    fn make_game_with_bombardier() -> (Game, String) {
        let pid = "thrower".to_string();
        let mut home = test_team("home", 0);
        home.players.push(ffb_model::model::player::Player {
            id: pid.clone(), name: pid.clone(), nr: 1, position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Bombardier, value: None }],
            extra_skills: vec![], temporary_skills: vec![], used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
});
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game.acting_player.player_id = Some(pid.clone());
        game.acting_player.player_action = Some(PlayerAction::ThrowBomb);
        (game, pid)
    }

    #[test]
    fn throw_bomb_action_sets_bomb_home_turn_mode() {
        let (mut game, _) = make_game_with_bombardier();
        StepBombardier::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::BombHome);
    }

    #[test]
    fn blitz_turn_mode_becomes_bomb_home_blitz() {
        let (mut game, _) = make_game_with_bombardier();
        game.set_turn_mode(TurnMode::Blitz);
        StepBombardier::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::BombHomeBlitz);
    }

    #[test]
    fn bomb_turn_mode_is_not_changed() {
        let (mut game, _) = make_game_with_bombardier();
        game.set_turn_mode(TurnMode::BombHome);
        StepBombardier::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::BombHome);
    }

    #[test]
    fn non_bomb_action_does_not_change_turn_mode() {
        let (mut game, _) = make_game_with_bombardier();
        game.acting_player.player_action = Some(PlayerAction::Pass);
        game.set_turn_mode(TurnMode::Regular);
        StepBombardier::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Regular);
    }

    #[test]
    fn away_player_sets_bomb_away() {
        let home = test_team("home", 0);
        let mut away = test_team("away", 0);
        let pid = "away_thrower".to_string();
        away.players.push(ffb_model::model::player::Player {
            id: pid.clone(), name: pid.clone(), nr: 1, position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![],
            extra_skills: vec![], temporary_skills: vec![], used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
});
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = false;
        game.acting_player.player_id = Some(pid);
        game.acting_player.player_action = Some(PlayerAction::ThrowBomb);
        StepBombardier::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::BombAway);
    }

    /// Java: actingPlayer.markSkillUsed(Bombardier) — the ACTING PLAYER's set (a term of
    /// hasActed(), read by changeActingPlayer's THROW_BOMB retire carve-out). The team
    /// Player's set is only written for skills whose usage tracks outside the activation.
    #[test]
    fn marks_bombardier_skill_used() {
        let (mut game, _pid) = make_game_with_bombardier();
        StepBombardier::new().start(&mut game, &mut GameRng::new(0));
        assert!(game.acting_player.used_skills.contains(&SkillId::Bombardier),
            "the acting player's used set drives hasActed() and the retire carve-out");
    }

    #[test]
    fn always_returns_next_step() {
        let (mut game, _) = make_game_with_bombardier();
        let out = StepBombardier::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }
}
