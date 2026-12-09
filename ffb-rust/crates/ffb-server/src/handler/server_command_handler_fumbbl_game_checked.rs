/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerFumbblGameChecked.
///
/// Java's `handleCommand` (:40-73) runs under `synchronized (gameState)` with the roster loads
/// (blocking HTTP) in the middle. Here the dispatcher runs it in three parts so that neither the
/// cache lock nor the async dispatch loop is held across the HTTP calls: [`prepare`] (:44-55),
/// [`load_roster`] for each team (:57-58, on a blocking thread), then [`apply`] (:63-67); the
/// dispatcher finishes with `queueDbUpdate` + `UtilServerStartGame.startGame` (:68-70).
///
/// [`prepare`]: ServerCommandHandlerFumbblGameChecked::prepare
/// [`load_roster`]: ServerCommandHandlerFumbblGameChecked::load_roster
/// [`apply`]: ServerCommandHandlerFumbblGameChecked::apply
use ffb_engine::i_server_log_level::IServerLogLevel;
use ffb_model::enums::NetCommandId;
use ffb_model::model::roster::Roster;
use ffb_model::xml::XmlHandler;
use crate::game_cache::GameCache;
use crate::request::fumbbl::util_fumbbl_request::{HttpClient, UtilFumbblRequest};

pub struct ServerCommandHandlerFumbblGameChecked;

impl ServerCommandHandlerFumbblGameChecked {
    pub fn new() -> Self {
        Self
    }

    /// Java: getId() — returns NetCommandId for FUMBBL_GAME_CHECKED.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::InternalServerFumbblGameChecked
    }

    /// Java :44-55: `initRulesDependentMembers()` / `initializeRules()` (the rules from the
    /// `rulesVersion` option the FUMBBL check put in), then `inflateIfNeeded` for both teams
    /// (:90-98): a TeamSkeleton (a FUMBBL-loaded team, its XML on the GameState) logs "Inflating
    /// team" and is read again from its XML with the game's rules (`inflateTeam` :76-88); any
    /// other team logs "already inflated". `None` when the game is not there.
    /// (`registerBehaviours` has no Rust counterpart: skill behaviour is static in the engine.)
    pub fn prepare(
        &self,
        game_id: i64,
        game_cache: &mut GameCache,
    ) -> Option<(String, String)> {
        let debug_log = game_cache.debug_log();
        let game_state = game_cache.get_game_state_by_id_mut(game_id)?;
        let skeletons = std::mem::take(&mut game_state.team_skeleton_xml);
        let game = game_state.get_game_mut()?;
        match game.options.rules_version() {
            Ok(rules) => game.rules = rules,
            Err(e) => log::error!("game {game_id}: {e}; keeping {:?}", game.rules),
        }
        for home in [true, false] {
            let id = if home { game.team_home.id.clone() } else { game.team_away.id.clone() };
            match skeletons.get(&id) {
                Some(xml) => {
                    if let Some(log) = &debug_log {
                        log.log(IServerLogLevel::DEBUG, game_id, &format!("Inflating team '{id}'"));
                    }
                    if let Some(team) = crate::request::fumbbl::fumbbl_request_load_team::inflate_team_xml(game, xml) {
                        if home { game.team_home = team } else { game.team_away = team }
                    }
                }
                None => {
                    if let Some(log) = &debug_log {
                        log.log(IServerLogLevel::DEBUG, game_id, &format!("Team '{id}' already inflated"));
                    }
                }
            }
        }
        Some((game.team_home.id.clone(), game.team_away.id.clone()))
    }

    /// Java `getRoster(gameState, teamId)` (:100-114) over UtilFumbblRequest.loadFumbblRosterForTeam
    /// (:158-177): the FUMBBL_ROSTER_TEAM page read into a `Roster`. `Err(Some(e))` where Java
    /// catches a FantasyFootballException, `Err(None)` for no roster or one without a name --
    /// both go to `handleInvalidRoster`.
    pub fn load_roster(client: &dyn HttpClient, roster_url_template: &str, team_id: &str) -> Result<Roster, Option<String>> {
        let xml = match UtilFumbblRequest::load_fumbbl_roster_for_team(client, roster_url_template, team_id) {
            Ok(Some(xml)) => xml,
            Ok(None) => return Err(None),
            Err(e) => return Err(Some(e)),
        };
        let roster = parse_roster(&xml);
        if roster.name.is_empty() {
            return Err(None);
        }
        Ok(roster)
    }

    /// Java :63-67: `updateRoster` on both teams and both re-added (`addTeamToGame`);
    /// `teamsAreInflated()` has nothing to mark here. `false` when the game is gone.
    pub fn apply(&self, game_id: i64, game_cache: &mut GameCache, roster_home: &Roster, roster_away: &Roster) -> bool {
        let Some(game) = game_cache.get_game_state_by_id_mut(game_id).and_then(|gs| gs.get_game_mut()) else {
            return false;
        };
        let mut home = game.team_home.clone();
        home.update_roster(roster_home);
        GameCache::add_team_to_game(game, home, true);
        let mut away = game.team_away.clone();
        away.update_roster(roster_away);
        GameCache::add_team_to_game(game, away, false);
        true
    }
}

