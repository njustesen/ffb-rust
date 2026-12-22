use ffb_model::enums::InducementPhase;
use ffb_model::model::game::Game;
use ffb_model::prompts::AgentPrompt;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_box::UtilBox;
use crate::action::Action;
// Java: game.getFactory(MECHANIC) gives the bb2025 SetupMechanic here (LINEMAN swarmers, the
// Team Captain check); the mixed one is bb2016 / bb2020's.
use crate::mechanic::bb2025::setup_mechanic::SetupMechanic;
use crate::mechanic::setup_mechanic::SetupMechanic as SetupMechanicTrait;
use crate::step::framework::{Step, StepOutcome};
use crate::step::framework::{StepId, StepParameter};
use crate::step::generator::common::Inducement;
use crate::step::generator::common::inducement::InducementParams;
use crate::util::util_server_setup::UtilServerSetup;

/// Handles team setup (pre-kickoff player placement).
///
/// Java logic on `fEndSetup = true`:
///  1. Play the "ding" sound.
///  2. Call `SetupMechanic.checkSetup(gameState, isHomePlaying)`.
///     - If valid: flip `home_playing`, reset turn data flags, refresh boxes.
///     - If it's the first offense setup (`!isSetupOffense`): push inducement
///       sequences (InducementPhase::BEFORE_SETUP) for both teams.
///     - NEXT_STEP.
///  3. If invalid: set `fEndSetup = false` and stay (Continue).
///
/// `checkSetup` is the bb2025 SetupMechanic's (LINEMAN swarmers, the Team Captain check).
/// The TurnData reset and `home_playing` flip are implemented.
///
/// Mirrors Java `com.fumbbl.ffb.server.step.bb2025.kickoff.StepSetup`.
pub struct StepSetup {
    /// Java: fEndSetup — set true when the coach sends CLIENT_END_TURN.
    pub end_setup: bool,
    /// Java (bb2016/bb2020): fGotoLabelOnEnd — mandatory init param GOTO_LABEL_ON_END.
    /// The bb2025 Java StepSetup does not accept it, but this struct serves all editions
    /// (make_step maps one struct per StepId); stored, unused by the bb2025 logic.
    pub goto_label_on_end: String,
}

impl StepSetup {
    pub fn new() -> Self {
        Self { end_setup: false, goto_label_on_end: String::new() }
    }
}

impl Default for StepSetup {
    fn default() -> Self { Self::new() }
}

impl Step for StepSetup {
    fn id(&self) -> StepId { StepId::Setup }

    /// Java `toJsonValue` (:117-121): END_KICKOFF (fEndSetup).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("endKickoff".into(), self.end_setup.into());
    }

    /// Java `initFrom` (:124-129): END_KICKOFF (fEndSetup). `goto_label_on_end` is not in the
    /// bb2025 class's JSON (it has no such field) and keeps its init value.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.end_setup = j.bool("endKickoff");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            Action::ConfirmSetup => {
                self.end_setup = true;
            }
            Action::PlacePlayer { player_id, coord } => {
                UtilServerSetup::setup_player(game, player_id, *coord);
                // Fall through to execute_step (not an early return): the coach hasn't
                // confirmed yet, so re-emit the TeamSetup prompt for the remaining
                // players instead of leaving the driver with no pending prompt at all.
            }
            _ => {}
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        // Java (bb2016/bb2020) init(): GOTO_LABEL_ON_END (mandatory)
        match param {
            StepParameter::GotoLabelOnEnd(v) => { self.goto_label_on_end = v.clone(); true }
            _ => false,
        }
    }
}

impl StepSetup {
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if !self.end_setup {
            // Java: the client shows setup UI automatically (implicit dialog).
            // In Rust we must be explicit: emit a TeamSetup prompt so the driver waits.
            // Exception: if the team has no players, auto-confirm (trivially valid setup).
            let (team_id, player_ids) = if game.home_playing {
                (game.team_home.id.clone(), game.team_home.players.iter().map(|p| p.id.clone()).collect::<Vec<_>>())
            } else {
                (game.team_away.id.clone(), game.team_away.players.iter().map(|p| p.id.clone()).collect::<Vec<_>>())
            };
            if player_ids.is_empty() {
                // No players: auto-advance without waiting for a client command.
                self.end_setup = true;
                return self.execute_step(game, rng);
            }
            return StepOutcome::cont().with_prompt(AgentPrompt::TeamSetup { team_id, players: player_ids });
        }

        // Java `if (fEndSetup) { getResult().setSound(SoundId.DING); ...`.
        game.step_sound = Some(ffb_model::model::SoundId::DING);
        let setup_valid = SetupMechanic::new().check_setup(game, game.home_playing);
        // client-only: show setup error dialog when !setup_valid

        if setup_valid {
            // Java: flip home_playing so the other team sets up next.
            game.home_playing = !game.home_playing;

            // Java: game.getTurnData().setTurnStarted(false); setFirstTurnAfterKickoff(false).
            game.turn_data_mut().turn_started = false;
            game.turn_data_mut().first_turn_after_kickoff = false;

            UtilBox::refresh_boxes(game);

            if !game.setup_offense {
                // Java: push Inducement(BEFORE_SETUP, home_playing) + Inducement(BEFORE_SETUP, !home_playing)
                game.setup_offense = true;
                let seq_own = Inducement::build_sequence(&InducementParams {
                    inducement_phase: InducementPhase::BeforeSetup,
                    home_team: game.home_playing,
                    check_forgo: false,
                });
                let seq_opponent = Inducement::build_sequence(&InducementParams {
                    inducement_phase: InducementPhase::BeforeSetup,
                    home_team: !game.home_playing,
                    check_forgo: false,
                });
                return StepOutcome::next()
                    .push_seq(seq_own)
                    .push_seq(seq_opponent);
            }

            self.end_setup = false;
            StepOutcome::next()
        } else {
            // Invalid setup: stay and let the coach try again. Recurse (not a bare
            // `StepOutcome::cont()`) so the `!self.end_setup` branch above re-emits a real
            // TeamSetup prompt — otherwise the driver is left waiting with no prompt at all.
            self.end_setup = false;
            self.execute_step(game, rng)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::test_team;
    use crate::step::framework::StepAction;
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        let home = test_team("home", 0);
        let away = test_team("away", 0);
        Game::new(home, away, Rules::Bb2025)
    }

