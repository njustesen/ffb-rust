/// 1:1 translation of `com.fumbbl.ffb.server.step.bb2020.end.StepAssignTouchdowns`.
///
/// Awards pending touchdowns (from illegal concession) to surviving players of the winning team.
///
/// Flow:
/// - If no winning team (winning_team_id == None) → NEXT_STEP immediately.
/// - Collect surviving players (TODO: filter killed/recoveringInjury via field_model).
/// - If no players → touchdowns = 0.
/// - If conceded legally → cap touchdowns at 1.
/// - If admin mode: randomly shuffle-assign each touchdown to a player.
/// - If player_id was set (via SelectPlayer dialog response): award one touchdown, decrement.
/// - When touchdowns <= 0 → NEXT_STEP, zero the other team's player touchdowns.
/// - While touchdowns remain → show ASSIGN_TOUCHDOWN dialog → Continue.
///
/// The ASSIGN_TOUCHDOWN dialog is shown (DialogPlayerChoiceParameter) and the step waits with a
/// `PlayerChoice` prompt; the coach's choice arrives as `SelectPlayer`.
/// PlayerNote("is awarded a touchdown") GameEvent wired.
use ffb_model::events::GameEvent;
use ffb_model::model::game::Game;
use ffb_model::report::mixed::report_player_event::ReportPlayerEvent;
use ffb_model::report::report_id::ReportId;
use ffb_model::util::rng::GameRng;
use crate::action::Action;
use crate::step::framework::{Step, StepOutcome, StepId, StepParameter};

/// Java: `StepAssignTouchdowns` (bb2020/end).
pub struct StepAssignTouchdowns {
    /// Java: `touchdowns`
    pub touchdowns: i32,
    /// Java: `winningTeamId`
    pub winning_team_id: Option<String>,
    /// Java: `playerId`
    pub player_id: Option<String>,
}

impl StepAssignTouchdowns {
    pub fn new() -> Self {
        Self {
            touchdowns: 0,
            winning_team_id: None,
            player_id: None,
        }
    }