/// Java `handleInvalidRoster(teamId, gameState, server, throwable)` (:116-122): an ERROR line,
/// the error, FUMBBL_ERROR "Unable to load Roster with for Team .." to the game's sessions, then
/// `UtilServerGame.closeGame`.
pub fn handle_invalid_roster(
    team_id: &str,
    game_id: i64,
    error: Option<&str>,
    debug_log: Option<&crate::debug_log::DebugLog>,
    communication: &crate::net::server_communication::ServerCommunication,
    game_cache: Option<&std::sync::Mutex<GameCache>>,
) {
    if let Some(log) = debug_log {
        log.log(IServerLogLevel::ERROR, game_id, &format!("Error loading Roster for Team {team_id}."));
        if let Some(error) = error {
            log.log_error(game_id, &error);
        }
    }
    // Java :120 `sendStatus(gameState, FUMBBL_ERROR, ..)`: the game's commandNr, all its
    // sessions, logged under the game id, into the GameLog.
    let status = ffb_protocol::commands::server_command_status::ServerCommandStatus::new(
        ffb_model::enums::ServerStatus::FumbblError, format!("Unable to load Roster with for Team {team_id}."));
    crate::util::server_game_sync::send_game_status(game_cache, game_id, status, &communication.session_manager());
    crate::util::server_game_sync::close_game(game_id, communication);
}

/// Java: `XmlHandler.parse(gameState.getGame(), xmlSource, new Roster())`.
fn parse_roster(xml: &str) -> Roster {
    let empty = || Roster {
        id: String::new(), name: String::new(), race: String::new(),
        reroll_cost: 0, max_rerolls: 0, positions: vec![], special_rules: vec![],
        necromancer: false, keywords: vec![], raised_position_id: None, ..Default::default()
    };
    let parsed = XmlHandler::parse(None, xml, Box::new(empty()));
    match parsed.into_any().downcast::<Roster>() {
        Ok(roster) => *roster,
        Err(_) => empty(),
    }
}

impl Default for ServerCommandHandlerFumbblGameChecked {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::fumbbl::util_fumbbl_request::MockHttpClient;
    use ffb_model::enums::Rules;
    use ffb_model::model::team::Team;

    fn team(id: &str) -> Team {
        Team { id: id.into(), name: id.into(), race: "Human".into(), roster_id: "human".into(), coach: "coach".into(), ..Default::default() }
    }

    fn roster_xml(name: &str) -> String {
        format!("<roster id=\"human\"><name>{}</name></roster>", name)
    }

    fn cache_with_game() -> (GameCache, i64) {
        let mut cache = GameCache::new();
        let game_id = cache.create_game_state();
        cache.get_game_state_by_id_mut(game_id).unwrap().start_game(team("home"), team("away"), Rules::Bb2025, 0);
        (cache, game_id)
    }

    #[test]
    fn prepare_without_a_game_is_none() {
        let mut cache = GameCache::new();
        assert!(ServerCommandHandlerFumbblGameChecked::new().prepare(999, &mut cache).is_none());
    }

    /// Java :45-46: the rules follow the rulesVersion option the FUMBBL check set.
    #[test]
    fn prepare_takes_the_rules_from_the_options() {
        let (mut cache, game_id) = cache_with_game();
        let game = cache.get_game_state_by_id_mut(game_id).unwrap().get_game_mut().unwrap();
        game.options.set("rulesVersion", "BB2020");
        let ids = ServerCommandHandlerFumbblGameChecked::new().prepare(game_id, &mut cache);
        assert_eq!(ids, Some(("home".to_string(), "away".to_string())));
        assert_eq!(cache.get_game_state_by_id(game_id).unwrap().get_game().unwrap().rules, Rules::Bb2020);
    }

