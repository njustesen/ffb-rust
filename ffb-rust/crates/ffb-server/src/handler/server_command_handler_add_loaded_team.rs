/// 1:1 translation of com.fumbbl.ffb.server.handler.ServerCommandHandlerAddLoadedTeam.
use ffb_model::enums::{GameStatus, NetCommandId};
use ffb_model::model::team::Team;
use crate::game_cache::GameCache;
use crate::net::commands::internal_server_command::InternalServerCommand;
use crate::net::commands::internal_server_command_add_loaded_team::InternalServerCommandAddLoadedTeam;

pub struct ServerCommandHandlerAddLoadedTeam;

impl ServerCommandHandlerAddLoadedTeam {
    pub fn new() -> Self {
        Self
    }

    /// Java: getId() — returns NetCommandId for ADD_LOADED_TEAM.
    pub fn get_id(&self) -> NetCommandId {
        NetCommandId::InternalServerAddLoadedTeam
    }

    /// Java: handleCommand(ReceivedCommand) — handles adding a loaded team to the game.
    ///
    /// `team` corresponds to `command.getTeam()`. The Rust
    /// `InternalServerCommandAddLoadedTeam` does not yet carry a typed `Team` field
    /// (that command struct predates the `Team` model port), so it is passed in
    /// explicitly here — this preserves the real 1:1 business logic below rather
    /// than inventing a substitute.
    ///
    /// `GameCache::add_team_to_game` (added in Phase ZX.2) and `Game::status` (a
    /// `GameStatus`, unlike Java where status lives on the server-side `GameState`
    /// wrapper instead of `Game` itself) now exist, so the real business logic —
    /// resolving `homeTeam`, swapping the team into the game/field model, and the
    /// `GameStatus::Scheduled` branch (log "GAME SCHEDULED") — is ported for real below.
    /// Java's `else` tail, `InternalServerCommandFumbblTeamLoaded` handed back to the
    /// dispatch queue, is sent by the dispatcher from `handle_command_with_follow_up`'s result.
    pub fn handle_command(
        &self,
        command: &InternalServerCommandAddLoadedTeam,
        team: Team,
        game_cache: &mut GameCache,
    ) -> bool {
        self.handle_command_with_follow_up(command, team, game_cache);
        true
    }

    /// `handle_command`, returning the follow-up Java hands back to the dispatch queue
    /// (:63-69): `Some(homeTeam)` when `InternalServerCommandFumbblTeamLoaded(gameId, coach,
    /// homeTeam, accountProperties)` is to be dispatched with this command's session (a game
    /// that is not SCHEDULED), `None` otherwise.
    pub fn handle_command_with_follow_up(
        &self,
        command: &InternalServerCommandAddLoadedTeam,
        team: Team,
        game_cache: &mut GameCache,
    ) -> Option<bool> {
        let game_id = command.get_game_id();
        let debug_log = game_cache.debug_log();

        let game_state = match game_cache.get_game_state_by_id_mut(game_id) {
            Some(gs) => gs,
            None => {
                // Java: getServer().getDebugLog().log(ERROR, command.getGameId(), "No gamestate
                // found in command or cache, should only happen if command was created during
                // scheduling a game and has been serialized");
                log::error!(
                    "game {}: no gamestate found in command or cache, should only happen if \
                     command was created during scheduling a game and has been serialized",
                    game_id
                );
                return None;
            }
        };

        let existing_home_team_id = match game_state.get_game() {
            Some(g) => g.team_home.id.clone(),
            None => {
                log::error!(
                    "game {}: no gamestate found in command or cache, should only happen if \
                     command was created during scheduling a game and has been serialized",
                    game_id
                );
                return None;
            }
        };

        // Java: game.teamsAreSkeletons(); — a marker; the skeletons themselves are the
        // GameState's `team_skeleton_xml` entries (below).

        // Java: Boolean homeTeam = command.getHomeTeam();
        //       if (homeTeam == null) homeTeam = (!StringTool.isProvided(game.getTeamHome().getId())
        //           || team.getId().equals(game.getTeamHome().getId()));
        let home_team = command
            .get_home_team()
            .unwrap_or_else(|| resolve_home_team(&existing_home_team_id, &team.id));

        // Java: the added team is the TeamSkeleton itself; its XML stays with the game until
        // ServerCommandHandlerFumbblGameChecked inflates it.
        match &command.team_xml {
            Some(xml) => { game_state.team_skeleton_xml.insert(team.id.clone(), xml.clone()); }
            None => { game_state.team_skeleton_xml.remove(&team.id); }
        }

        // Java: getServer().getGameCache().addTeamToGame(gameState, team, homeTeam);
        let game = game_state.get_game_mut().expect("checked above");
        GameCache::add_team_to_game(game, team, home_team);

        if GameStatus::Scheduled == game.status {
            // Java :53-61: "GAME SCHEDULED <home> vs. <away>" at WARN once both teams are in.
            if !game.team_home.id.is_empty() && !game.team_away.id.is_empty() {
                let line = format!("GAME SCHEDULED {} vs. {}", game.team_home.name, game.team_away.name);
                if let Some(log) = debug_log {
                    log.log(ffb_engine::i_server_log_level::IServerLogLevel::WARN, game_id, &line);
                }
            }
            None
        } else {
            // Java :63-68: `InternalServerCommandFumbblTeamLoaded(gameState.getId(), coach,
            // homeTeam, accountProperties)` with this session, sent by the dispatcher.
            Some(home_team)
        }
    }
}

