use ffb_model::enums::{InducementPhase, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::step::util_server_steps::check_touchdown;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{SequenceStep, StepId, StepParameter};
use crate::step::generator::bb2025::Select;
// Java: Type.EndTurn in a BB2016 game is generator.mixed.EndTurn -- the single END_TURN step.
use crate::step::generator::mixed::EndTurn;
use crate::step::generator::bb2025::select::SelectParams;
use crate::step::generator::common::Inducement;
use crate::step::generator::common::inducement::InducementParams;

/// Final step in the inducement sequence. Consumes HomeTeam/InducementPhase/EndInducementPhase/EndTurn.
/// Routes to EndTurn, Select, or back to Inducement sequence depending on phase and flags.
/// 1:1 translation of com.fumbbl.ffb.server.step.bb2016.StepEndInducement, with the
/// (R4.2: this file was rebuilt from the port of `com.fumbbl.ffb.server.step.bb2025.inducements.StepEndInducement` with its
/// edition gates resolved for BB2016; docs/FINISH_BACKLOG.md says which twins were then read against Java.)
/// BB2016 `StepCheckStalling` push edition-gated in (this step still serves BB2016 and BB2025;
/// a BB2020 game builds `step/bb2020/inducements/step_end_inducement.rs`).
pub struct StepEndInducement {
    pub end_inducement_phase: bool,
    pub end_turn: bool,
    pub home_team: bool,
    pub check_forgo: bool,
    pub inducement_phase: Option<InducementPhase>,
}

impl StepEndInducement {
    pub fn new(check_forgo: bool) -> Self {
        Self {
            end_inducement_phase: false,
            end_turn: false,
            home_team: false,
            check_forgo,
            inducement_phase: None,
        }
    }
}

impl Default for StepEndInducement {
    fn default() -> Self { Self::new(false) }
}

impl Step for StepEndInducement {
    fn id(&self) -> StepId { StepId::EndInducement }

    /// Java `bb2016.StepEndInducement.toJsonValue` (:116-123): INDUCEMENT_PHASE (its name),
    /// HOME_TEAM, END_TURN, END_INDUCEMENT_PHASE. bb2016 has no CHECK_FORGO key (`check_forgo`
    /// is not written).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("inducementPhase".into(), self.inducement_phase.map(|p| p.name()).into());
        obj.insert("homeTeam".into(), self.home_team.into());
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("endInducementPhase".into(), self.end_inducement_phase.into());
    }

    /// Java `initFrom` (:126-134), the same keys.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.inducement_phase = j.opt_str("inducementPhase").and_then(|p| InducementPhase::from_name(&p));
        self.home_team = j.bool("homeTeam");
        self.end_turn = j.bool("endTurn");
        self.end_inducement_phase = j.bool("endInducementPhase");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, _action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::HomeTeam(v) => { self.home_team = *v; true }
            StepParameter::InducementPhase(v) => { self.inducement_phase = Some(*v); true }
            StepParameter::EndInducementPhase(v) => { self.end_inducement_phase = *v; true }
            StepParameter::EndTurn(v) => { self.end_turn = *v; true }
            StepParameter::CheckForgo(v) => { self.check_forgo = *v; true }
            _ => false,
        }
    }

    // Java: setParameter consume()s these keys — publish delivery stops here, so one
    // inducement window's leaveStep() publishes never clobber the other pending window.
    fn consumes_parameter(&self, param: &StepParameter) -> bool {
        matches!(param,
            StepParameter::HomeTeam(_) | StepParameter::InducementPhase(_)
            | StepParameter::EndInducementPhase(_) | StepParameter::EndTurn(_))
    }
}

impl StepEndInducement {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
        let phase = match self.inducement_phase {
            Some(p) => p,
            None => return StepOutcome::next(),
        };

        // Java: fEndTurn |= UtilServerSteps.checkTouchdown(getGameState())
        self.end_turn |= check_touchdown(game);

        // bb2016's StepEndInducement never touches the turn mode (the later editions set it to
        // REGULAR here).

        let end_turn_seq = EndTurn::build_sequence();

        if self.end_turn {
            return StepOutcome::next().push_seq(end_turn_seq);
        }

        if self.end_inducement_phase {
            match phase {
                // Java bb2016: `case END_OF_OWN_TURN: endTurnGenerator.pushSequence(endTurnParams)`.
                // There is no END_OF_OPPONENT_TURN phase in this edition and no hand-back of
                // homePlaying: StepEndTurn flips the playing team itself.
                InducementPhase::EndOfOwnTurn => {
                    return StepOutcome::next().push_seq(end_turn_seq);
                }
                InducementPhase::StartOfOwnTurn => {
                    let seq = Select::build_sequence(&SelectParams { update_persistence: true, is_blitz_move: false, rules: game.rules, ..Default::default() });
                    // Java BB2016 (`bb2016/StepEndInducement:100-102`) and BB2020
                    // (`bb2020/inducements/StepEndInducement:113-115`) push the Select sequence and
                    // then `new StepCheckStalling(gameState)` on top of it, so the stalling check
                    // runs BEFORE Select. BB2025
                    // (`bb2025/inducements/StepEndInducement:124-126`) pushes Select only.
                    //
                    // This is the second of only two CHECK_STALLING push sites, and the one that
                    // matters: it constructs the step with no parameters, so `ignore_acted_flag`
                    // keeps its default `true` and `perform_check` does not require the acting
                    // player to have acted. The other site
                    // (`generator/bb2025/end_player_action.rs`, Java
                    // `generator/bb2020/EndPlayerAction:33`) passes `IGNORE_ACTED_FLAG = false`.
                    let check_stalling_seq = vec![SequenceStep::new(StepId::CheckStalling)];
                    return StepOutcome::next().push_seq(seq).push_seq(check_stalling_seq);
                }
                _ => {}
            }
        } else {
            // Java: push another Inducement sequence (re-enter for remaining inducements)
            let seq = Inducement::build_sequence(&InducementParams {
                inducement_phase: phase,
                home_team: self.home_team,
                check_forgo: false,
            });
            return StepOutcome::next().push_seq(seq);
        }

