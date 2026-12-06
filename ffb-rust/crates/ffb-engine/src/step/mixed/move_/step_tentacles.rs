/// 1:1 translation of `com.fumbbl.ffb.server.step.mixed.move.StepTentacles` (BB2020 + BB2025).
///
/// The step holds the state and calls the skill hooks; the check is the edition's
/// TentaclesBehaviour (`skill_behaviour::bb2025::tentacles_behaviour`,
/// `skill_behaviour::bb2020::tentacles_behaviour`).
///
/// Init parameters (mandatory): GOTO_LABEL_ON_SUCCESS (never read by the behaviours, kept 1:1).
/// Incoming parameters: COORDINATE_FROM. Incoming command: CLIENT_PLAYER_CHOICE (TENTACLES).
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::skill_behaviour::dispatch;
use crate::step::abstract_step_with_re_roll::ReRollState;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepTentacles.StepState` — all step-local state collected in one place.
#[derive(Debug, Default)]
pub struct StepTentaclesState {
    /// Java: `state.goToLabelOnSuccess`
    pub go_to_label_on_success: String,
    /// Java: `state.coordinateFrom`
    pub coordinate_from: Option<ffb_model::types::FieldCoordinate>,
    /// Java: `state.usingTentacles` — `None` = not yet decided.
    pub using_tentacles: Option<bool>,
}

/// What the hooks read and write: the step's state and its re-roll fields (Java passes the step
/// and its StepState), and the outcome the hook decided.
#[derive(Debug, Default)]
pub struct StepTentaclesHookState {
    pub state: StepTentaclesState,
    pub re_roll_state: ReRollState,
    pub outcome: Option<StepOutcome>,
}

/// Java: `StepTentacles` (mixed/move, BB2020 + BB2025).
/// Extends AbstractStepWithReRoll.
#[derive(Debug, Default)]
pub struct StepTentacles {
    pub state: StepTentaclesState,
    /// Re-roll tracking (AbstractStepWithReRoll).
    pub re_roll_state: ReRollState,
}

impl StepTentacles {
    pub fn new() -> Self { Self::default() }

    /// Java: `getGameState().executeStepHooks(this, state)`; the edition's TentaclesBehaviour.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepTentaclesHookState {
            state: std::mem::take(&mut self.state),
            re_roll_state: std::mem::take(&mut self.re_roll_state),
            outcome: None,
        };
        dispatch::execute_step_hooks(game, rng, StepId::Tentacles, &mut hs);
        self.state = hs.state;
        self.re_roll_state = hs.re_roll_state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

impl Step for StepTentacles {
    fn id(&self) -> StepId { StepId::Tentacles }

    /// Java `toJsonValue` (:130-136) after AbstractStepWithReRoll's keys: GOTO_LABEL_ON_SUCCESS,
    /// COORDINATE_FROM, USING_TENTACLES (Boolean, absent while null).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        use crate::step::step_json;
        self.re_roll_state.json_fields(obj);
        obj.insert("gotoLabelOnSuccess".into(), step_json::label(&self.state.go_to_label_on_success));
        obj.insert("coordinateFrom".into(), step_json::coordinate(self.state.coordinate_from));
        if let Some(v) = self.state.using_tentacles {
            obj.insert("usingTentacles".into(), v.into());
        }
    }

    /// Java `initFrom`: AbstractStepWithReRoll's keys, GOTO_LABEL_ON_SUCCESS, COORDINATE_FROM,
    /// USING_TENTACLES.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.re_roll_state.init_json(obj);
        self.state.go_to_label_on_success = j.label("gotoLabelOnSuccess");
        self.state.coordinate_from = j.coordinate("coordinateFrom");
        self.state.using_tentacles = j.opt_bool("usingTentacles");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java: CLIENT_PLAYER_CHOICE / PlayerChoiceMode.TENTACLES
            Action::PlayerChoice { player_id, mode, .. } if mode == "TENTACLES" => {
                // Java: state.usingTentacles = StringTool.isProvided(playerChoiceCommand.getPlayerId())
                self.state.using_tentacles = Some(player_id.is_some());
                if let Some(pid) = player_id {
                    // Java: game.setLastDefenderId(game.getDefenderId()); game.setDefenderId(playerId)
                    game.last_defender_id = game.defender_id.clone();
                    game.defender_id = Some(pid.clone());
                }
            }
            // Compatibility with the BB2016 SelectPlayer command shape used elsewhere.
            Action::SelectPlayer { player_id } => {
                self.state.using_tentacles = Some(!player_id.is_empty());
                if !player_id.is_empty() {
                    game.last_defender_id = game.defender_id.clone();
                    game.defender_id = Some(player_id.clone());
                }
            }
            Action::UseReRoll { use_reroll: false } => {
                self.re_roll_state.re_roll_source = None;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::CoordinateFrom(v)     => { self.state.coordinate_from = *v; true }
            StepParameter::GotoLabelOnSuccess(v) => { self.state.go_to_label_on_success = v.clone(); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{ReRollSource, Rules, SkillId};
    use ffb_model::model::re_rolled_action::ReRolledAction;
    use ffb_model::model::game::Game;
    use ffb_model::util::rng::GameRng;
    use ffb_model::types::FieldCoordinate;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2025)
    }

    fn make_game_bb2020() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    #[test]
    fn start_without_dodging_or_jumping_returns_next() {
        let mut step = StepTentacles::new();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.state.using_tentacles, Some(false));
    }

    #[test]
    fn dodging_with_no_tentacles_players_sets_false() {
        let mut step = StepTentacles::new();
        let mut game = make_game();
        game.acting_player.dodging = true;
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.state.using_tentacles, Some(false));
    }

    #[test]
    fn bb2020_has_blocked_with_coordinate_from_triggers_lookup() {
        // BB2020-only trigger: hasBlocked() && coordinateFrom != null (no dodge/jump needed).
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game_bb2020();
        game.home_playing = true;
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.has_blocked = true;
        game.team_home.players.push(Player {
            id: "actor".into(), name: "actor".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("actor", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("actor", PlayerState::new(PS_STANDING).change_active(true));
        game.team_away.players.push(Player {
            id: "tentacler".into(), name: "tentacler".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Tentacles, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("tentacler", FieldCoordinate::new(5, 4));
        game.field_model.set_player_state("tentacler", PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "hasBlocked trigger must offer PlayerChoice on BB2020");
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::PlayerChoice { .. })));
    }

    #[test]
    fn bb2025_has_blocked_without_dodge_or_jump_does_not_trigger() {
        // BB2025 has no hasBlocked trigger: same setup as above but under BB2025 rules.
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.has_blocked = true;
        game.team_home.players.push(Player {
            id: "actor".into(), name: "actor".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("actor", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("actor", PlayerState::new(PS_STANDING).change_active(true));
        game.team_away.players.push(Player {
            id: "tentacler".into(), name: "tentacler".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Tentacles, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("tentacler", FieldCoordinate::new(5, 4));
        game.field_model.set_player_state("tentacler", PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, "BB2025 must not trigger Tentacles on hasBlocked alone");
        assert_eq!(step.state.using_tentacles, Some(false));
    }

    #[test]
    fn tentacles_player_with_skill_triggers_player_choice_prompt() {
        // Regression: the eligible-holder lookup must key off squares adjacent to the
        // *mover's* coordinateFrom, and check the Tentacles skill specifically.
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        use ffb_model::model::skill_def::SkillWithValue;
        let mut game = make_game();
        game.home_playing = true;
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.dodging = true;
        game.team_home.players.push(Player {
            id: "actor".into(), name: "actor".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("actor", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("actor", PlayerState::new(PS_STANDING).change_active(true));
        game.team_away.players.push(Player {
            id: "tentacler".into(), name: "tentacler".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::Tentacles, value: None }],
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("tentacler", FieldCoordinate::new(5, 4));
        game.field_model.set_player_state("tentacler", PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "eligible Tentacles holder must offer the PlayerChoice dialog");
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::PlayerChoice { .. })));
    }

    #[test]
    fn player_choice_false_returns_next() {
        let mut step = StepTentacles::new();
        step.state.go_to_label_on_success = "success".into();
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.handle_command(
            &Action::PlayerChoice { player_id: None, player_ids: vec![], mode: "TENTACLES".into() },
            &mut game,
            &mut rng,
        );
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn player_choice_true_with_no_defender_returns_next() {
        // usingTentacles=true but game.getDefender() is None (no defender_id was actually
        // set to a real player in the roster) -> roll is skipped, falls to doNextStep with
        // usingTentacles staying true -> mover held in place.
        let mut step = StepTentacles::new();
        step.state.go_to_label_on_success = "success".into();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let mut game = make_game();
        let mut rng = GameRng::new(0);
        let out = step.handle_command(
            &Action::PlayerChoice { player_id: Some("def1".into()), player_ids: vec![], mode: "TENTACLES".into() },
            &mut game,
            &mut rng,
        );
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(step.state.using_tentacles, Some(true));
    }

    #[test]
    fn successful_roll_holds_mover_in_place() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        let mut game = make_game();
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.dodging = true;
        game.acting_player.strength = 3;
        game.team_home.players.push(Player {
            id: "actor".into(), name: "actor".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("actor", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("actor", PlayerState::new(PS_STANDING).change_active(true));
        game.team_away.players.push(Player {
            id: "tentacler".into(), name: "tentacler".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 6, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("tentacler", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("tentacler", PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.state.using_tentacles = Some(true);
        game.defender_id = Some("tentacler".into());
        // defender ST 6, actor ST 3 -> stDifference = 3 -> minRoll = max(6-3,2) = 3
        // a roll of 6 always succeeds regardless of seed; use a seed that yields a high d6.
        let mut rng = GameRng::new(1);
        let out = step.start(&mut game, &mut rng);
        // Whatever the die roll, the step must resolve deterministically: either it
        // finishes the strength contest (NEXT_STEP, holding the mover in place on a
        // Tentacles win) or it offers a re-roll (CONTINUE) -- it must never silently
        // drop the roll outcome.
        match out.action {
            StepAction::NextStep => {
                // usingTentacles is only ever left true (mover held) when the roll
                // succeeded or no re-roll was available; both leave a consistent state.
                if step.state.using_tentacles == Some(true) {
                    assert!(game.acting_player.held_in_place);
                }
            }
            StepAction::Continue => {
                assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::ReRollOffer { .. })));
            }
            other => panic!("unexpected step action: {other:?}"),
        }
    }

    /// Regression test: Java's `TentaclesBehaviour.handleExecuteStepHook` unconditionally
    /// calls `step.getResult().addReport(new ReportTentaclesShadowingRoll(...))` right after
    /// the strength-contest roll (win or lose). A prior translation computed
    /// `roll`/`min_roll`/`successful` but never added the report at all, so the client was
    /// never told a Tentacles roll happened.
    #[test]
    fn tentacles_roll_adds_shadowing_report() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender, PlayerState, PS_STANDING};
        let mut game = make_game();
        game.acting_player.player_id = Some("actor".into());
        game.acting_player.dodging = true;
        game.acting_player.strength = 3;
        game.team_home.players.push(Player {
            id: "actor".into(), name: "actor".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("actor", FieldCoordinate::new(6, 5));
        game.field_model.set_player_state("actor", PlayerState::new(PS_STANDING).change_active(true));
        game.team_away.players.push(Player {
            id: "tentacler".into(), name: "tentacler".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 6, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        game.field_model.set_player_coordinate("tentacler", FieldCoordinate::new(5, 5));
        game.field_model.set_player_state("tentacler", PlayerState::new(PS_STANDING).change_active(true));

        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.state.using_tentacles = Some(true);
        game.defender_id = Some("tentacler".into());
        let mut rng = GameRng::new(1);
        step.start(&mut game, &mut rng);

        assert!(
            game.report_list.has_report(ffb_model::report::report_id::ReportId::TENTACLES_SHADOWING_ROLL),
            "a Tentacles roll must add a ReportTentaclesShadowingRoll"
        );
    }

    /// Java TentaclesBehaviour (all editions): a mover held in place publishes
    /// `COORDINATE_FROM = null`, so StepShadowing behind it has no square to follow from
    /// (dark_elf_league + Maple Highgrove v slann bb2020 seed 8: Rust rolled Shadowing for a
    /// player the Tentacles had just held).
    #[test]
    fn a_held_mover_publishes_no_coordinate_from() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerState, PS_STANDING};
        let mut held_seen = false;
        for seed in 1..40 {
            let mut game = make_game();
            game.acting_player.player_id = Some("actor".into());
            game.acting_player.dodging = true;
            game.team_home.players.push(Player { id: "actor".into(), strength: 3, ..Default::default() });
            game.field_model.set_player_coordinate("actor", FieldCoordinate::new(6, 5));
            game.field_model.set_player_state("actor", PlayerState::new(PS_STANDING).change_active(true));
            game.team_away.players.push(Player { id: "tentacler".into(), strength: 6, ..Default::default() });
            game.field_model.set_player_coordinate("tentacler", FieldCoordinate::new(4, 5));
            game.field_model.set_player_state("tentacler", PlayerState::new(PS_STANDING).change_active(true));
            let mut step = StepTentacles::new();
            step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
            step.state.using_tentacles = Some(true);
            game.defender_id = Some("tentacler".into());
            let mut rng = GameRng::new(seed);
            let out = step.start(&mut game, &mut rng);
            let published_none = out.published.iter().any(|p| matches!(p, StepParameter::CoordinateFrom(None)));
            let held = game.acting_player.held_in_place;
            assert_eq!(published_none, held, "seed {seed}: COORDINATE_FROM null goes with a held mover only");
            held_seen |= held;
        }
        assert!(held_seen, "no seed held the mover");
    }

    #[test]
    fn set_parameter_goto_label_on_success() {
        let mut step = StepTentacles::new();
        step.set_parameter(&StepParameter::GotoLabelOnSuccess("lbl".into()));
        assert_eq!(step.state.go_to_label_on_success, "lbl");
    }

    #[test]
    fn coordinate_from_parameter_accepted() {
        let mut step = StepTentacles::new();
        let coord = FieldCoordinate::new(3, 4);
        assert!(step.set_parameter(&StepParameter::CoordinateFrom(Some(coord))));
        assert_eq!(step.state.coordinate_from, Some(coord));
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepTentacles::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn select_player_sets_defender_id() {
        let mut game = make_game();
        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.handle_command(
            &Action::SelectPlayer { player_id: "p1".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(game.defender_id.as_deref(), Some("p1"));
    }

    #[test]
    fn select_empty_player_declines_tentacles() {
        let mut game = make_game();
        let mut step = StepTentacles::new();
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        let out = step.handle_command(
            &Action::SelectPlayer { player_id: "".into() },
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(step.state.using_tentacles, Some(false));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn decline_reroll_clears_source() {
        let mut game = make_game();
        let mut step = StepTentacles::new();
        step.re_roll_state.re_rolled_action = Some(ReRolledAction::new("TENTACLES"));
        step.re_roll_state.re_roll_source = Some(ReRollSource::new("TRR"));
        step.state.coordinate_from = Some(FieldCoordinate::new(5, 5));
        step.handle_command(&Action::UseReRoll { use_reroll: false }, &mut game, &mut GameRng::new(0));
        assert!(step.re_roll_state.re_roll_source.is_none());
    }
}
