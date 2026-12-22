//! 1:1 port of upstream `com.fumbbl.ffb.server.step.bb2025.kickoff.StepDwarfenWisdom` (§U1.5
//! dwarfen wisdom; upstream PR #251, at the 0909 oracle point `b53c68235` and unchanged to the head
//! but for `edddf92a1`, switch `DWARFEN_WISDOM_REACTIVATE`). Not in 3.2.0: the bb2025 Kickoff
//! sequence pushes it only from switch `DWARFEN_WISDOM` on (`sequences::apply_dwarfen_wisdom`).
//!
//! After both teams set up, a team holding a Dwarfen Wisdom inducement (Josef Bugman) may use it:
//! D3 players on the pitch (at most the eligible ones) are taken off and set up again.
//!
//! Agent contract (Java's commands): the use-inducement dialog is `AgentPrompt::UseInducement`
//! (CLIENT_USE_INDUCEMENT = `Action::UseInducement`, a null type / `Acknowledge` declines); the
//! player choice is `AgentPrompt::PlayerChoice` with reason `DWARFEN_WISDOM` (CLIENT_PLAYER_CHOICE
//! = `Action::PlayerChoice`); the re-setup waits as `AgentPrompt::KickoffEventPlacement` with mode
//! `DwarfenWisdom` (CLIENT_SETUP_PLAYER = `Action::PlacePlayer`, CLIENT_END_TURN =
//! `Action::EndTurn` / `ConfirmSetup`).

use std::collections::HashMap;

use ffb_model::dialog::dialog_parameter_factory::DialogParameter;
use ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter;
use ffb_model::dialog::dialog_use_inducement_parameter::DialogUseInducementParameter;
use ffb_model::enums::{TurnMode, PS_PRONE, PS_RESERVE};
use ffb_model::inducement::usage::Usage;
use ffb_model::model::game::Game;
use ffb_model::model::server_revision::sw;
use ffb_model::report::bb2025::report_dwarfen_wisdom_roll::ReportDwarfenWisdomRoll;
use ffb_model::types::{FieldCoordinate, FieldCoordinateBounds};
use ffb_model::util::rng::GameRng;
use ffb_model::util::util_box::UtilBox;

use crate::action::Action;
use crate::step::framework::{Step, StepId, StepOutcome, StepParameter};
use crate::util::util_server_dialog::UtilServerDialog;
use crate::util::util_server_setup::UtilServerSetup;

/// Java `StepDwarfenWisdom` (`state` = Java's `StepState` fields, flattened).
#[derive(Debug, Default)]
pub struct StepDwarfenWisdom {
    /// Java `state.confirmed`: the use-inducement dialog was answered.
    pub confirmed: bool,
    /// Java `state.endTurn`: CLIENT_END_TURN arrived during the re-setup.
    pub end_turn: bool,
    /// Java `state.handleReceivingTeam` (init parameter HANDLE_RECEIVING_TEAM).
    pub handle_receiving_team: bool,
    /// Java `state.roll`: the D3.
    pub roll: i32,
    /// Java `state.allowedAmount`: min(roll, eligible players).
    pub allowed_amount: i32,
    /// Java `state.teamId`.
    pub team_id: Option<String>,
    /// Java `selectedInducementType` (null = declined).
    pub selected_inducement_type: Option<String>,
    /// Java `playersAtCoordinates`: each eligible player's square before the re-setup.
    pub players_at_coordinates: HashMap<String, FieldCoordinate>,
    /// Java `selectedPlayers`.
    pub selected_players: Vec<String>,
    /// Java `eligiblePlayers`.
    pub eligible_players: Vec<String>,
}

impl StepDwarfenWisdom {
    pub fn new() -> Self { Self::default() }

    /// Java `dwarfenWisdomTeam(Game)`.
    fn dwarfen_wisdom_team(&self, game: &Game) -> String {
        let home = if self.handle_receiving_team { !game.home_playing } else { game.home_playing };
        if home { game.team_home.id.clone() } else { game.team_away.id.clone() }
    }

    fn team_player_ids(game: &Game, team_id: &str) -> Vec<String> {
        let team = if game.team_home.id == team_id { &game.team_home } else { &game.team_away };
        team.players.iter().map(|p| p.id.clone()).collect()
    }

    fn on_field(game: &Game, player_id: &str) -> Option<FieldCoordinate> {
        game.field_model.player_coordinate(player_id).filter(|c| FieldCoordinateBounds::FIELD.is_in_bounds(*c))
    }

