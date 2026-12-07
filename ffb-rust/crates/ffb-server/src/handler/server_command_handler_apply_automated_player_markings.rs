/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerApplyAutomatedPlayerMarkings.
use ffb_engine::marking::auto_marking_config::AutoMarkingConfig;
use ffb_engine::marking::marker_generator::MarkerGenerator;
use ffb_model::enums::NetCommandId;
use ffb_model::marking::player_marker::PlayerMarker;
use ffb_model::model::game::Game;
use ffb_model::model::team::Team;
use ffb_model::model::ClientMode;
use std::sync::Mutex;
use crate::game_cache::GameCache;
use crate::game_state::GameState;
use crate::model::received_command::SessionId;
use crate::net::session_manager::SessionManager;

pub struct ServerCommandHandlerApplyAutomatedPlayerMarkings {
    /// Java: `private final MarkerGenerator markerGenerator = new MarkerGenerator();`
    marker_generator: MarkerGenerator,
}

impl ServerCommandHandlerApplyAutomatedPlayerMarkings {
    pub fn new() -> Self {
        Self {
            marker_generator: MarkerGenerator::new(),
        }
    }

    /// Java: getId() — returns NetCommandId for APPLY_AUTOMATED_PLAYER_MARKINGS.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::InternalApplyAutomaticPlayerMarkings
    }

    /// Java: handleCommand(ReceivedCommand) (:31-57) — applies automated player markings.
    /// Lock order as everywhere: the game cache (held by the caller), then the session manager,
    /// which is taken briefly here because `syncGameModel` locks it itself.
    pub fn handle_command(
        &self,
        config: &mut AutoMarkingConfig,
        game_id: i64,
        session_id: SessionId,
        game_cache: &mut GameCache,
        session_manager: &Mutex<SessionManager>,
    ) -> bool {
        let game_state = match game_cache.get_game_state_by_id_mut(game_id) {
            Some(gs) => gs,
            None => {
                log::error!("game {}: gamestate not found for ApplyAutomatedPlayerMarkings", game_id);
                return true;
            }
        };
        if game_state.get_game().is_none() {
            log::error!("game {}: game not started for ApplyAutomatedPlayerMarkings", game_id);
            return true;
        }

        // Java: if (config.getMarkings().isEmpty()) config.getMarkings().addAll(AutoMarkingConfig.defaults(...));
        if config.get_markings().is_empty() {
            config.markings = AutoMarkingConfig::defaults();
        }

        let mode = session_manager.lock().unwrap().get_mode_for_session(session_id);
        match mode {
            Some(ClientMode::PLAYER) => {
                self.mark_for_player(game_state, session_manager, config, session_id);
            }
            Some(ClientMode::SPECTATOR) | Some(ClientMode::REPLAY) => {
                self.mark_for_spec_or_replay(game_state, config, session_id, &session_manager.lock().unwrap());
            }
            _ => {}
        }

        true
    }

    /// Java: `markForSpecOrReplay(GameState, Game, AutoMarkingConfig, Session)` (:65-75).
    fn mark_for_spec_or_replay(
        &self,
        game_state: &GameState,
        config: &AutoMarkingConfig,
        session_id: SessionId,
        session_manager: &SessionManager,
    ) {
        let Some(game) = game_state.get_game() else { return };
        let markers: Vec<PlayerMarker> = all_players(game)
            .map(|player| {
                let marking = self.marker_generator.generate(game, player, config, false);
                let mut marker = PlayerMarker::with_player_id(player.id.clone());
                marker.set_home_text(marking);
                marker
            })
            .collect();

        // Java: gameState.getServer().getCommunication().sendUpdateLocalPlayerMarkers(session, markers);
        send_update_local_player_markers(
            game_state.debug_log.as_deref(), session_manager, session_id, &markers, game.started.is_some());
    }

    /// Java: `markForPlayer(GameState, SessionManager, Game, AutoMarkingConfig, Session)` (:77-96):
    /// each player's marker (the field model's, or a new one) gets the coach's side of the text
    /// and goes back into the field model; then `UtilServerGame.syncGameModel`.
    fn mark_for_player(
        &self,
        game_state: &mut GameState,
        session_manager: &Mutex<SessionManager>,
        config: &AutoMarkingConfig,
        session_id: SessionId,
    ) {
        // Java `sessionManager.getSessionOfHomeCoach(game.getId()) == session`.
        let home_coach = session_manager.lock().unwrap().get_session_of_home_coach(game_state.get_id()) == Some(session_id);
        let Some(game) = game_state.get_game_mut() else { return };
        let markings: Vec<(String, String)> = {
            let team: &Team = if home_coach { &game.team_home } else { &game.team_away };
            all_players(game)
                .map(|player| (player.id.clone(),
                    self.marker_generator.generate(game, player, config, team.has_player(&player.id))))
                .collect()
        };
        for (player_id, marking) in markings {
            let mut marker = game.field_model.get_player_marker(&player_id).cloned()
                .unwrap_or_else(|| PlayerMarker::with_player_id(player_id.clone()));
            if home_coach {
                marker.set_home_text(marking);
            } else {
                marker.set_away_text(marking);
            }
            game.field_model.add_player_marker(marker);
        }
        crate::util::server_game_sync::sync_game(game_state, session_manager);
    }
}