    fn execute_step(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        let mut pending_events: Vec<GameEvent> = vec![];
        // Java: if (winningTeamId == null) { setNextAction(NEXT_STEP); return; }
        let winning_team_id = match self.winning_team_id.clone() {
            Some(id) => id,
            None => return StepOutcome::next(),
        };

        // Java: List<Player> players = findPlayers(game, game.getTeamById(winningTeamId))
        // Filter: player.getRecoveringInjury() == null && !playerState.isKilled()
        let players: Vec<String> = if game.team_home.id == winning_team_id {
            game.team_home.players.iter()
        } else {
            game.team_away.players.iter()
        }
        .filter(|p| p.recovering_injury.is_none())
        .filter(|p| game.field_model.player_state(&p.id).map(|s| !s.is_killed()).unwrap_or(true))
        .map(|p| p.id.clone())
        .collect();

        // Java: if (players.isEmpty()) { touchdowns = 0; }
        if players.is_empty() {
            self.touchdowns = 0;
        }

        // Java: if (game.isConcededLegally()) { touchdowns = Math.min(touchdowns, 1); }
        // The bb2025 StepAssignTouchdowns (upstream ed017f81c, switch ASSIGN_TOUCHDOWNS, the only
        // way bb2025 reaches this step) drops the cap: 0909 bb2025/end/StepAssignTouchdowns.java:
        // 97-103 is this file with lines bb2020 :103-105 removed.
        if game.conceded_legally && game.rules != ffb_model::enums::Rules::Bb2025 {
            self.touchdowns = self.touchdowns.min(1);
        }

        // Java: if (game.isAdminMode()) {
        //   while (touchdowns-- > 0) { Collections.shuffle(players); award players.get(0); }
        // }
        if game.admin_mode {
            while self.touchdowns > 0 {
                self.touchdowns -= 1;
                if !players.is_empty() {
                    let idx = rng.range(players.len());
                    let pid = players[idx].clone();
                    pending_events.push(GameEvent::PlayerNote { player_id: pid.clone(), note: "is awarded a touchdown".into() });
                    // Java: getResult().addReport(new ReportPlayerEvent(player.getId(), "is awarded a touchdown"))
                    game.report_list.add(ReportPlayerEvent::new(Some(pid.clone()), Some("is awarded a touchdown".into())));
                    let result = if game.team_home.id == winning_team_id {
                        game.game_result.home.player_results.entry(pid).or_default()
                    } else {
                        game.game_result.away.player_results.entry(pid).or_default()
                    };
                    result.touchdowns += 1;
                }
            }
        }

        // Java: if (StringTool.isProvided(playerId)) {
        //   playerResult.setTouchdowns(playerResult.getTouchdowns() + 1); touchdowns--; playerId = null;
        // }
        if let Some(pid) = self.player_id.take() {
            if !pid.is_empty() {
                pending_events.push(GameEvent::PlayerNote { player_id: pid.clone(), note: "is awarded a touchdown".into() });
                // Java: getResult().addReport(new ReportPlayerEvent(playerId, "is awarded a touchdown"))
                game.report_list.add(ReportPlayerEvent::new(Some(pid.clone()), Some("is awarded a touchdown".into())));
                let result = if game.team_home.id == winning_team_id {
                    game.game_result.home.player_results.entry(pid).or_default()
                } else {
                    game.game_result.away.player_results.entry(pid).or_default()
                };
                result.touchdowns += 1;
                self.touchdowns -= 1;
            }
        }

        // Java: if (touchdowns <= 0) {
        //   setNextAction(NEXT_STEP);
        //   Arrays.stream(game.getOtherTeam(...).getPlayers())
        //     .map(p -> game.getGameResult().getPlayerResult(p))
        //     .forEach(pr -> pr.setTouchdowns(0));
        //   return; }
        if self.touchdowns <= 0 {
            // Zero out the other team's player touchdowns.
            let other_team_id = if game.team_home.id == winning_team_id {
                game.team_away.id.clone()
            } else {
                game.team_home.id.clone()
            };
            let other_player_ids: Vec<String> = if game.team_home.id == other_team_id {
                game.team_home.players.iter().map(|p| p.id.clone()).collect()
            } else {
                game.team_away.players.iter().map(|p| p.id.clone()).collect()
            };
            for pid in &other_player_ids {
                let result = if game.team_home.id == other_team_id {
                    game.game_result.home.player_results.entry(pid.clone()).or_default()
                } else {
                    game.game_result.away.player_results.entry(pid.clone()).or_default()
                };
                result.touchdowns = 0;
            }
            let mut out = StepOutcome::next();
            for ev in pending_events { out = out.with_event(ev); }
            return out;
        }

        // Java: DialogPlayerChoiceParameter(winningTeamId, ASSIGN_TOUCHDOWN, playerIds, null, 1, 1)
        // UtilServerDialog.showDialog(getGameState(), dialogParameter, false) → wait for player choice.
        // Rust waited with neither the dialog nor a prompt, so nobody was ever asked (a GUI game
        // after a concession stalled here).
        crate::util::util_server_dialog::UtilServerDialog::show_dialog(
            game,
            ffb_model::dialog::dialog_parameter_factory::DialogParameter::PlayerChoice(
                ffb_model::dialog::dialog_player_choice_parameter::DialogPlayerChoiceParameter {
                    team_id: Some(winning_team_id),
                    player_choice_mode: Some(ffb_model::model::player_choice_mode::PlayerChoiceMode::ASSIGN_TOUCHDOWN.get_name().to_string()),
                    player_ids: players.clone(),
                    descriptions: Vec::new(),
                    max_selects: 1,
                    min_selects: 1,
                },
            ),
            false,
        );
        let mut out = StepOutcome::cont().with_prompt(ffb_model::prompts::AgentPrompt::PlayerChoice {
            eligible_players: players,
            reason: "ASSIGN_TOUCHDOWN".into(),
            descriptions: Vec::new(),
        });
        for ev in pending_events { out = out.with_event(ev); }
        out
    }
}