    fn placement_prompt(&self, game: &Game) -> StepOutcome {
        StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::KickoffEventPlacement {
            team_id: self.team_id.clone().unwrap_or_else(|| game.active_team().id.clone()),
            mode: "DwarfenWisdom".into(),
        })
    }

    /// Java `executeStep()`.
    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        if game.turn_mode == TurnMode::DwarfenWisdom {
            if self.end_turn {
                self.end_turn = false;
                game.step_sound = Some(ffb_model::model::SoundId::DING);
                // Java: the eligible players whose square changed.
                let moved_players: Vec<String> = self.players_at_coordinates.iter()
                    .filter(|(id, c)| game.field_model.player_coordinate(id) != Some(**c))
                    .map(|(id, _)| id.clone())
                    .collect();
                if self.valid_dwarfen_wisdom(moved_players)
                    && crate::mechanic::setup_mechanic_for(game.rules).check_setup(game, game.home_playing)
                {
                    return self.leave(game);
                }
            } else {
                let team_id = self.team_id.clone().unwrap_or_default();
                // Java `UtilServerInducementUse.useInducement(gameState, actingTeam, type, 1)`.
                if let Some(t) = self.selected_inducement_type.clone() {
                    let set = if game.team_home.id == team_id {
                        &mut game.turn_data_home.inducement_set
                    } else {
                        &mut game.turn_data_away.inducement_set
                    };
                    crate::util::util_server_inducement_use::UtilServerInducementUse::use_inducement_in_set(&t, 1, set);
                }
                for pid in Self::team_player_ids(game, &team_id) {
                    if Self::on_field(game, &pid).is_some() {
                        let state = game.field_model.player_state(&pid).unwrap_or_default();
                        if self.selected_players.contains(&pid) {
                            game.field_model.set_player_state(&pid, state.change_base(PS_RESERVE));
                            UtilBox::put_player_into_box(game, &pid);
                        } else {
                            game.field_model.set_player_state(&pid, state.change_active(false));
                        }
                    }
                }
            }
            return self.placement_prompt(game);
        }

        if self.team_id.is_none() {
            self.team_id = Some(self.dwarfen_wisdom_team(game));
        }
        let team_id = self.team_id.clone().unwrap_or_default();
        let inducement_set = if game.team_home.id == team_id {
            &game.turn_data_home.inducement_set
        } else {
            &game.turn_data_away.inducement_set
        };
        // Java: the first type with Usage.RESETUP_D3_PLAYERS that has uses left.
        let wisdom_type = inducement_set.get_inducements().into_iter()
            .filter(|i| i.has_usage(Usage::RESETUP_D3_PLAYERS))
            .map(|i| i.type_id.clone())
            .find(|t| inducement_set.has_uses_left(t));
        let Some(wisdom_type) = wisdom_type else {
            return StepOutcome::next();
        };

        if !self.confirmed {
            if self.handle_receiving_team {
                game.home_playing = !game.home_playing;
            }
            // Java `game.setDialogParameter(new DialogUseInducementParameter(teamId, {type}))`.
            let dialog = DialogParameter::UseInducement(DialogUseInducementParameter {
                team_id: Some(team_id.clone()),
                inducement_types: vec![Some(wisdom_type.clone())],
                cards: Vec::new(),
                player_id: None,
            });
            game.dialog_id = Some(dialog.get_id());
            game.dialog_parameter = Some(dialog);
            game.dialog_set_count += 1;
            return StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::UseInducement {
                team_id,
                inducement_types: vec![wisdom_type],
                cards: Vec::new(),
            });
        }

        if self.selected_inducement_type.is_none() {
            if self.handle_receiving_team {
                game.home_playing = !game.home_playing;
            }
            return StepOutcome::next();
        }

        self.eligible_players.clear();
        self.selected_players.clear();
        self.players_at_coordinates.clear();

        for pid in Self::team_player_ids(game, &team_id) {
            if let Some(c) = Self::on_field(game, &pid) {
                self.eligible_players.push(pid.clone());
                self.players_at_coordinates.insert(pid, c);
            } else if let Some(state) = game.field_model.player_state(&pid) {
                if state.base() == PS_RESERVE {
                    game.field_model.set_player_state(&pid, state.change_base(PS_PRONE));
                }
            }
        }

        if self.eligible_players.is_empty() {
            return self.leave(game);
        }

        self.roll = rng.d3();
        self.allowed_amount = self.roll.min(self.eligible_players.len() as i32);
        game.report_list.add(ReportDwarfenWisdomRoll::new(team_id.clone(), self.roll, self.allowed_amount));

        UtilServerDialog::show_dialog(game, DialogParameter::PlayerChoice(DialogPlayerChoiceParameter {
            team_id: Some(team_id),
            player_choice_mode: Some("dwarfenWisdom".into()),
            player_ids: self.eligible_players.clone(),
            descriptions: Vec::new(),
            max_selects: self.allowed_amount,
            min_selects: 1,
        }), false);
        StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::PlayerChoice {
            eligible_players: self.eligible_players.clone(),
            reason: "DWARFEN_WISDOM".into(),
            descriptions: Vec::new(),
        })
    }

    /// Java `validDwarfenWisdom(List<Player> movedPlayers)`.
    fn valid_dwarfen_wisdom(&self, mut moved_players: Vec<String>) -> bool {
        let too_many_players_moved = moved_players.len() as i32 > self.allowed_amount;
        moved_players.retain(|p| !self.selected_players.contains(p));
        !too_many_players_moved && moved_players.is_empty()
    }

    /// Java `leave(Game)`.
    fn leave(&mut self, game: &mut Game) -> StepOutcome {
        let team_id = self.team_id.clone().unwrap_or_default();
        let reactivate = game.server_revision.is_on(sw::DWARFEN_WISDOM_REACTIVATE);
        for pid in Self::team_player_ids(game, &team_id) {
            let Some(state) = game.field_model.player_state(&pid) else { continue };
            if state.base() == PS_PRONE {
                game.field_model.set_player_state(&pid, state.change_base(PS_RESERVE));
            } else if reactivate && self.eligible_players.contains(&pid)
                && !self.selected_players.contains(&pid) && !state.is_active()
            {
                // 1121 / head (edddf92a1): the players locked in place get their active flag back.
                game.field_model.set_player_state(&pid, state.change_active(true));
            }
        }
        game.set_turn_mode(TurnMode::Kickoff);
        if self.handle_receiving_team {
            game.home_playing = !game.home_playing;
        }
        UtilServerDialog::hide_dialog(game);
        StepOutcome::next()
    }
}

