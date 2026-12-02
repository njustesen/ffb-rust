use ffb_model::enums::{InducementPhase, TurnMode};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::mechanic::mixed::state_mechanic::StateMechanic;
use crate::mechanic::state_mechanic::StateMechanic as StateMechanicTrait;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::sequences::inducement_sequence;
use crate::util::util_server_game::UtilServerGame;

/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.kickoff.StepInitKickoff`.
///
/// Initialises the kickoff sequence. If the game has not yet started
/// (`TurnMode::StartGame`), transitions into `TurnMode::Setup` and starts
/// the first half. Then pushes inducement sequences for both teams before
/// the setup phase.
///
/// BB2016 / BB2020.
pub struct StepInitKickoff;

impl StepInitKickoff {
    pub fn new() -> Self { Self }
}

impl Default for StepInitKickoff {
    fn default() -> Self { Self::new() }
}

impl Step for StepInitKickoff {
    fn id(&self) -> StepId { StepId::InitKickoff }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, _param: &StepParameter) -> bool { false }
}

impl StepInitKickoff {
    fn execute_step(&self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut events: Vec<GameEvent> = Vec::new();
        if game.turn_mode == TurnMode::StartGame {
            // Java: UtilServerDialog.hideDialog(getGameState())
            crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
            // Java: stateMechanic.startHalf(step, 1) — returns inducement-registration events.
            // ReportStartHalf is added inside startHalf.
            let half_events = StateMechanic::new().start_half(game, 1);
            events.extend(half_events);
            // Java mixed StateMechanic.startHalf:76 `if (mechanic.rollForChefAtStartOfHalf())
            // UtilServerGame.handleChefRolls(pStep, game)` — the Rust start_half has no rng, so
            // the rolls are made here (BB2016 only; BB2020 rolls them at the kick-off scatter).
            events.extend(crate::step::bb2025::start::step_master_chef::StepMasterChef::chef_rolls_at_start_of_half(game, rng));
            events.push(GameEvent::StartHalf { half: game.half });
            game.set_turn_mode(TurnMode::Setup);
            game.start_turn();
            // Java mixed StepInitKickoff: updatePlayerStateDependentProperties(this) — the
            // bb2025 class has no such call.
            UtilServerGame::update_player_state_dependent_properties(game);
            UtilServerGame::prepare_for_setup(game);
        }
        let home = game.home_playing;
        let seq_opponent = inducement_sequence(InducementPhase::BeforeSetup, !home);
        let seq_own = inducement_sequence(InducementPhase::BeforeSetup, home);
        StepOutcome::next()
            .push_seq(seq_opponent)
            .push_seq(seq_own)
            .with_events(events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::model::game::Game;
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    /// Java StepFactory: BB2016 and BB2020 games build `mixed.kickoff.StepInitKickoff`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016_and_bb2020() {
        for rules in [Rules::Bb2016, Rules::Bb2020] {
            let step = crate::step::driver::make_step_for(StepId::InitKickoff, rules);
            assert!(step.type_name().contains("::mixed::kickoff::step_init_kickoff::"), "{rules:?}");
        }
        let step = crate::step::driver::make_step_for(StepId::InitKickoff, Rules::Bb2025);
        assert!(step.type_name().contains("::bb2025::kickoff::step_init_kickoff::"));
    }

    #[test]
    fn start_returns_next_step_and_pushes_two_inducement_sequences() {
        let mut step = StepInitKickoff::new();
        let mut game = make_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 2);
    }

    #[test]
    fn start_game_mode_transitions_to_setup_and_calls_start_half() {
        let mut step = StepInitKickoff::new();
        let mut game = make_game();
        game.team_home.rerolls = 3;
        game.team_away.rerolls = 2;
        game.set_turn_mode(TurnMode::StartGame);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Setup);
        assert_eq!(game.half, 1);
        // start_half sets rerolls from team
        assert_eq!(game.turn_data_home.rerolls, 3);
        assert_eq!(game.turn_data_away.rerolls, 2);
    }

    #[test]
    fn non_start_game_mode_unchanged() {
        let mut step = StepInitKickoff::new();
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Kickoff);
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
    }

    #[test]
    fn set_parameter_returns_false() {
        let mut step = StepInitKickoff::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(false)));
    }
}
