use ffb_model::model::game::Game;
use ffb_model::types::FieldCoordinate;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2016.move.StepTentacles; the hook is the bb2016
/// TentaclesBehaviour (`skill_behaviour/bb2016/tentacles_behaviour.rs`).
///
/// Handles the Tentacles skill check during movement (BB2016).
///
/// When the acting player moves out of a tackle zone containing a player with Tentacles,
/// the Tentacles player may attempt to hold them. The hold is contested on 2d6
/// (each adds their ST): if actor fails to escape, they are pushed back to `coordinateFrom`.
///
/// Init params: GOTO_LABEL_ON_SUCCESS (mandatory), COORDINATE_FROM.
/// The dialog (opponent picks tentacles player) is via `AgentPrompt::PlayerChoice`.
///
/// BB2016 vs BB2020:
/// - `usingTentacles` checked only if actor is dodging or jumping
/// - 2d6 roll: `is_tentacles_escape_successful(roll, defenderST, actorST)`
/// - Re-roll action: "TENTACLES_ESCAPE"
/// - On Tentacles win: publish FEEDING_ALLOWED=false, END_PLAYER_ACTION=true, COORDINATE_FROM=null
///   then GOTO_LABEL(gotoLabelOnSuccess)
pub struct StepTentaclesState {
    /// Java: StepState.goToLabelOnSuccess
    pub goto_label_on_success: String,
    /// Java: StepState.coordinateFrom
    pub coordinate_from: Option<FieldCoordinate>,
    /// Java: StepState.usingTentacles (Boolean tristate)
    pub using_tentacles: Option<bool>,
    /// Java: AbstractStepWithReRoll.reRolledAction
    pub re_rolled_action: Option<String>,
    /// Java: AbstractStepWithReRoll.reRollSource
    pub re_roll_source: Option<String>,
}

impl StepTentaclesState {
    pub fn new(goto_label_on_success: impl Into<String>) -> Self {
        Self {
            goto_label_on_success: goto_label_on_success.into(),
            coordinate_from: None,
            using_tentacles: None,
            re_rolled_action: None,
            re_roll_source: None,
        }
    }
}

impl Default for StepTentaclesState {
    fn default() -> Self { Self::new(String::new()) }
}

/// Java `StepTentacles` (bb2016): holds the state, read and written by the bb2016 TentaclesBehaviour.
pub struct StepTentacles {
    pub state: StepTentaclesState,
}

impl std::ops::Deref for StepTentacles {
    type Target = StepTentaclesState;
    fn deref(&self) -> &StepTentaclesState { &self.state }
}

impl std::ops::DerefMut for StepTentacles {
    fn deref_mut(&mut self) -> &mut StepTentaclesState { &mut self.state }
}

/// What the hooks see: the step's state, and the outcome they decide.
pub struct StepTentaclesHookState {
    pub state: StepTentaclesState,
    pub outcome: Option<StepOutcome>,
}