/// Java: the null-`homeTeam` inference inside `handleCommand`:
/// `!StringTool.isProvided(game.getTeamHome().getId()) || team.getId().equals(game.getTeamHome().getId())`.
fn resolve_home_team(existing_home_team_id: &str, team_id: &str) -> bool {
    existing_home_team_id.is_empty() || team_id == existing_home_team_id
}

impl Default for ServerCommandHandlerAddLoadedTeam {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn handle_command_missing_gamestate_returns_true() {
        let h = ServerCommandHandlerAddLoadedTeam::new();
        let mut cache = GameCache::new();
        let command = InternalServerCommandAddLoadedTeam::new(999, "coach".into(), None, team("t1"), vec![]);
        let t = team("t1");
        assert!(h.handle_command(&command, t, &mut cache));
    }

    #[test]
    fn handle_command_unstarted_game_returns_true() {
        // GameState exists in the cache but has no driver/Game yet (mirrors the Java case of a
        // serialized command referencing a gamestate that was never fully created).
        let h = ServerCommandHandlerAddLoadedTeam::new();
        let mut cache = GameCache::new();
        let game_id = cache.create_game_state();
        let command = InternalServerCommandAddLoadedTeam::new(game_id, "coach".into(), None, team("t1"), vec![]);
        let t = team("t1");
        assert!(h.handle_command(&command, t, &mut cache));
    }

    #[test]
    fn handle_command_scheduled_status_adds_team_and_logs_scheduled() {
        use ffb_model::enums::Rules;

        let h = ServerCommandHandlerAddLoadedTeam::new();
        let mut cache = GameCache::new();
        let game_id = cache.create_game_state();
        {
            let gs = cache.get_game_state_by_id_mut(game_id).unwrap();
            let mut home_placeholder = team("");
            home_placeholder.id = String::new();
            gs.start_game(home_placeholder, team("away1"), Rules::Bb2025, 0);
            gs.get_game_mut().unwrap().status = GameStatus::Scheduled;
        }
        let command = InternalServerCommandAddLoadedTeam::new(game_id, "coach".into(), None, team("home1"), vec![]);
        let t = team("home1");
        assert!(h.handle_command(&command, t, &mut cache));

        let game = cache.get_game_state_by_id(game_id).unwrap().get_game().unwrap();
        assert_eq!(game.team_home.id, "home1");
        assert_eq!(game.status, GameStatus::Scheduled);
    }

