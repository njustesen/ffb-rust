use ffb_model::enums::{TurnMode, InducementPhase};
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::report::bb2016::report_no_players_to_field::ReportNoPlayersToField;
use ffb_model::report::report_id::ReportId;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_box::UtilBox;
use ffb_model::util::util_player::UtilPlayer;
use crate::action::Action;
use crate::mechanic::mixed::setup_mechanic::SetupMechanic;
use crate::mechanic::setup_mechanic::SetupMechanic as SetupMechanicTrait;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::common::inducement::{Inducement, InducementParams};
use crate::util::util_server_setup::UtilServerSetup;

/// 1:1 translation of com.fumbbl.ffb.server.step.bb2016.StepSetup.
///
/// Handles team setup before kickoff. Manages loading/saving/deleting presets
/// (SKIP_STEP), individual player placement (SKIP_STEP), and the final
/// CLIENT_END_TURN that commits the setup.
///
/// On end-setup:
///   - checkNoPlayersInBoxOrField → if triggered, goto GOTO_LABEL_ON_END (auto-TD)
///   - checkSetup() validates formation rules
///   - toggles isHomePlaying, pushes Inducement sequences for BEFORE_SETUP phase
///   - or switches to KICKOFF turn mode
///
/// Init: mandatory GOTO_LABEL_ON_END.
pub struct StepSetup {
    /// Java: fGotoLabelOnEnd (mandatory)
    pub goto_label_on_end: Option<String>,
    /// Java: fEndSetup
    pub end_setup: bool,
}

impl StepSetup {
    pub fn new() -> Self {
        Self {
            goto_label_on_end: None,
            end_setup: false,
        }
    }
}

impl Default for StepSetup {
    fn default() -> Self { Self::new() }
}

impl Step for StepSetup {
    fn id(&self) -> StepId { StepId::Setup }

    /// Java bb2016 `StepSetup.toJsonValue` (:195-200): fEndSetup is written as `endKickoff`.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnEnd".into(), crate::step::step_json::opt_label(self.goto_label_on_end.as_deref()));
        obj.insert("endKickoff".into(), self.end_setup.into());
    }

    /// Java bb2016 `StepSetup.initFrom` (:203-...): GOTO_LABEL_ON_END, END_KICKOFF (fEndSetup).
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.opt_label("gotoLabelOnEnd");
        self.end_setup = j.bool("endKickoff");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // Java: CLIENT_TEAM_SETUP_LOAD/SAVE/DELETE, CLIENT_SETUP_PLAYER → SKIP_STEP
            // In Rust: these are no-ops (the engine processes them transparently)
            Action::PlacePlayer { player_id, coord } => {
                UtilServerSetup::setup_player(game, player_id, *coord);
                // Java: SKIP_STEP. Fall through so the TeamSetup prompt is emitted again (the
                // driver needs a pending prompt), as the live port does.
            }
            Action::ConfirmSetup => {
                // Java: CLIENT_END_TURN from current player → fEndSetup = true → executeStep
                self.end_setup = true;
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            StepParameter::GotoLabelOnEnd(label) => {
                self.goto_label_on_end = Some(label.clone());
                true
            }
            _ => false,
        }
    }
}

