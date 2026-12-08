//! A built-in agent in a coach's seat (BACKLOG §P P6, no Java counterpart: Java's opponent AI is
//! a second client process, `ffb-ai` `AiMain`).
//!
//! `FFB_BOT=<teamId>[:<agent>]` seats an agent as the coach of that team in every game a human
//! coach opens: when the first coach has joined with a team, the bot joins the same game through
//! the ordinary `InternalServerCommandJoinApproved` path with a session nobody listens on, and
//! from then on answers every engine prompt that is addressed to its side. Agents: `heuristic`
//! (the scripted agent of the parity suites, default), `random`, `model` (the learned policy of
//! ml/game_bc, served by the command in `FFB_BOT_MODEL_CMD`). `scripts/play_bot.py` starts the
//! server this way together with a Java client.
//!
//! Who a prompt is addressed to follows the Java client: each `Dialog*Handler.showDialog()` decides
//! from the dialog parameter whether the local coach answers ([`addressee`]).
use ffb_engine::action::Action;
use ffb_engine::agent::{Agent, HeuristicAgent, RandomAgent};
use ffb_engine::step::driver::DriverGameState;
use ffb_engine::legal_actions::TeamSide;
use ffb_model::model::game::Game;
use ffb_model::prompts::AgentPrompt;

/// The session id of the `index`-th bot seated in `game_id`: far above the socket counter's range.
pub fn session_id(game_id: i64, index: usize) -> u64 {
    u64::MAX - 1 - game_id.unsigned_abs() * 2 - index as u64
}

/// The "session" that opens `FFB_BOT_GAME` (no client behind it).
pub const HOST_SESSION: u64 = u64::MAX;

/// The bots seated, by game id, and the games whose bots are being played by a [`play`] task.
#[derive(Default)]
pub struct BotTable {
    pub seats: std::collections::HashMap<i64, Vec<BotSeat>>,
    pub running: std::collections::HashSet<i64>,
}

/// `FFB_BOT_DELAY_MS`: the pause after each bot command, so a coach or a spectator can follow
/// the play (default 300; 0 for tests).
pub fn delay() -> std::time::Duration {
    let ms = std::env::var("FFB_BOT_DELAY_MS").ok().and_then(|v| v.trim().parse::<u64>().ok()).unwrap_or(300);
    std::time::Duration::from_millis(ms)
}

/// Plays the bots of one game: one command at a time for as long as the engine waits for one of
/// them, each synced to the clients like a coach's command. Ends when a coach has to answer (the
/// next coach command starts it again) or the game is over.
pub async fn play(
    game_cache: std::sync::Arc<std::sync::Mutex<crate::game_cache::GameCache>>,
    session_manager: std::sync::Arc<std::sync::Mutex<crate::net::session_manager::SessionManager>>,
    bots: std::sync::Arc<std::sync::Mutex<BotTable>>,
    game_id: i64,
    delay: std::time::Duration,
    db: crate::db::db_connection_manager::DbConnectionManager,
) {
    loop {
        let (acted, end_game_tail, fumbbl_update) = {
            // lock order: game cache, then bots (as the command handler)
            let mut gc = game_cache.lock().unwrap();
            let mut table = bots.lock().unwrap();
            let (acted, tail, update, unmap) = match gc.get_game_state_by_id_mut(game_id) {
                Some(gs) => {
                    let acted = step(gs, &mut table, &session_manager);
                    let update = crate::util::server_game_sync::take_fumbbl_update(gs);
                    let unmap = crate::util::server_game_sync::take_remove_name_mapping(gs);
                    (acted, crate::util::server_game_sync::take_end_game_tail(gs), update, unmap)
                }
                None => (false, None, None, None),
            };
            // Java StepInitStartGame :93 when a bot's command started the game.
            if let Some(started) = unmap {
                gc.remove_mapping_after_start(started);
            }
            if !acted {
                // cleared under the cache lock: a coach command that arrives later starts a new task
                table.running.remove(&game_id);
            }
            (acted, tail, update)
        };
        // Java StepEndTurn's updateFumbblGame when a bot's command ended the turn (FUMBBL mode).
        if let Some(update) = fumbbl_update {
            crate::util::server_game_sync::run_fumbbl_update(update, &game_cache, &session_manager).await;
        }
        // Java StepEndGame's server tail when a bot's command finished the game (:50-65).
        if let Some(tail) = end_game_tail {
            crate::util::server_game_sync::run_end_game_tail(tail, &game_cache, &db, &session_manager).await;
        }
        if !acted {
            break;
        }
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
    }
}

