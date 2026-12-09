/// 1:1 translation of com.fumbbl.ffb.server.admin.AdminServlet.
/// HTTP servlet handling admin commands for the game server.
///
/// Java wires this to a live `FantasyFootballServer` (game cache, DB queries, session manager,
/// communication layer) that does not exist in this simplified server crate yet. Commands that
/// only touch that plumbing (`cache`, `stats`, `portrait`, `redeploy`, `schedule`, and the
/// `InternalServerCommand*` dispatches inside `close`/`delete`/`upload`/`concede`) are ported as
/// XML-shape-only stubs; commands whose logic is pure parameter parsing / XML building
/// (`challenge`, `loglevel`, `block`/`unblock`, `close`, `delete`, `upload`, `backup`,
/// `concede`, `message`, `forcelog`, `list`) are fully ported, including the `blockingNewGames`
/// flag which is now tracked on this struct directly instead of on `FantasyFootballServer`.
///
/// The challenge and its response are Java's `PasswordChallenge` MD5 forms
/// ([`super::admin_challenge`], [`super::admin_response`]).
pub struct AdminServlet {
    last_challenge: Option<String>,
    /// Java `getServer().isBlockingNewGames()` as the route last read it (for `/schedule`).
    pub blocking_new_games: bool,
    /// What `/cache` renders (Java `handleCache` reads the GameCache and the session manager),
    /// filled by the route.
    pub cache_view: Vec<CacheGame>,
    /// `/portrait`'s answer: the coach's SETTING_UI_LAYOUT equals SETTING_LAYOUT_PORTRAIT
    /// (Java `handlePortrait` reads it with DbUserSettingsQuery), filled by the route.
    pub portrait: bool,
    /// What `/stats` reports (Java `handleStats` reads the server's parts), filled by the route.
    pub stats_view: StatsView,
    /// `/redeploy`: Java `getGameCache().findActiveGames().getEntriesSorted()` as (home coach,
    /// away coach), filled by the route.
    pub active_games: Vec<(String, String)>,
    /// `/redeploy`: Java `getServer().isInTestMode()`, filled by the route.
    pub test_mode: bool,
}

/// Java `handleStats` (:652-711): the command queue, Fortuna, the cache, the sessions.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StatsView {
    pub queue_length: usize,
    pub rekeyings: u64,
    pub num_bytes: u64,
    pub cache_size: usize,
    pub cache_active: usize,
    pub sessions_open: usize,
    pub sessions_closed: usize,
}

/// One game of Java `handleCache` (:619-647).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CacheGame {
    pub id: i64,
    pub name: Option<String>,
    pub status: Option<String>,
    pub team_home: Option<String>,
    pub team_away: Option<String>,
    /// `DateTool.formatTimestamp(game.getStarted())`.
    pub started: Option<String>,
    pub finished: Option<String>,
    pub players: usize,
    pub spectators: usize,
}

/// The character escaping Java's `UtilXml.addValueElement` gets from its TransformerHandler.
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// An attribute value as the TransformerHandler writes it (also `"`).
fn xml_attr_escape(s: &str) -> String {
    xml_escape(s).replace('"', "&quot;")
}

impl CacheGame {
    fn to_xml(&self) -> String {
        let mut s = format!("<game id=\"{}\"", self.id);
        if let Some(name) = &self.name {
            s.push_str(&format!(" name=\"{name}\""));
        }
        s.push('>');
        for (tag, value) in [("status", &self.status), ("teamHome", &self.team_home), ("teamAway", &self.team_away),
                             ("started", &self.started), ("finished", &self.finished)] {
            if let Some(v) = value {
                s.push_str(&format!("<{tag}>{v}</{tag}>"));
            }
        }
        s.push_str(&format!("<connections players=\"{}\" spectators=\"{}\"/></game>", self.players, self.spectators));
        s
    }
}

/// What a command does to the server beyond its XML (Java calls the server directly; the route
/// carries these out with the server's handles).
pub enum AdminEffect {
    /// `getServer().getCommunication().handleCommand(internalCommand)`.
    Internal(crate::net::commands::any_internal_server_command::AnyInternalServerCommand),
    /// `getServer().getCommunication().sendAdminMessage(messages)`.
    AdminMessage(Vec<String>),
    /// `getServer().setBlockingNewGames(blocking)`.
    SetBlockingNewGames(bool),
    /// `/schedule`'s `latch.await()` on the game-id listener; the route writes
    /// `<gameId>` before the status once the id is heard.
    AwaitGameId(tokio::sync::oneshot::Receiver<i64>),
    /// `/shutdown`: `new Thread(() -> getServer().stop(0)).start()`.
    Shutdown,
    /// `/backup`: `getServer().getRequestProcessor().add(new ServerRequestSaveReplay(gameId))`.
    SaveReplay(i64),
    /// `/forcelog`: `getServer().getDebugLog().forceLog(gameId)`.
    ForceLog(i64),
    /// `/loglevel`: `getServer().getDebugLog().setLogLevel(logLevel)`.
    SetLogLevel(i32),
    /// `/redeploy`: `redeployHandler.redeploy(getServer(), branch)` (exits the process).
    Redeploy(Option<String>),
}

