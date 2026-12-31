/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2020.kickoff.StepSetup`.
///
/// Handles team setup before kickoff (BB2020).
///
/// Java logic on `fEndSetup = true`:
///  1. Play the "ding" sound.
///  2. Call `SetupMechanic.checkSetup(gameState, isHomePlaying)`.
///     - If valid:
///       - flip `home_playing`, reset turn data flags, refresh boxes.
///       - if `isSetupOffense`: set turn mode to KICKOFF.
///       - else: set `setup_offense = true`, push two Inducement(BEFORE_SETUP) sequences.
///     - If invalid: reset `fEndSetup = false`, stay (Continue).
///  3. CLIENT_TEAM_SETUP_LOAD/SAVE/DELETE and CLIENT_SETUP_PLAYER are SKIP_STEP.
///  4. CLIENT_END_TURN (from current player) sets `fEndSetup = true` and calls EXECUTE_STEP.
///
/// Mandatory init param: `GOTO_LABEL_ON_END` (used by the generator, stored here for JSON).
///
/// client-only: setup error dialog — invalid setup errors shown via dialog; headless rejects silently.
/// client-only: CLIENT_TEAM_SETUP_LOAD/SAVE/DELETE — saved setup management is client-side only.
use ffb_model::enums::{InducementPhase, TurnMode};
use ffb_model::model::game::Game;
use ffb_model::prompts::AgentPrompt;
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_box::UtilBox;
use crate::action::Action;
use crate::mechanic::mixed::setup_mechanic::SetupMechanic;
use crate::mechanic::setup_mechanic::SetupMechanic as SetupMechanicTrait;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};
use crate::step::generator::common::Inducement;
use crate::step::generator::common::inducement::InducementParams;
use crate::util::util_server_setup::UtilServerSetup;

/// Java: `StepSetup` (bb2020/kickoff).
pub struct StepSetup {
    /// Java: `fGotoLabelOnEnd` — mandatory init param.
    pub goto_label_on_end: String,
    /// Java: `fEndSetup` — set true when the coach sends CLIENT_END_TURN.
    pub end_setup: bool,
}

impl StepSetup {
    pub fn new() -> Self {
        Self {
            goto_label_on_end: String::new(),
            end_setup: false,
        }
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if !self.end_setup {
            // Java: implicit setup UI (the step stays in Continue waiting for the client).
            // Emit TeamSetup prompt so the driver waits. Auto-confirm for empty teams.
            // The prompt lists the team as the live port always did (the agents pick the players
            // that `PlayerState.canBeSetUpNextDrive()` allows themselves, as Java's harness does).
            let (team_id, player_ids) = {
                let team = if game.home_playing { &game.team_home } else { &game.team_away };
                (team.id.clone(), team.players.iter().map(|p| p.id.clone()).collect::<Vec<String>>())
            };
            if player_ids.is_empty() {
                // No players: auto-advance without waiting for a client command.
                self.end_setup = true;
                return self.execute_step(game, rng);
            }
            return StepOutcome::cont()
                .with_prompt(AgentPrompt::TeamSetup { team_id, players: player_ids });
        }

        // Java: getResult().setSound(SoundId.DING)
        let setup_valid = SetupMechanic::new().check_setup(game, game.home_playing);
        // client-only: show setup error dialog when !setup_valid

        if setup_valid {
            // Java: game.setHomePlaying(!game.isHomePlaying())
            game.home_playing = !game.home_playing;

            // Java: game.getTurnData().setTurnStarted(false)
            // Java: game.getTurnData().setFirstTurnAfterKickoff(false)
            game.turn_data_mut().turn_started = false;
            game.turn_data_mut().first_turn_after_kickoff = false;

            UtilBox::refresh_boxes(game);

            if game.setup_offense {
                game.set_turn_mode(TurnMode::Kickoff);
                self.end_setup = false;
                StepOutcome::next()
            } else {
                // Java: game.setSetupOffense(true)
                game.setup_offense = true;
                // Java: push Inducement(BEFORE_SETUP, home_playing) + Inducement(BEFORE_SETUP, !home_playing)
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
                // Java: getResult().setNextAction(StepAction.NEXT_STEP)
                StepOutcome::next()
                    .push_seq(seq_own)
                    .push_seq(seq_opponent)
            }
        } else {
            // Invalid setup: let the coach try again. Recurse (not a bare `StepOutcome::cont()`)
            // so the `!self.end_setup` branch above re-emits a real TeamSetup prompt — otherwise
            // the driver is left waiting with no prompt at all.
            self.end_setup = false;
            self.execute_step(game, rng)
        }
    }
}

impl Default for StepSetup {
    fn default() -> Self { Self::new() }
}

impl Step for StepSetup {
    fn id(&self) -> StepId { StepId::Setup }

    /// Java bb2020.kickoff.StepSetup `toJsonValue` (:153-158): GOTO_LABEL_ON_END, END_KICKOFF
    /// (fEndSetup).
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("gotoLabelOnEnd".into(), crate::step::step_json::label(&self.goto_label_on_end));
        obj.insert("endKickoff".into(), self.end_setup.into());
    }

    /// Java bb2020.kickoff.StepSetup `initFrom` (:161-...): GOTO_LABEL_ON_END, END_KICKOFF.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.goto_label_on_end = j.label("gotoLabelOnEnd");
        self.end_setup = j.bool("endKickoff");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: start() calls executeStep() (no super.start() call in bb2020 version)
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: commandStatus = super.handleCommand(pReceivedCommand)
        // Java: switch (pReceivedCommand.getId()):
        //   CLIENT_TEAM_SETUP_LOAD → UtilServerSetup.loadTeamSetup; SKIP_STEP
        //   CLIENT_TEAM_SETUP_SAVE → UtilServerSetup.saveTeamSetup; SKIP_STEP
        //   CLIENT_TEAM_SETUP_DELETE → UtilServerSetup.deleteTeamSetup; SKIP_STEP
        //   CLIENT_SETUP_PLAYER → UtilServerSetup.setupPlayer; SKIP_STEP
        //   CLIENT_END_TURN (from current player) → set fEndSetup=true; EXECUTE_STEP
        match action {
            Action::ConfirmSetup => {
                // Java: CLIENT_END_TURN → fEndSetup = true; EXECUTE_STEP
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
        match param {
            // Java: case GOTO_LABEL_ON_END: fGotoLabelOnEnd = (String) parameter.getValue()
            StepParameter::GotoLabelOnEnd(v) => {
                self.goto_label_on_end = v.clone();
                true
            }
            _ => false,
        }
    }
}

// ── Tests ──────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::Rules;
    use ffb_model::util::rng::GameRng;

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    #[test]
    fn start_with_no_players_auto_advances() {
        // Zero-player teams: setup is trivially valid, auto-advance.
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
    fn set_parameter_goto_label_on_end() {
        let mut step = StepSetup::new();
        assert!(step.set_parameter(&StepParameter::GotoLabelOnEnd("END".into())));
        assert_eq!(step.goto_label_on_end, "END");
    }

    #[test]
    fn place_player_returns_cont_without_advancing() {
        use ffb_model::model::player::Player;
        use ffb_model::enums::{PlayerType, PlayerGender};
        let mut game = make_game();
        // Add player "p1" to home team so UtilServerSetup can find and place them.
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
            &mut game,
            &mut GameRng::new(0),
        );
        assert_eq!(out.action, StepAction::Continue);
        assert_eq!(game.field_model.player_coordinate("p1"), Some(coord));
    }

    #[test]
    fn first_offense_setup_pushes_two_inducement_sequences() {
        let mut game = make_game();
        game.setup_offense = false;
        let mut step = StepSetup::new();
        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(out.pushes.len(), 2, "should push two BeforeSetup Inducement sequences");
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
    fn subsequent_setup_no_sequence_push() {
        let mut game = make_game();
        game.setup_offense = true;
        let mut step = StepSetup::new();
        let out = step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        assert!(out.pushes.is_empty(), "no sequences after first offense setup");
    }

    #[test]
    fn turn_data_reset_on_confirm() {
        let mut game = make_game();
        game.turn_data_mut().turn_started = true;
        game.turn_data_mut().first_turn_after_kickoff = true;
        let mut step = StepSetup::new();
        step.handle_command(&Action::ConfirmSetup, &mut game, &mut GameRng::new(0));
        // The turn data for the flipped side is reset.
        // Since home_playing flips, we check via the turn data accessor for the now-active side.
        // Both were reset before the flip.
        assert!(!game.turn_data_mut().turn_started);
        assert!(!game.turn_data_mut().first_turn_after_kickoff);
    }

    /// NEVER_REACHED bb2020 dialog setupError, on the dispatched step. Java bb2020/kickoff/StepSetup.java:
    /// CLIENT_END_TURN (:105-108) sets fEndSetup and runs `mechanic.checkSetup` (:128), which shows
    /// `DialogSetupErrorParameter` (mechanic/mixed/SetupMechanic.java:110-113) for an illegal setup; the step then
    /// clears fEndSetup (:145) and keeps waiting with the same team to set up. A CLIENT_SETUP_PLAYER
    /// (:99) that makes the setup legal lets the next CLIENT_END_TURN pass: the other team is on,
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
        let mut step = crate::step::driver::make_step_for(StepId::Setup, Rules::Bb2020);
        assert!(step.type_name().contains("::bb2020::kickoff::step_setup::"), "{}", step.type_name());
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
