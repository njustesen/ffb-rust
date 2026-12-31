use ffb_model::enums::{TurnMode, SkillId, PS_PRONE, PS_RESERVE};
use ffb_model::model::SpecialRule;
use ffb_model::report::bb2025::report_swarming_roll::ReportSwarmingRoll;
use ffb_model::report::report_id::ReportId;
use ffb_model::types::FieldCoordinateBounds;
use ffb_model::model::game::Game;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_player::UtilPlayer;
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
/// The placement check (the edition's SetupMechanic with the rolled swarmers), the error dialog
/// and `leave()` are ported.
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.kickoff.StepSwarming`.
pub struct StepSwarming {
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
    /// Java: state.teamId — ID of the swarming team.
    pub team_id: Option<String>,
}

impl StepSwarming {
    pub fn new() -> Self {
        Self {
            status: None,
            end_turn: false,
            handle_receiving_team: false,
            rolled_amount: 0,
            allowed_amount: 0,
            team_id: None,
        }
    }
}

impl Default for StepSwarming {
    fn default() -> Self { Self::new() }
}

impl Step for StepSwarming {
    fn id(&self) -> StepId { StepId::Swarming }

    /// Java `toJsonValue` (:209-216): END_TURN, HANDLE_RECEIVING_TEAM, SWARMING_PLAYER_ROLL,
    /// TEAM_ID.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("handleReceivingTeam".into(), self.handle_receiving_team.into());
        obj.insert("swarmingPlayerRoll".into(), self.rolled_amount.into());
        obj.insert("teamId".into(), self.team_id.as_deref().into());
    }

    /// Java `bb2025.kickoff.StepSwarming.initFrom`: END_TURN, HANDLE_RECEIVING_TEAM,
    /// SWARMING_PLAYER_ROLL, TEAM_ID.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_turn = j.bool("endTurn");
        self.handle_receiving_team = j.bool("handleReceivingTeam");
        self.rolled_amount = j.i32("swarmingPlayerRoll");
        self.team_id = j.opt_str("teamId");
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

impl StepSwarming {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if game.turn_mode == TurnMode::Swarming {
            // Second entry: coach has submitted their swarming placement.
            if self.end_turn {
                self.end_turn = false;
                game.step_sound = Some(ffb_model::model::SoundId::DING);
                // Count active on-pitch swarming players (those not in box).
                let placed = if let Some(ref team_id) = self.team_id {
                    let team = if game.team_home.id == *team_id { &game.team_home } else { &game.team_away };
                    team.players.iter().filter(|p| {
                        game.field_model.player_coordinate(&p.id)
                            .map(|c| FieldCoordinateBounds::FIELD.is_in_bounds(c))
                            .unwrap_or(false)
                            && game.field_model.player_state(&p.id)
                                   .map(|s| s.is_active())
                                   .unwrap_or(false)
                    }).count() as i32
                } else {
                    0
                };

                let allowed = self.allowance(game);
                if placed > allowed {
                    // Java: showDialog(new DialogSwarmingErrorParameter(allowed, placedSwarmingPlayers), false)
                    // -- `state.rolledAmount` (bb2025), `state.allowedAmount` (bb2016/bb2020).
                    crate::util::util_server_dialog::UtilServerDialog::show_dialog(
                        game,
                        ffb_model::dialog::dialog_parameter_factory::DialogParameter::SwarmingError(
                            ffb_model::dialog::dialog_swarming_error_parameter::DialogSwarmingErrorParameter {
                                allowed,
                                actual: placed,
                            },
                        ),
                        false,
                    );
                    return StepOutcome::cont().with_prompt(self.placement_prompt(game));
                }

                // Java bb2025: `mechanic.checkSetup(gameState, isHomePlaying, rolledAmount)` with the
                // EDITION's SetupMechanic (§Q2.5b: this called the mixed one without the swarmers,
                // which rejects a team over eleven). bb2016/bb2020 SwarmingBehaviour run no setup
                // check: within the allowance they leave.
                let setup_valid = crate::mechanic::setup_mechanic_for(game.rules)
                        .check_setup_with_swarmers(game, game.home_playing, self.rolled_amount);
                if setup_valid {
                    // Java leave(): pop the step, NEXT_STEP.
                    self.leave(game, placed);
                    return StepOutcome::next();
                }
            }
            return StepOutcome::cont().with_prompt(self.placement_prompt(game));
        }

        // First entry.

        // Java: if !handleReceivingTeam → gameState.setKickingSwarmers(0)
        if !self.handle_receiving_team {
            game.kicking_swarmers = 0;
        }

        // Determine the swarming team.
        let team_id = self.swarming_team_id(game);
        self.team_id = Some(team_id.clone());

        // EDITION TWINS DIFFER on how a swarming team is RECOGNISED, and this file is live for
        // every edition:
        //   bb2025 `StepSwarming`      -> team.getSpecialRules().contains(SWARMING), reserves by
        //                                 the LINEMAN keyword;
        //   bb2020/bb2016 `SwarmingBehaviour` -> a SKILL behaviour: UtilCards.hasSkill(player, skill).
        // bb2020 rosters carry NO `special_rules` field at all, so the bb2025 gate below was always
        // false there and bb2020 never swarmed -- snotling bb2020 diverged at the KICKOFF of every
        // seed (0/100), because Java spent two d3s on `rollSwarmingPlayers` that Rust never spent,
        // and the kickoff-result roll then read the next pair of dice (4+2=6 Cheering Fans in Rust
        // against 5+2=7 Brilliant Coaching in Java).
        let team = if game.team_home.id == team_id { &game.team_home } else { &game.team_away };
        let is_swarming_team = {
            team.special_rules.iter()
                .any(|r| SpecialRule::from(r) == Some(SpecialRule::SWARMING))
        };
        if !is_swarming_team {
            return StepOutcome::next();
        }
        // Java: partitions the team's players into playersOnPitch (FIELD bounds) and,
        // for players in the RESERVE box, playersReserveNoSwarming (non-LINEMAN
        // reserves) vs. hasSwarmingReserves (any LINEMAN reserve).
        let mut has_swarming_reserves = false;
        let mut players_on_pitch: Vec<String> = Vec::new();
        let mut players_reserve_no_swarming: Vec<String> = Vec::new();
        // Java bb2020 SwarmingBehaviour: `limitingAmount = swarmersOnPitch` (Swarming players
        // already on the field cap how many may swarm on).
        let mut swarmers_on_pitch = 0;
        for p in &team.players {
            let coord = game.field_model.player_coordinate(&p.id);
            if coord.map(|c| FieldCoordinateBounds::FIELD.is_in_bounds(c)).unwrap_or(false) {
                if p.has_skill(SkillId::Swarming) {
                    swarmers_on_pitch += 1;
                }
                players_on_pitch.push(p.id.clone());
            } else if game.field_model.player_state(&p.id).map(|s| s.base() == PS_RESERVE).unwrap_or(false) {
                // bb2025 keys the reserve on the LINEMAN keyword; the bb2016/bb2020 behaviour
                // keys it on the Swarming SKILL itself.
                let counts_as_swarmer = p.is_lineman;
                if counts_as_swarmer {
                    has_swarming_reserves = true;
                } else {
                    players_reserve_no_swarming.push(p.id.clone());
                }
            }
        }

        if !has_swarming_reserves {
            return StepOutcome::next();
        }

        // Java: deactivate all on-pitch players, and set non-lineman reserves to PRONE.
        for pid in &players_on_pitch {
            if let Some(state) = game.field_model.player_state(pid) {
                game.field_model.set_player_state(pid, state.change_active(false));
            }
        }
        for pid in &players_reserve_no_swarming {
            if let Some(state) = game.field_model.player_state(pid) {
                game.field_model.set_player_state(pid, state.change_base(PS_PRONE));
            }
        }

        // Flip home_playing if we are handling the receiving team.
        if self.handle_receiving_team {
            game.home_playing = !game.home_playing;
        }

        game.set_turn_mode(TurnMode::Swarming);

        // Java `DiceRoller.rollSwarmingPlayers()` is `rollDice(3)` -- a d3 in EVERY edition. This
        // read d6, so even where the step did fire it consumed the wrong die.
        self.rolled_amount = rng.d3();
        // Java bb2016 `allowedAmount = roll`; bb2020 `allowedAmount = min(limitingAmount, roll)`.
        self.allowed_amount = self.rolled_amount;

        // The report differs per edition, and BB2016/BB2020 run this shared step:
        //   bb2025 StepSwarming:     new ReportSwarmingRoll(teamId, rolledAmount)
        //   bb2020 SwarmingBehaviour: new ReportSwarmingRoll(teamId, allowedAmount = min(limit, rolled),
        //                                                    rolledAmount, limitingAmount)
        //   bb2016 SwarmingBehaviour: new ReportSwarmingRoll(teamId, allowedAmount = rolled, -1, -1)
        game.report_list.add(ReportSwarmingRoll::new(team_id.clone(), self.rolled_amount));

        self.end_turn = false;
        // Java bb2020 SwarmingBehaviour: `if (allowedAmount == 0) { leave(.., 0); NEXT_STEP }` --
        // no dialog, no wait.

        // Java bb2025: showDialog(new DialogSwarmingPlayersParameter(rolledAmount, false), false);
        // bb2016/bb2020: showDialog(new DialogSwarmingPlayersParameter(allowedAmount), false) --
        // the one-argument constructor restricts placement.
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::SwarmingPlayers(
                ffb_model::dialog::dialog_swarming_players_parameter::DialogSwarmingPlayersParameter {
                    amount: self.allowance(game),
                    restrict_placement: false,
                },
            ),
            false,
        );

        // Java pushes itself back on the stack and waits for the coach to place swarmers
        // (CLIENT_SETUP_PLAYER) and end the turn (CLIENT_END_TURN). §Q2.5b: every edition now
        // waits the same way, asking the agent (`AgentPrompt::SwarmingPlacement`);
        // ParityRunner.placeSwarmers answers with the same rule. The `pushCurrentStepOnStack()`
        // (StepSwarming.java:164, bb2020 SwarmingBehaviour.java:111, bb2016 :122) leaves the
        // waiting step on the stack as well (`push_self` on a wait); `leave()` pops it
        // (StepSwarming.java:196), which the driver does when this step stops being current.
        StepOutcome::cont().with_prompt(self.placement_prompt(game)).push_self()
    }

    /// How many swarmers may be placed: Java bb2025 `rolledAmount`, bb2016/bb2020 `allowedAmount`.
    fn allowance(&self, _game: &Game) -> i32 {
        self.rolled_amount
    }

    fn placement_prompt(&self, game: &Game) -> ffb_model::prompts::AgentPrompt {
        ffb_model::prompts::AgentPrompt::SwarmingPlacement {
            team_id: self.team_id.clone().unwrap_or_default(),
            amount: self.allowance(game),
        }
    }

    fn leave(&mut self, game: &mut Game, placed_swarming_players: i32) {
        // Java: restore PRONE → RESERVE for all swarming-team players, then kickoff housekeeping.
        if let Some(ref team_id) = self.team_id.clone() {
            let team = if game.team_home.id == *team_id { &game.team_home } else { &game.team_away };
            let prone_ids: Vec<String> = team.players.iter()
                .filter(|p| game.field_model.player_state(&p.id).map(|s| s.base() == PS_PRONE).unwrap_or(false))
                .map(|p| p.id.clone())
                .collect();
            for pid in prone_ids {
                if let Some(state) = game.field_model.player_state(&pid) {
                    game.field_model.set_player_state(&pid, state.change_base(PS_RESERVE));
                }
            }
        }
        let mechanic = crate::mechanic::game_mechanic_for(game.rules);
        UtilPlayer::refresh_players_for_turn_start(game, &mechanic.enhancements_to_remove_at_end_of_turn(), &mechanic.enhancements_to_remove_at_end_of_turn_when_not_setting_active());
        game.field_model.clear_track_numbers();

        if self.handle_receiving_team {
            game.home_playing = !game.home_playing;
        } else {
            // Java: gameState.setKickingSwarmers(placedSwarmingPlayers)
            game.kicking_swarmers = placed_swarming_players;
        }

        game.set_turn_mode(TurnMode::Kickoff);
        // Java: UtilServerDialog.hideDialog(getGameState())
        crate::util::util_server_dialog::UtilServerDialog::hide_dialog(game);
    }

    fn swarming_team_id(&self, game: &Game) -> String {
        // Java: if handleReceivingTeam → receiving team; else → kicking team.
        if self.handle_receiving_team {
            if game.home_playing {
                game.team_away.id.clone()
            } else {
                game.team_home.id.clone()
            }
        } else {
            if game.home_playing {
                game.team_home.id.clone()
            } else {
                game.team_away.id.clone()
            }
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

    /// §Q2.5b Java bb2025 StepSwarming: the d3 is spent, the step WAITS in TurnMode SWARMING for
    /// placements (`AgentPrompt::SwarmingPlacement`), and CLIENT_END_TURN (ConfirmSetup) with a
    /// legal placement leaves: back to Kickoff, `kickingSwarmers` = the swarmers placed.
    #[test]
    fn swarming_waits_for_placements_and_leaves_on_end_turn() {
        use ffb_model::types::FieldCoordinate;
        let mut game = make_swarming_game();
        let mut step = StepSwarming::new();
        step.handle_receiving_team = false;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert!((1..=3).contains(&step.rolled_amount), "a d3 must be spent");
        assert_eq!(game.turn_mode, TurnMode::Swarming);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SwarmingPlacement { .. })));
        // StepSwarming.java:164: `pushCurrentStepOnStack()` before the dialog -- the waiting step
        // is also the stack top (bc10 s1199224 line 31).
        assert!(out.push_self && out.action == StepAction::Continue);
        let reserve = game.team_home.players.iter()
            .find(|p| game.field_model.player_state(&p.id).map(|s| s.base()) == Some(ffb_model::enums::PS_RESERVE))
            .map(|p| p.id.clone())
            .expect("a reserve lineman");
        let out = step.handle_command(
            // On the LoS: this one-player team must put all its players there (MIN_PLAYERS_ON_LOS).
            &Action::PlacePlayer { player_id: reserve, coord: FieldCoordinate::new(12, 7) }, &mut game, &mut GameRng::new(0));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SwarmingPlacement { .. })), "keeps waiting");
        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
        assert_eq!(game.kicking_swarmers, 1);
    }

    /// NEVER_REACHED bb2025 dialog swarmingError. Java bb2025/kickoff/StepSwarming.java:100-122:
    /// CLIENT_END_TURN (:79-82) counts the team's active players on the pitch (:104-111); more
    /// than `state.rolledAmount` shows `DialogSwarmingErrorParameter(rolledAmount, placed)`
    /// (:116-118) and the step keeps waiting in TurnMode SWARMING. With a player taken back the
    /// next CLIENT_END_TURN passes checkSetup (:119) and leaves (:177-197): KICKOFF, the kicking
    /// swarmers recorded (:191), the dialog hidden (:194).
    #[test]
    fn more_swarmers_than_rolled_show_the_swarming_error_dialog() {
        use ffb_model::dialog::dialog_id::DialogId;
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::enums::PS_STANDING;
        use ffb_model::option::game_option_id;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_swarming_game();
        for id in ["p2", "old"] {
            let p = Player { id: id.into(), name: id.into(), is_lineman: true, ..Default::default() };
            game.team_home.players.push(p);
        }
        game.options.set(game_option_id::MAX_PLAYERS_ON_FIELD, "1");
        game.options.set(game_option_id::MAX_PLAYERS_IN_WIDE_ZONE, "2");
        game.options.set(game_option_id::MIN_PLAYERS_ON_LOS, "0");
        game.turn_mode = TurnMode::Swarming;
        // p1 and p2 swarmed on (active); "old" was fielded before and deactivated (:149-152).
        for (id, y, active) in [("p1", 5, true), ("p2", 6, true), ("old", 7, false)] {
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(8, y));
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING).change_active(active));
        }
        let built = crate::step::driver::make_step_for(StepId::Swarming, Rules::Bb2025);
        assert!(built.type_name().contains("::bb2025::kickoff::step_swarming::"));
        let mut step = StepSwarming::new();
        step.team_id = Some("home".into());
        step.rolled_amount = 1;
        step.allowed_amount = 1;

        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        match &game.dialog_parameter {
            Some(DialogParameter::SwarmingError(p)) => assert_eq!((p.allowed, p.actual), (1, 2)),
            other => panic!("no swarmingError dialog: {other:?}"),
        }
        assert_eq!(game.dialog_id, Some(DialogId::SWARMING_ERROR));
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(out.prompt, Some(ffb_model::prompts::AgentPrompt::SwarmingPlacement { team_id: "home".into(), amount: 1 }));
        assert_eq!(game.turn_mode, TurnMode::Swarming);
        assert_eq!(game.kicking_swarmers, 0);

        // p2 goes back to the reserve box; one regular-cap player plus one swarmer is legal.
        game.field_model.set_player_coordinate("p2", FieldCoordinate::new(-1, 0));
        game.field_model.set_player_state("p2", PlayerState::new(PS_RESERVE));
        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
        assert_eq!(game.kicking_swarmers, 1);
        assert!(game.dialog_parameter.is_none(), ":194 hideDialog");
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

    #[test]
    fn swarming_roll_adds_report() {
        let mut game = make_swarming_game();
        let mut step = StepSwarming::new();
        step.handle_receiving_team = false;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::SWARMING_PLAYERS_ROLL));
    }

    #[test]
    fn swarming_roll_sets_rolled_amount() {
        let mut game = make_swarming_game();
        let mut step = StepSwarming::new();
        step.handle_receiving_team = false;
        step.start(&mut game, &mut GameRng::new(0));
        // rolled_amount should have been set to a valid d6 result (1..=6)
        assert!(step.rolled_amount >= 1 && step.rolled_amount <= 6);
        assert!(game.report_list.has_report(ReportId::SWARMING_PLAYERS_ROLL));
    }
}