impl AdminServlet {
    // Command name constants
    pub const BACKUP: &'static str = "backup";
    pub const BLOCK: &'static str = "block";
    pub const CACHE: &'static str = "cache";
    pub const CHALLENGE: &'static str = "challenge";
    pub const CLOSE: &'static str = "close";
    pub const CONCEDE: &'static str = "concede";
    pub const DELETE: &'static str = "delete";
    pub const LIST: &'static str = "list";
    pub const LOGLEVEL: &'static str = "loglevel";
    pub const MESSAGE: &'static str = "message";
    pub const REFRESH: &'static str = "refresh";
    pub const SCHEDULE: &'static str = "schedule";
    pub const SHUTDOWN: &'static str = "shutdown";
    pub const STATS: &'static str = "stats";
    pub const UNBLOCK: &'static str = "unblock";
    pub const UPLOAD: &'static str = "upload";
    pub const FORCE_LOG: &'static str = "forcelog";
    pub const PORTRAIT: &'static str = "portrait";
    pub const PURGE_TEST: &'static str = "purgetest";
    pub const LOGFILE: &'static str = "logfile";
    pub const REDEPLOY: &'static str = "redeploy";

    pub const STATUS_OK: &'static str = "ok";
    pub const STATUS_FAIL: &'static str = "fail";

    // Request parameter constants
    pub const PARAMETER_BRANCH: &'static str = "branch";
    pub const PARAMETER_COACH: &'static str = "coach";
    pub const PARAMETER_RESPONSE: &'static str = "response";
    pub const PARAMETER_GAME_ID: &'static str = "gameId";
    pub const PARAMETER_TEAM_ID: &'static str = "teamId";
    pub const PARAMETER_STATUS: &'static str = "status";
    pub const PARAMETER_MESSAGE: &'static str = "message";
    pub const PARAMETER_TEAM_HOME_ID: &'static str = "teamHomeId";
    pub const PARAMETER_TEAM_AWAY_ID: &'static str = "teamAwayId";
    pub const PARAMETER_VALUE: &'static str = "value";
    pub const PARAMETER_LIMIT: &'static str = "limit";
    pub const PARAMETER_PERFORM: &'static str = "perform";
    pub const PARAMETER_FORCE: &'static str = "force";

    pub fn new() -> Self {
        Self {
            last_challenge: None,
            blocking_new_games: false,
            cache_view: Vec::new(),
            portrait: false,
            stats_view: StatsView::default(),
            active_games: Vec::new(),
            test_mode: false,
        }
    }

    /// Java `handleChallenge` (:237-240): MD5 of `ADMIN_SALT + currentTimeMillis`, hex.
    fn hash_challenge(salt: &str, now_millis: i64) -> String {
        super::admin_challenge(salt, now_millis)
    }

    pub fn parse_game_id(&self, s: &str) -> i64 {
        if s.is_empty() {
            return 0;
        }
        s.parse::<i64>().unwrap_or(0)
    }

    /// Java `checkResponse` (:790-803): the response must equal
    /// `createResponse(lastChallenge, fromHexString(ADMIN_PASSWORD))`. Consumes the challenge
    /// (one-shot), as Java's `fLastChallenge = null` at the end.
    pub fn check_response(&mut self, response: &str, admin_password: &str) -> bool {
        let is_ok = match &self.last_challenge {
            Some(challenge) => super::admin_response(challenge, admin_password).as_deref() == Some(response),
            None => false,
        };
        self.last_challenge = None;
        is_ok
    }

