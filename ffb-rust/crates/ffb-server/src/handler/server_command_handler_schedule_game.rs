/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerScheduleGame.
use std::sync::{Arc, Mutex};
use ffb_model::enums::NetCommandId;
use crate::game_cache::GameCache;
use crate::net::commands::internal_server_command_schedule_game::InternalServerCommandScheduleGame;
use crate::roster_cache::RosterCache;
use crate::team_cache::TeamCache;

pub struct ServerCommandHandlerScheduleGame {
    game_cache: Arc<Mutex<GameCache>>,
    team_cache: Arc<TeamCache>,
    roster_cache: Arc<RosterCache>,
}

impl ServerCommandHandlerScheduleGame {
    pub fn new(game_cache: Arc<Mutex<GameCache>>, team_cache: Arc<TeamCache>, roster_cache: Arc<RosterCache>) -> Self {
        Self { game_cache, team_cache, roster_cache }
    }

    /// Java: getId() — returns NetCommandId for SCHEDULE_GAME.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::InternalServerScheduleGame
    }

    /// Java: `handleCommand(ReceivedCommand)` — handles scheduling a new game.
    ///
    /// Creates the empty game slot (Java: `GameCache.createGameState(SCHEDULE_GAME)`)
    /// for real, then delegates team-loading to `load_teams`.
    /// The standalone branch end to end (the dispatch takes the FUMBBL branch itself: it queues
    /// the two FumbblRequestLoadTeam on the request processor, Java :35-41).
    pub fn handle_command(&self, cmd: &InternalServerCommandScheduleGame) -> bool {
        let game_id = self.create_scheduled_game();
        self.load_teams(game_id, cmd);
        // Java: `if (getGameIdListener() != null) getGameIdListener().setGameId(gameState.getId())`.
        cmd.notify_game_id(game_id);
        true
    }

    /// Java `GameCache.createGameState(GameStartMode.SCHEDULE_GAME)` (:214-229): status SCHEDULED
    /// and `game.setScheduled(new Date())`. (Java keeps a scheduled game out of the cache, in the
    /// database only; the Rust server has no games-info insert yet -- R4.6g (d2) -- so it stays
    /// cached, where the joins find it.)
    pub(crate) fn create_scheduled_game(&self) -> i64 {
        let mut gc = self.game_cache.lock().unwrap();
        let game_id = gc.create_game_state();
        if let Some(gs) = gc.get_game_state_by_id_mut(game_id) {
            gs.set_status(ffb_model::enums::GameStatus::Scheduled);
            if let Some(game) = gs.get_game_mut() {
                game.scheduled = Some(ffb_model::util::java_json::format_date_millis(
                    ffb_engine::util::util_server_timer::now_millis()));
            }
        }
        game_id
    }

    /// Java :43-46 (standalone): `getTeamById` + `addTeamToGame(gameState, team, home)` for each team -- the
    /// teams go into the (team-less) scheduled game; the engine starts when the coaches join.
    pub(crate) fn load_teams(&self, game_id: i64, cmd: &InternalServerCommandScheduleGame) {
        for (team_id, home) in [(cmd.get_team_home_id(), true), (cmd.get_team_away_id(), false)] {
            match GameCache::get_team_by_id(team_id, &self.team_cache, &self.roster_cache) {
                Ok(team) => {
                    let mut gc = self.game_cache.lock().unwrap();
                    if let Some(game) = gc.get_game_state_by_id_mut(game_id).and_then(|gs| gs.get_game_mut()) {
                        GameCache::add_team_to_game(game, team, home);
                    }
                }
                // Java's getTeamById on an unknown team ends in an exception (no team added).
                Err(e) => log::error!("game {game_id}: unable to resolve team {team_id} for ScheduleGame: {e}"),
            }
        }
    }
}