impl Default for StepAssignTouchdowns {
    fn default() -> Self { Self::new() }
}

impl Step for StepAssignTouchdowns {
    fn id(&self) -> StepId { StepId::AssignTouchdowns }

    /// Java bb2020 `StepAssignTouchdowns.toJsonValue` (:153-159): TOUCHDOWNS, TEAM_ID
    /// (winningTeamId), PLAYER_ID.
    fn json_fields(&self, _rules: ffb_model::enums::Rules, obj: &mut serde_json::Map<String, serde_json::Value>) {
        obj.insert("touchdowns".into(), self.touchdowns.into());
        obj.insert("teamId".into(), self.winning_team_id.as_deref().into());
        obj.insert("playerId".into(), self.player_id.as_deref().into());
    }

    /// Java bb2020 `StepAssignTouchdowns.initFrom` (:162-169): the same keys back.
    fn init_json_fields(&mut self, _rules: ffb_model::enums::Rules, obj: &serde_json::Map<String, serde_json::Value>) {
        let j = crate::step::step_json::JsonIn(obj);
        self.touchdowns = j.i32("touchdowns");
        self.winning_team_id = j.opt_str("teamId");
        self.player_id = j.opt_str("playerId");
    }

    fn start(&mut self, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        self.execute_step(game, rng)
    }

    fn handle_command(&mut self, action: &Action, game: &mut Game, rng: &mut GameRng) -> StepOutcome {
        // Java: CLIENT_PLAYER_CHOICE (PlayerChoiceMode.ASSIGN_TOUCHDOWN) → sets playerId.
        // Rust: SelectPlayer is the closest available action.
        if let Action::SelectPlayer { player_id } = action {
            self.player_id = Some(player_id.clone());
        }
        // Java :68-75: the wire form, CLIENT_PLAYER_CHOICE with PlayerChoiceMode.ASSIGN_TOUCHDOWN
        // (a GUI client or a replayed tape); its playerId is the first of playerIds. Before this
        // arm the coach's pick was dropped and the step asked again (tape 1964851).
        if let Action::PlayerChoice { mode, player_id, .. } = action {
            if mode == "ASSIGN_TOUCHDOWN" {
                if let Some(pid) = player_id {
                    self.player_id = Some(pid.clone());
                }
            }
        }
        self.execute_step(game, rng)
    }