    /// Java doGet (:160-165): `handler.startDocument()` -- the JDK transformer writes the XML
    /// declaration (`standalone="no"`) -- then the admin element. (Java also indents; not here.)
    fn wrap_admin_xml(is_ok: bool, body: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?><admin>{}<status>{}</status></admin>",
            body,
            if is_ok { Self::STATUS_OK } else { Self::STATUS_FAIL }
        )
    }

    /// Routes a GET command (the XML only; see [`Self::handle_get_with_effects`]).
    pub fn handle_get(
        &mut self,
        command: &str,
        params: &std::collections::HashMap<String, String>,
        admin_password: &str,
        admin_salt: &str,
        now_millis: i64,
        admin_list: Option<&super::admin_list::AdminList>,
    ) -> String {
        self.handle_get_with_effects(command, params, admin_password, admin_salt, now_millis, admin_list).0
    }

    /// Java `doGet` (:144-233). `admin_salt`/`now_millis` are used only for [`Self::CHALLENGE`];
    /// `admin_password` gates every other command via [`Self::check_response`]. Returns the XML
    /// and what the command does to the server, for the caller to carry out.
    pub fn handle_get_with_effects(
        &mut self,
        command: &str,
        params: &std::collections::HashMap<String, String>,
        admin_password: &str,
        admin_salt: &str,
        now_millis: i64,
        admin_list: Option<&super::admin_list::AdminList>,
    ) -> (String, Vec<AdminEffect>) {
        use crate::net::commands::any_internal_server_command::AnyInternalServerCommand as Internal;
        use crate::net::commands::internal_server_command_close_game::InternalServerCommandCloseGame;
        use crate::net::commands::internal_server_command_delete_game::InternalServerCommandDeleteGame;
        use crate::net::commands::internal_server_command_upload_game::InternalServerCommandUploadGame;
        if command == Self::CHALLENGE {
            let challenge = Self::hash_challenge(admin_salt, now_millis);
            self.last_challenge = Some(challenge.clone());
            return (Self::wrap_admin_xml(true, &format!("<challenge>{}</challenge>", challenge)), vec![]);
        }
        if command == Self::CACHE {
            // Java handleCache (:605-650): the games sorted by id, how many are ACTIVE, each game.
            let mut games = self.cache_view.clone();
            games.sort_by_key(|g| g.id);
            let active = games.iter().filter(|g| g.status.as_deref() == Some(ffb_model::enums::GameStatus::Active.name())).count();
            let body: String = games.iter().map(|g| g.to_xml()).collect();
            return (Self::wrap_admin_xml(true, &format!("<cache size=\"{}\" activeGames=\"{active}\">{body}</cache>", games.len())), vec![]);
        }

        let response = params.get(Self::PARAMETER_RESPONSE).map(|s| s.as_str()).unwrap_or("");
        if !self.check_response(response, admin_password) {
            return (Self::wrap_admin_xml(false, ""), vec![]);
        }

        let get = |key: &str| params.get(key).map(|s| s.as_str()).unwrap_or("");
        let game_id_string = get(Self::PARAMETER_GAME_ID);
        let game_id = self.parse_game_id(game_id_string);

        let xml = match command {
            // Java handleShutdown (:713-720): `initiated` in _TIMESTAMP_FORMAT
            // (yyyy-MM-dd'T'HH:mm:ss.SSS), then the server stops.
            Self::SHUTDOWN => {
                let initiated = ffb_model::util::java_json::format_date_millis(now_millis);
                return (Self::wrap_admin_xml(true, &format!("<shutdown initiated=\"{initiated}\"/>")), vec![AdminEffect::Shutdown]);
            }
            // Java handleRefresh (:722-727).
            Self::REFRESH => Self::wrap_admin_xml(true, &format!(
                "<refresh initiated=\"{}\"/>", ffb_model::util::java_json::format_date_millis(now_millis))),
            // Java handleStats (:652-711).
            Self::STATS => {
                let s = &self.stats_view;
                Self::wrap_admin_xml(true, &format!(
                    "<stats><communication queueLength=\"{}\"></communication>\
                     <fortuna rekeyings=\"{}\" numBytes=\"{}\"></fortuna>\
                     <cache size=\"{}\" active=\"{}\" inactive=\"{}\"></cache>\
                     <sessions size=\"{}\" open=\"{}\" closed=\"{}\"></sessions></stats>",
                    s.queue_length, s.rekeyings, s.num_bytes,
                    s.cache_size, s.cache_active, s.cache_size - s.cache_active,
                    s.sessions_open + s.sessions_closed, s.sessions_open, s.sessions_closed))
            }
            // Java handleBlock (:459-468).
            Self::BLOCK => {
                return (Self::wrap_admin_xml(true, "<block/>"), vec![AdminEffect::SetBlockingNewGames(true)]);
            }
            Self::UNBLOCK => {
                return (Self::wrap_admin_xml(true, "<unblock/>"), vec![AdminEffect::SetBlockingNewGames(false)]);
            }
            // Java handleLogLevel (:449-457): `Integer.parseInt(value)`, 0 when missing. (A value
            // that is not a number throws in Java and answers no XML; here it changes nothing.)
            Self::LOGLEVEL => {
                let value = get(Self::PARAMETER_VALUE);
                let level = if value.is_empty() { Some(0) } else { value.parse::<i32>().ok() };
                let effects = level.map(AdminEffect::SetLogLevel).into_iter().collect();
                return (Self::wrap_admin_xml(true, &format!("<loglevel value=\"{}\"/>", value)), effects);
            }
            // Java handleClose (:419-432): InternalServerCommandCloseGame.
            Self::CLOSE => {
                let effects = if game_id > 0 { vec![AdminEffect::Internal(Internal::CloseGame(InternalServerCommandCloseGame::new(game_id)))] } else { vec![] };
                return (self.game_id_command(game_id_string, "close"), effects);
            }
            // Java handleForceLog (:434-447): DebugLog.forceLog(gameId).
            Self::FORCE_LOG => {
                let effects = if game_id > 0 { vec![AdminEffect::ForceLog(game_id)] } else { vec![] };
                return (self.game_id_command(game_id_string, "forcelog"), effects);
            }
            // Java handleDelete (:481-495): close, then delete with the games info.
            Self::DELETE => {
                let effects = if game_id > 0 {
                    vec![
                        AdminEffect::Internal(Internal::CloseGame(InternalServerCommandCloseGame::new(game_id))),
                        AdminEffect::Internal(Internal::DeleteGame(InternalServerCommandDeleteGame::new(game_id, true))),
                    ]
                } else {
                    vec![]
                };
                return (self.game_id_command(game_id_string, "delete"), effects);
            }
            // Java handleUpload (:509-522): InternalServerCommandUploadGame(gameId).
            Self::UPLOAD => {
                let effects = if game_id > 0 { vec![AdminEffect::Internal(Internal::UploadGame(InternalServerCommandUploadGame::new(game_id)))] } else { vec![] };
                return (self.game_id_command(game_id_string, "upload"), effects);
            }
            // Java handleBackup (:524-536): ServerRequestSaveReplay(gameId).
            Self::BACKUP => {
                let effects = if game_id > 0 { vec![AdminEffect::SaveReplay(game_id)] } else { vec![] };
                return (self.game_id_command(game_id_string, "backup"), effects);
            }
            // Java handleConcede (:539-558): InternalServerCommandUploadGame(gameId, teamId).
            Self::CONCEDE => {
                let team_id = get(Self::PARAMETER_TEAM_ID);
                if team_id.is_empty() || team_id == "0" {
                    return (Self::wrap_admin_xml(false, "<error>Invalid or missing teamId parameter</error>"), vec![]);
                }
                if game_id > 0 {
                    let upload = InternalServerCommandUploadGame::new_with_conceding(game_id, Some(team_id.to_string()));
                    return (
                        Self::wrap_admin_xml(true, &format!("<concede gameId=\"{}\" teamId=\"{}\"/>",
                            xml_attr_escape(game_id_string), xml_attr_escape(team_id))),
                        vec![AdminEffect::Internal(Internal::UploadGame(upload))],
                    );
                }
                Self::wrap_admin_xml(false, "<error>Invalid or missing gameId parameter</error>")
            }
            // Java handleMessage (:497-507): sendAdminMessage to every session.
            Self::MESSAGE => {
                let message = get(Self::PARAMETER_MESSAGE);
                if message.is_empty() {
                    Self::wrap_admin_xml(false, "<message/>")
                } else {
                    return (
                        Self::wrap_admin_xml(true, &format!("<message>{}</message>", xml_escape(message))),
                        vec![AdminEffect::AdminMessage(vec![message.to_string()])],
                    );
                }
            }
            // Java handleList (:560-591) + addGames (:777-788): the list element carries the status
            // and gameId parameters as given, then the size; the entries come from the two DB
            // queries the route ran (`admin_list`).
            Self::LIST => {
                let mut attributes = String::new();
                let status = get(Self::PARAMETER_STATUS);
                if !status.is_empty() {
                    attributes.push_str(&format!(" gameStatus=\"{status}\""));
                }
                if !game_id_string.is_empty() {
                    attributes.push_str(&format!(" gameId=\"{game_id_string}\""));
                }
                let list = admin_list.map(|l| l.size()).unwrap_or(0);
                attributes.push_str(&format!(" size=\"{list}\""));
                if list == 0 {
                    Self::wrap_admin_xml(true, &format!("<list{attributes}/>"))
                } else {
                    let entries = admin_list
                        .map(|l| l.get_entries().iter().map(|e| e.to_xml()).collect::<String>())
                        .unwrap_or_default();
                    Self::wrap_admin_xml(true, &format!("<list{attributes}>{entries}</list>"))
                }
            }
            // Java handlePurge (:730-769): the oldest `limit` test games (DbTestGameListQuery, run
            // by the route into `admin_list`) as a list; with perform each is deleted
            // (InternalServerCommandDeleteGame(id, true)).
            Self::PURGE_TEST => {
                let limit = get(Self::PARAMETER_LIMIT);
                if limit.is_empty() || limit.parse::<i64>().map(|v| v < 1).unwrap_or(true) {
                    return (Self::wrap_admin_xml(false, ""), vec![]);
                }
                let entries: Vec<&super::admin_list_entry::AdminListEntry> =
                    admin_list.map(|l| l.get_entries().iter().collect()).unwrap_or_default();
                let list_xml = if entries.is_empty() {
                    "<list size=\"0\"/>".to_string()
                } else {
                    format!("<list size=\"{}\">{}</list>", entries.len(), entries.iter().map(|e| e.to_xml()).collect::<String>())
                };
                let perform = params
                    .get(Self::PARAMETER_PERFORM)
                    .map(|v| v.eq_ignore_ascii_case("true"))
                    .unwrap_or(false);
                let effects = if perform {
                    entries.iter().map(|e| AdminEffect::Internal(Internal::DeleteGame(
                        InternalServerCommandDeleteGame::new(e.get_game_id(), true)))).collect()
                } else {
                    vec![]
                };
                return (Self::wrap_admin_xml(true, &format!("{list_xml}<deleted>{perform}</deleted>")), effects);
            }
            // Java handleSchedule (:383-417).
            Self::SCHEDULE => {
                let team_home_id = get(Self::PARAMETER_TEAM_HOME_ID);
                if team_home_id.is_empty() || team_home_id == "0" {
                    return (Self::wrap_admin_xml(false, &format!("<error>Invalid parameter {}</error>", Self::PARAMETER_TEAM_HOME_ID)), vec![]);
                }
                let team_away_id = get(Self::PARAMETER_TEAM_AWAY_ID);
                if team_away_id.is_empty() || team_away_id == "0" {
                    return (Self::wrap_admin_xml(false, &format!("<error>Invalid parameter {}</error>", Self::PARAMETER_TEAM_AWAY_ID)), vec![]);
                }
                let element = format!("<schedule teamHomeId=\"{team_home_id}\" teamAwayId=\"{team_away_id}\"/>");
                if self.blocking_new_games {
                    return (Self::wrap_admin_xml(false, &format!("{element}<error>No new games allowed</error>")), vec![]);
                }
                let mut schedule = crate::net::commands::internal_server_command_schedule_game::InternalServerCommandScheduleGame::new(
                    team_home_id.to_string(), team_away_id.to_string());
                let (tx, rx) = tokio::sync::oneshot::channel();
                schedule.set_game_id_listener(tx);
                return (
                    Self::wrap_admin_xml(true, &element),
                    vec![AdminEffect::Internal(Internal::ScheduleGame(schedule)), AdminEffect::AwaitGameId(rx)],
                );
            }
            // Java handlePortrait (:593-603).
            Self::PORTRAIT => Self::wrap_admin_xml(true, &format!("<isPortrait>{}</isPortrait>", self.portrait)),
            // Java handleRedeploy (:354-381): unless forced, active games are listed, everyone is
            // warned and nothing happens; else the redeploy (which ends the process).
            Self::REDEPLOY => {
                let force = get(Self::PARAMETER_FORCE).eq_ignore_ascii_case("true");
                if !force && !self.active_games.is_empty() {
                    let games: String = self.active_games.iter()
                        .map(|(home, away)| format!("<game>{}</game>", xml_escape(&format!("{home} vs {away}"))))
                        .collect();
                    let mut messages = vec!["System will go down for redeploy shortly.".to_string()];
                    if !self.test_mode {
                        messages.push("Please try to finish your current turn and then close the client.".to_string());
                    }
                    return (Self::wrap_admin_xml(false, &format!("<games>{games}</games>")), vec![AdminEffect::AdminMessage(messages)]);
                }
                let branch = params.get(Self::PARAMETER_BRANCH).cloned();
                return (Self::wrap_admin_xml(true, ""), vec![AdminEffect::Redeploy(branch)]);
            }
            _ => Self::wrap_admin_xml(false, ""),
        };
        (xml, vec![])
    }

    /// Java's game-id handlers (close, forcelog, delete, upload, backup): the element with the
    /// `gameId` attribute as given is written first (`addAttribute` skips a null value), then
    /// the error when the id is not a positive number.
    fn game_id_command(&self, game_id_string: &str, tag: &str) -> String {
        let element = if game_id_string.is_empty() {
            format!("<{tag}/>")
        } else {
            format!("<{tag} gameId=\"{}\"/>", xml_attr_escape(game_id_string))
        };
        if self.parse_game_id(game_id_string) > 0 {
            Self::wrap_admin_xml(true, &element)
        } else {
            Self::wrap_admin_xml(false, &format!("{element}<error>Invalid or missing gameId parameter</error>"))
        }
    }
}