    #[test]
    fn handle_command_non_scheduled_status_still_adds_team() {
        use ffb_model::enums::Rules;

        let h = ServerCommandHandlerAddLoadedTeam::new();
        let mut cache = GameCache::new();
        let game_id = cache.create_game_state();
        {
            let gs = cache.get_game_state_by_id_mut(game_id).unwrap();
            gs.start_game(team("oldhome"), team("away1"), Rules::Bb2025, 0);
            // Default status from `GameState::start_game` is not `Scheduled`, so this
            // exercises the (currently unwired) redispatch branch instead of the log branch.
        }
        let command = InternalServerCommandAddLoadedTeam::new(game_id, "coach".into(), Some(true), team("newhome"), vec![]);
        let t = team("newhome");
        assert!(h.handle_command(&command, t, &mut cache));

        let game = cache.get_game_state_by_id(game_id).unwrap().get_game().unwrap();
        assert_eq!(game.team_home.id, "newhome");
    }

    /// Java :44-50: the added team is the TeamSkeleton FumbblRequestLoadTeam built; its XML stays
    /// with the game for FumbblGameChecked's inflation.
    #[test]
    fn a_skeleton_team_keeps_its_xml_on_the_game_state() {
        use ffb_model::enums::Rules;
        let h = ServerCommandHandlerAddLoadedTeam::new();
        let mut cache = GameCache::new();
        let game_id = cache.create_game_state();
        cache.get_game_state_by_id_mut(game_id).unwrap().start_game(team("oldhome"), team("away1"), Rules::Bb2025, 0);
        let command = InternalServerCommandAddLoadedTeam::new(game_id, "coach".into(), Some(true), team("newhome"), vec![])
            .with_team_xml("<team id=\"newhome\"/>".into());
        assert!(h.handle_command(&command, team("newhome"), &mut cache));
        let gs = cache.get_game_state_by_id(game_id).unwrap();
        assert_eq!(gs.team_skeleton_xml.get("newhome").map(String::as_str), Some("<team id=\"newhome\"/>"));
    }

    /// Java :51-68: a SCHEDULED game only logs; any other game hands FumbblTeamLoaded back
    /// with the resolved home flag (here inferred: the team's id is the home team's).
    #[test]
    fn only_a_game_that_is_not_scheduled_follows_up_with_team_loaded() {
        use ffb_model::enums::Rules;
        let h = ServerCommandHandlerAddLoadedTeam::new();
        let mut cache = GameCache::new();
        let game_id = cache.create_game_state();
        cache.get_game_state_by_id_mut(game_id).unwrap().start_game(team("h"), team("a"), Rules::Bb2025, 0);
        let command = InternalServerCommandAddLoadedTeam::new(game_id, "coach".into(), None, team("h"), vec![]);
        assert_eq!(h.handle_command_with_follow_up(&command, team("h"), &mut cache), Some(true));
        let command = InternalServerCommandAddLoadedTeam::new(game_id, "coach".into(), Some(false), team("a"), vec![]);
        assert_eq!(h.handle_command_with_follow_up(&command, team("a"), &mut cache), Some(false));
        cache.get_game_state_by_id_mut(game_id).unwrap().get_game_mut().unwrap().status = GameStatus::Scheduled;
        assert_eq!(h.handle_command_with_follow_up(&command, team("a"), &mut cache), None);
        assert_eq!(h.handle_command_with_follow_up(&command, team("a"), &mut GameCache::new()), None);
    }

    #[test]
    fn resolve_home_team_empty_existing_id_is_home() {
        assert!(resolve_home_team("", "away-team"));
    }

    #[test]
    fn resolve_home_team_matching_id_is_home() {
        assert!(resolve_home_team("t1", "t1"));
    }

    #[test]
    fn resolve_home_team_non_matching_id_is_not_home() {
        assert!(!resolve_home_team("t1", "t2"));
    }
}