impl StepSetup {
    fn execute_step(&mut self, game: &mut Game, _rng: &mut GameRng) -> StepOutcome {
        // Java init() throws without GOTO_LABEL_ON_END; the label is only read on the
        // no-players branch.
        let goto_label = self.goto_label_on_end.clone().unwrap_or_default();

        // Java: checkNoPlayersInBoxOrField()
        let (no_players, no_players_events) = self.check_no_players_in_box_or_field(game);
        if no_players {
            game.set_turn_mode(TurnMode::NoPlayersToField);
            let mut out = StepOutcome::goto(&goto_label);
            for ev in no_players_events { out = out.with_event(ev); }
            return out;
        }

        if self.end_setup {
            // Java: getResult().setSound(SoundId.DING)
            let setup_valid = SetupMechanic::new().check_setup(game, game.home_playing);
            // client-only: show setup error dialog when !setup_valid
            if setup_valid {
                game.home_playing = !game.home_playing;
                // Java: game.getTurnData().setTurnStarted(false); game.getTurnData().setFirstTurnAfterKickoff(false);
                game.turn_data_mut().turn_started = false;
                game.turn_data_mut().first_turn_after_kickoff = false;
                UtilBox::refresh_boxes(game);

                if game.setup_offense {
                    // Java: game.setTurnMode(TurnMode.KICKOFF)
                    game.set_turn_mode(TurnMode::Kickoff);
                } else {
                    // Java: game.setSetupOffense(true)
                    game.setup_offense = true;
                    // Java: push Inducement sequences for BEFORE_SETUP phase (home + away)
                    let seq_home = Inducement::build_sequence(&InducementParams {
                        inducement_phase: InducementPhase::BeforeSetup,
                        home_team: game.home_playing,
                        check_forgo: false,
                    });
                    let seq_away = Inducement::build_sequence(&InducementParams {
                        inducement_phase: InducementPhase::BeforeSetup,
                        home_team: !game.home_playing,
                        check_forgo: false,
                    });
                    return StepOutcome::next().push_seq(seq_home).push_seq(seq_away);
                }
                return StepOutcome::next();
            } else {
                // Java: fEndSetup = false — back to setup (the prompt below asks again).
                self.end_setup = false;
            }
        }

        // Java: neither trigger fired → wait for client commands. The client shows the setup
        // UI by itself; the agents need an explicit ask (same prompt as the live port).
        let (team_id, player_ids) = {
            let team = if game.home_playing { &game.team_home } else { &game.team_away };
            (team.id.clone(), team.players.iter().map(|p| p.id.clone()).collect::<Vec<String>>())
        };
        StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::TeamSetup { team_id, players: player_ids })
    }

    /// Java: checkNoPlayersInBoxOrField() — awards TD if one team has no eligible players.
    fn check_no_players_in_box_or_field(&self, game: &mut Game) -> (bool, Vec<GameEvent>) {
        let team_home = game.team_home.clone();
        let team_away = game.team_away.clone();
        let home_players = UtilPlayer::find_players_in_reserve_or_field(game, &team_home);
        let away_players = UtilPlayer::find_players_in_reserve_or_field(game, &team_away);
        let home_empty = home_players.is_empty();
        let away_empty = away_players.is_empty();
        if home_empty || away_empty {
            let event_team_id = if !home_empty && away_empty {
                // Away has no players — home scores
                game.home_playing = true;
                game.game_result.home.score += 1;
                let id = game.team_away.id.clone();
                // Java: getResult().addReport(new ReportNoPlayersToField(game.getTeamAway().getId()))
                game.report_list.add(ReportNoPlayersToField::new(id.clone()));
                Some(id)
            } else if home_empty && !away_empty {
                // Home has no players — away scores
                game.home_playing = false;
                game.game_result.away.score += 1;
                let id = game.team_home.id.clone();
                // Java: getResult().addReport(new ReportNoPlayersToField(game.getTeamHome().getId()))
                game.report_list.add(ReportNoPlayersToField::new(id.clone()));
                Some(id)
            } else {
                // Both empty — no team id
                // Java: getResult().addReport(new ReportNoPlayersToField(null))
                game.report_list.add(ReportNoPlayersToField::new(String::new()));
                None
            };
            let events = vec![GameEvent::NoPlayersToField { team_id: event_team_id }];
            (true, events)
        } else {
            (false, vec![])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::{Rules, PlayerState, PS_RESERVE, PlayerType, PlayerGender};
    use ffb_model::model::player::Player;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2016)
    }

    /// Creates a game with one reserve player on each team so check_no_players_in_box_or_field = false.
    fn make_game_with_reserves() -> Game {
        let mut game = make_game();
        let p_home = Player {
            id: "h1".into(), name: "h1".into(), nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
                    ..Default::default()
};
        let p_away = Player { id: "a1".into(), name: "a1".into(), ..p_home.clone()
        };
        game.team_home.players.push(p_home);
        game.team_away.players.push(p_away);
        game.field_model.set_player_state("h1", PlayerState::new(PS_RESERVE));
        game.field_model.set_player_state("a1", PlayerState::new(PS_RESERVE));
        // An empty board is only a VALID setup with the field and line-of-scrimmage minimums off.
        // These tests exercise the confirm transition, not setup validation, and used to get both
        // for free because an unset int option read 0; they now read the factory defaults 11 / 3
        // (Java getOptionWithDefault), under which the one available player must be fielded on
        // the line.
        game.options.set(ffb_model::option::game_option_id::MAX_PLAYERS_ON_FIELD, "0");
        game.options.set(ffb_model::option::game_option_id::MIN_PLAYERS_ON_LOS, "0");
        game
    }

    #[test]
    fn goto_label_on_end_parameter_accepted() {
        let mut step = StepSetup::new();
        let ok = step.set_parameter(&StepParameter::GotoLabelOnEnd("end".to_string()));
        assert!(ok);
        assert_eq!(step.goto_label_on_end.as_deref(), Some("end"));
    }

    /// Java StepFactory: a BB2016 game builds `bb2016.StepSetup`.
    #[test]
    fn the_driver_builds_this_class_for_bb2016() {
        let step = crate::step::driver::make_step_for(StepId::Setup, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::step_setup::"));
    }

    /// Java: a waiting setup shows the client its setup UI; the agents get the TeamSetup prompt
    /// (a bare CONTINUE would leave the driver with nothing to ask).
    #[test]
    fn a_waiting_setup_asks_the_team_to_set_up() {
        let mut step = StepSetup::new();
        step.goto_label_on_end = Some("end".into());
        let mut game = make_game_with_reserves();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::TeamSetup { .. })));
    }

    /// Java bb2016 :96 `if (game.isSetupOffense()) game.setTurnMode(TurnMode.KICKOFF)` — the
    /// mixed StepKickoff that follows does not set it.
    #[test]
    fn the_second_setup_sets_the_kickoff_turn_mode() {
        let mut step = StepSetup::new();
        step.goto_label_on_end = Some("end".into());
        let mut game = make_game_with_reserves();
        game.setup_offense = true;
        game.set_turn_mode(TurnMode::Setup);
        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
    }

    #[test]
    fn start_with_label_waits_for_client() {
        let mut step = StepSetup::new();
        step.goto_label_on_end = Some("end".to_string());
        let mut game = make_game_with_reserves();
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Not end_setup yet → Continue
        assert_eq!(out.action, StepAction::Continue);
    }

    #[test]
    fn no_players_on_either_team_gotos_label() {
        let mut step = StepSetup::new();
        step.goto_label_on_end = Some("end".to_string());
        let mut game = make_game(); // empty rosters
        let out = step.start(&mut game, &mut GameRng::new(0));
        // Both teams empty → goto label
        assert_eq!(out.action, StepAction::GotoLabel);
        assert_eq!(out.goto_label.as_deref(), Some("end"));
    }

    #[test]
    fn confirm_setup_transitions_to_next() {
        let mut step = StepSetup::new();
        step.goto_label_on_end = Some("end".to_string());
        let mut game = make_game_with_reserves();
        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        // Setup valid → NextStep
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn confirm_setup_toggles_home_playing() {
        let mut step = StepSetup::new();
        step.goto_label_on_end = Some("end".to_string());
        let mut game = make_game_with_reserves();
        game.home_playing = true;
        step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert!(!game.home_playing);
    }

    #[test]
    fn confirm_setup_sets_kickoff_when_setup_offense() {
        let mut step = StepSetup::new();
        step.goto_label_on_end = Some("end".to_string());
        let mut game = make_game_with_reserves();
        game.setup_offense = true;
        step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
    }

    #[test]
    fn confirm_setup_resets_turn_started_and_first_turn_after_kickoff() {
        // Java: game.getTurnData().setTurnStarted(false); game.getTurnData().setFirstTurnAfterKickoff(false);
        // executed on the newly-playing team's turn data right after the home_playing toggle.
        let mut step = StepSetup::new();
        step.goto_label_on_end = Some("end".to_string());
        let mut game = make_game_with_reserves();
        game.home_playing = true;
        // Away team will become the playing team after toggle — pre-seed dirty flags on it.
        game.turn_data_away.turn_started = true;
        game.turn_data_away.first_turn_after_kickoff = true;
        step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert!(!game.home_playing);
        assert!(!game.turn_data_away.turn_started, "turn_started should be reset to false");
        assert!(!game.turn_data_away.first_turn_after_kickoff, "first_turn_after_kickoff should be reset to false");
    }

    #[test]
    fn unrecognised_parameter_returns_false() {
        let mut step = StepSetup::new();
        let accepted = step.set_parameter(&StepParameter::EndTurn(true));
        assert!(!accepted);
    }

    #[test]
    fn no_away_players_emits_no_players_to_field_report() {
        // Java: addReport(new ReportNoPlayersToField(game.getTeamAway().getId()))
        // when away has no reserve/field players and home does.
        let mut step = StepSetup::new();
        step.goto_label_on_end = Some("end".to_string());
        let mut game = make_game(); // both rosters empty — but we add only home player
        let p_home = Player {
            id: "h1".into(), name: "h1".into(), nr: 1,
            position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 3, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(), niggling_injuries: 0, stat_injuries: vec![],
            current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        };
        game.team_home.players.push(p_home);
        game.field_model.set_player_state("h1", PlayerState::new(PS_RESERVE));
        // Away roster empty → home scores, away team ID is reported
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::NO_PLAYERS_TO_FIELD));
    }

    #[test]
    fn both_teams_empty_emits_no_players_to_field_report() {
        // Java: addReport(new ReportNoPlayersToField(null)) when both teams have no players.
        let mut step = StepSetup::new();
        step.goto_label_on_end = Some("end".to_string());
        let mut game = make_game(); // both rosters empty
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::NO_PLAYERS_TO_FIELD));
    }

    /// NEVER_REACHED bb2016 dialog setupError, on the dispatched step. Java bb2016/StepSetup.java:
    /// CLIENT_END_TURN (:113-115) sets fEndSetup and runs `mechanic.checkSetup` (:140), which shows
    /// `DialogSetupErrorParameter` (mechanic/mixed/SetupMechanic.java:110-113) for an illegal setup; the step then
    /// clears fEndSetup (:157) and keeps waiting with the same team to set up. A CLIENT_SETUP_PLAYER
    /// (:107) that makes the setup legal lets the next CLIENT_END_TURN pass: the other team is on,
    /// and the second setup sets TurnMode KICKOFF.
    #[test]
    fn an_illegal_setup_shows_the_setup_error_dialog_and_asks_again() {
        use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
        use ffb_model::enums::{PlayerState, PS_RESERVE, TurnMode};
        use ffb_model::model::player::Player;
        use ffb_model::option::game_option_id;
        use ffb_model::prompts::AgentPrompt;
        use ffb_model::types::FieldCoordinate;
        let mut game = make_game();
        game.options.set(game_option_id::MAX_PLAYERS_ON_FIELD, "11");
        game.options.set(game_option_id::MAX_PLAYERS_IN_WIDE_ZONE, "2");
        game.options.set(game_option_id::MIN_PLAYERS_ON_LOS, "3");
        for (home, id) in [(true, "h1"), (false, "a1")] {
            let p = Player { id: id.into(), name: id.into(), nr: 1, movement: 6, strength: 3, agility: 3, armour: 8, ..Default::default() };
            if home { game.team_home.players.push(p) } else { game.team_away.players.push(p) }
            game.field_model.set_player_state(id, PlayerState::new(PS_RESERVE));
        }
        game.home_playing = true;
        game.setup_offense = true;
        let mut step = crate::step::driver::make_step_for(StepId::Setup, Rules::Bb2016);
        assert!(step.type_name().contains("::bb2016::step_setup::"), "{}", step.type_name());
        step.set_parameter(&StepParameter::GotoLabelOnEnd("end".into()));

        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        match &game.dialog_parameter {
            Some(DialogParameter::SetupError(p)) => {
                assert_eq!(p.team_id.as_deref(), Some("home"));
                assert_eq!(p.setup_errors, vec![
                    "You placed 0 Players on the field. You have to put all players (except Keen Players) on the field.".to_string(),
                    "You placed 0 Players on the Line of Scrimmage. You have to put all your Players there.".to_string(),
                ]);
            }
            other => panic!("no setupError dialog: {other:?}"),
        }
        assert_eq!(out.action, StepAction::Continue);
        assert!(matches!(&out.prompt, Some(AgentPrompt::TeamSetup { team_id, .. }) if team_id == "home"), "{:?}", out.prompt);
        assert!(game.home_playing, "the same team sets up again");
        assert!(out.pushes.is_empty());

        let out = step.handle_command(
            &Action::PlacePlayer { player_id: "h1".into(), coord: FieldCoordinate::new(12, 7) }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!game.home_playing);
        assert_eq!(game.turn_mode, TurnMode::Kickoff);
    }
}