impl Step for StepDwarfenWisdom {
    fn id(&self) -> StepId { StepId::DwarfenWisdom }

    /// Java `toJsonValue`: CONFIRMED, END_TURN, HANDLE_RECEIVING_TEAM, ROLL, NR_OF_PLAYERS_ALLOWED,
    /// TEAM_ID, INDUCEMENT_TYPE, PLAYERS_AT_COORDINATES, PLAYER_IDS_SELECTED, ELIGIBLE_PLAYER_IDS.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("confirmed".into(), self.confirmed.into());
        obj.insert("endTurn".into(), self.end_turn.into());
        obj.insert("handleReceivingTeam".into(), self.handle_receiving_team.into());
        obj.insert("roll".into(), self.roll.into());
        obj.insert("nrOfPlayersAllowed".into(), self.allowed_amount.into());
        obj.insert("teamId".into(), self.team_id.as_deref().into());
        obj.insert("inducementType".into(), self.selected_inducement_type.as_deref().into());
        obj.insert("playersAtCoordinates".into(), crate::step::step_json::coordinate_map(&self.players_at_coordinates));
        obj.insert("playerIdsSelected".into(), crate::step::step_json::strings(Some(&self.selected_players)));
        obj.insert("eligiblePlayerIds".into(), crate::step::step_json::strings(Some(&self.eligible_players)));
    }

    /// Java `initFrom`.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.confirmed = j.bool("confirmed");
        self.end_turn = j.bool("endTurn");
        self.handle_receiving_team = j.bool("handleReceivingTeam");
        self.roll = j.i32("roll");
        self.allowed_amount = j.i32("nrOfPlayersAllowed");
        self.team_id = j.opt_str("teamId");
        self.selected_inducement_type = j.opt_str("inducementType");
        self.players_at_coordinates = obj.get("playersAtCoordinates").and_then(|v| v.as_object())
            .map(|m| m.iter().filter_map(|(k, v)| FieldCoordinate::from_json(v).map(|c| (k.clone(), c))).collect())
            .unwrap_or_default();
        self.selected_players = j.strings("playerIdsSelected").unwrap_or_default();
        self.eligible_players = j.strings("eligiblePlayerIds").unwrap_or_default();
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    /// Java `handleCommand`.
    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        match action {
            // CLIENT_USE_INDUCEMENT: the type (null = declined).
            Action::UseInducement { inducement_type, .. } => {
                self.selected_inducement_type = inducement_type.clone();
                self.confirmed = true;
            }
            Action::Acknowledge if !self.confirmed => {
                self.selected_inducement_type = None;
                self.confirmed = true;
            }
            // CLIENT_END_TURN. cddbe82fd :116: the sender test only (any turn mode); from
            // END_TURN_COMMAND_VALIDATOR (546c2fbcc, :117) valid only in TurnMode DWARFEN_WISDOM
            // (the ffb-server bridge applies the same validator before the step sees it).
            Action::EndTurn | Action::ConfirmSetup
                if !game.server_revision.is_on(sw::END_TURN_COMMAND_VALIDATOR)
                    || game.turn_mode == TurnMode::DwarfenWisdom =>
            {
                self.end_turn = true;
            }
            // CLIENT_SETUP_PLAYER: place, SKIP_STEP (no executeStep).
            Action::PlacePlayer { player_id, coord } => {
                UtilServerSetup::setup_player(game, player_id, *coord);
                return self.placement_prompt(game);
            }
            // CLIENT_PLAYER_CHOICE in mode DWARFEN_WISDOM.
            Action::PlayerChoice { player_ids, mode, .. } if mode == "DWARFEN_WISDOM" => {
                // Java throws on an empty or ineligible selection (FantasyFootballException).
                assert!(!player_ids.is_empty(), "Client submitted Dwarfen Wisdom without selecting a player");
                assert!(player_ids.iter().all(|p| self.eligible_players.contains(p)),
                    "Client selected player that is not eligible");
                self.selected_players.extend(player_ids.iter().cloned());
                game.set_turn_mode(TurnMode::DwarfenWisdom);
            }
            _ => {
                return if game.turn_mode == TurnMode::DwarfenWisdom {
                    self.placement_prompt(game)
                } else {
                    StepOutcome::cont()
                };
            }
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
    use crate::step::framework::{test_team, StepAction};
    use ffb_model::enums::{PlayerState, PlayerType, PlayerGender, Rules, PS_STANDING};
    use ffb_model::inducement::inducement::Inducement;
    use ffb_model::model::player::Player;
    use ffb_model::model::server_revision::ServerRevision;

    fn player(id: &str, nr: i32) -> Player {
        Player {
            id: id.into(), name: id.into(), nr, position_id: "lineman".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            ..Default::default()
        }
    }

    /// Home kicks (home playing); home has two players on the pitch and one reserve.
    fn game(revision: &str, with_wisdom: bool) -> Game {
        let mut home = test_team("home", 0);
        home.players = vec![player("h1", 1), player("h2", 2), player("h3", 3)];
        let away = test_team("away", 0);
        let mut game = Game::new(home, away, Rules::Bb2025);
        game.server_revision = ServerRevision::at(revision).unwrap();
        game.home_playing = true;
        game.set_turn_mode(TurnMode::Kickoff);
        // a two-player setup (both on the line of scrimmage) passes the setup check
        game.options.set(ffb_model::option::game_option_id::MAX_PLAYERS_ON_FIELD, "2");
        game.options.set(ffb_model::option::game_option_id::MIN_PLAYERS_ON_LOS, "2");
        for (id, y) in [("h1", 7), ("h2", 8)] {
            game.field_model.set_player_state(id, PlayerState::new(PS_STANDING));
            game.field_model.set_player_coordinate(id, FieldCoordinate::new(12, y));
        }
        game.field_model.set_player_state("h3", PlayerState::new(PS_RESERVE));
        UtilBox::put_player_into_box(&mut game, "h3");
        if with_wisdom {
            game.turn_data_home.inducement_set.add_inducement(
                Inducement::new("dwarfenWisdom", 1, vec![Usage::RESETUP_D3_PLAYERS]));
        }
        game
    }

    /// Java `executeStep`: no type with RESETUP_D3_PLAYERS and uses left -> NEXT_STEP, no die.
    #[test]
    fn without_a_dwarfen_wisdom_inducement_the_step_passes() {
        let mut g = game("0909", false);
        let mut rng = GameRng::new(1);
        let mut step = StepDwarfenWisdom::new();
        assert_eq!(step.start(&mut g, &mut rng).action, StepAction::NextStep);
        // no die drawn: the stream continues as a fresh one
        assert_eq!(rng.d6(), GameRng::new(1).d6());
    }

    /// Java: the use-inducement dialog first (CONTINUE); a declined dialog (null type) leaves with
    /// NEXT_STEP and the receiving team's home flip undone.
    #[test]
    fn a_declined_dialog_leaves_and_restores_the_playing_team() {
        let mut g = game("0909", true);
        g.home_playing = false; // home is the receiving team
        let mut step = StepDwarfenWisdom::new();
        step.set_parameter(&StepParameter::HandleReceivingTeam(true));
        let out = step.start(&mut g, &mut GameRng::new(1));
        assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::UseInducement { .. })));
        assert!(g.home_playing, "receiving team plays the dialog");
        let out = step.handle_command(&Action::UseInducement { inducement_type: None, card_id: None, player_ids: vec![] },
            &mut g, &mut GameRng::new(1));
        assert_eq!(out.action, StepAction::NextStep);
        assert!(!g.home_playing);
    }

    /// Java: used -> D3, eligible = players on the pitch, reserves set PRONE (cddbe82fd), a
    /// DWARFEN_WISDOM player choice; the choice boxes the chosen, deactivates the rest, uses the
    /// inducement; an unmoved CLIENT_END_TURN leaves: PRONE back to RESERVE, TurnMode KICKOFF.
    /// At 0909 the locked player stays inactive; from DWARFEN_WISDOM_REACTIVATE (1121) it is
    /// reactivated (edddf92a1, leave :273-276).
    #[test]
    fn the_re_setup_reactivates_locked_players_only_from_its_switch() {
        for (rev, reactivated) in [("0909", false), ("1121", true)] {
            let mut g = game(rev, true);
            let mut rng = GameRng::new(7);
            let mut step = StepDwarfenWisdom::new();
            step.start(&mut g, &mut rng);
            let out = step.handle_command(&Action::UseInducement { inducement_type: Some("dwarfenWisdom".into()),
                card_id: None, player_ids: vec![] }, &mut g, &mut rng);
            assert!((1..=3).contains(&step.roll));
            assert_eq!(step.allowed_amount, step.roll.min(2));
            assert_eq!(step.eligible_players, vec!["h1".to_string(), "h2".to_string()]);
            assert_eq!(g.field_model.player_state("h3").unwrap().base(), PS_PRONE);
            assert!(g.report_list.has_report(ffb_model::report::report_id::ReportId::DWARFEN_WISDOM_ROLL));
            assert!(matches!(out.prompt, Some(ffb_model::prompts::AgentPrompt::PlayerChoice { ref reason, .. }) if reason == "DWARFEN_WISDOM"));
            step.handle_command(&Action::PlayerChoice { player_id: Some("h1".into()), player_ids: vec!["h1".into()],
                mode: "DWARFEN_WISDOM".into() }, &mut g, &mut rng);
            assert_eq!(g.turn_mode, TurnMode::DwarfenWisdom);
            assert_eq!(g.field_model.player_state("h1").unwrap().base(), PS_RESERVE);
            assert!(!g.field_model.player_state("h2").unwrap().is_active());
            assert!(!g.turn_data_home.inducement_set.has_uses_left("dwarfenWisdom"));
            // h1 back on its old square, nobody else moved.
            step.handle_command(&Action::PlacePlayer { player_id: "h1".into(), coord: FieldCoordinate::new(12, 7) },
                &mut g, &mut rng);
            let out = step.handle_command(&Action::EndTurn, &mut g, &mut rng);
            assert_eq!(out.action, StepAction::NextStep, "{rev}");
            assert_eq!(g.turn_mode, TurnMode::Kickoff);
            assert_eq!(g.field_model.player_state("h3").unwrap().base(), PS_RESERVE);
            assert_eq!(g.field_model.player_state("h2").unwrap().is_active(), reactivated, "{rev}");
        }
    }

    /// U9.3: u14head StepDwarfenWisdom.java:251-257: one d3, `allowedAmount = min(roll, eligible)`,
    /// ReportDwarfenWisdomRoll(teamId, roll, allowedAmount), then the DWARFEN_WISDOM player choice
    /// over the players on the pitch with max `allowedAmount` and min 1.
    #[test]
    fn the_wisdom_roll_report_and_dialog_carry_the_d3_and_the_allowed_amount() {
        use ffb_model::report::i_report::IReport;
        use ffb_model::report::report_id::ReportId;
        let mut seen = std::collections::BTreeSet::new();
        for seed in 0..30u64 {
            let mut g = game("u14head", true);
            let mut rng = GameRng::new(seed);
            let mut step = StepDwarfenWisdom::new();
            step.start(&mut g, &mut rng);
            assert!(!g.report_list.has_report(ReportId::DWARFEN_WISDOM_ROLL), "no roll before the inducement is used");
            step.handle_command(&Action::UseInducement { inducement_type: Some("dwarfenWisdom".into()),
                card_id: None, player_ids: vec![] }, &mut g, &mut rng);
            let reports: Vec<_> = g.report_list.get_reports().iter()
                .filter(|r| r.get_id() == ReportId::DWARFEN_WISDOM_ROLL).filter_map(|r| r.to_json()).collect();
            assert_eq!(reports.len(), 1);
            let roll = reports[0]["roll"].as_i64().unwrap();
            assert!((1..=3).contains(&roll));
            seen.insert(roll);
            assert_eq!(reports[0]["nrOfPlayers"].as_i64(), Some(roll.min(2)), "two players on the pitch");
            assert_eq!(reports[0]["teamId"].as_str(), Some(g.team_home.id.as_str()));
            match &g.dialog_parameter {
                Some(DialogParameter::PlayerChoice(p)) => {
                    assert_eq!(p.player_choice_mode.as_deref(), Some("dwarfenWisdom"));
                    assert_eq!(p.player_ids, vec!["h1".to_string(), "h2".to_string()]);
                    assert_eq!((p.max_selects as i64, p.min_selects), (roll.min(2), 1));
                }
                other => panic!("expected the player choice, got {:?}", other.as_ref().map(|d| d.get_id())),
            }
        }
        assert_eq!(seen.len(), 3, "every d3 face in 30 seeds");
    }

    /// Java `validDwarfenWisdom`: more players moved than allowed, or an unchosen one moved, keeps
    /// the re-setup waiting.
    #[test]
    fn moving_an_unchosen_player_keeps_the_re_setup_waiting() {
        let mut step = StepDwarfenWisdom { allowed_amount: 1, selected_players: vec!["h1".into()], ..Default::default() };
        assert!(step.valid_dwarfen_wisdom(vec!["h1".into()]));
        assert!(!step.valid_dwarfen_wisdom(vec!["h2".into()]));
        step.allowed_amount = 0;
        assert!(!step.valid_dwarfen_wisdom(vec!["h1".into()]));
    }

    /// CLIENT_END_TURN outside TurnMode DWARFEN_WISDOM: cddbe82fd :116 takes it (sender test only,
    /// endTurn set); from END_TURN_COMMAND_VALIDATOR (546c2fbcc :117) it is ignored.
    #[test]
    fn an_end_turn_outside_the_re_setup_is_ignored_from_the_validator_switch() {
        for (rev, taken) in [("2026-09-03", true), ("0909", false)] {
            let mut g = game(rev, true);
            let mut rng = GameRng::new(7);
            let mut step = StepDwarfenWisdom::new();
            step.start(&mut g, &mut rng); // the use-inducement dialog, TurnMode KICKOFF
            step.handle_command(&Action::EndTurn, &mut g, &mut rng);
            assert_eq!(step.end_turn, taken, "{rev}");
        }
    }

    /// Java `toJsonValue` / `initFrom` keys (the U1.4 tapes carry the step on the kick-off stack).
    #[test]
    fn json_round_trips() {
        let mut step = StepDwarfenWisdom { confirmed: true, handle_receiving_team: true, roll: 2, allowed_amount: 2,
            team_id: Some("t".into()), selected_inducement_type: Some("dwarfenWisdom".into()),
            selected_players: vec!["a".into()], eligible_players: vec!["a".into(), "b".into()], ..Default::default() };
        step.players_at_coordinates.insert("a".into(), FieldCoordinate::new(3, 4));
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2025, &mut obj);
        assert_eq!(obj["nrOfPlayersAllowed"], 2);
        let mut back = StepDwarfenWisdom::new();
        back.init_json_fields(Rules::Bb2025, &obj);
        assert_eq!((back.confirmed, back.handle_receiving_team, back.roll, back.allowed_amount), (true, true, 2, 2));
        assert_eq!(back.players_at_coordinates.get("a"), Some(&FieldCoordinate::new(3, 4)));
        assert_eq!(back.eligible_players.len(), 2);
        assert_eq!(back.selected_inducement_type.as_deref(), Some("dwarfenWisdom"));
    }
}
