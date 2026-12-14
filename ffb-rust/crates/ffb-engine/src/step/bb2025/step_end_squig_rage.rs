/// 1:1 translation of upstream `com.fumbbl.ffb.server.step.bb2025.StepEndSquigRage` (after 3.2.0;
/// §U1.5 SQUIG_RAGE, d97d0232f, unchanged at head): the last step of the squig rage sequence.
/// A turnover leaves for the failure label; otherwise the player now awaits an action declaration.
use ffb_model::enums::{PlayerAction, Rules};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepId, StepOutcome, StepParameter};

pub struct StepEndSquigRage {
    /// Java `goToLabelOnFailure` (init only).
    pub goto_label_on_failure: Option<String>,
    /// Java `endTurn`.
    pub end_turn: bool,
}

impl StepEndSquigRage {
    pub fn new() -> Self { Self { goto_label_on_failure: None, end_turn: false } }
}

impl Default for StepEndSquigRage {
    fn default() -> Self { Self::new() }
}

impl Step for StepEndSquigRage {
    fn id(&self) -> StepId { StepId::EndSquigRage }

    /// Java `init` (:44-56) reads GOTO_LABEL_ON_FAILURE; everything else goes to `setParameter`.
    fn init_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(l) => { self.goto_label_on_failure = Some(l.clone()); true }
            other => self.set_parameter(other),
        }
    }

    /// Java `setParameter` (:59-65): END_TURN, accepted without `consume()`.
    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            _ => false,
        }
    }

    /// Java `start` (:68-80).
    fn start(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        if self.end_turn {
            return StepOutcome::goto(self.goto_label_on_failure.as_deref().unwrap_or_default());
        }
        // only now the player is offered to declare an action, intermediate states of the
        // sequence must not do so
        if game.acting_player.player_action == Some(PlayerAction::SquigRage) {
            game.acting_player.set_awaiting_action_declaration(true);
        }
        StepOutcome::next()
    }

    fn handle_command(&mut self, _action: &Action, _game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        StepOutcome::cont()
    }

    /// Java `toJsonValue` (:83-88).
    fn json_fields(&self, _rules: Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::opt_label(self.goto_label_on_failure.as_deref()));
        obj.insert("endTurn".into(), self.end_turn.into());
    }

    /// Java `initFrom` (:91-97).
    fn init_json_fields(&mut self, _rules: Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_failure = j.opt_label("gotoLabelOnFailure");
        self.end_turn = j.bool("endTurn");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};

    fn game() -> Game {
        let mut g = Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025);
        g.acting_player.player_id = Some("h1".into());
        g
    }

    /// StepEndSquigRage :70-71: END_TURN leaves for the failure label.
    #[test]
    fn end_turn_goes_to_the_failure_label() {
        let mut g = game();
        g.acting_player.player_action = Some(PlayerAction::SquigRage);
        let mut step = StepEndSquigRage::new();
        assert!(step.init_parameter(&StepParameter::GotoLabelOnFailure("END_SELECTING".into())));
        assert!(step.set_parameter(&StepParameter::EndTurn(true)));
        assert!(!step.consumes_parameter(&StepParameter::EndTurn(true)));
        let out = step.start(&mut g, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert!(!g.acting_player.is_awaiting_action_declaration());
    }

    /// StepEndSquigRage :74-78: still on SQUIG_RAGE, the player awaits a declaration; after the
    /// rage turned the action into a BLOCK he does not.
    #[test]
    fn awaits_a_declaration_only_on_squig_rage() {
        let mut g = game();
        g.acting_player.player_action = Some(PlayerAction::SquigRage);
        let mut step = StepEndSquigRage::new();
        step.init_parameter(&StepParameter::GotoLabelOnFailure("END_SELECTING".into()));
        assert_eq!(step.start(&mut g, &mut GameRng::new(0)).action, StepAction::NextStep);
        assert!(g.acting_player.is_awaiting_action_declaration());

        let mut g = game();
        g.acting_player.player_action = Some(PlayerAction::Block);
        assert_eq!(step.start(&mut g, &mut GameRng::new(0)).action, StepAction::NextStep);
        assert!(!g.acting_player.is_awaiting_action_declaration());
    }

    /// StepEndSquigRage :83-97: `initFrom` reads back what `toJsonValue` writes.
    #[test]
    fn json_round_trip() {
        let mut step = StepEndSquigRage::new();
        step.goto_label_on_failure = Some("END_SELECTING".into());
        step.end_turn = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["gotoLabelOnFailure"], "endSelecting");
        let mut back = StepEndSquigRage::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!(back.goto_label_on_failure.as_deref(), Some("END_SELECTING"));
        assert!(back.end_turn);
    }
}