impl StepTentacles {
    pub fn new(goto_label_on_success: impl Into<String>) -> Self {
        Self { state: StepTentaclesState::new(goto_label_on_success) }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepTentaclesHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::Tentacles, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

impl Default for StepTentacles {
    fn default() -> Self { Self::new(String::new()) }
}

impl Step for StepTentacles {
    fn id(&self) -> StepId { StepId::Tentacles }

    /// Java bb2016 `StepTentacles.toJsonValue` (:116-122) after AbstractStepWithReRoll's keys;
    /// `usingTentacles` is a Java `Boolean` (:139), absent while null.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.state.re_rolled_action.as_deref(),
            self.state.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnSuccess".into(), step_json::label(&self.state.goto_label_on_success));
        obj.insert("coordinateFrom".into(), step_json::coordinate(self.state.coordinate_from));
        if let Some(v) = self.state.using_tentacles {
            obj.insert("usingTentacles".into(), v.into());
        }
    }

    /// Java bb2016 `StepTentacles.initFrom` (:127-...): AbstractStepWithReRoll's keys,
    /// GOTO_LABEL_ON_SUCCESS, COORDINATE_FROM, USING_TENTACLES (Boolean). R5.4c gap: the step
    /// keeps no playerIdSingleUseReRoll (written as null).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.state.re_rolled_action = action;
        self.state.re_roll_source = source;
        self.state.goto_label_on_success = j.label("gotoLabelOnSuccess");
        self.state.coordinate_from = j.coordinate("coordinateFrom");
        self.state.using_tentacles = j.opt_bool("usingTentacles");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java: CLIENT_PLAYER_CHOICE (PlayerChoiceMode.TENTACLES)
            // Java bb2016: usingTentacles = isProvided(playerId); game.setDefenderId(playerId) —
            // unconditional, and unlike BB2020+ no lastDefenderId bookkeeping.
            Action::PlayerChoice { player_id, mode, .. } if mode == "TENTACLES" => {
                self.using_tentacles = Some(player_id.is_some());
                game.defender_id = player_id.clone();
            }
            Action::SelectPlayer {player_id } => {
                self.using_tentacles = Some(!player_id.is_empty());
                game.defender_id = if player_id.is_empty() { None } else { Some(player_id.clone()) };
            }
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnSuccess(v) => { self.goto_label_on_success = v.clone(); true }
            StepParameter::CoordinateFrom(v)     => { self.coordinate_from = *v; true }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2016)
    }

    #[test]
    fn goto_label_on_success_parameter_accepted() {
        let mut step = StepTentacles::new("old");
        assert!(step.set_parameter(&StepParameter::GotoLabelOnSuccess("new".into())));
        assert_eq!(step.goto_label_on_success, "new");
    }

    #[test]
    fn coordinate_from_parameter_accepted() {
        let mut step = StepTentacles::new("label");
        let coord = FieldCoordinate::new(5, 5);
        assert!(step.set_parameter(&StepParameter::CoordinateFrom(Some(coord))));
        assert_eq!(step.coordinate_from, Some(coord));
    }

    #[test]
    fn not_dodging_not_jumping_sets_using_tentacles_false() {
        let mut game = make_game();
        game.acting_player.dodging = false;
        game.acting_player.jumping = false;
        let mut step = StepTentacles::new("label");
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.using_tentacles, Some(false));
    }

    #[test]
    fn dodging_with_no_tentacles_players_sets_false() {
        let mut game = make_game();
        game.acting_player.dodging = true;
        let mut step = StepTentacles::new("label");
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.using_tentacles, Some(false));
    }

    /// Java bb2016 TentaclesBehaviour :51-70: an adjacent opposing Tentacles player makes the
    /// opposing team choose: DialogPlayerChoiceParameter(teamId = the other team, TENTACLES,
    /// players, ST descriptions, 1). The dialog names the choosing coach (FUMBBL 1964986 tape
    /// command 84).
    #[test]
    fn the_tentacles_choice_dialog_goes_to_the_opposing_team() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::enums::{PlayerState, PS_STANDING, SkillId};
        let mut game = make_game();
        game.team_away.players.push(ffb_model::model::player::Player {
            id: "runner".into(), name: "runner".into(), nr: 1, position_id: "p".into(),
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8, ..Default::default()
        });
        let mut tentacler = ffb_model::model::player::Player {
            id: "tent".into(), name: "tent".into(), nr: 2, position_id: "p".into(),
            movement: 6, strength: 4, agility: 3, passing: 4, armour: 8, ..Default::default()
        };
        tentacler.add_skill(SkillId::Tentacles);
        game.team_home.players.push(tentacler);
        game.home_playing = false;
        game.field_model.set_player_coordinate("runner", FieldCoordinate::new(5, 6));
        game.field_model.set_player_state("runner", PlayerState::new(PS_STANDING));
        game.field_model.set_player_coordinate("tent", FieldCoordinate::new(4, 5));
        game.field_model.set_player_state("tent", PlayerState::new(PS_STANDING));
        game.acting_player.player_id = Some("runner".into());
        game.acting_player.strength = 3;
        game.acting_player.dodging = true;
        let mut step = StepTentacles::new("label");
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        match game.dialog_parameter.as_ref() {
            Some(DialogParameter::PlayerChoice(p)) => {
                assert_eq!(p.team_id.as_deref(), Some(game.team_home.id.as_str()));
                assert_eq!(p.player_ids, vec!["tent".to_string()]);
                assert_eq!(p.descriptions, vec!["(1 ST advantage)".to_string()]);
                assert_eq!(p.max_selects, 1);
            }
            other => panic!("expected the Tentacles player choice, got {other:?}"),
        }
    }

    #[test]
    fn using_tentacles_false_returns_next_step() {
        let mut game = make_game();
        let mut step = StepTentacles::new("label");
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.using_tentacles = Some(false);
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn select_player_sets_using_tentacles_true() {
        let mut game = make_game();
        let mut step = StepTentacles::new("label");
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.handle_command(
            &Action::SelectPlayer {player_id: "tentpid".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(game.defender_id.as_deref(), Some("tentpid"));
    }

    #[test]
    fn select_empty_player_declines_tentacles() {
        let mut game = make_game();
        let mut step = StepTentacles::new("label");
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.handle_command(
            &Action::SelectPlayer {player_id: "".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(step.using_tentacles, Some(false));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn decline_reroll_clears_source() {
        let mut game = make_game();
        let mut step = StepTentacles::new("label");
        step.re_rolled_action = Some("TENTACLES_ESCAPE".into());
        step.re_roll_source = Some("TRR".into());
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert!(step.re_roll_source.is_none());
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepTentacles::new("label");
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn using_tentacles_with_defender_adds_shadowing_roll_report() {
        // Java: TentaclesBehaviour.handleExecuteStepHook always calls
        // getResult().addReport(new ReportTentaclesShadowingRoll(...)) whenever rollTentacles is
        // true (i.e. whenever a dice roll actually happens), regardless of success/failure.
        // Previously the Rust translation never added this report at all.
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        use ffb_model::report::report_id::ReportId;
        use std::collections::HashSet;

        let mut game = make_game();
        game.team_away.players.push(Player {
            id: "defender1".into(), name: "Defender".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 4, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: HashSet::new(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("defender1", FieldCoordinate::new(6, 5));
        game.defender_id = Some("defender1".into());

        let mut step = StepTentacles::new("label");
        step.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.using_tentacles = Some(true);
        step.start(&mut game, &mut GameRng::new(0));

        assert!(
            game.report_list.has_report(ReportId::TENTACLES_SHADOWING_ROLL),
            "TENTACLES_SHADOWING_ROLL report should be added whenever the escape dice are rolled"
        );
    }

    #[test]
    fn no_coordinate_from_sets_tentacles_false() {
        let mut game = make_game();
        game.acting_player.dodging = true;
        let mut step = StepTentacles::new("label");
        // No coordinate_from → using_tentacles = false
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.using_tentacles, Some(false));
    }
}