    /// Java inflateIfNeeded (:90-98) / inflateTeam (:76-88): a TeamSkeleton is read again from
    /// its XML with the game; a team that is no skeleton stays as it is. The skeleton is used once.
    #[test]
    fn prepare_inflates_a_skeleton_from_its_xml_and_leaves_other_teams() {
        let (mut cache, game_id) = cache_with_game();
        cache.get_game_state_by_id_mut(game_id).unwrap().team_skeleton_xml.insert("home".into(),
            r#"<team id="home"><name>The Inflated</name><coach>coach</coach></team>"#.into());
        let ids = ServerCommandHandlerFumbblGameChecked::new().prepare(game_id, &mut cache);
        assert_eq!(ids, Some(("home".to_string(), "away".to_string())));
        let gs = cache.get_game_state_by_id(game_id).unwrap();
        assert_eq!(gs.get_game().unwrap().team_home.name, "The Inflated");
        assert_eq!(gs.get_game().unwrap().team_away.name, "away", "no skeleton: already inflated");
        assert!(gs.team_skeleton_xml.is_empty());
    }

    /// Java getRoster (:100-114): a failed fetch carries its error, an empty page or a roster
    /// without a name carries none; an empty team id loads nothing.
    #[test]
    fn load_roster_failures_are_invalid_rosters() {
        let load = |response: Result<String, String>, id: &str| {
            ServerCommandHandlerFumbblGameChecked::load_roster(&MockHttpClient { response }, "http://f/roster/$1", id)
        };
        assert_eq!(load(Ok(String::new()), "t").err(), Some(None));
        assert_eq!(load(Err("refused".into()), "t").err(), Some(Some("refused".to_string())));
        assert_eq!(load(Ok(r#"<roster id="human"/>"#.into()), "t").err(), Some(None));
        assert_eq!(load(Ok(roster_xml("Human")), "").err(), Some(None));
        assert_eq!(load(Ok(roster_xml("Human")), "t").map(|r| r.name).ok(), Some("Human".to_string()));
    }

    /// Java :63-66: each team gets its roster and is re-added.
    #[test]
    fn apply_updates_both_rosters() {
        let (mut cache, game_id) = cache_with_game();
        let h = ServerCommandHandlerFumbblGameChecked::new();
        let home = ServerCommandHandlerFumbblGameChecked::load_roster(
            &MockHttpClient { response: Ok(roster_xml("Home Roster")) }, "u/$1", "home").unwrap();
        let away = ServerCommandHandlerFumbblGameChecked::load_roster(
            &MockHttpClient { response: Ok(roster_xml("Away Roster")) }, "u/$1", "away").unwrap();
        assert!(h.apply(game_id, &mut cache, &home, &away));
        let game = cache.get_game_state_by_id(game_id).unwrap().get_game().unwrap();
        assert_eq!(game.team_home.race, "Home Roster");
        assert_eq!(game.team_away.race, "Away Roster");
        assert!(!h.apply(999, &mut cache, &home, &away));
    }

    /// Java handleInvalidRoster (:116-122): FUMBBL_ERROR to the game's session, then closeGame.
    #[test]
    fn an_invalid_roster_reports_and_closes_the_game() {
        use std::sync::{Arc, Mutex};
        let sm = Arc::new(Mutex::new(crate::net::session_manager::SessionManager::new()));
        let (session_tx, mut session_rx) = tokio::sync::mpsc::unbounded_channel();
        sm.lock().unwrap().add_session(4, 11, "c".into(), ffb_model::model::ClientMode::PLAYER, true, vec![], session_tx);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let communication = crate::net::server_communication::ServerCommunication::from_parts(
            tx, sm, Arc::new(Mutex::new(crate::net::replay_session_manager::ReplaySessionManager::new())));
        // Java :120 sendStatus(gameState, ..): the game's commandNr; sendAllSessions(.., true)
        // logs it under the game id.
        let dir = std::env::temp_dir().join(format!("ffb_invalid_roster_log_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = Arc::new(crate::debug_log::DebugLog::new(dir.join("server.log"), dir.clone(), IServerLogLevel::DEBUG, false));
        let mut cache = GameCache::new();
        cache.set_debug_log(Some(Arc::clone(&log)));
        cache.add_game(crate::game_state::GameState::new(11));
        let cache = Mutex::new(cache);
        handle_invalid_roster("t9", 11, None, Some(&log), &communication, Some(&cache));
        let status: serde_json::Value = serde_json::from_str(&session_rx.try_recv().unwrap()).unwrap();
        assert_eq!(status["message"], "Unable to load Roster with for Team t9.");
        assert!(status["commandNr"].as_i64().unwrap_or(0) > 0, "{status}");
        assert!(session_rx.try_recv().is_err());
        assert!(rx.try_recv().is_ok(), "closeGame queues SocketClosed");
        let text = std::fs::read_to_string(dir.join("server.log")).unwrap();
        assert!(text.lines().any(|l| l.contains(" 00000011 ") && l.contains("serverStatus")), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
