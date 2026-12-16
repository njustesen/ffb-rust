use ffb_model::enums::PlayerAction;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::skill_behaviour::dispatch;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};

// ── Hook state ────────────────────────────────────────────────────────────────

/// Java: StepBloodLust.StepState { goToLabelOnFailure, bloodlustAction, status }, plus the
/// AbstractStepWithReRoll fields the hook reads. Each edition's BloodLustBehaviour
/// (`skill_behaviour::{bb2016,bb2020,bb2025}::blood_lust_behaviour`) reads and writes it through
/// `dispatch::execute_step_hooks`.
#[derive(Debug)]
pub struct StepBloodLustHookState {
    pub goto_label_on_failure: Option<String>,
    pub re_rolled_action: Option<String>,
    pub re_roll_source: Option<String>,
    pub bloodlust_action: Option<PlayerAction>,
    /// Java `state.status`: only WAIT_FOR_ACTION_CHANGE is read back, on the dialog's answer.
    pub status: BloodLustStatus,
    pub outcome: Option<StepOutcome>,
    pub updated_re_rolled_action: Option<String>,
    pub updated_re_roll_source: Option<String>,
}

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2025.shared.StepBloodLust.
///
/// Handles the Vampire blood-lust mechanic (BB2025).
///
/// Identical to the BB2020 version: on failure for non-MOVE actions the server shows
/// a `DialogBloodlustActionParameter` dialog offering the player an action change.
///
/// Java state fields: goToLabelOnFailure, bloodlustAction, status (ActionStatus).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BloodLustStatus {
    None,
    WaitingForReRoll,
    WaitForActionChange,
    Success,
    Failure,
}

pub struct StepBloodLust {
    /// Java: state.goToLabelOnFailure (init param GOTO_LABEL_ON_FAILURE)
    pub goto_label_on_failure: Option<String>,
    /// Java: state.bloodlustAction — alternate action chosen by the client
    pub bloodlust_action: Option<PlayerAction>,
    /// Java: state.status (ActionStatus)
    pub status: BloodLustStatus,
    /// Java: AbstractStepWithReRoll.reRolledAction
    pub re_rolled_action: Option<String>,
    /// Java: AbstractStepWithReRoll.reRollSource
    pub re_roll_source: Option<String>,
}

impl StepBloodLust {
    pub fn new(goto_label_on_failure: impl Into<String>) -> Self {
        let label = goto_label_on_failure.into();
        Self {
            goto_label_on_failure: if label.is_empty() { None } else { Some(label) },
            bloodlust_action: None,
            status: BloodLustStatus::None,
            re_rolled_action: None,
            re_roll_source: None,
        }
    }
}

impl Default for StepBloodLust {
    fn default() -> Self { Self::new("") }
}