impl Default for AdminServlet {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn extract_challenge(xml: &str) -> String {
        xml.split("<challenge>").nth(1).unwrap().split("</challenge>").next().unwrap().to_string()
    }

    #[test]
    fn challenge_command_bypasses_check_response() {
        let mut servlet = AdminServlet::new();
        let params = std::collections::HashMap::new();
        let xml = servlet.handle_get(AdminServlet::CHALLENGE, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        assert!(xml.contains("<challenge>"));
        assert!(xml.contains(AdminServlet::STATUS_OK));
    }

    #[test]
    fn other_commands_require_valid_response() {
        let mut servlet = AdminServlet::new();
        let params = std::collections::HashMap::new();
        servlet.handle_get(AdminServlet::CHALLENGE, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);

        let mut bad_params = std::collections::HashMap::new();
        bad_params.insert(AdminServlet::PARAMETER_RESPONSE.to_string(), "wrong".to_string());
        let xml = servlet.handle_get(AdminServlet::REFRESH, &bad_params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        assert!(xml.contains(AdminServlet::STATUS_FAIL));

        // Re-issue a challenge since the previous check_response call consumed it.
        let challenge_xml = servlet.handle_get(AdminServlet::CHALLENGE, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        let challenge = extract_challenge(&challenge_xml);
        let mut good_params = std::collections::HashMap::new();
        good_params.insert(
            AdminServlet::PARAMETER_RESPONSE.to_string(),
            crate::admin::admin_response(&challenge, "5ebe2294ecd0e0f08eab7690d2a6ee69").unwrap(),
        );
        let xml = servlet.handle_get(AdminServlet::REFRESH, &good_params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        assert!(xml.contains(AdminServlet::STATUS_OK));
        assert!(xml.contains("<refresh"));
    }

    fn authorized_params(servlet: &mut AdminServlet) -> std::collections::HashMap<String, String> {
        let empty = std::collections::HashMap::new();
        let challenge_xml = servlet.handle_get(AdminServlet::CHALLENGE, &empty, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        let challenge = extract_challenge(&challenge_xml);
        let mut params = std::collections::HashMap::new();
        params.insert(AdminServlet::PARAMETER_RESPONSE.to_string(), crate::admin::admin_response(&challenge, "5ebe2294ecd0e0f08eab7690d2a6ee69").unwrap());
        params
    }

    /// Java handleBlock (:459-468): `setBlockingNewGames(true / false)` on the server.
    #[test]
    fn block_and_unblock_set_the_servers_flag() {
        let mut servlet = AdminServlet::new();
        let params = authorized_params(&mut servlet);
        let (_, effects) = servlet.handle_get_with_effects(AdminServlet::BLOCK, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        assert!(matches!(effects.as_slice(), [AdminEffect::SetBlockingNewGames(true)]));

        let params = authorized_params(&mut servlet);
        let (_, effects) = servlet.handle_get_with_effects(AdminServlet::UNBLOCK, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        assert!(matches!(effects.as_slice(), [AdminEffect::SetBlockingNewGames(false)]));
    }

    /// Java handleDelete (:481-495) closes, then deletes with the games info; handleConcede
    /// (:552) uploads with the conceding team; handleMessage (:501) messages every session.
    #[test]
    fn delete_concede_and_message_reach_the_server() {
        use crate::net::commands::any_internal_server_command::AnyInternalServerCommand as Internal;
        let pw = "5ebe2294ecd0e0f08eab7690d2a6ee69";
        let mut servlet = AdminServlet::new();
        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_GAME_ID.to_string(), "42".to_string());
        let (_, effects) = servlet.handle_get_with_effects(AdminServlet::DELETE, &params, pw, "salt", 1000, None);
        assert!(matches!(effects.as_slice(), [AdminEffect::Internal(Internal::CloseGame(_)), AdminEffect::Internal(Internal::DeleteGame(_))]));

        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_GAME_ID.to_string(), "42".to_string());
        params.insert(AdminServlet::PARAMETER_TEAM_ID.to_string(), "t1".to_string());
        let (_, effects) = servlet.handle_get_with_effects(AdminServlet::CONCEDE, &params, pw, "salt", 1000, None);
        assert!(matches!(effects.as_slice(), [AdminEffect::Internal(Internal::UploadGame(_))]));

        // Java handleMessage (:497-507) through the TransformerHandler: the text escaped.
        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_MESSAGE.to_string(), "a < b & c".to_string());
        let (xml, _) = servlet.handle_get_with_effects(AdminServlet::MESSAGE, &params, pw, "salt", 1000, None);
        assert!(xml.contains("<message>a &lt; b &amp; c</message>"), "{xml}");
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>"));

        // Java handleBackup (:524-536): `<backup gameId>` and ServerRequestSaveReplay(gameId).
        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_GAME_ID.to_string(), "42".to_string());
        let (xml, effects) = servlet.handle_get_with_effects(AdminServlet::BACKUP, &params, pw, "salt", 1000, None);
        assert!(xml.contains("<backup gameId=\"42\"/>"), "{xml}");
        assert!(matches!(effects.as_slice(), [AdminEffect::SaveReplay(42)]));

        // Java handleRedeploy (:354-381): active games block it unless forced (listed, everyone
        // warned, the test-mode line left out on a test server); forced, the redeploy.
        servlet.active_games = vec![("Ann".into(), "Bob".into())];
        servlet.test_mode = true;
        let params = authorized_params(&mut servlet);
        let (xml, effects) = servlet.handle_get_with_effects(AdminServlet::REDEPLOY, &params, pw, "salt", 1000, None);
        assert_eq!(xml, "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?><admin><games><game>Ann vs Bob</game></games><status>fail</status></admin>");
        assert!(matches!(effects.as_slice(), [AdminEffect::AdminMessage(m)] if m.len() == 1));
        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_FORCE.to_string(), "TRUE".to_string());
        params.insert(AdminServlet::PARAMETER_BRANCH.to_string(), "main".to_string());
        let (_, effects) = servlet.handle_get_with_effects(AdminServlet::REDEPLOY, &params, pw, "salt", 1000, None);
        assert!(matches!(effects.as_slice(), [AdminEffect::Redeploy(Some(b))] if b == "main"));

        // Java handleForceLog (:434-447) and handleLogLevel (:449-457).
        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_GAME_ID.to_string(), "42".to_string());
        let (xml, effects) = servlet.handle_get_with_effects(AdminServlet::FORCE_LOG, &params, pw, "salt", 1000, None);
        assert!(xml.contains("<forcelog gameId=\"42\"/>"), "{xml}");
        assert!(matches!(effects.as_slice(), [AdminEffect::ForceLog(42)]));
        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_VALUE.to_string(), "4".to_string());
        let (xml, effects) = servlet.handle_get_with_effects(AdminServlet::LOGLEVEL, &params, pw, "salt", 1000, None);
        assert!(xml.contains("<loglevel value=\"4\"/>"), "{xml}");
        assert!(matches!(effects.as_slice(), [AdminEffect::SetLogLevel(4)]));

        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_MESSAGE.to_string(), "down soon".to_string());
        let (_, effects) = servlet.handle_get_with_effects(AdminServlet::MESSAGE, &params, pw, "salt", 1000, None);
        assert!(matches!(effects.as_slice(), [AdminEffect::AdminMessage(m)] if m == &vec!["down soon".to_string()]));
    }

    /// Java handleSchedule (:383-417): the schedule element; blocked -> "No new games allowed";
    /// otherwise the schedule command goes out with a game-id listener the route awaits.
    #[test]
    fn schedule_dispatches_and_waits_for_the_game_id_unless_blocked() {
        use crate::net::commands::any_internal_server_command::AnyInternalServerCommand as Internal;
        let pw = "5ebe2294ecd0e0f08eab7690d2a6ee69";
        let mut servlet = AdminServlet::new();
        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_TEAM_HOME_ID.to_string(), "h1".to_string());
        params.insert(AdminServlet::PARAMETER_TEAM_AWAY_ID.to_string(), "a1".to_string());
        servlet.blocking_new_games = true;
        let (xml, effects) = servlet.handle_get_with_effects(AdminServlet::SCHEDULE, &params, pw, "salt", 1000, None);
        assert!(xml.contains("<schedule teamHomeId=\"h1\" teamAwayId=\"a1\"/><error>No new games allowed</error>"));
        assert!(effects.is_empty());

        servlet.blocking_new_games = false;
        let mut params2 = authorized_params(&mut servlet);
        params2.extend(params.into_iter().filter(|(k, _)| k != AdminServlet::PARAMETER_RESPONSE));
        let (xml, effects) = servlet.handle_get_with_effects(AdminServlet::SCHEDULE, &params2, pw, "salt", 1000, None);
        assert!(xml.contains("<status>ok</status>"));
        let mut effects = effects.into_iter();
        let Some(AdminEffect::Internal(Internal::ScheduleGame(cmd))) = effects.next() else { panic!("schedule") };
        let Some(AdminEffect::AwaitGameId(mut rx)) = effects.next() else { panic!("wait") };
        cmd.notify_game_id(77);
        assert_eq!(rx.try_recv().unwrap(), 77);
    }

    /// Java handleCache (:605-650): size, active games, the games sorted by id with their
    /// optional elements and connections; no response check.
    #[test]
    fn cache_lists_the_games_by_id() {
        let mut servlet = AdminServlet::new();
        servlet.cache_view = vec![
            CacheGame { id: 9, status: Some("scheduled".into()), players: 0, spectators: 1, ..Default::default() },
            CacheGame { id: 3, name: Some("G".into()), status: Some("active".into()), team_home: Some("Reds".into()),
                started: Some("2026-12-05 10:00:00.000".into()), players: 2, ..Default::default() },
        ];
        let xml = servlet.handle_get(AdminServlet::CACHE, &std::collections::HashMap::new(), "", "", 0, None);
        assert_eq!(xml, "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?><admin><cache size=\"2\" activeGames=\"1\">\
            <game id=\"3\" name=\"G\"><status>active</status><teamHome>Reds</teamHome><started>2026-12-05 10:00:00.000</started>\
            <connections players=\"2\" spectators=\"0\"/></game>\
            <game id=\"9\"><status>scheduled</status><connections players=\"0\" spectators=\"1\"/></game>\
            </cache><status>ok</status></admin>");
    }

    /// Java handleStats (:681-708), handleShutdown (:715-718), handlePurge (:755-765).
    #[test]
    fn stats_shutdown_and_purge_as_java() {
        use crate::net::commands::any_internal_server_command::AnyInternalServerCommand as Internal;
        let pw = "5ebe2294ecd0e0f08eab7690d2a6ee69";
        let mut servlet = AdminServlet::new();
        servlet.stats_view = StatsView { queue_length: 0, rekeyings: 3, num_bytes: 80, cache_size: 4, cache_active: 1, sessions_open: 2, sessions_closed: 0 };
        let params = authorized_params(&mut servlet);
        let xml = servlet.handle_get(AdminServlet::STATS, &params, pw, "salt", 1000, None);
        assert!(xml.contains("<fortuna rekeyings=\"3\" numBytes=\"80\"></fortuna><cache size=\"4\" active=\"1\" inactive=\"3\"></cache>\
            <sessions size=\"2\" open=\"2\" closed=\"0\"></sessions>"), "{xml}");

        let params = authorized_params(&mut servlet);
        let (xml, effects) = servlet.handle_get_with_effects(AdminServlet::SHUTDOWN, &params, pw, "salt", 0, None);
        assert!(xml.contains("<shutdown initiated=\"1970-01-01T00:00:00.000\"/>"));
        assert!(matches!(effects.as_slice(), [AdminEffect::Shutdown]));

        let mut list = super::super::admin_list::AdminList::new();
        list.add(super::super::admin_list_entry::AdminListEntry::new(5));
        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_LIMIT.to_string(), "10".to_string());
        params.insert(AdminServlet::PARAMETER_PERFORM.to_string(), "TRUE".to_string());
        let (xml, effects) = servlet.handle_get_with_effects(AdminServlet::PURGE_TEST, &params, pw, "salt", 0, Some(&list));
        assert!(xml.contains("<list size=\"1\"><game") && xml.contains("<deleted>true</deleted>"), "{xml}");
        assert!(matches!(effects.as_slice(), [AdminEffect::Internal(Internal::DeleteGame(_))]));
    }

    /// Java handlePortrait (:600): `<isPortrait>` with the coach's layout.
    #[test]
    fn portrait_answers_the_layout() {
        let mut servlet = AdminServlet::new();
        servlet.portrait = true;
        let params = authorized_params(&mut servlet);
        let xml = servlet.handle_get(AdminServlet::PORTRAIT, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        assert_eq!(xml, "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?><admin><isPortrait>true</isPortrait><status>ok</status></admin>");
    }

    /// Java writes the command's element before the gameId error (:421-430).
    #[test]
    fn an_invalid_game_id_still_writes_the_element_first() {
        let mut servlet = AdminServlet::new();
        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_GAME_ID.to_string(), "x".to_string());
        let (xml, effects) = servlet.handle_get_with_effects(AdminServlet::CLOSE, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        assert_eq!(xml, "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?><admin><close gameId=\"x\"/><error>Invalid or missing gameId parameter</error><status>fail</status></admin>");
        assert!(effects.is_empty());
    }

    #[test]
    fn close_with_valid_game_id_succeeds() {
        let mut servlet = AdminServlet::new();
        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_GAME_ID.to_string(), "42".to_string());
        let xml = servlet.handle_get(AdminServlet::CLOSE, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        assert!(xml.contains(AdminServlet::STATUS_OK));
        assert!(xml.contains("gameId=\"42\""));
    }

    #[test]
    fn close_with_missing_game_id_fails() {
        let mut servlet = AdminServlet::new();
        let params = authorized_params(&mut servlet);
        let xml = servlet.handle_get(AdminServlet::CLOSE, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        assert!(xml.contains(AdminServlet::STATUS_FAIL));
    }

    #[test]
    fn concede_requires_team_id_and_game_id() {
        let mut servlet = AdminServlet::new();
        let params = authorized_params(&mut servlet);
        let xml = servlet.handle_get(AdminServlet::CONCEDE, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        assert!(xml.contains("teamId"));
        assert!(xml.contains(AdminServlet::STATUS_FAIL));

        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_TEAM_ID.to_string(), "3".to_string());
        params.insert(AdminServlet::PARAMETER_GAME_ID.to_string(), "42".to_string());
        let xml = servlet.handle_get(AdminServlet::CONCEDE, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        assert!(xml.contains(AdminServlet::STATUS_OK));
    }

    #[test]
    fn list_with_entries_renders_admin_list_entries() {
        let mut servlet = AdminServlet::new();
        let params = authorized_params(&mut servlet);
        let mut list = super::super::admin_list::AdminList::new();
        list.add(super::super::admin_list_entry::AdminListEntry::new(1));
        let xml = servlet.handle_get(AdminServlet::LIST, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, Some(&list));
        assert!(xml.contains("size=\"1\""));
        assert!(xml.contains("<game"));
    }

    /// Java handleList (:562-577) + addGames: `gameStatus` and `gameId` as given, then `size`.
    #[test]
    fn list_carries_its_parameters_before_the_size() {
        let mut servlet = AdminServlet::new();
        let mut params = authorized_params(&mut servlet);
        params.insert(AdminServlet::PARAMETER_STATUS.to_string(), "Active".to_string());
        params.insert(AdminServlet::PARAMETER_GAME_ID.to_string(), "12".to_string());
        let list = super::super::admin_list::AdminList::new();
        let xml = servlet.handle_get(AdminServlet::LIST, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, Some(&list));
        assert_eq!(xml, "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?><admin><list gameStatus=\"Active\" gameId=\"12\" size=\"0\"/><status>ok</status></admin>");
    }

    #[test]
    fn purge_test_without_limit_fails() {
        let mut servlet = AdminServlet::new();
        let params = authorized_params(&mut servlet);
        let xml = servlet.handle_get(AdminServlet::PURGE_TEST, &params, "5ebe2294ecd0e0f08eab7690d2a6ee69", "salt", 1000, None);
        assert!(xml.contains(AdminServlet::STATUS_FAIL));
    }

    #[test]
    fn parse_game_id_returns_zero_for_invalid_input() {
        let servlet = AdminServlet::new();
        assert_eq!(servlet.parse_game_id("not-a-number"), 0);
        assert_eq!(servlet.parse_game_id("42"), 42);
    }
}