/// Java: `Arrays.stream(game.getPlayers())` — all players of both teams.
fn all_players(game: &Game) -> impl Iterator<Item = &ffb_model::model::player::Player> {
    game.team_home.players.iter().chain(game.team_away.players.iter())
}

/// Java: `ServerCommunication.sendUpdateLocalPlayerMarkers(Session, List<PlayerMarker>)`
/// (:612-614): `send(session, new ServerCommandUpdateLocalPlayerMarkers(markers), true)`. The
/// command's own JSON (`netCommandId`, `playerMarkerArray`); a hand-built `{"id": ..}` object
/// stood here before, which the Java client cannot decode.
pub(crate) fn send_update_local_player_markers(
    debug_log: Option<&crate::debug_log::DebugLog>,
    session_manager: &SessionManager,
    session_id: SessionId,
    markers: &[PlayerMarker],
    game_started: bool,
) {
    let json = ffb_protocol::commands::server_command_update_local_player_markers::ServerCommandUpdateLocalPlayerMarkers::new(markers.to_vec())
        .to_json_value()
        .to_string();
    crate::util::server_game_sync::send_session_logged(debug_log, session_manager, session_id, &json, |_| game_started);
}

impl Default for ServerCommandHandlerApplyAutomatedPlayerMarkings {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffb_engine::marking::auto_marking_record::Builder;
    use ffb_model::enums::Rules;
    use ffb_model::model::player::Player;
    use ffb_model::model::skill_def::{SkillId, SkillWithValue};
    use tokio::sync::mpsc;

    fn team(id: &str) -> Team {
        Team {
            id: id.into(),
            name: id.into(),
            race: "Human".into(),
            roster_id: "human".into(),
            coach: "coach".into(),
            rerolls: 0,
            apothecaries: 0,
            bribes: 0,
            master_chefs: 0,
            prayers_to_nuffle: 0,
            bloodweiser_kegs: 0,
            riotous_rookies: 0,
            cheerleaders: 0,
            assistant_coaches: 0,
            fan_factor: 0,
            dedicated_fans: 0,
            team_value: 0,
            treasury: 0,
            special_rules: vec![],
            players: vec![],
            vampire_lord: false, roster: None, base_icon_path: None, logo_url: None,
            necromancer: false,
        }
    }

    fn player(id: &str, extra_skill: Option<SkillId>) -> Player {
        let mut p = Player {
            id: id.into(),
            ..Default::default()
        };
        if let Some(skill) = extra_skill {
            p.extra_skills.push(SkillWithValue::new(skill));
        }
        p
    }

    fn config_with_block_marking() -> AutoMarkingConfig {
        let mut config = AutoMarkingConfig::new();
        config.markings.push(
            Builder::new()
                .with_skill(SkillId::Block)
                .with_marking("B")
                .with_gained_only(true)
                .build(),
        );
        config
    }

    #[test]
    fn handle_command_missing_gamestate_returns_true() {
        let h = ServerCommandHandlerApplyAutomatedPlayerMarkings::new();
        let mut cache = GameCache::new();
        let sm = Mutex::new(SessionManager::new());
        let mut config = AutoMarkingConfig::new();
        assert!(h.handle_command(&mut config, 999, 1, &mut cache, &sm));
    }