/// One bot command, if the engine waits for a seated bot. False: nothing to do for now.
fn step(
    gs: &mut crate::game_state::GameState,
    table: &mut BotTable,
    session_manager: &std::sync::Mutex<crate::net::session_manager::SessionManager>,
) -> bool {
    let game_id = gs.get_id();
    let Some(seats) = table.seats.get_mut(&game_id) else { return false };
    let next = gs.driver.as_ref().and_then(|driver| {
        seats.iter_mut().find_map(|seat| seat.next_action(driver).map(|action| (seat.side, action)))
    });
    let Some((side, action)) = next else {
        if gs.is_finished() {
            table.seats.remove(&game_id);
        } else if let Some(driver) = gs.driver.as_ref() {
            if let Some(prompt) = driver.current_prompt() {
                log::debug!(
                    "game {game_id}: bot waits; {:?} answers {} (dialog {:?})",
                    addressee(&driver.game, prompt),
                    format!("{prompt:?}").chars().take(120).collect::<String>(),
                    driver.game.dialog_parameter.as_ref().map(|d| d.get_id()),
                );
            }
        }
        return false;
    };
    log::debug!("game {game_id}: engine <- {action:?} (bot {side:?})");
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| gs.handle_action(side, action))) {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => {
            log::warn!("game {game_id}: engine rejected the bot's action: {e}");
            return false;
        }
        Err(_) => {
            log::error!("game {game_id}: engine panicked on a bot command");
            table.seats.remove(&game_id);
            return false;
        }
    }
    crate::util::server_game_sync::sync_game(gs, session_manager);
    if gs.is_finished() {
        if let Some(g) = gs.get_game() {
            log::info!(
                "GAME FINISHED game {game_id}: {} {} - {} {}",
                g.team_home.name, g.game_result.home.score, g.game_result.away.score, g.team_away.name
            );
        }
        table.seats.remove(&game_id);
        return false;
    }
    true
}

/// `FFB_BOT`, parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotConfig {
    pub team_id: String,
    pub agent: String,
}

impl BotConfig {
    pub fn parse(spec: &str) -> Option<Self> {
        let mut parts = spec.splitn(2, ':');
        let team_id = parts.next()?.trim();
        if team_id.is_empty() {
            return None;
        }
        let agent = parts.next().map(str::trim).filter(|a| !a.is_empty()).unwrap_or("heuristic");
        Some(Self { team_id: team_id.to_string(), agent: agent.to_string() })
    }

    /// `FFB_BOT`: one seat, or two separated by a comma (agent against agent).
    pub fn parse_all(spec: &str) -> Vec<Self> {
        spec.split(',').filter_map(Self::parse).take(2).collect()
    }

    pub fn from_env() -> Vec<Self> {
        std::env::var("FFB_BOT").map(|s| Self::parse_all(&s)).unwrap_or_default()
    }
}

/// A bot in a coach's seat of one game.
pub struct BotSeat {
    pub side: TeamSide,
    agent: Box<dyn Agent + Send>,
    /// The bot's CLIENT_START_GAME has been sent.
    start_sent: bool,
    /// The prompt answered last and how often in a row (a prompt the agent cannot move past).
    last: (String, u32),
}

impl BotSeat {
    pub fn new(side: TeamSide, agent: &str, seed: u64) -> Result<Self, String> {
        let agent: Box<dyn Agent + Send> = match agent {
            "heuristic" => Box::new(HeuristicAgent::new(seed, 1.0)),
            "random" => Box::new(RandomAgent::new(seed)),
            // The learned policy of ml/game_bc: a child process answers its decisions
            // (`FFB_BOT_MODEL_CMD`, e.g. `python ml/game_bc/serve.py --ckpt <file> --device cpu`),
            // the scripted agent the few it was not trained on. `FFB_MODEL_JOINT` / `FFB_MODEL_HIRE`
            // select the checkpoint's label round, as in the arena.
            "model" => {
                let cmd = std::env::var("FFB_BOT_MODEL_CMD")
                    .map_err(|_| "FFB_BOT=<team>:model needs FFB_BOT_MODEL_CMD (the model server command)".to_string())?;
                Box::new(ffb_parity::model_agent::ModelAgent::new(&cmd, seed, 1.0)?)
            }
            other => return Err(format!("unknown bot agent {other:?} (heuristic, random, model)")),
        };
        Ok(Self { side, agent, start_sent: false, last: (String::new(), 0) })
    }

