use ffb_model::enums::TurnMode;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::mechanic::mixed::setup_mechanic::SetupMechanic;
use crate::mechanic::setup_mechanic::SetupMechanic as SetupMechanicTrait;
use crate::step::framework::{Step, StepOutcome, SequenceStep};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::bb2016::Select;
use crate::step::generator::bb2016::select::SelectParams;
use crate::util::util_server_game::UtilServerGame;
use crate::util::util_server_timer::{now_millis, UtilServerTimer};

/// Executes the Charge/Blitz! kickoff result turn (BB2016).
///
/// Two-entry state machine driven by TurnMode:
///  - Entry 1 (non-BLITZ): pin players, set TurnMode=BLITZ, push self + Select onto stack.
///  - Entry 2 (BLITZ): if fEndTurn → set TurnMode=KICKOFF; NEXT_STEP.
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2016.StepBlitzTurn`.
pub struct StepBlitzTurn {
    /// Java: fEndTurn
    pub end_turn: bool,
}

impl StepBlitzTurn {
    pub fn new() -> Self { Self { end_turn: false } }
}

impl Default for StepBlitzTurn {
    fn default() -> Self { Self::new() }
}

impl Step for StepBlitzTurn {
    fn id(&self) -> StepId { StepId::BlitzTurn }

    /// Java bb2016 `StepBlitzTurn.toJsonValue` (:122-126).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("endTurn".into(), self.end_turn.into());
    }

    /// Java bb2016 `StepBlitzTurn.initFrom` (:129-134): END_TURN.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        self.end_turn = crate::step::step_json::JsonIn(obj).bool("endTurn");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            _ => false,
        }
    }

    // Java: setParameter consume()s END_TURN, guarded by `game.getTurnMode() == BLITZ`.
    // consumes_parameter has no game access; END_TURN is only ever published while this
    // step is stack-resident during the blitz sub-turn (mode IS Blitz then — the step
    // re-pushes itself under the Select sequence after setting TurnMode::Blitz), so the
    // guard is always satisfied when it matters.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param, StepParameter::EndTurn(_))
    }
}

impl StepBlitzTurn {
    fn execute_step(&self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        if game.turn_mode == TurnMode::Blitz {
            // Second entry: blitz turn is over.
            if self.end_turn {
                game.set_turn_mode(TurnMode::Kickoff);
            }
            StepOutcome::next()
        } else {
            // First entry, in Java's order:
            //     game.setTurnMode(TurnMode.BLITZ);
            //     mechanic.pinPlayersInTacklezones(getGameState(), blitzingTeam);
            //     (turn timer) game.startTurn();
            //     UtilServerGame.updatePlayerStateDependentProperties(this);
            //     pushCurrentStepOnStack(); Select.pushSequence(gameState, true)
            game.set_turn_mode(TurnMode::Blitz);
            let blitzing_team_id = if game.home_playing {
                game.team_home.id.clone()
            } else {
                game.team_away.id.clone()
            };
            // the two-argument overload: pinBallAndChain = false (bb2025's class passes true)
            SetupMechanic::new().pin_players_in_tacklezones(game, &blitzing_team_id);
            // Java bb2016/StepBlitzTurn:99-104.
            let current_time_millis = now_millis();
            if game.is_turn_time_enabled() {
                UtilServerTimer::stop_turn_timer(game, current_time_millis);
                game.turn_time = 0;
                UtilServerTimer::start_turn_timer(game, current_time_millis);
            }
            game.start_turn();
            UtilServerGame::update_player_state_dependent_properties(game);

            // Push order: self first (bottom), Select on top (runs first).
            // Java :108 `pushCurrentStepOnStack()` re-pushes this step WITH its label (the
            // kick-off's BLITZ_TURN); unlabelled, the step-stack digest differed in every played
            // bb2016 Blitz! turn (R3.3c, orc seed 1001250).
            let self_seq = vec![SequenceStep::labelled(
                StepId::BlitzTurn, crate::step::generator::sequence::labels::BLITZ_TURN, Vec::new())];
            let select_seq = Select::build_sequence(&SelectParams { update_persistence: true });
            StepOutcome::next()
                .push_seq(self_seq)
                .push_seq(select_seq)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java bb2016 StepBlitzTurn.initFrom (:129-134) reads back what toJsonValue (:122-126) writes.
    #[test]
    fn json_round_trip_restores_end_turn() {
        let rules = ffb_model::enums::Rules::Bb2016;
        let mut step = StepBlitzTurn::new();
        step.end_turn = true;
        let mut a = serde_json::Map::new();
        step.json_fields(rules, &mut a);
        let mut back = StepBlitzTurn::new();
        back.init_json_fields(rules, &a);
        let mut b = serde_json::Map::new();
        back.json_fields(rules, &mut b);
        assert_eq!(a, b);
        assert!(back.end_turn);
    }
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    #[test]
    fn first_entry_sets_blitz_mode() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Kickoff);
        let mut step = StepBlitzTurn::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Blitz);
    }

    /// Java bb2016/StepBlitzTurn:93-104: in a started game the Blitz! turn gets a fresh turn
    /// clock (turn time 0, timer running).
    #[test]
    fn first_entry_restarts_the_turn_timer() {
        let mut game = make_game();
        game.started = Some(ffb_model::util::java_json::format_date_millis(0));
        game.set_turn_mode(TurnMode::Kickoff);
        game.turn_time = 5_000;
        StepBlitzTurn::new().start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_time, 0);
        assert!(game.turn_time_started > 0);
    }

    #[test]
    fn first_entry_pushes_self_and_select_sequence() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Kickoff);
        let mut step = StepBlitzTurn::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 2);
        assert_eq!(out.pushes[0][0].step_id, StepId::BlitzTurn);
        // Java :108 pushCurrentStepOnStack keeps the kick-off's BLITZ_TURN label.
        assert_eq!(out.pushes[0][0].label.as_deref(), Some(crate::step::generator::sequence::labels::BLITZ_TURN));
        assert_eq!(out.pushes[1][0].step_id, StepId::InitSelecting);
    }

    #[test]
    fn second_entry_end_turn_sets_kickoff_mode() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Blitz);
        let mut step = StepBlitzTurn::new();
        step.end_turn = true;
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
    }

    #[test]
    fn second_entry_no_end_turn_stays_in_blitz() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Blitz);
        let mut step = StepBlitzTurn::new();
        step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Blitz);
    }

    #[test]
    fn always_returns_next_step() {
        let mut game = make_game();
        let mut step = StepBlitzTurn::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_end_turn_accepted() {
        let mut step = StepBlitzTurn::new();
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(step.end_turn);
    }

    /// Java bb2016 `mechanic.pinPlayersInTacklezones(gameState, blitzingTeam)`: the overload
    /// without `pinBallAndChain`, so an unmarked Ball and Chain player stays active (bb2025's
    /// class passes `true` and pins him wherever he stands).
    #[test]
    fn an_unmarked_ball_and_chain_player_stays_active() {
        use ffb_model::enums::{PlayerState, SkillId, PS_STANDING};
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.home_playing = true;
        game.team_home.players.push(Player {
            id: "fanatic".into(), name: "fanatic".into(), nr: 1,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::BallAndChain, value: None }],
            ..Default::default()
        });
        game.team_home.players.push(Player { id: "line".into(), name: "line".into(), nr: 2, ..Default::default() });
        game.team_away.players.push(Player { id: "opp".into(), name: "opp".into(), nr: 1, ..Default::default() });
        let standing = PlayerState::new(PS_STANDING).change_active(true);
        game.field_model.set_player_coordinate("fanatic", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("fanatic", standing);
        game.field_model.set_player_coordinate("line", FieldCoordinate::new(12, 7));
        game.field_model.set_player_state("line", standing);
        game.field_model.set_player_coordinate("opp", FieldCoordinate::new(13, 6));
        game.field_model.set_player_state("opp", standing);
        StepBlitzTurn::new().start(&mut game, &mut GameRng::new(0));
        assert!(!game.field_model.player_state("line").unwrap().is_active(), "a marked player is pinned");
        assert!(game.field_model.player_state("fanatic").unwrap().is_active());
    }

    #[test]
    fn set_parameter_unknown_returns_false() {
        let mut step = StepBlitzTurn::new();
        assert!(!step.set_parameter(&StepParameter::HomeTeam(true)));
    }
}