        StepOutcome::next()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepId};
    use ffb_model::enums::{Rules, InducementPhase, TurnMode};

    /// Java bb2016 StepEndInducement.toJsonValue :116-123, initFrom :126-134.
    #[test]
    fn json_round_trip() {
        let mut step = StepEndInducement::new(false);
        step.inducement_phase = Some(InducementPhase::EndOfOwnTurn);
        step.home_team = true;
        step.end_turn = true;
        step.end_inducement_phase = true;
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2016, &mut obj);
        assert_eq!(obj["inducementPhase"], serde_json::json!(InducementPhase::EndOfOwnTurn.name()));
        assert_eq!(obj["homeTeam"], serde_json::json!(true));
        assert_eq!(obj["endTurn"], serde_json::json!(true));
        assert_eq!(obj["endInducementPhase"], serde_json::json!(true));
        assert!(!obj.contains_key("checkForgo"));
        let mut back = StepEndInducement::new(false);
        back.init_json_fields(Rules::Bb2016, &obj);
        assert_eq!(back.inducement_phase, Some(InducementPhase::EndOfOwnTurn));
        assert!(back.home_team && back.end_turn && back.end_inducement_phase);
    }

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2016)
    }

    /// Java StepFactory: a BB2016 game builds `bb2016.StepEndInducement`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::EndInducement, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::step_end_inducement::"));
    }

    /// Java bb2016 StepEndInducement: a finished END_OF_OWN_TURN window pushes the EndTurn
    /// sequence, leaves the playing team alone (StepEndTurn flips it) and never touches the
    /// turn mode.
    #[test]
    fn a_finished_end_of_own_turn_window_pushes_end_turn_and_changes_nothing_else() {
        let mut game = make_game();
        game.set_turn_mode(TurnMode::Blitz);
        game.home_playing = true;
        let mut step = StepEndInducement::new(false);
        step.inducement_phase = Some(InducementPhase::EndOfOwnTurn);
        step.end_inducement_phase = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert!(out.pushes[0].iter().any(|s| s.step_id == StepId::EndTurn));
        assert!(game.home_playing, "the playing team is not handed over here");
        assert_eq!(game.turn_mode, TurnMode::Blitz, "bb2016 leaves the turn mode");
    }

    /// Java bb2016 StepEndInducement START_OF_OWN_TURN: the Select sequence, then
    /// `new StepCheckStalling` on top of it.
    #[test]
    fn a_finished_start_of_own_turn_window_pushes_select_under_check_stalling() {
        let mut game = make_game();
        let mut step = StepEndInducement::new(false);
        step.inducement_phase = Some(InducementPhase::StartOfOwnTurn);
        step.end_inducement_phase = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 2);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitSelecting);
        assert_eq!(out.pushes[1][0].step_id, StepId::CheckStalling);
    }

    #[test]
    fn no_phase_returns_next_immediately() {
        let mut game = make_game();
        let mut step = StepEndInducement::new(false);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(out.pushes.is_empty());
    }

    #[test]
    fn end_turn_pushes_end_turn_sequence() {
        let mut game = make_game();
        let mut step = StepEndInducement::new(false);
        step.inducement_phase = Some(InducementPhase::EndOfOwnTurn);
        step.end_turn = true;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        // Java generator.mixed.EndTurn (BB2016 + BB2020): the single END_TURN step.
        assert_eq!(out.pushes[0].len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::EndTurn);
    }

    #[test]
    fn no_end_phase_pushes_inducement_sequence() {
        let mut game = make_game();
        let mut step = StepEndInducement::new(false);
        step.inducement_phase = Some(InducementPhase::BeforeSetup);
        step.end_inducement_phase = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 1);
        assert_eq!(out.pushes[0][0].step_id, StepId::InitInducement);
    }

    #[test]
    fn set_parameter_home_team_accepted() {
        let mut step = StepEndInducement::new(false);
        assert!(step.set_parameter(&StepParameter::HomeTeam(true)));
        assert!(step.home_team);
    }

    #[test]
    fn set_parameter_inducement_phase_accepted() {
        let mut step = StepEndInducement::new(false);
        assert!(step.set_parameter(&StepParameter::InducementPhase(InducementPhase::BeforeSetup)));
        assert_eq!(step.inducement_phase, Some(InducementPhase::BeforeSetup));
    }

    #[test]
    fn set_parameter_check_forgo_accepted() {
        let mut step = StepEndInducement::new(false);
        assert!(step.set_parameter(&StepParameter::CheckForgo(true)));
        assert!(step.check_forgo);
    }
}