    /// The bot's next command, if the engine waits for one from its side.
    pub fn next_action(&mut self, driver: &DriverGameState) -> Option<Action> {
        if driver.is_finished() || !driver.has_waiting_step() {
            return None;
        }
        let Some(prompt) = driver.current_prompt() else {
            // Java StepInitStartGame waits for both coaches' CLIENT_START_GAME and shows no dialog
            // of its own (the fresh game carries DialogStartGameParameter).
            if self.start_sent {
                return None;
            }
            self.start_sent = true;
            return Some(Action::StartGame { home: self.side == TeamSide::Home });
        };
        if !addressee(&driver.game, prompt).includes(self.side) {
            return None;
        }
        let text = format!("{prompt:?}");
        if text == self.last.0 {
            self.last.1 += 1;
            if self.last.1 > 200 {
                log::error!("bot: stuck on {}", text.chars().take(200).collect::<String>());
                return None;
            }
        } else {
            self.last = (text, 0);
        }
        Some(self.agent.act(driver))
    }
}

/// The coach who has to answer `prompt`.
///
/// A prompt without a Java dialog (activation, move, setup, pushback...) is the acting coach's:
/// the Java client acts on it from the turn mode while `game.isHomePlaying()` holds for it. A
/// prompt with a dialog is answered by the coach the Java client shows the dialog to.
pub fn addressee(game: &Game, prompt: &AgentPrompt) -> Addressee {
    use ffb_model::dialog::dialog_id::DialogId;
    let side = |home: bool| Addressee::Side(if home { TeamSide::Home } else { TeamSide::Away });
    let acting = side(game.home_playing);
    // PushbackLogicModule (:61, :83): a coach clicks only unlocked squares whose `isHomeChoice()`
    // holds in its own (the away coach's: transformed) model. Side Step hands the choice to the
    // defender's coach (SidestepBehaviour :73 `setHomeChoice(sideStepHomePlayer)`).
    if let AgentPrompt::Pushback { .. } = prompt {
        if let Some(sq) = game.field_model.pushback_squares.iter().find(|s| !s.locked) {
            return side(sq.home_choice);
        }
        return acting;
    }
    if crate::util::server_game_sync::prompt_without_dialog(prompt) {
        return acting;
    }
    let Some(dialog) = game.dialog_parameter.as_ref() else { return acting };
    let json = dialog.to_json_value(game.rules).unwrap_or(serde_json::Value::Null);
    // `game.getTeamHome().hasPlayer(player)`
    let owner = |player_id: Option<&str>| match player_id {
        Some(id) if game.team_home.has_player(id) => Some(side(true)),
        Some(id) if game.team_away.has_player(id) => Some(side(false)),
        _ => None,
    };
    // `game.getTeamHome().getId().equals(teamId)`
    let team = |team_id: Option<&str>| match team_id {
        Some(id) if id == game.team_home.id => Some(side(true)),
        Some(id) if id == game.team_away.id => Some(side(false)),
        _ => None,
    };
    let by_rule = match dialog.get_id() {
        // DialogStartGameHandler / DialogPenaltyShootoutHandler: every coach answers.
        DialogId::START_GAME | DialogId::PENALTY_SHOOTOUT => Some(Addressee::Both),
        // DialogFollowupChoiceHandler / DialogBloodlustActionHandler: hasPlayer(actingPlayer).
        DialogId::FOLLOWUP_CHOICE | DialogId::BLOODLUST_ACTION => owner(game.acting_player.player_id.as_deref()),
        // DialogPickUpChoiceHandler: hasPlayer(game.getDefender()).
        DialogId::PICK_UP_CHOICE => owner(game.defender_id.as_deref()),
        // DialogDefenderActionHandler: the owner of the selected target, else of the defender.
        DialogId::DEFENDER_ACTION => {
            let selected = game.field_model.target_selection_state.as_ref()
                .and_then(|t| t.get_selected_player_id().cloned());
            owner(selected.as_deref().or(game.defender_id.as_deref()))
        }
        // DialogInterceptionHandler: the coach who does NOT own the thrower.
        DialogId::INTERCEPTION => match owner(json["throwerId"].as_str()) {
            Some(Addressee::Side(TeamSide::Home)) => Some(side(false)),
            Some(Addressee::Side(TeamSide::Away)) => Some(side(true)),
            other => other,
        },
        // DialogTouchbackHandler: `!game.isHomePlaying()`.
        DialogId::TOUCHBACK => Some(side(!game.home_playing)),
        // DialogReRollRegenerationMultipleHandler: hasPlayer(playerIds[0]).
        DialogId::RE_ROLL_REGENERATION_MULTIPLE => owner(json["playerIds"][0].as_str()),
        // DialogUseInducementHandler reads the team, not the player the parameter also carries.
        DialogId::USE_INDUCEMENT => team(json["teamId"].as_str()),
        // Every other handler: the choosing team, the team, or the owner of the player named;
        // a dialog naming none of them is shown while `game.isHomePlaying()`.
        _ => team(json["choosingTeamId"].as_str())
            .or_else(|| team(json["teamId"].as_str()))
            .or_else(|| owner(json["playerId"].as_str())),
    };
    by_rule.unwrap_or(acting)
}