    /// Java `initFrom` (:124-129) is the inverse of `toJsonValue` (:117-121).
    #[test]
    fn json_round_trip() {
        for end_setup in [true, false] {
            let mut step = StepSetup::new();
            step.end_setup = end_setup;
            let mut obj = serde_json::Map::new();
            step.json_fields(Rules::Bb2025, &mut obj);
            assert_eq!(obj["endKickoff"], serde_json::json!(end_setup));
            let mut back = StepSetup::new();
            back.end_setup = !end_setup;
            back.init_json_fields(Rules::Bb2025, &obj);
            let mut again = serde_json::Map::new();
            back.json_fields(Rules::Bb2025, &mut again);
            assert_eq!(obj, again);
            assert_eq!(back.end_setup, end_setup);
        }
    }

    #[test]
    fn start_with_no_players_auto_advances() {
        // Zero-player teams: setup is trivially valid, auto-advance without prompting.
        let mut game = make_game();
        let mut step = StepSetup::new();
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn confirm_setup_action_returns_next_step() {
        let mut game = make_game();
        let mut step = StepSetup::new();
        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn confirm_setup_flips_home_playing() {
        let mut game = make_game();
        game.home_playing = true;
        let mut step = StepSetup::new();
        step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert!(!game.home_playing);
    }

    #[test]
    fn place_player_action_returns_cont_without_advancing() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        let mut game = make_game();
        game.team_home.players.push(Player {
            id: "p1".into(), name: "p1".into(), nr: 1, position_id: "pos".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 8,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        });
        let mut step = StepSetup::new();
        let coord = ffb_model::types::FieldCoordinate::new(5, 7);
        let out = step.handle_command(
            &Action::PlacePlayer { player_id: "p1".into(), coord },
            &mut game, &mut GameRng::new(0),
        );
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(game.field_model.player_coordinate("p1"), Some(coord));
    }

    #[test]
    fn first_offense_setup_sets_setup_offense_flag() {
        let mut game = make_game();
        game.setup_offense = false;
        let mut step = StepSetup::new();
        step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert!(game.setup_offense);
    }

    #[test]
    fn first_offense_setup_pushes_two_inducement_sequences() {
        let mut game = make_game();
        game.setup_offense = false;
        let mut step = StepSetup::new();
        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert_eq!(out.pushes.len(), 2, "should push two BeforeSetup Inducement sequences");
        assert_eq!(out.pushes[0][0].step_id, StepId::InitInducement);
        assert_eq!(out.pushes[1][0].step_id, StepId::InitInducement);
    }

    /// Java bb2025 SetupMechanic.checkSetup:73-75 / 116-118 (the bb2025 class, not the mixed one):
    /// a needsToBeSetUp player (Team Captain) left in reserves fails the setup, so the coach is
    /// asked again and the other team does not set up yet.
    #[test]
    fn a_team_captain_in_reserves_fails_the_setup() {
        use ffb_model::model::player::Player;
        use ffb_model::model::skill_def::SkillWithValue;
        use ffb_model::enums::{PlayerState, SkillId, PS_RESERVE};
        let mut game = make_game();
        game.home_playing = true;
        game.setup_offense = true;
        game.team_home.players.push(Player {
            id: "captain".into(), nr: 1, movement: 6, strength: 3, agility: 3, armour: 8,
            starting_skills: vec![SkillWithValue { skill_id: SkillId::TeamCaptain, value: None }],
            ..Default::default()
        });
        game.field_model.set_player_state("captain", PlayerState::new(PS_RESERVE));
        let mut step = StepSetup::new();
        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue, "asked to set up again");
        assert!(game.home_playing, "the other team does not set up yet");
    }

    #[test]
    fn subsequent_offense_setup_no_sequence_push() {
        let mut game = make_game();
        game.setup_offense = true;
        let mut step = StepSetup::new();
        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert!(out.pushes.is_empty(), "no sequences after first offense");
    }

    /// NEVER_REACHED bb2025 dialog setupError, on the dispatched step. Java bb2025/kickoff/StepSetup.java:
    /// CLIENT_END_TURN (:71-74) sets fEndSetup and runs `mechanic.checkSetup` (:94), which shows
    /// `DialogSetupErrorParameter` (mechanic/bb2025/SetupMechanic.java:120-123) for an illegal setup; the step then
    /// clears fEndSetup (:109) and keeps waiting with the same team to set up. A CLIENT_SETUP_PLAYER
    /// (:65) that makes the setup legal lets the next CLIENT_END_TURN pass: the other team is on
    /// (:95) and the step goes on (:107); this class sets no turn mode.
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
        let mut step = crate::step::driver::make_step_for(StepId::Setup, Rules::Bb2025);
        assert!(step.type_name().contains("::bb2025::kickoff::step_setup::"), "{}", step.type_name());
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
        // bb2025/kickoff/StepSetup.java:94-107 sets no turn mode (the bb2016 / bb2020 classes
        // set KICKOFF at the end of the second setup).
        assert_ne!(game.turn_mode, TurnMode::Kickoff);
    }
}
