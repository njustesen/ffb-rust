use ffb_model::enums::{TurnMode, SkillId};
use ffb_model::report::report_id::ReportId;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::util::util_server_setup::UtilServerSetup;

/// Handles the Swarming kickoff result: the Swarming team places extra lineman
/// reserves onto the Line of Scrimmage.
///
/// Java logic:
///  1. If game is already in TurnMode::Swarming (second+ entry — coach has submitted setup):
///     - Count active on-pitch swarming players actually placed.
///     - If over the rolled limit → show error dialog; stay.
///     - If SetupMechanic.checkSetup passes → leave().
///  2. Otherwise (first entry):
///     - If `handle_receiving_team = false`, reset kicking-swarmers counter.
///     - Find the swarming team (kicking or receiving based on `handle_receiving_team`).
///     - If team does not have SpecialRule::Swarming → NEXT_STEP immediately.
///     - Otherwise: find players on pitch (inactive) and lineman reserves.
///     - If no swarming lineman reserves exist → NEXT_STEP.
///     - Roll for swarming players (Java: `DiceRoller.rollSwarmingPlayers()` = d6).
///     - Set TurnMode::Swarming, push self back onto stack, show dialog.
///
/// Mirrors Java `com.fumbbl.ffb.server.step.mixed.kickoff.StepSwarming` (bb2016, bb2020); the
/// hook is the edition's SwarmingBehaviour (`skill_behaviour/bb2020/swarming_behaviour.rs`, with
/// the bb2016 class calling the same body).
pub struct StepSwarmingState {
    /// Java: state.status (ActionStatus) — declared in Java and never read or written.
    pub status: Option<String>,
    /// Java: state.endTurn — set true when CLIENT_END_TURN arrives.
    pub end_turn: bool,
    /// Java: state.handleReceivingTeam — init param.
    pub handle_receiving_team: bool,
    /// Java: state.rolledAmount — D6 swarming roll result.
    pub rolled_amount: i32,
    /// Java bb2016/bb2020 SwarmingBehaviour `state.allowedAmount` (bb2016: the roll; bb2020:
    /// min(swarmers already on the pitch, roll)); bb2025 has none (the roll is the allowance).
    pub allowed_amount: i32,
    /// Java: state.limitingAmount (-1 until bb2020 SwarmingBehaviour :93 sets the swarmers on
    /// the pitch).
    pub limiting_amount: i32,
    /// Java: state.teamId — ID of the swarming team.
    pub team_id: Option<String>,
}

impl StepSwarmingState {
    pub fn new() -> Self {
        Self {
            status: None,
            end_turn: false,
            handle_receiving_team: false,
            // Java StepSwarming.StepState :30: rolledAmount = -1, limitingAmount = -1.
            rolled_amount: -1,
            allowed_amount: 0,
            limiting_amount: -1,
            team_id: None,
        }
    }
}

impl Default for StepSwarmingState {
    fn default() -> Self { Self::new() }
}

/// Java mixed `StepSwarming`: holds the state, read and written by the edition's SwarmingBehaviour.
pub struct StepSwarming {
    pub state: StepSwarmingState,
}

impl std::ops::Deref for StepSwarming {
    type Target = StepSwarmingState;
    fn deref(&self) -> &StepSwarmingState { &self.state }
}

impl std::ops::DerefMut for StepSwarming {
    fn deref_mut(&mut self) -> &mut StepSwarmingState { &mut self.state }
}

/// What the hooks see: the step's state, and the outcome they decide.
pub struct StepSwarmingHookState {
    pub state: StepSwarmingState,
    pub outcome: Option<StepOutcome>,
}

impl StepSwarming {
    pub fn new() -> Self {
        Self { state: StepSwarmingState::new() }
    }

    /// Java: `getGameState().executeStepHooks(this, state)`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut hs = StepSwarmingHookState { state: std::mem::take(&mut self.state), outcome: None };
        crate::skill_behaviour::dispatch::execute_step_hooks(game, rng, StepId::Swarming, &mut hs);
        self.state = hs.state;
        hs.outcome.unwrap_or_else(StepOutcome::next)
    }
}

impl Default for StepSwarming {
    fn default() -> Self { Self::new() }
}

impl Step for StepSwarming {
    fn id(&self) -> StepId { StepId::Swarming }