impl Step for StepBloodLust {
    fn id(&self) -> StepId { StepId::BloodLust }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if let Action::UseReRoll { use_reroll: false } = action {
            self.re_roll_source = None;
        }
        // Java: CLIENT_BLOODLUST_ACTION → if (change) state.bloodlustAction = getAlternateAction(currentAction)
        if let Action::BloodlustAction { change } = action {
            if *change {
                if let Some(current) = game.acting_player.player_action {
                    self.bloodlust_action = Some(Self::get_alternate_action(current));
                }
            }
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnFailure(v) => {
                self.goto_label_on_failure = Some(v.clone());
                true
            }
            StepParameter::BloodLustAction(v) => {
                self.bloodlust_action = *v;
                true
            }
            _ => false,
        }
    }

    /// Java `toJsonValue` (:108-118): AbstractStepWithReRoll's keys, GOTO_LABEL_ON_FAILURE,
    /// STATUS (`ActionStatus.name()`) and PLAYER_ACTION only when set.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        crate::step::abstract_step_with_re_roll::re_roll_json(obj, self.re_rolled_action.as_deref(),
            self.re_roll_source.as_deref(), None);
        obj.insert("gotoLabelOnFailure".into(), crate::step::step_json::opt_label(self.goto_label_on_failure.as_deref()));
        let status = match self.status {
            BloodLustStatus::None => None,
            BloodLustStatus::WaitingForReRoll => Some("WAITING_FOR_RE_ROLL"),
            BloodLustStatus::WaitForActionChange => Some("WAIT_FOR_ACTION_CHANGE"),
            BloodLustStatus::Success => Some("SUCCESS"),
            BloodLustStatus::Failure => Some("FAILURE"),
        };
        if let Some(status) = status {
            obj.insert("status".into(), status.into());
        }
        if let Some(action) = self.bloodlust_action {
            obj.insert("playerAction".into(), action.name().into());
        }
    }

    /// Java `initFrom`: AbstractStepWithReRoll's keys, GOTO_LABEL_ON_FAILURE, STATUS,
    /// PLAYER_ACTION — the inverse of `json_fields`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let (action, source, _single) = j.re_roll();
        self.re_rolled_action = action;
        self.re_roll_source = source;
        self.goto_label_on_failure = j.opt_label("gotoLabelOnFailure");
        self.status = match j.opt_str("status").as_deref() {
            Some("WAITING_FOR_RE_ROLL") => BloodLustStatus::WaitingForReRoll,
            Some("WAIT_FOR_ACTION_CHANGE") => BloodLustStatus::WaitForActionChange,
            Some("SUCCESS") => BloodLustStatus::Success,
            Some("FAILURE") => BloodLustStatus::Failure,
            _ => BloodLustStatus::None,
        };
        self.bloodlust_action = j.opt_str("playerAction")
            .and_then(|a| ffb_model::enums::PlayerAction::for_name_loaded(&a));
    }
}