/// Who answers a prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Addressee {
    Side(TeamSide),
    Both,
}

impl Addressee {
    pub fn includes(self, side: TeamSide) -> bool {
        match self {
            Addressee::Side(s) => s == side,
            Addressee::Both => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_parses_team_and_agent() {
        assert_eq!(BotConfig::parse("teamHumanBattleLore"),
            Some(BotConfig { team_id: "teamHumanBattleLore".into(), agent: "heuristic".into() }));
        assert_eq!(BotConfig::parse("t1:random"),
            Some(BotConfig { team_id: "t1".into(), agent: "random".into() }));
        assert_eq!(BotConfig::parse(""), None);
    }

    fn game() -> Game {
        use ffb_model::model::player::Player;
        use ffb_model::model::team::Team;
        let team = |id: &str| {
            let mut t = Team::default();
            t.id = id.into();
            t.players.push(Player { id: format!("{id}1"), ..Default::default() });
            t
        };
        Game::new(team("home"), team("away"), ffb_model::enums::Rules::Bb2025)
    }

    fn dialog(id: ffb_model::dialog::dialog_id::DialogId) -> ffb_model::dialog::dialog_parameter_factory::DialogParameter {
        ffb_model::dialog::dialog_parameter_factory::DialogParameterFactory.create_dialog_parameter(Some(id)).unwrap()
    }

    /// The Java client's handlers: a prompt without a dialog is the acting coach's; the touchback
    /// goes to the coach who is NOT playing; the start-game dialog to both.
    #[test]
    fn addressee_follows_the_java_dialog_handlers() {
        use ffb_model::dialog::dialog_id::DialogId;
        let mut g = game();
        g.home_playing = false;
        let activate = AgentPrompt::ActivatePlayer { eligible_players: vec![] };
        assert_eq!(addressee(&g, &activate), Addressee::Side(TeamSide::Away));
        g.home_playing = true;
        assert_eq!(addressee(&g, &activate), Addressee::Side(TeamSide::Home));

        let touchback = AgentPrompt::Touchback { eligible_players: vec![] };
        g.dialog_parameter = Some(dialog(DialogId::TOUCHBACK));
        assert_eq!(addressee(&g, &touchback), Addressee::Side(TeamSide::Away));
        // a dialog that lingers while the engine asks for an activation does not move the prompt
        assert_eq!(addressee(&g, &activate), Addressee::Side(TeamSide::Home));

        g.dialog_parameter = Some(dialog(DialogId::START_GAME));
        assert!(addressee(&g, &touchback).includes(TeamSide::Home));
        assert!(addressee(&g, &touchback).includes(TeamSide::Away));

        // FOLLOWUP_CHOICE: the owner of the acting player, whoever's turn the flag says it is
        g.dialog_parameter = Some(dialog(DialogId::FOLLOWUP_CHOICE));
        g.acting_player.player_id = Some("away1".into());
        assert_eq!(addressee(&g, &touchback), Addressee::Side(TeamSide::Away));
    }

    /// PushbackLogicModule :61/:83 over PushbackSquare.transform (:68-72 flips homeChoice): the
    /// coach whose unlocked squares are `homeChoice` in its own model answers the pushback --
    /// the acting coach normally, the defender's after Side Step (SidestepBehaviour :73).
    #[test]
    fn the_pushback_goes_to_the_coach_whose_choice_the_squares_are() {
        use ffb_model::types::PushbackSquare;
        let mut g = game();
        g.home_playing = true;
        let pushback = AgentPrompt::Pushback { attacker_id: "home1".into(), defender_id: "away1".into(), squares: vec![] };
        let c = ffb_model::types::FieldCoordinate::new(5, 5);
        g.field_model.pushback_squares = vec![PushbackSquare::new(c, ffb_model::enums::Direction::North, true)];
        assert_eq!(addressee(&g, &pushback), Addressee::Side(TeamSide::Home));
        // Side Step: the away defender's coach chooses
        g.field_model.pushback_squares = vec![PushbackSquare::new(c, ffb_model::enums::Direction::North, false)];
        assert_eq!(addressee(&g, &pushback), Addressee::Side(TeamSide::Away));
        // a locked (already chosen) square does not decide
        let mut locked = PushbackSquare::new(c, ffb_model::enums::Direction::North, false);
        locked.locked = true;
        g.field_model.pushback_squares = vec![locked];
        assert_eq!(addressee(&g, &pushback), Addressee::Side(TeamSide::Home));
    }

    #[test]
    fn unknown_agent_is_refused() {
        assert!(BotSeat::new(TeamSide::Away, "nope", 1).is_err());
        assert!(BotSeat::new(TeamSide::Away, "heuristic", 1).is_ok());
    }
}