    #[test]
    fn handle_command_spectator_sends_markers() {
        let h = ServerCommandHandlerApplyAutomatedPlayerMarkings::new();
        let mut cache = GameCache::new();
        let game_id = cache.create_game_state();
        cache
            .get_game_state_by_id_mut(game_id)
            .unwrap()
            .start_game(team("home"), team("away"), Rules::Bb2025, 0);
        cache
            .get_game_state_by_id_mut(game_id)
            .unwrap()
            .get_game_mut()
            .unwrap()
            .team_home
            .players
            .push(player("p1", Some(SkillId::Block)));

        let mut sm = SessionManager::new();
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm.add_session(1, game_id, "Spec".into(), ClientMode::SPECTATOR, false, vec![], tx);

        let mut config = config_with_block_marking();
        let sm = Mutex::new(sm);
        assert!(h.handle_command(&mut config, game_id, 1, &mut cache, &sm));

        // The protocol command (ServerCommandUpdateLocalPlayerMarkers.toJsonValue), which the
        // Java client decodes by netCommandId.
        let sent: serde_json::Value = serde_json::from_str(&rx.try_recv().expect("expected a markers message")).unwrap();
        assert_eq!(sent["netCommandId"], "serverUpdateLocalPlayerMarkers");
        assert_eq!(sent["playerMarkerArray"][0]["playerId"], "p1");
        assert_eq!(sent["playerMarkerArray"][0]["homeText"], "B");
    }

    #[test]
    fn handle_command_empty_config_fills_defaults() {
        let h = ServerCommandHandlerApplyAutomatedPlayerMarkings::new();
        let mut cache = GameCache::new();
        let game_id = cache.create_game_state();
        cache
            .get_game_state_by_id_mut(game_id)
            .unwrap()
            .start_game(team("home"), team("away"), Rules::Bb2025, 0);

        let mut sm = SessionManager::new();
        let (tx, _rx) = mpsc::unbounded_channel();
        sm.add_session(1, game_id, "Spec".into(), ClientMode::SPECTATOR, false, vec![], tx);

        let mut config = AutoMarkingConfig::new();
        assert!(config.get_markings().is_empty());
        h.handle_command(&mut config, game_id, 1, &mut cache, &Mutex::new(sm));
        assert!(!config.get_markings().is_empty());
    }

    /// Java markForPlayer (:77-96): the home coach's marking lands in the FIELD MODEL's marker
    /// (homeText; an existing awayText is kept), then syncGameModel sends the change -- no
    /// local-markers command to the coach.
    #[test]
    fn mark_for_player_writes_the_field_model_and_syncs() {
        let h = ServerCommandHandlerApplyAutomatedPlayerMarkings::new();
        let mut cache = GameCache::new();
        let game_id = cache.create_game_state();
        let gs = cache.get_game_state_by_id_mut(game_id).unwrap();
        gs.start_game(team("home"), team("away"), Rules::Bb2025, 0);
        let game = gs.get_game_mut().unwrap();
        game.team_home.players.push(player("p1", Some(SkillId::Block)));
        let mut old = PlayerMarker::with_player_id("p1");
        old.set_away_text("A".to_string());
        game.field_model.add_player_marker(old);
        let mut sm = SessionManager::new();
        let (tx, mut rx) = mpsc::unbounded_channel();
        sm.add_session(1, game_id, "Home".into(), ClientMode::PLAYER, true, vec![], tx);
        let sm = Mutex::new(sm);

        let mut config = config_with_block_marking();
        h.handle_command(&mut config, game_id, 1, &mut cache, &sm);

        let marker = cache.get_game_state_by_id(game_id).unwrap().get_game().unwrap()
            .field_model.get_player_marker("p1").cloned().expect("marker in the field model");
        assert_eq!(marker.get_home_text(), Some("B"));
        assert_eq!(marker.get_away_text(), Some("A"));
        let sent = rx.try_recv().expect("the model sync");
        assert!(!sent.contains("serverUpdateLocalPlayerMarkers"), "{sent}");
    }

    #[test]
    fn all_players_iterates_both_teams() {
        let mut home = team("home");
        home.players.push(player("p1", None));
        let mut away = team("away");
        away.players.push(player("p2", None));
        let game = Game::new(home, away, Rules::Bb2025);
        let ids: Vec<&str> = all_players(&game).map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["p1", "p2"]);
    }
}