impl StepBloodLust {
    /// Java: `getGameState().executeStepHooks(this, state)`. The roll, the re-roll and the failure
    /// handling are the edition's BloodLustBehaviour.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut state = StepBloodLustHookState {
            goto_label_on_failure: self.goto_label_on_failure.clone(),
            re_rolled_action: self.re_rolled_action.clone(),
            re_roll_source: self.re_roll_source.clone(),
            bloodlust_action: self.bloodlust_action,
            status: self.status,
            outcome: None,
            updated_re_rolled_action: None,
            updated_re_roll_source: None,
        };
        dispatch::execute_step_hooks(game, rng, StepId::BloodLust, &mut state);
        self.status = state.status;
        if let Some(a) = state.updated_re_rolled_action {
            self.re_rolled_action = Some(a);
        }
        if let Some(s) = state.updated_re_roll_source {
            self.re_roll_source = Some(s);
        }
        state.outcome.unwrap_or_else(StepOutcome::next)
    }

    /// Java: private PlayerAction getAlternateAction(PlayerAction currentAction)
    fn get_alternate_action(current: PlayerAction) -> PlayerAction {
        match current {
            PlayerAction::Pass => PlayerAction::PassMove,
            PlayerAction::HandOver => PlayerAction::HandOverMove,
            PlayerAction::Foul => PlayerAction::FoulMove,
            PlayerAction::StandUpBlitz => PlayerAction::BlitzSelect,
            PlayerAction::ThrowTeamMate => PlayerAction::ThrowTeamMateMove,
            PlayerAction::KickTeamMate => PlayerAction::KickTeamMateMove,
            _ => PlayerAction::Move,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{Rules, SkillId, TurnMode};
    use ffb_model::prompts::agent_prompt::AgentPrompt;
    use ffb_model::model::skill_def::SkillWithValue;

    fn add_player(team: &mut ffb_model::model::team::Team, id: &str, skills: Vec<SkillId>) {
        team.players.push(ffb_model::model::player::Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "pos".into(),
            player_type: ffb_model::enums::PlayerType::Regular,
            gender: ffb_model::enums::PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: skills.into_iter()
                .map(|s| SkillWithValue { skill_id: s, value: None }).collect(),
            extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
    }

    fn make_game(skills: Vec<SkillId>, action: Option<PlayerAction>) -> Game {
        let mut home = test_team("home", 0);
        add_player(&mut home, "vamp", skills);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game.acting_player.player_id = Some("vamp".into());
        game.acting_player.player_action = action;
        game.set_turn_mode(TurnMode::Regular);
        game
    }

    /// §K: a failed Blood Lust owes the deferred move-stack discard to the activation's first
    /// client command. For a GAZE that command is CLIENT_GAZE, already folded into the
    /// declaration, so nothing is owed and the next path is a real delivery (vampire bb2025 seed
    /// 19). A plain MOVE still owes it. REMOVE_CONFUSION delivers no path before the roll either:
    /// Java's StepInitSelecting :481 goes NEXT_STEP on the bare declaration, so the CLIENT_MOVE
    /// that follows the switch to MOVE is a real delivery (FUMBBL 1964327 cmd 286).
    #[test]
    fn failed_blood_lust_owes_no_discard_for_a_gaze() {
        for (action, owed) in [(PlayerAction::Gaze, false), (PlayerAction::RemoveConfusion, false),
                               (PlayerAction::Move, true)] {
            let mut game = make_game(vec![SkillId::BloodLust], Some(action));
            crate::skill_behaviour::bb2025::blood_lust_behaviour::owe_move_stack_discard(&mut game);
            assert_eq!(game.acting_player.blood_lust_discards_move_stack, owed, "{action:?}");
        }
    }

    fn seed_for_d6(target: i32) -> u64 {
        for s in 0u64..10_000 {
            if GameRng::new(s).d6() == target { return s; }
        }
        panic!("no seed for d6={}", target);
    }

    #[test]
    fn negatraits_disabled_skips_roll() {
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Block));
        game.set_turn_mode(TurnMode::KickoffReturn);
        let out = StepBloodLust::new("fail").start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn no_blood_lust_skill_returns_next() {
        let mut game = make_game(vec![], Some(PlayerAction::Block));
        let out = StepBloodLust::new("fail").start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// Java `BloodLustBehaviour:105` reports every Blood Lust roll. Rust built the event and
    /// never the report, so `bloodLustRoll` was absent from a 33,000-game report census.
    #[test]
    fn every_blood_lust_roll_is_reported() {
        use ffb_model::report::report_id::ReportId;
        for target in 1..=6 {
            let seed = seed_for_d6(target);
            let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Block));
            StepBloodLust::new("fail").start(&mut game, &mut GameRng::new(seed));
            assert!(
                game.report_list.has_report(ReportId::BLOOD_LUST_ROLL),
                "d6={target}: the roll reached the event stream but not the report stream",
            );
        }
    }

    /// Java bb2025 BloodLustBehaviour.java:83-84 (bb2020 the same lines): `if (doRoll) {
    /// step.commitTargetSelection(); ...`. The Blood Lust roll of a blitzer commits the blitz's
    /// target selection, whatever it shows; no roll, no commit. (bb2020's StepBloodLust wraps
    /// this step, so the test covers both editions.)
    #[test]
    fn the_blood_lust_roll_commits_the_target_selection() {
        use ffb_model::model::target_selection_state::TargetSelectionState;
        for face in [1, 6] {
            let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::BlitzMove));
            game.field_model.target_selection_state = Some(TargetSelectionState::default());
            let mut rng = GameRng::new(seed_for_d6(face));
            let before = rng.call_count;
            StepBloodLust::new("fail").start(&mut game, &mut rng);
            assert!(rng.call_count > before, "rolled");
            assert!(game.field_model.target_selection_state.as_ref().is_some_and(|t| t.is_committed()),
                "face {face}");
        }
        let mut game = make_game(vec![], Some(PlayerAction::BlitzMove));
        game.field_model.target_selection_state = Some(TargetSelectionState::default());
        StepBloodLust::new("fail").start(&mut game, &mut GameRng::new(0));
        assert!(!game.field_model.target_selection_state.as_ref().unwrap().is_committed(), "no roll, no commit");
    }

    #[test]
    fn successful_roll_returns_next_no_suffering() {
        let seed = seed_for_d6(3);
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Block));
        let out = StepBloodLust::new("fail").start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!game.acting_player.suffering_blood_lust);
    }

    #[test]
    fn failed_roll_block_action_shows_dialog() {
        let seed = seed_for_d6(1);
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Block));
        let mut step = StepBloodLust::new("fail");
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::BloodlustAction { .. })));
        // Java sets setSufferingBloodLust(true) at the failure, BEFORE showing the action-change dialog.
        assert!(game.acting_player.suffering_blood_lust);
    }

    #[test]
    fn failed_roll_move_action_direct_failure() {
        let seed = seed_for_d6(1);
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Move));
        let out = StepBloodLust::new("fail").start(&mut game, &mut GameRng::new(seed));
        assert_ne!(out.action, StepAction::Continue);
        assert!(game.acting_player.suffering_blood_lust);
    }

    /// Java `BloodLustBehaviour.handleExecuteStepHook`, FAILURE branch:
    /// ```java
    /// step.publishParameter(new StepParameter(StepParameterKey.MOVE_STACK, null));
    /// getResult().setNextAction(StepAction.GOTO_LABEL, state.goToLabelOnFailure);
    /// ```
    /// The stack it discards is the path the client delivered at `StepInitSelecting` phase 2. When
    /// Rust reaches this step with NO square popped yet (`has_moved == false`) that publish throws
    /// nothing away, because Rust asks for the path later, at `StepInitMoving` — so the discard is
    /// owed to the first path that arrives. bb2025 seed 3 i=37 and bb2020 seed 8 i=26 are both this
    /// shape; without the debt the vampire walked a path Java had thrown away.
    #[test]
    fn a_failure_before_any_square_owes_the_move_stack_discard() {
        let seed = seed_for_d6(1);
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Move));
        game.acting_player.has_moved = false;
        let out = StepBloodLust::new("fail").start(&mut game, &mut GameRng::new(seed));
        assert_ne!(out.action, StepAction::Continue);
        assert!(game.acting_player.suffering_blood_lust);
        assert!(game.acting_player.blood_lust_discards_move_stack,
            "no square has been popped, so Java's MOVE_STACK=null discarded nothing here");
    }

    /// The other half of the pair, and the one that keeps the debt from double-counting: when a
    /// square HAS been popped (`StepInitMoving.executeStep`'s `actingPlayer.setHasMoved(true)`) the
    /// publish above throws away a real stack, exactly as Java does, and nothing is owed. bb2020
    /// seed 7 separates them — i=29 fails with `moved=false` and the vampire never moves, i=30
    /// fails with `moved=true` and walks four more squares.
    #[test]
    fn a_failure_after_a_square_owes_nothing() {
        let seed = seed_for_d6(1);
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Move));
        game.acting_player.has_moved = true;
        let out = StepBloodLust::new("fail").start(&mut game, &mut GameRng::new(seed));
        assert_ne!(out.action, StepAction::Continue);
        assert!(game.acting_player.suffering_blood_lust);
        assert!(!game.acting_player.blood_lust_discards_move_stack,
            "the MOVE_STACK=null publish already discarded the delivered path");
    }

    #[test]
    fn bloodlust_dialog_yes_publishes_alternate_action() {
        let seed = seed_for_d6(1);
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Pass));
        let mut step = StepBloodLust::new("fail");
        step.start(&mut game, &mut GameRng::new(seed));
        let out = step.handle_command(&Action::BloodlustAction { change: true }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::GotoLabel);
        let ba = out.published.iter().find_map(|p| {
            if let StepParameter::BloodLustAction(v) = p { *v } else { None }
        });
        assert_eq!(ba, Some(PlayerAction::PassMove));
    }

    /// R3.2b: CHANGING the action jumps to the failure label, whose step pushes a fresh Move
    /// sequence; Java's client sends that sequence a new path and nothing discards it, so no
    /// discard is owed. Keeping the action continues (NEXT_STEP) and still owes it. Java
    /// `BloodLustBehaviour` :49-64 (`bloodlustAction != null` -> GOTO_LABEL).
    #[test]
    fn a_changed_action_owes_no_move_stack_discard() {
        for (change, owed) in [(true, false), (false, true)] {
            let seed = seed_for_d6(1);
            let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Block));
            game.acting_player.has_moved = false;
            let mut step = StepBloodLust::new("fail");
            step.start(&mut game, &mut GameRng::new(seed));
            step.handle_command(&Action::BloodlustAction { change }, &mut game, &mut GameRng::new(0));
            assert_eq!(game.acting_player.blood_lust_discards_move_stack, owed, "change={change}");
        }
    }

    #[test]
    fn bloodlust_dialog_no_proceeds_to_action() {
        // Java WAIT_FOR_ACTION_CHANGE: keeping a BLOCK (bloodlustAction == null, not passing) routes to
        // NEXT_STEP so the declared action still executes while suffering blood lust — NOT the failure label.
        let seed = seed_for_d6(1);
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Block));
        let mut step = StepBloodLust::new("fail");
        step.start(&mut game, &mut GameRng::new(seed));
        let out = step.handle_command(&Action::BloodlustAction { change: false }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(game.acting_player.suffering_blood_lust);
        assert!(!out.published.iter().any(|p| matches!(p, StepParameter::BloodLustAction(Some(_)))));
    }

    #[test]
    fn failed_roll_with_trr_offers_reroll_before_dialog() {
        let seed = seed_for_d6(1);
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Block));
        game.turn_data_home.rerolls = 1;
        let mut step = StepBloodLust::new("fail");
        let out = step.start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(AgentPrompt::ReRollOffer { .. })));
    }

    #[test]
    fn goto_label_on_failure_used() {
        let seed = seed_for_d6(1);
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Move));
        let out = StepBloodLust::new("feed_label").start(&mut game, &mut GameRng::new(seed));
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("feed_label"));
    }

    #[test]
    fn set_parameter_goto_label_on_failure() {
        let mut step = StepBloodLust::default();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnFailure("x".to_string())));
        assert_eq!(step.goto_label_on_failure.as_deref(), Some("x"));
    }

    #[test]
    fn set_parameter_blood_lust_action() {
        let mut step = StepBloodLust::default();
        assert!(step.set_parameter(&StepParameter::BloodLustAction(Some(PlayerAction::Move))));
        assert_eq!(step.bloodlust_action, Some(PlayerAction::Move));
    }

    #[test]
    fn get_alternate_action_pass_becomes_pass_move() {
        assert_eq!(StepBloodLust::get_alternate_action(PlayerAction::Pass), PlayerAction::PassMove);
    }

    #[test]
    fn get_alternate_action_foul_becomes_foul_move() {
        assert_eq!(StepBloodLust::get_alternate_action(PlayerAction::Foul), PlayerAction::FoulMove);
    }

    #[test]
    fn get_alternate_action_default_becomes_move() {
        assert_eq!(StepBloodLust::get_alternate_action(PlayerAction::Block), PlayerAction::Move);
    }

    /// `failBloodLustForAction` — the dialog that offers to convert the declared action into its
    /// Blood Lust alternate — is a BB2020/BB2025 addition. `bb2016/BloodLustBehaviour` has no such
    /// branch: a failed roll goes straight to the failure path (`setSufferingBloodLust` +
    /// `MOVE_STACK null` + `GOTO_LABEL goToLabelOnFailure`), so the declared Block is CANCELLED.
    /// Running the bb2025 dialog for bb2016 let a Vampire that failed Blood Lust still throw its
    /// block: Java drew ONE die and passed the turn over, Rust drew thirteen (vampire bb2016
    /// seed 1 i=100 — Java 77 rng calls vs Rust 89).
    #[test]
    fn bb2016_failure_cancels_the_declared_block_without_the_conversion_dialog() {
        let run = |rules: Rules| {
            let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Block));
            game.rules = rules;
            game.turn_data_home.rerolls = 0;
            game.turn_data_away.rerolls = 0;
            let mut step = StepBloodLust::new("endBlocking");
            let out = step.start(&mut game, &mut GameRng::new(seed_for_d6(1)));
            out.action
        };

        assert_eq!(run(Rules::Bb2016), StepAction::GotoLabel,
            "bb2016 jumps to the failure label, cancelling the declared Block");
        assert_eq!(run(Rules::Bb2025), StepAction::Continue,
            "bb2025 stops for the action-conversion dialog instead");
    }

    /// Java (BOTH editions): `doRoll = UtilCards.hasUnusedSkill(actingPlayer, skill)` and
    /// `actingPlayer.markSkillUsed(skill)` — the used-set belongs to the ACTING PLAYER, which
    /// `changeActingPlayer` clears at every activation, so a Vampire rolls Blood Lust ONCE PER
    /// ACTIVATION. Reading/writing `Player.used_skills` (whole GAME) let a Vampire roll Blood Lust
    /// exactly once ever. Same per-activation shape as the Bone-head / Really Stupid fix.
    #[test]
    fn blood_lust_is_rolled_once_per_activation_not_once_per_game() {
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Move));
        game.rules = Rules::Bb2016;

        let mut rng = GameRng::new(seed_for_d6(6));
        let before = rng.call_count;
        let _ = StepBloodLust::new(String::new()).start(&mut game, &mut rng);
        assert_eq!(rng.call_count - before, 1, "the first activation rolls");
        assert!(game.acting_player.used_skills.contains(&SkillId::BloodLust),
            "the ACTING player's used-set is marked");
        assert!(!game.player("vamp").unwrap().used_skills.contains(&SkillId::BloodLust),
            "the Player's whole-game used-set must NOT be marked");

        // Same activation → no second roll.
        let before = rng.call_count;
        let _ = StepBloodLust::new(String::new()).start(&mut game, &mut rng);
        assert_eq!(rng.call_count - before, 0, "no second roll within the same activation");

        // New activation (changeActingPlayer clears the set) → rolls again.
        game.acting_player.used_skills.clear();
        let before = rng.call_count;
        let _ = StepBloodLust::new(String::new()).start(&mut game, &mut rng);
        assert_eq!(rng.call_count - before, 1, "a fresh activation rolls Blood Lust again");
    }

    /// End-to-end through the registry: a BB2020 vampire who fails Blood Lust on a BLITZ_MOVE IS
    /// asked, because the step dispatches to `bb2020/BloodLustBehaviour`, whose list has
    /// BLITZ_MOVE (:114-116), where the bb2025 class's does not (the test below).
    #[test]
    fn bb2020_failed_bloodlust_on_blitz_move_asks_through_its_own_class() {
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::BlitzMove));
        game.rules = Rules::Bb2020;
        game.turn_data_home.rerolls = 0;
        game.turn_data_away.rerolls = 0;
        let mut rng = GameRng::new(seed_for_d6(1));
        let out = StepBloodLust::new(String::new()).start(&mut game, &mut rng);
        assert!(matches!(out.prompt, Some(AgentPrompt::BloodlustAction { .. })), "{:?}", out.prompt);
    }

    /// End-to-end on the live step: a BB2025 vampire who fails Blood Lust on a BLITZ_MOVE must NOT
    /// be prompted. Before the fix this returned `Continue` + `BloodlustAction`, which published
    /// MOVE_STACK/BLOOD_LUST_ACTION and cut the blitz short.
    #[test]
    fn bb2025_failed_bloodlust_on_blitz_move_asks_nothing() {
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::BlitzMove));
        game.rules = Rules::Bb2025;
        // No team re-roll available, so the failure is final and reaches the failure branch.
        game.turn_data_home.rerolls = 0;
        game.turn_data_away.rerolls = 0;
        let mut rng = GameRng::new(seed_for_d6(1));
        let out = StepBloodLust::new(String::new()).start(&mut game, &mut rng);
        assert!(out.prompt.is_none(),
            "bb2025 BLITZ_MOVE is not in the Java dialog list, so no prompt: {:?}", out.prompt);
        assert!(game.acting_player.suffering_blood_lust);
    }

    /// The same failure on a BLOCK — which IS in the bb2025 list — still prompts, so the fix did
    /// not simply delete the dialog.
    #[test]
    fn bb2025_failed_bloodlust_on_block_still_prompts() {
        let mut game = make_game(vec![SkillId::BloodLust], Some(PlayerAction::Block));
        game.rules = Rules::Bb2025;
        game.turn_data_home.rerolls = 0;
        game.turn_data_away.rerolls = 0;
        let mut rng = GameRng::new(seed_for_d6(1));
        let out = StepBloodLust::new(String::new()).start(&mut game, &mut rng);
        assert!(matches!(out.prompt, Some(AgentPrompt::BloodlustAction { .. })),
            "BLOCK is in the bb2025 list: {:?}", out.prompt);
    }
}