impl Default for ServerCommandHandlerScheduleGame {
    fn default() -> Self {
        Self::new(
            Arc::new(Mutex::new(GameCache::new())),
            Arc::new(TeamCache::new()),
            Arc::new(RosterCache::new()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ffb_schedule_game_test_{}", name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn get_id_returns_internal_server_schedule_game() {
        let h = ServerCommandHandlerScheduleGame::default();
        assert_eq!(h.get_id(), NetCommandId::InternalServerScheduleGame);
    }

    #[test]
    fn create_scheduled_game_registers_a_new_game_in_the_cache() {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let h = ServerCommandHandlerScheduleGame::new(
            Arc::clone(&gc), Arc::new(TeamCache::new()), Arc::new(RosterCache::new()),
        );
        let game_id = h.create_scheduled_game();
        assert!(gc.lock().unwrap().get_game_state_by_id(game_id).is_some());
    }

    /// Java handleCommand: the listener is told the new game's id (AdminServlet waits for it).
    #[test]
    fn the_game_id_listener_hears_the_new_game() {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let h = ServerCommandHandlerScheduleGame::new(Arc::clone(&gc), Arc::new(TeamCache::new()), Arc::new(RosterCache::new()));
        let mut cmd = InternalServerCommandScheduleGame::new("h".into(), "a".into());
        let (tx, mut rx) = tokio::sync::oneshot::channel();
        cmd.set_game_id_listener(tx);
        assert!(h.handle_command(&cmd));
        let game_id = rx.try_recv().expect("told");
        assert!(gc.lock().unwrap().get_game_state_by_id(game_id).is_some());
    }

    #[test]
    fn create_scheduled_game_returns_distinct_ids() {
        let h = ServerCommandHandlerScheduleGame::default();
        let a = h.create_scheduled_game();
        let b = h.create_scheduled_game();
        assert_ne!(a, b);
    }

    #[test]
    fn load_teams_with_unresolvable_teams_leaves_game_unstarted() {
        let gc = Arc::new(Mutex::new(GameCache::new()));
        let h = ServerCommandHandlerScheduleGame::new(
            Arc::clone(&gc), Arc::new(TeamCache::new()), Arc::new(RosterCache::new()),
        );
        let game_id = h.create_scheduled_game();
        let cmd = InternalServerCommandScheduleGame::new("home".to_string(), "away".to_string());
        h.load_teams(game_id, &cmd);
        // No team/roster files were ever loaded, so the game slot exists but was never started.
        let gc = gc.lock().unwrap();
        let gs = gc.get_game_state_by_id(game_id).unwrap();
        assert!(!gs.is_started());
    }

    #[test]
    fn handle_command_resolves_teams_into_the_scheduled_game() {
        let team_dir = scratch_dir("teams");
        let roster_dir = scratch_dir("rosters");
        fs::write(
            team_dir.join("team_home.xml"),
            r#"<team id="home1"><name>Home Team</name><rosterId>human</rosterId><coach>Alice</coach><reRolls>1</reRolls></team>"#,
        ).unwrap();
        fs::write(
            team_dir.join("team_away.xml"),
            r#"<team id="away1"><name>Away Team</name><rosterId>human</rosterId><coach>Bob</coach></team>"#,
        ).unwrap();
        fs::write(
            roster_dir.join("roster_human.xml"),
            r#"<roster id="human"><name>Human</name><reRollCost>50000</reRollCost></roster>"#,
        ).unwrap();

        let mut team_cache = TeamCache::new();
        team_cache.init(&team_dir).unwrap();
        let mut roster_cache = RosterCache::new();
        roster_cache.init(&roster_dir).unwrap();

        let gc = Arc::new(Mutex::new(GameCache::new()));
        let h = ServerCommandHandlerScheduleGame::new(
            Arc::clone(&gc), Arc::new(team_cache), Arc::new(roster_cache),
        );
        let game_id = h.create_scheduled_game();
        let cmd = InternalServerCommandScheduleGame::new("home1".to_string(), "away1".to_string());
        h.load_teams(game_id, &cmd);

        // Java ScheduleGame :43-46 + createGameState(SCHEDULE_GAME): the teams are in the
        // SCHEDULED game, the engine is not started.
        let gc = gc.lock().unwrap();
        let gs = gc.get_game_state_by_id(game_id).unwrap();
        assert!(!gs.is_started());
        let game = gs.get_game().unwrap();
        assert_eq!(game.status, ffb_model::enums::GameStatus::Scheduled);
        assert!(game.scheduled.is_some());
        assert_eq!(game.team_home.name, "Home Team");
        assert_eq!(game.team_away.name, "Away Team");
        assert_eq!(game.team_home.roster_id, "human");
        assert_eq!(game.team_home.team_value, 50_000);

        let _ = fs::remove_dir_all(&team_dir);
        let _ = fs::remove_dir_all(&roster_dir);
    }
}
