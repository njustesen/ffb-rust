/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2016.block.StepBlockBallAndChain`.
///
/// Handles the Ball and Chain skill in a block sequence.  If the acting player has the
/// `movesRandomly` property (Ball and Chain), and the old defender state is prone/stunned,
/// the defender is set to FALLING and a pushback is initiated.  Otherwise, NEXT_STEP.
///
/// Init parameter: `GOTO_LABEL_ON_PUSHBACK` (mandatory).
/// Expects `OLD_DEFENDER_STATE` from a preceding step.
use ffb_model::enums::{PlayerState, PS_FALLING};
use ffb_model::model::game::Game;
use ffb_model::model::property::named_properties::NamedProperties;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::action::block::util_block_sequence::init_pushback;

/// Java: `StepBlockBallAndChain` (bb2016/block).
pub struct StepBlockBallAndChain {
    /// Java: `fGotoLabelOnPushback` — init parameter (mandatory).
    goto_label_on_pushback: String,
    /// Java: `fOldDefenderState`
    old_defender_state: Option<PlayerState>,
}

impl StepBlockBallAndChain {
    pub fn new() -> Self {
        Self { goto_label_on_pushback: String::new(), old_defender_state: None }
    }

    fn execute_step(&self, game: &mut Game) -> StepOutcome {
        let attacker_has_property = game.acting_player.player_id.as_deref()
            .and_then(|id| game.player(id))
            .map(|p| p.has_skill_property(NamedProperties::MOVES_RANDOMLY))
            .unwrap_or(false);

        let old_prone_or_stunned = self.old_defender_state
            .map(|s| s.is_prone_or_stunned())
            .unwrap_or(false);

        if attacker_has_property && self.old_defender_state.is_some() && old_prone_or_stunned {
            // Java: publishParameters(UtilBlockSequence.initPushback(this));
            //       setPlayerState(defender, fOldDefenderState.changeBase(PlayerState.FALLING));
            let pushback_params = init_pushback(game);
            if let (Some(defender_id), Some(old)) = (game.defender_id.clone(), self.old_defender_state) {
                game.field_model.set_player_state(&defender_id, old.change_base(PS_FALLING));
            }
            let mut outcome = StepOutcome::goto(&self.goto_label_on_pushback);
            outcome.published.extend(pushback_params);
            outcome
        } else {
            StepOutcome::next()
        }
    }
}

impl Default for StepBlockBallAndChain {
    fn default() -> Self { Self::new() }
}

impl Step for StepBlockBallAndChain {
    fn id(&self) -> StepId { StepId::BlockBallAndChain }

    /// Java bb2016 `StepBlockBallAndChain.toJsonValue` (:100-105).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        obj.insert("gotoLabelOnPushback".into(), step_json::label(&self.goto_label_on_pushback));
        obj.insert("oldDefenderState".into(), step_json::player_state(self.old_defender_state));
    }

    /// Java bb2016 `StepBlockBallAndChain.initFrom` (:108-...): GOTO_LABEL_ON_PUSHBACK,
    /// OLD_DEFENDER_STATE.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_pushback = j.label("gotoLabelOnPushback");
        self.old_defender_state = j.player_state("oldDefenderState");
    }

    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnPushback(s) => { self.goto_label_on_pushback = s.clone(); true }
            StepParameter::OldDefenderState(s)    => { self.old_defender_state = Some(*s); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, PS_PRONE, PS_STANDING};
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    #[test]
    fn no_property_returns_next() {
        // has_skill_property stub always returns false → next step
        let mut step = StepBlockBallAndChain::new();
        step.set_parameter(&StepParameter::GotoLabelOnPushback("push".into()));
        step.set_parameter(&StepParameter::OldDefenderState(PlayerState::new(PS_PRONE)));
        let mut game = make_game();
        game.acting_player.player_id = None;
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::NextStep));
    }

    #[test]
    fn no_old_defender_state_returns_next() {
        let mut step = StepBlockBallAndChain::new();
        step.set_parameter(&StepParameter::GotoLabelOnPushback("push".into()));
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::NextStep));
    }

    #[test]
    fn old_state_standing_returns_next() {
        let mut step = StepBlockBallAndChain::new();
        step.set_parameter(&StepParameter::GotoLabelOnPushback("push".into()));
        step.set_parameter(&StepParameter::OldDefenderState(PlayerState::new(PS_STANDING)));
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let outcome = step.start(&mut game, &mut rng);
        assert!(matches!(outcome.action, StepAction::NextStep));
    }

    /// Java StepFactory: a BB2016 game builds `bb2016.block.StepBlockBallAndChain`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::BlockBallAndChain, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::block::step_block_ball_and_chain::"));
    }

    fn ball_and_chain_game() -> Game {
        use ffb_model::enums::SkillId;
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.team_home.players.push(ffb_model::model::player::Player {
            id: "att".into(), name: "att".into(), nr: 1, position_id: "pos".into(),
            starting_skills: vec![SkillWithValue { skill_id: SkillId::BallAndChain, value: None }],
            ..Default::default()
        });
        game.team_away.players.push(ffb_model::model::player::Player {
            id: "def".into(), name: "def".into(), nr: 1, position_id: "pos".into(),
            ..Default::default()
        });
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 4));
        game.field_model.set_player_state("att", PlayerState::new(PS_STANDING));
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("def", PlayerState::new(PS_PRONE));
        game.acting_player.player_id = Some("att".into());
        game.defender_id = Some("def".into());
        game
    }

    /// Java bb2016: a Ball and Chain player hitting a prone / stunned defender starts a pushback
    /// and the defender is FALLING (the mixed class: HIT_ON_GROUND).
    #[test]
    fn a_prone_defender_is_set_falling_and_pushed() {
        let mut step = StepBlockBallAndChain::new();
        step.set_parameter(&StepParameter::GotoLabelOnPushback("push".into()));
        step.set_parameter(&StepParameter::OldDefenderState(PlayerState::new(PS_PRONE)));
        let mut game = ball_and_chain_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("push"));
        assert_eq!(game.field_model.player_state("def").unwrap().base(), PS_FALLING);
        assert!(!out.published.is_empty(), "initPushback's parameters are published");
    }

    /// Java bb2016 has no END_TURN case: the mixed class's "endTurn" branch (the attacker
    /// falls) does not exist here.
    #[test]
    fn end_turn_is_not_taken() {
        let mut step = StepBlockBallAndChain::new();
        step.set_parameter(&StepParameter::GotoLabelOnPushback("push".into()));
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
        step.set_parameter(&StepParameter::OldDefenderState(PlayerState::new(PS_STANDING)));
        let mut game = ball_and_chain_game();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.field_model.player_state("att").unwrap().base(), PS_STANDING);
    }

    #[test]
    fn set_parameter_stores_label() {
        let mut step = StepBlockBallAndChain::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnPushback("lbl".into())));
        assert_eq!(step.goto_label_on_pushback, "lbl");
    }

    #[test]
    fn set_parameter_old_defender_state() {
        let mut step = StepBlockBallAndChain::new();
        let state = PlayerState::new(PS_PRONE);
        assert!(step.set_parameter(&StepParameter::OldDefenderState(state)));
        assert_eq!(step.old_defender_state, Some(state));
    }

    #[test]
    fn init_pushback_clears_squares_and_returns_params() {
        use ffb_model::types::PushbackSquare;
        use ffb_model::enums::Direction;
        let mut game = make_game();
        game.field_model.pushback_squares.push(PushbackSquare::new(FieldCoordinate::new(1, 1), Direction::North, false));
        game.acting_player.player_id = Some("att".into());
        game.field_model.set_player_coordinate("att", FieldCoordinate::new(5, 4));
        game.defender_id = Some("def".into());
        game.field_model.set_player_coordinate("def", FieldCoordinate::new(5, 5));
        let params = init_pushback(&mut game);
        assert!(game.field_model.pushback_squares.is_empty());
        assert!(!params.is_empty());
    }
}