    fn set_parameter(&mut self, param: &StepParameter) -> bool {
        match param {
            // Java: StepParameterKey.TOUCHDOWNS
            StepParameter::Touchdowns(v) => { self.touchdowns = *v; true }
            // Java: StepParameterKey.TEAM_ID
            StepParameter::TeamId(id) => { self.winning_team_id = Some(id.clone()); true }
            _ => false,
        }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::step::framework::{StepAction, test_team};
    use ffb_model::enums::{Rules, PlayerGender, PlayerType};
    use ffb_model::model::player::Player;

    /// Java bb2020 `StepAssignTouchdowns.toJsonValue` (:153-159) and `initFrom` (:162-169).
    #[test]
    fn json_round_trip_uses_the_java_keys() {
        let mut step = StepAssignTouchdowns::new();
        step.touchdowns = 2;
        step.winning_team_id = Some("home".into());
        step.player_id = Some("p7".into());
        let mut obj = serde_json::Map::new();
        step.json_fields(Rules::Bb2020, &mut obj);
        assert_eq!(obj["touchdowns"], 2);
        assert_eq!(obj["teamId"], "home");
        assert_eq!(obj["playerId"], "p7");
        let mut back = StepAssignTouchdowns::new();
        back.init_json_fields(Rules::Bb2020, &obj);
        assert_eq!(back.touchdowns, 2);
        assert_eq!(back.winning_team_id.as_deref(), Some("home"));
        assert_eq!(back.player_id.as_deref(), Some("p7"));
    }

    fn make_game() -> Game {
        Game::new(test_team("home", 0), test_team("away", 0), Rules::Bb2020)
    }

    #[test]
    fn no_winning_team_returns_next_step() {
        let mut game = make_game();
        let mut step = StepAssignTouchdowns::new();
        // winning_team_id is None → immediate NEXT_STEP
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn zero_touchdowns_no_players_returns_next_step() {
        let mut game = make_game();
        let team_id = game.team_home.id.clone();
        let mut step = StepAssignTouchdowns::new();
        step.winning_team_id = Some(team_id);
        step.touchdowns = 2;
        // test_team creates 0 players → players.is_empty() → touchdowns = 0 → NEXT_STEP
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn set_parameter_touchdowns() {
        let mut step = StepAssignTouchdowns::new();
        assert!(step.set_parameter(&StepParameter::Touchdowns(3)));
        assert_eq!(step.touchdowns, 3);
    }

    #[test]
    fn set_parameter_team_id() {
        let mut step = StepAssignTouchdowns::new();
        assert!(step.set_parameter(&StepParameter::TeamId("team_a".into())));
        assert_eq!(step.winning_team_id, Some("team_a".into()));
    }

    #[test]
    fn set_parameter_unknown_returns_false() {
        let mut step = StepAssignTouchdowns::new();
        assert!(!step.set_parameter(&StepParameter::EndTurn(true)));
    }

    #[test]
    fn conceded_legally_caps_at_1_with_no_players_returns_next() {
        let mut game = make_game();
        game.conceded_legally = true;
        let team_id = game.team_home.id.clone();
        let mut step = StepAssignTouchdowns::new();
        step.winning_team_id = Some(team_id);
        step.touchdowns = 5;
        // conceded legally → min(5,1) = 1, no players → touchdowns=0 → NEXT_STEP
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    /// 0909 bb2025/end/StepAssignTouchdowns.java has no `isConcededLegally` cap (bb2020 :103-105):
    /// with two touchdowns and a legal concession bb2025 still asks for a scorer after the first.
    #[test]
    fn bb2025_assigns_every_touchdown_after_a_legal_concession() {
        for (rules, asks_again) in [(Rules::Bb2020, false), (Rules::Bb2025, true)] {
            let mut game = Game::new(test_team("home", 0), test_team("away", 0), rules);
            game.conceded_legally = true;
            game.team_home.players.push(make_bare_player("p1"));
            let mut step = StepAssignTouchdowns::new();
            step.winning_team_id = Some(game.team_home.id.clone());
            step.touchdowns = 2;
            step.player_id = Some("p1".into());
            let out = step.start(&mut game, &mut GameRng::new(0));
            assert_eq!(out.action == StepAction::Continue, asks_again, "{rules:?}");
        }
    }

    #[test]
    fn select_player_action_sets_player_id() {
        let mut game = make_game();
        let team_id = game.team_home.id.clone();
        let mut step = StepAssignTouchdowns::new();
        step.winning_team_id = Some(team_id);
        step.touchdowns = 1;
        let action = Action::SelectPlayer { player_id: "p1".into() };
        // With 0 players and playerId set → award then decrement → 0 touchdowns → NEXT_STEP
        let out = step.handle_command(&action, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
    }

    #[test]
    fn award_touchdown_increments_player_result() {
        let mut game = make_game();
        let team_id = game.team_home.id.clone();
        let mut step = StepAssignTouchdowns::new();
        step.winning_team_id = Some(team_id);
        step.touchdowns = 1;
        step.player_id = Some("p_winner".into());
        step.start(&mut game, &mut GameRng::new(0));
        let td = game.game_result.home.player_results
            .get("p_winner").map(|r| r.touchdowns).unwrap_or(0);
        assert_eq!(td, 1);
    }

    fn make_bare_player(id: &str) -> Player {
        Player {
            id: id.into(), name: id.into(), nr: 1, position_id: "l".into(),
            player_type: PlayerType::Regular, gender: PlayerGender::Male,
            movement: 6, strength: 3, agility: 3, passing: 4, armour: 9,
            starting_skills: vec![], extra_skills: vec![], temporary_skills: vec![],
            used_skills: Default::default(),
            niggling_injuries: 0, stat_injuries: vec![], current_spps: 0, career_spps: 0, race: None,
            is_big_guy: false,
            ..Default::default()
        }
    }

    #[test]
    fn select_player_adds_player_event_report() {
        // Java: getResult().addReport(new ReportPlayerEvent(playerId, "is awarded a touchdown"))
        // Verify report_list gets a PLAYER_EVENT report when a player_id is provided via SelectPlayer.
        let mut game = make_game();
        let team_id = game.team_home.id.clone();
        let mut step = StepAssignTouchdowns::new();
        step.winning_team_id = Some(team_id);
        step.touchdowns = 1;
        step.player_id = Some("p1".into());
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PLAYER_EVENT));
    }

    /// Java: touchdowns left → showDialog(PlayerChoice ASSIGN_TOUCHDOWN, eligible players, 1, 1)
    /// and wait; the coach's choice awards one and the step moves on.
    #[test]
    fn remaining_touchdown_asks_the_winning_coach() {
        let mut game = make_game();
        let team_id = game.team_home.id.clone();
        game.team_home.players.push(make_bare_player("p1"));
        game.team_home.players.push(make_bare_player("p2"));
        let mut step = StepAssignTouchdowns::new();
        step.winning_team_id = Some(team_id);
        step.touchdowns = 1;
        let out = step.start(&mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::Continue);
        match &out.prompt {
            Some(ffb_model::prompts::AgentPrompt::PlayerChoice { eligible_players, reason, .. }) => {
                assert_eq!(eligible_players, &vec!["p1".to_string(), "p2".to_string()]);
                assert_eq!(reason, "ASSIGN_TOUCHDOWN");
            }
            other => panic!("expected the ASSIGN_TOUCHDOWN prompt, got {other:?}"),
        }
        assert!(game.dialog_parameter.is_some(), "the Java dialog is set for the GUI client");
        let out = step.handle_command(&Action::SelectPlayer { player_id: "p2".into() }, &mut game, &mut GameRng::new(0));
        assert_eq!(out.action, StepAction::NextStep);
        assert_eq!(game.game_result.home.player_results.get("p2").map(|r| r.touchdowns), Some(1));
    }

    /// Java :68-75: CLIENT_PLAYER_CHOICE in mode ASSIGN_TOUCHDOWN sets playerId; another mode's
    /// choice awards nothing.
    #[test]
    fn the_client_player_choice_command_awards_the_touchdown() {
        for (mode, awarded) in [("ASSIGN_TOUCHDOWN", Some(1)), ("MVP", None)] {
            let mut game = make_game();
            game.team_home.players.push(make_bare_player("p1"));
            let mut step = StepAssignTouchdowns::new();
            step.winning_team_id = Some(game.team_home.id.clone());
            step.touchdowns = 1;
            step.start(&mut game, &mut GameRng::new(0));
            step.handle_command(&Action::PlayerChoice { player_id: Some("p1".into()), mode: mode.into(),
                player_ids: vec!["p1".into()] }, &mut game, &mut GameRng::new(0));
            assert_eq!(game.game_result.home.player_results.get("p1").map(|r| r.touchdowns), awarded, "{mode}");
        }
    }

    #[test]
    fn admin_mode_adds_player_event_report() {
        // Java: getResult().addReport(new ReportPlayerEvent(player.getId(), "is awarded a touchdown"))
        // Verify report_list gets a PLAYER_EVENT report when admin_mode assigns a touchdown.
        let mut game = make_game();
        game.admin_mode = true;
        let team_id = game.team_home.id.clone();
        game.team_home.players.push(make_bare_player("p_admin"));
        let mut step = StepAssignTouchdowns::new();
        step.winning_team_id = Some(team_id);
        step.touchdowns = 1;
        step.start(&mut game, &mut GameRng::new(0));
        assert!(game.report_list.has_report(ReportId::PLAYER_EVENT));
    }
}