    /// Java `mixed/kickoff/StepSwarming.toJsonValue` (:90-99): END_TURN, HANDLE_RECEIVING_TEAM,
    /// SWARMING_PLAYER_AMOUNT (allowedAmount), SWARMING_PLAYER_LIMIT (limitingAmount),
    /// SWARMING_PLAYER_ROLL (rolledAmount), TEAM_ID.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        let s = &self.state;
        obj.insert("endTurn".into(), s.end_turn.into());
        obj.insert("handleReceivingTeam".into(), s.handle_receiving_team.into());
        obj.insert("swarmingPlayerAmount".into(), s.allowed_amount.into());
        obj.insert("swarmingPlayerLimit".into(), s.limiting_amount.into());
        obj.insert("swarmingPlayerRoll".into(), s.rolled_amount.into());
        obj.insert("teamId".into(), s.team_id.as_deref().into());
    }

    /// Java `mixed.kickoff.StepSwarming.initFrom`: END_TURN, HANDLE_RECEIVING_TEAM,
    /// SWARMING_PLAYER_AMOUNT / _LIMIT / _ROLL, TEAM_ID — the inverse of `json_fields`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        let s = &mut self.state;
        s.end_turn = j.bool("endTurn");
        s.handle_receiving_team = j.bool("handleReceivingTeam");
        s.allowed_amount = j.i32("swarmingPlayerAmount") as _;
        s.limiting_amount = j.i32("swarmingPlayerLimit") as _;
        s.rolled_amount = j.i32("swarmingPlayerRoll") as _;
        s.team_id = j.opt_str("teamId");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::ConfirmSetup => {
                // Java CLIENT_END_TURN during Swarming mode.
                self.end_turn = true;
            }
            Action::PlacePlayer { player_id, coord } => {
                // Java CLIENT_SETUP_PLAYER: place and keep waiting (no executeStep). §Q2.5b: the
                // wait now re-asks, as the setup step does (a bare cont() reads as a stall).
                UtilServerSetup::setup_player(game, player_id, *coord);
                return StepOutcome::cont().with_prompt(self.placement_prompt(game));
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::HandleReceivingTeam(v) => { self.handle_receiving_team = *v; true }
            _ => false,
        }
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::{StepAction, StepParameter};
    use ffb_model::enums::{Rules, PlayerType, PlayerGender, PlayerState, PS_RESERVE};
    use ffb_model::model::player::Player;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    fn make_swarming_game() -> Game {
        let mut home = test_team("home", 0);
        home.special_rules = vec!["Swarming".to_string()];
        let p = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            is_lineman: true,
            ..Default::default()
        };
        home.players.push(p);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game.field_model.set_player_state("p1", PlayerState::new(PS_RESERVE));
        game
    }

    /// Java `executeStep()`: hasSwarmingReserves is only set when a RESERVE player has
    /// the LINEMAN keyword; non-lineman reserves go into playersReserveNoSwarming and do
    /// NOT trigger swarming. Before the fix, the Rust check ignored `is_lineman` entirely
    /// and treated any RESERVE player as a swarming reserve, so this non-lineman-only
    /// team would have wrongly rolled swarming (NextStep would fail; roll would happen).
    #[test]
    fn non_lineman_reserve_does_not_trigger_swarming() {
        let mut home = test_team("home", 0);
        home.special_rules = vec!["Swarming".to_string()];
        let p = Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "catcher".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            is_lineman: false,
            ..Default::default()
        };
        home.players.push(p);
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.home_playing = true;
        game.field_model.set_player_state("p1", PlayerState::new(PS_RESERVE));

        let mut step = StepSwarming::new();
        step.handle_receiving_team = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep, "non-lineman reserve must not trigger swarming");
        assert!(!game.report_list.has_report(ReportId::SWARMING_PLAYERS_ROLL));
    }

    /// Java StepFactory: `mixed.kickoff.StepSwarming` is the class of BB2016 and BB2020 games.
    #[test]
    fn the_driver_builds_this_class_for_bb2016_and_bb2020() {
        for rules in [Rules::Bb2016, Rules::Bb2020] {
            let step = crate::step::driver::make_step_for(StepId::Swarming, rules);
            assert!(step.type_name().contains("::mixed::kickoff::step_swarming::"), "{rules:?}");
        }
    }

    /// Java bb2016 SwarmingBehaviour: a Swarming SKILL in the reserves makes the team swarm,
    /// `allowedAmount` is the d3 itself (no cap by swarmers on the pitch), the report is
    /// `ReportSwarmingRoll(teamId, allowed, -1, -1)` and the step waits for the placement.
    #[test]
    fn bb2016_allowance_is_the_roll() {
        let mut game = make_swarming_game();
        game.rules = Rules::Bb2016;
        for p in &mut game.team_home.players {
            if p.id == "p1" {
                p.starting_skills.push(ffb_model::model::skill_def::SkillWithValue { skill_id: SkillId::Swarming, value: None });
            }
        }
        let mut step = StepSwarming::new();
        step.handle_receiving_team = false;
        let mut rng = GameRng::new(0);
        let out = step.start(&mut game, &mut rng);
        assert_eq!(rng.call_count, 1, "one d3");
        assert!((1..=3).contains(&step.rolled_amount));
        assert_eq!(step.allowed_amount, step.rolled_amount);
        assert_eq!(game.turn_mode, TurnMode::Swarming);
        assert!(matches!(out.prompt,
            Some(ffb_model::prompts::AgentPrompt::SwarmingPlacement { amount, .. }) if amount == step.rolled_amount));
        assert_eq!(game.report_list.get_reports().len(), 1);
        // bb2016 SwarmingBehaviour.java:122 pushCurrentStepOnStack() before the dialog.
        assert!(out.push_self && out.action == StepAction::Continue);
    }

    /// Java bb2020 SwarmingBehaviour: `allowedAmount = min(swarmers already on the pitch, d3)`.
    /// With a swarmer on the pitch the step waits for placements (prompt amount = the allowance);
    /// with none it spends the d3 and leaves inside `start()` (no dialog, no wait).
    #[test]
    fn bb2020_allowance_is_capped_by_swarmers_on_the_pitch() {
        use ffb_model::types::FieldCoordinate;
        for (swarmer_on_pitch, waits) in [(true, true), (false, false)] {
            let mut game = make_swarming_game();
            let on_pitch = Player {
                id: "p2".into(), name: "p2".into(), nr: 2, position_id: "lineman".into(),
                player_type: PlayerType::Regular, gender: PlayerGender::Male,
                movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
                is_lineman: true,
                ..Default::default()
            };
            game.team_home.players.push(on_pitch);
            game.field_model.set_player_coordinate("p2", FieldCoordinate::new(5, 5));
            game.field_model.set_player_state("p2", PlayerState::new(ffb_model::enums::PS_STANDING));
            // bb2020's twin is the skill-based SwarmingBehaviour: the reserve has the skill, the
            // on-pitch player only in the first case.
            game.rules = ffb_model::enums::Rules::Bb2020;
            for p in &mut game.team_home.players {
                if p.id == "p1" || swarmer_on_pitch {
                    p.starting_skills.push(ffb_model::model::skill_def::SkillWithValue { skill_id: SkillId::Swarming, value: None });
                }
            }

            let mut step = StepSwarming::new();
            step.handle_receiving_team = false;
            let out = step.start(&mut game, &mut GameRng::new(0));

            assert!((1..=3).contains(&step.rolled_amount), "a d3 must be spent");
            assert_eq!(step.allowed_amount, if swarmer_on_pitch { 1 } else { 0 });
            if waits {
                assert_eq!(game.turn_mode, TurnMode::Swarming);
                assert!(matches!(out.prompt,
                    Some(ffb_model::prompts::AgentPrompt::SwarmingPlacement { amount: 1, .. })));
                // SwarmingBehaviour.java:111 pushCurrentStepOnStack(): the waiting step is also
                // the stack top.
                assert!(out.push_self && out.action == StepAction::Continue);
            } else {
                // :111 pushed, :117 leave() popped (:147): nothing of the step stays.
                assert!(!out.push_self);
                assert_eq!(out.action, StepAction::NextStep);
                assert_eq!(game.turn_mode, TurnMode::Kickoff);
                assert_eq!(game.kicking_swarmers, 0);
            }
        }
    }

    #[test]
    fn start_no_swarming_reserves_returns_next_step() {
        let mut game = make_game();
        // No players on either team → no swarming reserves → skip.
        let mut step = StepSwarming::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn handle_receiving_team_parameter_accepted() {
        let mut step = StepSwarming::new();
        assert!(step.set_parameter(&StepParameter::HandleReceivingTeam(true)));
        assert!(step.handle_receiving_team);
    }

    #[test]
    fn handle_receiving_team_false_by_default() {
        let step = StepSwarming::default();
        assert!(!step.handle_receiving_team);
    }

    #[test]
    fn swarming_team_kicking_is_home_when_home_playing() {
        let game = make_game();
        let mut step = StepSwarming::new();
        step.handle_receiving_team = false;
        let tid = step.swarming_team_id(&game);
        assert_eq!(tid, game.team_home.id);
    }

    #[test]
    fn swarming_team_receiving_is_away_when_home_playing() {
        let game = make_game();
        let mut step = StepSwarming::new();
        step.handle_receiving_team = true;
        let tid = step.swarming_team_id(&game);
        assert_eq!(tid, game.team_away.id);
    }

    #[test]
    fn unknown_parameter_returns_false() {
        let mut step = StepSwarming::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(false)));
    }

}
